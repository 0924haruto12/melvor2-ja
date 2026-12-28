//! Windows-safe file replacement, streaming hashes, backups, smart install,
//! and safe restore.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ecfg;
use crate::pck::{self, PckIndex, JA_PCK_PATH, PROJECT_BINARY_PATH};

pub const PATCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BACKUP_PCK_NAME: &str = "Melvor2.pck.orig";
pub const BACKUP_META_NAME: &str = "backup_meta.json";
pub const CHUNK_SIZE: usize = 4 * 1024 * 1024;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Create a unique temporary sibling path in `dst`'s parent directory.
pub(crate) fn temp_sibling(dst: &Path, tag: &str) -> PathBuf {
    let parent = dst
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let name = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{name}.{tag}.{}.{n}.tmp", std::process::id()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Streaming SHA-256 of a file in 4 MB chunks.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|e| format!("ファイルを開けません ({}): {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("ファイルを読み込めません ({}): {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

/// SHA-256 of an in-memory byte slice as lowercase hex.
pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_lower(&hasher.finalize())
}

/// Atomic replacement on Unix (`rename`), and unique-sibling swap with rollback on Windows.
pub fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::rename(tmp, dst)
    }

    #[cfg(not(unix))]
    {
        let swap_old = temp_sibling(dst, "swap_old");
        let dst_existed = dst.exists();
        if dst_existed {
            fs::rename(dst, &swap_old)?;
            if let Err(err) = fs::rename(tmp, dst) {
                if let Err(rb_err) = fs::rename(&swap_old, dst) {
                    return Err(std::io::Error::new(
                        err.kind(),
                        format!(
                            "置換失敗 ({err}) かつロールバック失敗 ({rb_err})。元ファイルは {} に残っています",
                            swap_old.display()
                        ),
                    ));
                }
                return Err(err);
            }
            let _ = fs::remove_file(&swap_old);
        } else {
            fs::rename(tmp, dst)?;
        }
        Ok(())
    }
}

fn copy_atomic(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("出力先フォルダを作成できません ({}): {e}", parent.display())
            })?;
        }
    }
    let tmp = temp_sibling(dst, "copy");
    let copy = || -> Result<(), String> {
        let mut fin = File::open(src)
            .map_err(|e| format!("コピー元を開けません ({}): {e}", src.display()))?;
        let mut fout = File::create(&tmp)
            .map_err(|e| format!("一時ファイルを作成できません ({}): {e}", tmp.display()))?;
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = fin
                .read(&mut buf)
                .map_err(|e| format!("コピー元を読み込めません ({}): {e}", src.display()))?;
            if n == 0 {
                break;
            }
            fout.write_all(&buf[..n])
                .map_err(|e| format!("一時ファイルへ書き込めません ({}): {e}", tmp.display()))?;
        }
        fout.flush()
            .map_err(|e| format!("一時ファイルをフラッシュできません: {e}"))?;
        fout.sync_all()
            .map_err(|e| format!("一時ファイルを同期できません: {e}"))?;
        Ok(())
    };
    if let Err(e) = copy() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    replace_file(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("ファイルを置き換えできません ({}): {e}", dst.display())
    })
}

/// Backup metadata stored next to `Melvor2.pck.orig`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupMeta {
    pub pck_path: String,
    pub game_version: String,
    pub original_sha256: String,
    #[serde(default)]
    pub patched_sha256: Option<String>,
    pub patcher_version: String,
}

fn normalized_path_key(pck_path: &Path) -> String {
    let resolved = fs::canonicalize(pck_path)
        .or_else(|_| std::path::absolute(pck_path))
        .unwrap_or_else(|_| pck_path.to_path_buf());
    let mut s = resolved.to_string_lossy().into_owned();
    if cfg!(windows) {
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            s = stripped.to_string();
        }
        s = s.to_ascii_lowercase();
    }
    s
}

/// Cross-platform base backup directory:
/// `<data_local_dir>/melvor2-ja-patcher/backups/`.
pub fn backup_root_dir() -> Result<PathBuf, String> {
    let base = dirs::data_local_dir()
        .ok_or_else(|| "バックアップ用のデータディレクトリを特定できませんでした".to_string())?;
    Ok(base.join("melvor2-ja-patcher").join("backups"))
}

/// Per-PCK backup directory keyed by the first 16 hex chars of SHA-256(normalized path).
pub fn backup_dir_for(pck_path: &Path) -> Result<PathBuf, String> {
    let key = normalized_path_key(pck_path);
    let hash = sha256_bytes(key.as_bytes());
    Ok(backup_root_dir()?.join(&hash[..16]))
}

pub fn read_meta_from(backup_dir: &Path) -> Result<Option<BackupMeta>, String> {
    let path = backup_dir.join(BACKUP_META_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "バックアップ情報を読み込めません ({}): {e}",
                path.display()
            ))
        }
    };
    let meta: BackupMeta = serde_json::from_str(&text).map_err(|e| {
        format!(
            "バックアップ情報の JSON が破損しています ({}): {e}",
            path.display()
        )
    })?;
    Ok(Some(meta))
}

fn write_meta(backup_dir: &Path, meta: &BackupMeta) -> Result<(), String> {
    fs::create_dir_all(backup_dir).map_err(|e| {
        format!(
            "バックアップフォルダを作成できません ({}): {e}",
            backup_dir.display()
        )
    })?;
    let json = serde_json::to_string_pretty(meta)
        .map_err(|e| format!("バックアップ情報の JSON 変換に失敗しました: {e}"))?;
    let dst = backup_dir.join(BACKUP_META_NAME);
    let tmp = temp_sibling(&dst, "meta");
    let write = || -> Result<(), String> {
        let mut f = File::create(&tmp)
            .map_err(|e| format!("一時メタファイルを作成できません ({}): {e}", tmp.display()))?;
        f.write_all(format!("{json}\n").as_bytes())
            .map_err(|e| format!("一時メタファイルを書き込めません: {e}"))?;
        f.flush()
            .map_err(|e| format!("一時メタファイルをフラッシュできません: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("一時メタファイルを同期できません: {e}"))?;
        Ok(())
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    replace_file(&tmp, &dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!(
            "バックアップ情報を置き換えできません ({}): {e}",
            dst.display()
        )
    })
}

fn inspect_patch_state(pck_path: &Path, index: &PckIndex) -> Result<(bool, bool, String), String> {
    let entry = index.find_entry(PROJECT_BINARY_PATH).ok_or_else(|| {
        format!(
            "PCK に {PROJECT_BINARY_PATH} がありません: {}",
            pck_path.display()
        )
    })?;
    let pb = index.read_entry(pck_path, entry)?;
    let has_entry = index.has_entry(JA_PCK_PATH);
    let has_reg = ecfg::read_translations(&pb)
        .map(|list| list.iter().any(|s| s == ecfg::JA_RES_PATH))
        .unwrap_or(false);
    let version = ecfg::read_game_version(&pb).unwrap_or_else(|| "unknown".to_string());
    Ok((has_entry, has_reg, version))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// The target had no `Locale/ja.po` or registration; a fresh backup was taken first.
    FreshBackup,
    /// The target was already patched; re-patched from the verified clean backup.
    RepatchFromBackup,
    /// The target was externally modified after patching; re-patched in place without touching the backup.
    RepatchInPlace,
}

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub pck_path: PathBuf,
    pub backup_path: PathBuf,
    pub meta: BackupMeta,
    pub mode: InstallMode,
}

/// Smart install: per-PCK backups, partial-patch detection, `patched_sha256`
/// tracking, and verify-before-swap patching.
pub fn install(pck_path: &Path, ja_po_bytes: &[u8]) -> Result<InstallResult, String> {
    let dir = backup_dir_for(pck_path)?;
    install_into_dir(pck_path, ja_po_bytes, &dir)
}

fn validate_clean_backup(
    backup_pck: &Path,
    backup_dir: &Path,
    expected_version: &str,
) -> Result<(String, Option<BackupMeta>), String> {
    if !backup_pck.is_file() {
        return Err(
            "元の PCK のバックアップが見つかりません。Steam の「ゲームファイルの整合性を確認」で元に戻してから再実行してください。"
                .to_string(),
        );
    }
    let meta = read_meta_from(backup_dir)?;
    let backup_sha = sha256_file(backup_pck)?;
    let backup_index = PckIndex::open(backup_pck)?;
    let (b_entry, b_reg, backup_version) = inspect_patch_state(backup_pck, &backup_index)?;
    if b_entry || b_reg {
        return Err("バックアップが未パッチの PCK ではないため使用できません".to_string());
    }
    if backup_version != expected_version {
        return Err(format!(
            "対象 PCK のバージョン ({expected_version}) とバックアップ ({backup_version}) が一致しません。Steam の「ゲームファイルの整合性を確認」で元に戻してから再実行してください。"
        ));
    }
    if let Some(m) = &meta {
        if !m.original_sha256.is_empty() && m.original_sha256 != backup_sha {
            return Err(
                "バックアップファイルが変更または破損しています。中止しました。".to_string(),
            );
        }
    }
    Ok((backup_sha, meta))
}

pub(crate) fn install_into_dir(
    pck_path: &Path,
    ja_po_bytes: &[u8],
    backup_dir: &Path,
) -> Result<InstallResult, String> {
    fs::create_dir_all(backup_dir).map_err(|e| {
        format!(
            "バックアップフォルダを作成できません ({}): {e}",
            backup_dir.display()
        )
    })?;
    let backup_pck = backup_dir.join(BACKUP_PCK_NAME);

    let target_index = PckIndex::open(pck_path)?;
    let (has_entry, has_reg, target_version) = inspect_patch_state(pck_path, &target_index)?;
    let pck_key = normalized_path_key(pck_path);

    let (source_pck, mode, original_sha256, preserve_meta) = if !has_entry && !has_reg {
        // Fresh backup of the clean target (covers first install and Steam updates).
        let original_sha = sha256_file(pck_path)?;
        copy_atomic(pck_path, &backup_pck)?;
        let copied_sha = sha256_file(&backup_pck)?;
        if copied_sha != original_sha {
            return Err("バックアップの SHA-256 が元ファイルと一致しません".to_string());
        }
        let pending_meta = BackupMeta {
            pck_path: pck_key.clone(),
            game_version: target_version.clone(),
            original_sha256: original_sha.clone(),
            patched_sha256: None,
            patcher_version: PATCHER_VERSION.to_string(),
        };
        write_meta(backup_dir, &pending_meta)?;
        (
            backup_pck.clone(),
            InstallMode::FreshBackup,
            original_sha,
            None,
        )
    } else if has_entry != has_reg {
        // Partially patched or corrupted PCK: recover from verified clean backup if possible.
        let (backup_sha, _) = validate_clean_backup(&backup_pck, backup_dir, &target_version)
            .map_err(|e| format!("部分的にパッチされた PCK を検出しました。{e}"))?;
        (
            backup_pck.clone(),
            InstallMode::RepatchFromBackup,
            backup_sha,
            None,
        )
    } else {
        // Already patched (both entry and registration present).
        let current_sha = sha256_file(pck_path)?;
        let (backup_sha, existing_meta) =
            validate_clean_backup(&backup_pck, backup_dir, &target_version)?;
        let matches_patched = existing_meta
            .as_ref()
            .and_then(|m| m.patched_sha256.as_deref())
            .is_some_and(|s| s == current_sha);
        if matches_patched {
            (
                backup_pck.clone(),
                InstallMode::RepatchFromBackup,
                backup_sha,
                None,
            )
        } else {
            eprintln!(
                "警告: 現在のパッチ済み PCK は前回適用時の SHA-256 と異なります。バックアップを保持したまま上書き再適用します。"
            );
            (
                pck_path.to_path_buf(),
                InstallMode::RepatchInPlace,
                backup_sha,
                existing_meta,
            )
        }
    };

    // patch_pck verifies the temporary output BEFORE swapping into pck_path.
    pck::patch_pck(&source_pck, pck_path, ja_po_bytes)?;
    let patched_sha256 = sha256_file(pck_path)?;
    let meta = match preserve_meta {
        Some(mut prev) => {
            prev.patched_sha256 = Some(patched_sha256);
            prev.patcher_version = PATCHER_VERSION.to_string();
            prev
        }
        None => BackupMeta {
            pck_path: pck_key,
            game_version: target_version,
            original_sha256,
            patched_sha256: Some(patched_sha256),
            patcher_version: PATCHER_VERSION.to_string(),
        },
    };
    write_meta(backup_dir, &meta)?;
    Ok(InstallResult {
        pck_path: pck_path.to_path_buf(),
        backup_path: backup_pck,
        meta,
        mode,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreOutcome {
    Restored,
    AlreadyOriginal,
}

#[derive(Debug, Clone)]
pub struct RestoreResult {
    pub pck_path: PathBuf,
    pub backup_path: PathBuf,
    pub outcome: RestoreOutcome,
}

/// Safe restore: checks backup/meta first (works even when target is missing or corrupted)
/// and refuses to overwrite a newer/different valid Steam PCK unless `force`.
pub fn restore(pck_path: &Path, force: bool) -> Result<RestoreResult, String> {
    let dir = backup_dir_for(pck_path)?;
    restore_from_dir(pck_path, force, &dir)
}

pub(crate) fn restore_from_dir(
    pck_path: &Path,
    force: bool,
    backup_dir: &Path,
) -> Result<RestoreResult, String> {
    let backup_pck = backup_dir.join(BACKUP_PCK_NAME);
    if !backup_pck.is_file() {
        return Err("バックアップが見つかりません。先に日本語化を適用してください。".to_string());
    }
    let meta = read_meta_from(backup_dir)?;
    let backup_sha = sha256_file(&backup_pck)?;
    if let Some(m) = &meta {
        if !m.original_sha256.is_empty() && m.original_sha256 != backup_sha {
            return Err("バックアップファイルが破損または変更されています".to_string());
        }
    }
    let backup_index = PckIndex::open(&backup_pck)?;
    let (b_entry, b_reg, backup_version) = inspect_patch_state(&backup_pck, &backup_index)?;
    if b_entry || b_reg {
        return Err("バックアップがパッチ適用済みの PCK のため復元できません".to_string());
    }

    if pck_path.is_file() {
        let target_sha = sha256_file(pck_path)?;
        if target_sha == backup_sha {
            return Ok(RestoreResult {
                pck_path: pck_path.to_path_buf(),
                backup_path: backup_pck,
                outcome: RestoreOutcome::AlreadyOriginal,
            });
        }

        let matches_patched = meta
            .as_ref()
            .and_then(|m| m.patched_sha256.as_deref())
            .is_some_and(|s| s == target_sha);

        if !matches_patched && !force {
            // If target parses as a valid PCK, refuse overwriting a likely Steam update.
            // If target is unreadable/corrupted, allow restoring from the verified backup.
            if let Ok(target_index) = PckIndex::open(pck_path) {
                let state = inspect_patch_state(pck_path, &target_index);
                match state {
                    Ok((has_entry, has_reg, target_version)) => {
                        if !has_entry && !has_reg {
                            return Err(
                                "対象の Melvor2.pck は未パッチかつバックアップと異なります（Steam アップデートされた可能性があります）。古いバージョンへ巻き戻すのを防ぐため復元を中止しました。強制的に復元する場合は --force を指定してください。"
                                    .to_string(),
                            );
                        }
                        if target_version != backup_version {
                            return Err(format!(
                                "対象 PCK のバージョン ({target_version}) がバックアップ ({backup_version}) と異なります。強制的に復元する場合は --force を指定してください。"
                            ));
                        }
                    }
                    Err(_) => {
                        // Project binary unreadable -> corrupted PCK; permit recovery.
                    }
                }
            }
        }
    }

    copy_atomic(&backup_pck, pck_path)?;
    let restored_sha = sha256_file(pck_path)?;
    if restored_sha != backup_sha {
        return Err("復元後の SHA-256 がバックアップと一致しません".to_string());
    }
    Ok(RestoreResult {
        pck_path: pck_path.to_path_buf(),
        backup_path: backup_pck,
        outcome: RestoreOutcome::Restored,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pck::test_support::build_clean_pck;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "melvor2-ja-backup-{}-{}-{}",
            std::process::id(),
            tag,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replace_file_replaces_existing_and_removes_swap_old() {
        let dir = temp_dir("replace");
        let dst = dir.join("dst.bin");
        let tmp = dir.join("tmp.bin");
        fs::write(&dst, b"old-content").unwrap();
        fs::write(&tmp, b"new-content").unwrap();

        replace_file(&tmp, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new-content");
        assert!(!tmp.exists());
        assert!(!dir.join("dst.bin.swap_old").exists());

        // Works when dst does not exist yet.
        let tmp2 = dir.join("tmp2.bin");
        let dst2 = dir.join("dst2.bin");
        fs::write(&tmp2, b"fresh").unwrap();
        replace_file(&tmp2, &dst2).unwrap();
        assert_eq!(fs::read(&dst2).unwrap(), b"fresh");
        assert!(!tmp2.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replace_file_rolls_back_when_tmp_rename_fails() {
        let dir = temp_dir("rollback");
        let dst = dir.join("dst.bin");
        let missing_tmp = dir.join("does-not-exist.tmp");
        fs::write(&dst, b"original").unwrap();

        let err = replace_file(&missing_tmp, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(fs::read(&dst).unwrap(), b"original");
        assert!(!dir.join("dst.bin.swap_old").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sha256_helpers_match_known_vector() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_bytes(b"abc"), expected);
        let dir = temp_dir("sha");
        let path = dir.join("abc.bin");
        fs::write(&path, b"abc").unwrap();
        assert_eq!(sha256_file(&path).unwrap(), expected);

        // Larger than one 4 MB chunk exercises the streaming loop.
        let big = vec![0xabu8; CHUNK_SIZE + 137];
        let big_path = dir.join("big.bin");
        fs::write(&big_path, &big).unwrap();
        assert_eq!(sha256_file(&big_path).unwrap(), sha256_bytes(&big));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn smart_install_and_safe_restore_flow() {
        let dir = temp_dir("flow");
        let target = dir.join("Melvor2.pck");
        let backups = dir.join("backups");
        let clean_v1 = build_clean_pck("0.11.9", Some("alpha.7"), &[]);
        fs::write(&target, &clean_v1).unwrap();
        let clean_sha = sha256_bytes(&clean_v1);
        let po_v1 = b"# v1\nmsgid \"\"\nmsgstr \"Language: ja\\n\"\n";
        let po_v2 =
            b"# v2\nmsgid \"\"\nmsgstr \"Language: ja\\nPlural-Forms: nplurals=1; plural=0;\\n\"\n";

        // Fresh install on a clean target creates a backup.
        let r1 = install_into_dir(&target, po_v1, &backups).unwrap();
        assert_eq!(r1.mode, InstallMode::FreshBackup);
        assert_eq!(r1.backup_path, backups.join(BACKUP_PCK_NAME));
        assert_eq!(fs::read(r1.backup_path.clone()).unwrap(), clean_v1);
        assert_eq!(r1.meta.game_version, "0.11.9-alpha.7");
        assert_eq!(r1.meta.original_sha256, clean_sha);
        assert_eq!(r1.meta.patched_sha256, Some(sha256_file(&target).unwrap()));
        assert_eq!(r1.meta.patcher_version, PATCHER_VERSION);
        let meta_disk = read_meta_from(&backups).unwrap().unwrap();
        assert_eq!(meta_disk, r1.meta);
        pck::verify_pck(&target).unwrap();

        // Re-install same version: idempotent re-patch from clean backup.
        let r2 = install_into_dir(&target, po_v2, &backups).unwrap();
        assert_eq!(r2.mode, InstallMode::RepatchFromBackup);
        assert_eq!(
            read_meta_from(&backups).unwrap().unwrap().original_sha256,
            clean_sha
        );
        pck::verify_pck(&target).unwrap();
        let idx = PckIndex::open(&target).unwrap();
        assert_eq!(idx.read_entry_by_name(JA_PCK_PATH).unwrap(), po_v2);

        // Safe restore puts the original PCK back.
        let restored = restore_from_dir(&target, false, &backups).unwrap();
        assert_eq!(restored.outcome, RestoreOutcome::Restored);
        assert_eq!(fs::read(&target).unwrap(), clean_v1);
        let again = restore_from_dir(&target, false, &backups).unwrap();
        assert_eq!(again.outcome, RestoreOutcome::AlreadyOriginal);

        // Simulate a Steam update: target becomes a new clean version.
        let clean_v2 = build_clean_pck("0.12.0", None, &[]);
        fs::write(&target, &clean_v2).unwrap();
        let err = restore_from_dir(&target, false, &backups).unwrap_err();
        assert!(err.contains("--force"));
        assert_eq!(fs::read(&target).unwrap(), clean_v2);

        // Force restore overwrites it.
        let forced = restore_from_dir(&target, true, &backups).unwrap();
        assert_eq!(forced.outcome, RestoreOutcome::Restored);
        assert_eq!(fs::read(&target).unwrap(), clean_v1);

        // Installing after a Steam update makes a fresh backup of the new PCK.
        fs::write(&target, &clean_v2).unwrap();
        let r3 = install_into_dir(&target, po_v1, &backups).unwrap();
        assert_eq!(r3.mode, InstallMode::FreshBackup);
        assert_eq!(r3.meta.game_version, "0.12.0");
        assert_eq!(r3.meta.original_sha256, sha256_bytes(&clean_v2));
        assert_eq!(fs::read(&r3.backup_path).unwrap(), clean_v2);
        pck::verify_pck(&target).unwrap();

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restore_requires_backup_and_integrity() {
        let dir = temp_dir("nobackup");
        let target = dir.join("Melvor2.pck");
        let backups = dir.join("backups");
        fs::write(&target, build_clean_pck("1.0.0", None, &[])).unwrap();
        assert!(restore_from_dir(&target, false, &backups).is_err());

        let result = install_into_dir(&target, b"ja", &backups).unwrap();
        // Corrupt backup: restore must refuse.
        fs::write(&result.backup_path, b"corrupted").unwrap();
        assert!(restore_from_dir(&target, true, &backups).is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
