//! Godot PCK (v3/v4) reader, patcher, and verifier.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use md5::{Digest as _, Md5};

use crate::{backup, ecfg};

pub const HEADER_SIZE: usize = 112;
pub const MIN_HEADER_SIZE: u64 = 104;
pub const DATA_CHUNK_SIZE: usize = 4 * 1024 * 1024;
pub const PACK_DIR_ENCRYPTED: u32 = 0x1;
pub const REQUIRED_FLAGS: u32 = 0x2;
pub const PACK_SPARSE_BUNDLE: u32 = 0x4;

pub const PROJECT_BINARY_PATH: &str = "project.binary";
pub const JA_PCK_PATH: &str = "Locale/ja.po";
pub const EN_PCK_PATH: &str = "Locale/en_GB.po";
pub const JA_RES_PATH: &str = ecfg::JA_RES_PATH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PckHeader {
    pub version: u32,
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub flags: u32,
    pub file_base: u64,
    pub dir_offset: u64,
    pub reserved: [u8; 72],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PckEntry {
    pub path: String,
    /// Offset relative to `file_base`.
    pub offset: u64,
    pub size: u64,
    pub md5: [u8; 16],
    pub flags: u32,
}

pub fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let mut hasher = Md5::new();
    hasher.update(data);
    hasher.finalize().into()
}

fn align_padding(rel_pos: u64, align: u64) -> u64 {
    let rem = rel_pos % align;
    if rem == 0 {
        0
    } else {
        align - rem
    }
}

fn parse_header(raw: &[u8]) -> Result<PckHeader, String> {
    if raw.len() != HEADER_SIZE {
        return Err(format!(
            "PCK ヘッダ長が不正です: {} バイト (期待値 {HEADER_SIZE})",
            raw.len()
        ));
    }
    if &raw[..4] != b"GDPC" {
        return Err("PCK のマジックが GDPC ではありません".to_string());
    }
    let u32_at = |off: usize| -> u32 {
        u32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
    };
    let u64_at = |off: usize| -> u64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&raw[off..off + 8]);
        u64::from_le_bytes(b)
    };
    let version = u32_at(4);
    let major = u32_at(8);
    let minor = u32_at(12);
    let patch = u32_at(16);
    let flags = u32_at(20);
    let file_base = u64_at(24);
    let dir_offset = u64_at(32);
    let mut reserved = [0u8; 72];
    reserved.copy_from_slice(&raw[40..112]);

    if version != 3 && version != 4 {
        return Err(format!("未対応の PCK バージョンです: {version}"));
    }
    if flags & PACK_DIR_ENCRYPTED != 0 {
        return Err("暗号化された PCK ディレクトリには対応していません (flags & 0x1)".to_string());
    }
    if flags & PACK_SPARSE_BUNDLE != 0 {
        return Err("スパースバンドル形式の PCK には対応していません (flags & 0x4)".to_string());
    }
    if flags & REQUIRED_FLAGS == 0 {
        return Err(format!(
            "PCK フラグ 0x2 が立っていません (flags=0x{flags:x})"
        ));
    }
    if file_base < MIN_HEADER_SIZE {
        return Err(format!(
            "PCK の file_base が小さすぎます: {file_base} (最小 {MIN_HEADER_SIZE})"
        ));
    }
    Ok(PckHeader {
        version,
        major,
        minor,
        patch,
        flags,
        file_base,
        dir_offset,
        reserved,
    })
}

fn read_u32_from<R: Read>(reader: &mut R, what: &str) -> Result<u32, String> {
    let mut b = [0u8; 4];
    reader
        .read_exact(&mut b)
        .map_err(|e| format!("PCK ディレクトリの {what} を読み込めません: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64_from<R: Read>(reader: &mut R, what: &str) -> Result<u64, String> {
    let mut b = [0u8; 8];
    reader
        .read_exact(&mut b)
        .map_err(|e| format!("PCK ディレクトリの {what} を読み込めません: {e}"))?;
    Ok(u64::from_le_bytes(b))
}

/// Opened PCK index (header + directory table).
#[derive(Debug, Clone)]
pub struct PckIndex {
    path: PathBuf,
    /// Where the PCK starts in `path`; non-zero when embedded in an executable.
    start: u64,
    header: PckHeader,
    entries: Vec<PckEntry>,
}

impl PckIndex {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        Self::open_at(path, 0)
    }

    /// Open a PCK that begins at byte `start` of `path`.
    pub fn open_at<P: AsRef<Path>>(path: P, start: u64) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        let mut file =
            File::open(&path).map_err(|e| format!("PCK を開けません ({}): {e}", path.display()))?;
        let file_len = file
            .metadata()
            .map_err(|e| format!("PCK の情報を取得できません ({}): {e}", path.display()))?
            .len()
            .saturating_sub(start);
        if file_len < HEADER_SIZE as u64 {
            return Err(format!("PCK ヘッダが短すぎます ({} バイト)", file_len));
        }
        file.seek(SeekFrom::Start(start))
            .map_err(|e| format!("PCK の先頭へ移動できません: {e}"))?;
        let mut raw_hdr = [0u8; HEADER_SIZE];
        file.read_exact(&mut raw_hdr)
            .map_err(|e| format!("PCK ヘッダを読み込めません: {e}"))?;
        let header = parse_header(&raw_hdr)?;
        if header.dir_offset > file_len {
            return Err(format!(
                "PCK の dir_offset ({}) がファイルサイズ ({file_len}) を超えています",
                header.dir_offset
            ));
        }
        file.seek(SeekFrom::Start(start + header.dir_offset))
            .map_err(|e| format!("PCK のディレクトリ位置へ移動できません: {e}"))?;
        let mut reader = BufReader::new(file);
        let count = read_u32_from(&mut reader, "ファイル数")?;
        let mut entries = Vec::with_capacity((count as usize).min(65_536));
        for i in 0..count {
            let plen = read_u32_from(&mut reader, "パス長")? as usize;
            if plen == 0 || plen > 65_536 {
                return Err(format!("PCK エントリ {i} のパス長が不正です: {plen}"));
            }
            let mut path_buf = vec![0u8; plen];
            reader
                .read_exact(&mut path_buf)
                .map_err(|e| format!("PCK エントリ {i} のパスを読み込めません: {e}"))?;
            let mut end = path_buf.len();
            while end > 0 && path_buf[end - 1] == 0 {
                end -= 1;
            }
            let entry_path = String::from_utf8(path_buf[..end].to_vec())
                .map_err(|e| format!("PCK エントリ {i} のパスが UTF-8 ではありません: {e}"))?;
            let offset = read_u64_from(&mut reader, "オフセット")?;
            let size = read_u64_from(&mut reader, "サイズ")?;
            let mut md5 = [0u8; 16];
            reader
                .read_exact(&mut md5)
                .map_err(|e| format!("PCK エントリ {i} の MD5 を読み込めません: {e}"))?;
            let flags = read_u32_from(&mut reader, "フラグ")?;
            entries.push(PckEntry {
                path: entry_path,
                offset,
                size,
                md5,
                flags,
            });
        }
        Ok(Self {
            path,
            start,
            header,
            entries,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn header(&self) -> &PckHeader {
        &self.header
    }

    pub fn entries(&self) -> &[PckEntry] {
        &self.entries
    }

    pub fn find_entry(&self, name: &str) -> Option<&PckEntry> {
        self.entries.iter().find(|e| e.path == name)
    }

    pub fn has_entry(&self, name: &str) -> bool {
        self.find_entry(name).is_some()
    }

    /// Read an entry's bytes from the PCK at `path` (normally `self.path()`).
    pub fn read_entry<P: AsRef<Path>>(&self, path: P, entry: &PckEntry) -> Result<Vec<u8>, String> {
        let path = path.as_ref();
        let mut file =
            File::open(path).map_err(|e| format!("PCK を開けません ({}): {e}", path.display()))?;
        let file_len = file
            .metadata()
            .map_err(|e| format!("PCK の情報を取得できません ({}): {e}", path.display()))?
            .len();
        let abs_start = self
            .header
            .file_base
            .checked_add(self.start)
            .and_then(|base| base.checked_add(entry.offset))
            .ok_or_else(|| {
                format!(
                    "PCK エントリ {} のオフセットがオーバーフローしました",
                    entry.path
                )
            })?;
        let abs_end = abs_start.checked_add(entry.size).ok_or_else(|| {
            format!(
                "PCK エントリ {} のサイズがオーバーフローしました",
                entry.path
            )
        })?;
        if abs_end > file_len {
            return Err(format!(
                "PCK エントリ {} がファイル範囲外です (end={abs_end}, file_len={file_len})",
                entry.path
            ));
        }
        let size = usize::try_from(entry.size)
            .map_err(|_| format!("PCK エントリ {} が大きすぎます", entry.path))?;
        file.seek(SeekFrom::Start(abs_start))
            .map_err(|e| format!("PCK エントリ {} の位置へ移動できません: {e}", entry.path))?;
        let mut data = vec![0u8; size];
        file.read_exact(&mut data)
            .map_err(|e| format!("PCK エントリ {} を読み込めません: {e}", entry.path))?;
        Ok(data)
    }

    /// Convenience wrapper: read an entry by its PCK path name.
    pub fn read_entry_by_name(&self, name: &str) -> Result<Vec<u8>, String> {
        let entry = self
            .find_entry(name)
            .ok_or_else(|| format!("PCK に {name} がありません"))?
            .clone();
        self.read_entry(&self.path, &entry)
    }
}

/// Patch `src_pck` into `dst_pck`, registering `res://Locale/ja.po` in
/// `project.binary` and adding `Locale/ja.po` with `ja_po_bytes`.
///
/// `src_pck` may equal `dst_pck`; output is written to a temp file in the
/// destination directory and swapped in atomically.
pub fn patch_pck(src_pck: &Path, dst_pck: &Path, ja_po_bytes: &[u8]) -> Result<(), String> {
    let index = PckIndex::open(src_pck)?;
    let header = index.header().clone();

    let project_entry = index
        .find_entry(PROJECT_BINARY_PATH)
        .ok_or_else(|| format!("PCK に {PROJECT_BINARY_PATH} がありません"))?;
    let orig_pb = index.read_entry(src_pck, project_entry)?;
    let patched_pb = ecfg::add_translation(&orig_pb, JA_RES_PATH)?;
    let patched_pb_md5 = md5_bytes(&patched_pb);
    let ja_md5 = md5_bytes(ja_po_bytes);

    if let Some(parent) = dst_pck.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("出力先フォルダを作成できません ({}): {e}", parent.display())
            })?;
        }
    }
    let tmp_pck = backup::temp_sibling(dst_pck, "patch");

    let build = || -> Result<(), String> {
        let mut fin = File::open(src_pck)
            .map_err(|e| format!("元 PCK を開けません ({}): {e}", src_pck.display()))?;
        let mut fout = File::create(&tmp_pck)
            .map_err(|e| format!("一時ファイルを作成できません ({}): {e}", tmp_pck.display()))?;

        // Stream header + original data region [0, orig_dir_offset) in 4 MB chunks.
        let mut remaining = header.dir_offset;
        let mut buf = vec![0u8; DATA_CHUNK_SIZE];
        while remaining > 0 {
            let to_read = remaining.min(DATA_CHUNK_SIZE as u64) as usize;
            fin.read_exact(&mut buf[..to_read])
                .map_err(|e| format!("元 PCK の読み込みに失敗しました: {e}"))?;
            fout.write_all(&buf[..to_read])
                .map_err(|e| format!("一時ファイルへの書き込みに失敗しました: {e}"))?;
            remaining -= to_read as u64;
        }

        // Append patched project.binary, 16-byte aligned relative to file_base.
        let mut cur_pos = header.dir_offset;
        if cur_pos < header.file_base {
            return Err("PCK の file_base がデータ位置より後ろです".to_string());
        }
        let pad = align_padding(cur_pos - header.file_base, 16);
        if pad > 0 {
            fout.write_all(&vec![0u8; pad as usize])
                .map_err(|e| format!("パディングの書き込みに失敗しました: {e}"))?;
            cur_pos += pad;
        }
        let pb_rel_offset = cur_pos - header.file_base;
        fout.write_all(&patched_pb)
            .map_err(|e| format!("project.binary の書き込みに失敗しました: {e}"))?;
        cur_pos += patched_pb.len() as u64;

        // Append Locale/ja.po, 16-byte aligned relative to file_base.
        let pad = align_padding(cur_pos - header.file_base, 16);
        if pad > 0 {
            fout.write_all(&vec![0u8; pad as usize])
                .map_err(|e| format!("パディングの書き込みに失敗しました: {e}"))?;
            cur_pos += pad;
        }
        let ja_rel_offset = cur_pos - header.file_base;
        fout.write_all(ja_po_bytes)
            .map_err(|e| format!("Locale/ja.po の書き込みに失敗しました: {e}"))?;
        cur_pos += ja_po_bytes.len() as u64;

        // Updated directory table, sorted by path.
        let mut updated: BTreeMap<String, PckEntry> = BTreeMap::new();
        for entry in index.entries() {
            updated.insert(entry.path.clone(), entry.clone());
        }
        updated.insert(
            PROJECT_BINARY_PATH.to_string(),
            PckEntry {
                path: PROJECT_BINARY_PATH.to_string(),
                offset: pb_rel_offset,
                size: patched_pb.len() as u64,
                md5: patched_pb_md5,
                flags: 0,
            },
        );
        updated.insert(
            JA_PCK_PATH.to_string(),
            PckEntry {
                path: JA_PCK_PATH.to_string(),
                offset: ja_rel_offset,
                size: ja_po_bytes.len() as u64,
                md5: ja_md5,
                flags: 0,
            },
        );

        let new_dir_offset = cur_pos;
        let count =
            u32::try_from(updated.len()).map_err(|_| "PCK エントリ数が多すぎます".to_string())?;
        fout.write_all(&count.to_le_bytes())
            .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
        for entry in updated.values() {
            let path_bytes = entry.path.as_bytes();
            let plen = path_bytes.len().div_ceil(4) * 4;
            let plen_u32 =
                u32::try_from(plen).map_err(|_| format!("パスが長すぎます: {}", entry.path))?;
            fout.write_all(&plen_u32.to_le_bytes())
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            fout.write_all(path_bytes)
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            let name_pad = plen - path_bytes.len();
            if name_pad > 0 {
                fout.write_all(&vec![0u8; name_pad])
                    .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            }
            fout.write_all(&entry.offset.to_le_bytes())
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            fout.write_all(&entry.size.to_le_bytes())
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            fout.write_all(&entry.md5)
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
            fout.write_all(&entry.flags.to_le_bytes())
                .map_err(|e| format!("ディレクトリの書き込みに失敗しました: {e}"))?;
        }

        // Patch dir_offset at byte 32 of the header.
        fout.seek(SeekFrom::Start(32))
            .map_err(|e| format!("ヘッダのシークに失敗しました: {e}"))?;
        fout.write_all(&new_dir_offset.to_le_bytes())
            .map_err(|e| format!("ヘッダの書き込みに失敗しました: {e}"))?;
        fout.flush()
            .map_err(|e| format!("一時ファイルのフラッシュに失敗しました: {e}"))?;
        fout.sync_all()
            .map_err(|e| format!("一時ファイルの同期に失敗しました: {e}"))?;
        Ok(())
    };

    if let Err(e) = build() {
        let _ = fs::remove_file(&tmp_pck);
        return Err(e);
    }
    if let Err(e) = verify_pck(&tmp_pck) {
        let _ = fs::remove_file(&tmp_pck);
        return Err(format!("生成した PCK の検証に失敗しました: {e}"));
    }
    drop(index);
    backup::replace_file(&tmp_pck, dst_pck).map_err(|e| {
        let _ = fs::remove_file(&tmp_pck);
        format!(
            "パッチ適用後の PCK を置き換えできません ({}): {e}",
            dst_pck.display()
        )
    })?;
    Ok(())
}

/// Verify a patched PCK: header, required entries and MD5s, 16-byte alignment
/// on modified/added entries, `res://Locale/ja.po` registration, and a spot
/// check of the first 3 entries.
pub fn verify_pck(path: &Path) -> Result<(), String> {
    let index = PckIndex::open(path)?;
    let header = index.header();
    if header.dir_offset < MIN_HEADER_SIZE {
        return Err(format!(
            "PCK の dir_offset が不正です: {}",
            header.dir_offset
        ));
    }

    let mut project_binary: Option<Vec<u8>> = None;
    for name in [PROJECT_BINARY_PATH, JA_PCK_PATH, EN_PCK_PATH] {
        let entry = index
            .find_entry(name)
            .ok_or_else(|| format!("PCK に {name} がありません"))?
            .clone();
        if (name == PROJECT_BINARY_PATH || name == JA_PCK_PATH) && entry.offset % 16 != 0 {
            return Err(format!(
                "{name} のオフセットが 16 バイト境界ではありません: {}",
                entry.offset
            ));
        }
        let data = index.read_entry(path, &entry)?;
        if md5_bytes(&data) != entry.md5 {
            return Err(format!("{name} の MD5 が一致しません"));
        }
        if name == PROJECT_BINARY_PATH {
            project_binary = Some(data);
        }
    }

    let pb = project_binary.ok_or_else(|| "project.binary を読み込めませんでした".to_string())?;
    let translations = ecfg::read_translations(&pb)?;
    if !translations.iter().any(|s| s == JA_RES_PATH) {
        return Err(format!(
            "project.binary に {JA_RES_PATH} が登録されていません"
        ));
    }

    for entry in index.entries().iter().take(3) {
        let data = index.read_entry(path, entry)?;
        if md5_bytes(&data) != entry.md5 {
            return Err(format!(
                "スポットチェックの MD5 が一致しません: {}",
                entry.path
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::ecfg::{self, EcfgEntry};

    fn string_variant(s: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&ecfg::VARIANT_STRING.to_le_bytes());
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
        let pad = (4 - ((8 + s.len()) % 4)) % 4;
        out.extend(std::iter::repeat_n(0u8, pad));
        out
    }

    /// Build a valid Godot PCK v4 from `(path, bytes)` entries.
    pub fn build_pck_with_entries(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut sorted: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (path, data) in entries {
            sorted.insert(path.clone(), data.clone());
        }
        let file_base: u64 = HEADER_SIZE as u64;
        let mut data_area: Vec<u8> = Vec::new();
        let mut table_entries: Vec<PckEntry> = Vec::new();
        for (path, data) in &sorted {
            let rel = data_area.len() as u64;
            let pad = align_padding(rel, 16);
            data_area.extend(std::iter::repeat_n(0u8, pad as usize));
            let offset = data_area.len() as u64;
            data_area.extend_from_slice(data);
            table_entries.push(PckEntry {
                path: path.clone(),
                offset,
                size: data.len() as u64,
                md5: md5_bytes(data),
                flags: 0,
            });
        }
        let dir_offset = file_base + data_area.len() as u64;

        let mut out = Vec::new();
        out.extend_from_slice(b"GDPC");
        out.extend_from_slice(&4u32.to_le_bytes()); // version
        out.extend_from_slice(&4u32.to_le_bytes()); // major
        out.extend_from_slice(&8u32.to_le_bytes()); // minor
        out.extend_from_slice(&0u32.to_le_bytes()); // patch
        out.extend_from_slice(&REQUIRED_FLAGS.to_le_bytes());
        out.extend_from_slice(&file_base.to_le_bytes());
        out.extend_from_slice(&dir_offset.to_le_bytes());
        out.extend(std::iter::repeat_n(0u8, 72));
        assert_eq!(out.len(), HEADER_SIZE);
        out.extend_from_slice(&data_area);

        out.extend_from_slice(&(table_entries.len() as u32).to_le_bytes());
        for entry in &table_entries {
            let path_bytes = entry.path.as_bytes();
            let plen = path_bytes.len().div_ceil(4) * 4;
            out.extend_from_slice(&(plen as u32).to_le_bytes());
            out.extend_from_slice(path_bytes);
            out.extend(std::iter::repeat_n(0u8, plen - path_bytes.len()));
            out.extend_from_slice(&entry.offset.to_le_bytes());
            out.extend_from_slice(&entry.size.to_le_bytes());
            out.extend_from_slice(&entry.md5);
            out.extend_from_slice(&entry.flags.to_le_bytes());
        }
        out
    }

    /// Build a clean synthetic PCK with a valid `project.binary`, `Locale/en_GB.po`,
    /// and optional extra entries.
    pub fn build_clean_pck(
        version: &str,
        subversion: Option<&str>,
        extra: &[(&str, &[u8])],
    ) -> Vec<u8> {
        let mut ecfg_entries = vec![
            EcfgEntry {
                key: "application/config/name".to_string(),
                value: string_variant("Synthetic Game"),
            },
            EcfgEntry {
                key: ecfg::VERSION_KEY.to_string(),
                value: string_variant(version),
            },
        ];
        if let Some(sub) = subversion {
            ecfg_entries.push(EcfgEntry {
                key: ecfg::SUBVERSION_KEY.to_string(),
                value: string_variant(sub),
            });
        }
        ecfg_entries.push(EcfgEntry {
            key: ecfg::TRANSLATIONS_KEY.to_string(),
            value: ecfg::encode_packed_string_array(&[
                "res://Locale/en_GB.po".to_string(),
                "res://Locale/fr.po".to_string(),
            ])
            .unwrap(),
        });
        let pb = ecfg::encode(&ecfg_entries).unwrap();

        let mut entries: Vec<(String, Vec<u8>)> = vec![
            (PROJECT_BINARY_PATH.to_string(), pb),
            (
                EN_PCK_PATH.to_string(),
                b"msgid \"\"\nmsgstr \"\"\n\nmsgid \"Synthetic\"\nmsgstr \"Synthetic\"\n".to_vec(),
            ),
            ("abcd".to_string(), b"multiple-of-four-path".to_vec()),
            ("first.bin".to_string(), b"first-entry".to_vec()),
            ("second.bin".to_string(), b"second-entry".to_vec()),
        ];
        for (path, data) in extra {
            entries.push(((*path).to_string(), data.to_vec()));
        }
        build_pck_with_entries(&entries)
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{build_clean_pck, build_pck_with_entries};
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "melvor2-ja-pck-{}-{}-{}",
            std::process::id(),
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn opens_index_finds_reads_entries() {
        let dir = temp_dir("open");
        let pck = dir.join("clean.pck");
        fs::write(&pck, build_clean_pck("0.11.9", Some("alpha.7"), &[])).unwrap();

        let index = PckIndex::open(&pck).unwrap();
        assert_eq!(index.header().version, 4);
        assert_eq!(index.header().major, 4);
        assert_eq!(index.header().minor, 8);
        assert_eq!(index.header().flags, REQUIRED_FLAGS);
        assert_eq!(index.header().file_base, 112);
        assert!(index.has_entry(PROJECT_BINARY_PATH));
        assert!(index.has_entry(EN_PCK_PATH));
        assert!(index.has_entry("abcd"));
        assert!(!index.has_entry(JA_PCK_PATH));

        let entry = index.find_entry("abcd").unwrap();
        assert_eq!(
            index.read_entry(&index.path, entry).unwrap(),
            b"multiple-of-four-path"
        );
        assert_eq!(
            index.read_entry_by_name("first.bin").unwrap(),
            b"first-entry"
        );

        let pb = index.read_entry_by_name(PROJECT_BINARY_PATH).unwrap();
        assert_eq!(
            ecfg::read_game_version(&pb).as_deref(),
            Some("0.11.9-alpha.7")
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_invalid_headers() {
        let dir = temp_dir("bad");
        let path = dir.join("bad.pck");

        let mut magic = build_clean_pck("1.0.0", None, &[]);
        magic[0] = b'X';
        fs::write(&path, &magic).unwrap();
        assert!(PckIndex::open(&path).is_err());

        let mut flags = build_clean_pck("1.0.0", None, &[]);
        flags[20..24].copy_from_slice(&0u32.to_le_bytes());
        fs::write(&path, &flags).unwrap();
        assert!(PckIndex::open(&path).is_err());

        fs::write(&path, b"GDPC").unwrap();
        assert!(PckIndex::open(&path).is_err());

        let mut version = build_clean_pck("1.0.0", None, &[]);
        version[4..8].copy_from_slice(&2u32.to_le_bytes());
        fs::write(&path, &version).unwrap();
        assert!(PckIndex::open(&path).is_err());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn directory_table_uses_padded_path_length_without_extra_word() {
        let entries = vec![("abcd".to_string(), b"x".to_vec())];
        let bytes = build_pck_with_entries(&entries);
        let dir_offset = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(bytes[dir_offset..dir_offset + 4].try_into().unwrap());
        assert_eq!(count, 1);
        let plen = u32::from_le_bytes(bytes[dir_offset + 4..dir_offset + 8].try_into().unwrap());
        assert_eq!(plen, 4);
        assert_eq!(&bytes[dir_offset + 8..dir_offset + 12], b"abcd");
        // The offset follows immediately (no extra 4 zero bytes).
        let offset =
            u64::from_le_bytes(bytes[dir_offset + 12..dir_offset + 20].try_into().unwrap());
        assert_eq!(offset, 0);
        assert_eq!(bytes.len(), dir_offset + 4 + 4 + 4 + 8 + 8 + 16 + 4);
    }

    #[test]
    fn patch_pck_adds_locale_and_verifies() {
        let dir = temp_dir("patch");
        let src = dir.join("clean.pck");
        let dst = dir.join("patched.pck");
        fs::write(&src, build_clean_pck("0.11.9", Some("alpha.7"), &[])).unwrap();

        let ja_po = "# Japanese\nmsgid \"\"\nmsgstr \"Language: ja\\n\"\n";
        patch_pck(&src, &dst, ja_po.as_bytes()).unwrap();
        verify_pck(&dst).unwrap();

        let index = PckIndex::open(&dst).unwrap();
        assert!(index.has_entry(JA_PCK_PATH));
        assert_eq!(
            index.read_entry_by_name(JA_PCK_PATH).unwrap(),
            ja_po.as_bytes()
        );
        let pb = index.read_entry_by_name(PROJECT_BINARY_PATH).unwrap();
        let locales = ecfg::read_translations(&pb).unwrap();
        assert!(locales.iter().any(|l| l == JA_RES_PATH));
        assert_eq!(
            ecfg::read_game_version(&pb).as_deref(),
            Some("0.11.9-alpha.7")
        );

        // Required entries are 16-byte aligned relative to file_base.
        for name in [PROJECT_BINARY_PATH, JA_PCK_PATH, EN_PCK_PATH] {
            let e = index.find_entry(name).unwrap();
            assert_eq!(e.offset % 16, 0, "{name} alignment");
        }
        // A 4-byte-multiple path survives the directory encode/decode roundtrip.
        assert!(index.has_entry("abcd"));

        // Re-patching the already patched PCK (in place) updates ja.po cleanly.
        let ja_po_v2 = "# Japanese v2\nmsgid \"\"\nmsgstr \"Language: ja\\n\"\n";
        patch_pck(&dst, &dst, ja_po_v2.as_bytes()).unwrap();
        verify_pck(&dst).unwrap();
        let index2 = PckIndex::open(&dst).unwrap();
        assert_eq!(
            index2.read_entry_by_name(JA_PCK_PATH).unwrap(),
            ja_po_v2.as_bytes()
        );

        // Deterministic output from clean source.
        let dst_a = dir.join("a.pck");
        let dst_b = dir.join("b.pck");
        patch_pck(&src, &dst_a, ja_po.as_bytes()).unwrap();
        patch_pck(&src, &dst_b, ja_po.as_bytes()).unwrap();
        assert_eq!(fs::read(&dst_a).unwrap(), fs::read(&dst_b).unwrap());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn verify_pck_detects_tampering() {
        let dir = temp_dir("tamper");
        let src = dir.join("clean.pck");
        let dst = dir.join("patched.pck");
        fs::write(&src, build_clean_pck("0.11.9", None, &[])).unwrap();
        patch_pck(&src, &dst, b"msgid \"\"\nmsgstr \"\"\n").unwrap();
        verify_pck(&dst).unwrap();

        let index = PckIndex::open(&dst).unwrap();
        let ja = index.find_entry(JA_PCK_PATH).unwrap();
        let abs = (index.header().file_base + ja.offset) as usize;
        let mut bytes = fs::read(&dst).unwrap();
        bytes[abs] ^= 0xff;
        fs::write(&dst, &bytes).unwrap();
        let err = verify_pck(&dst).unwrap_err();
        assert!(err.contains("MD5"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn patch_handles_unaligned_original_dir_offset() {
        // Append a trailing byte to the data region before the dir table would be
        // invalid; instead build a source where first entry length makes dir_offset
        // not a multiple of 16 (it already is arbitrary after last entry).
        let dir = temp_dir("align");
        let src = dir.join("clean.pck");
        let dst = dir.join("patched.pck");
        // Extra odd-sized entry ensures dir_offset is not 16-byte aligned.
        let bytes = build_clean_pck("1.0.0", None, &[("odd.bin", b"12345")]);
        fs::write(&src, &bytes).unwrap();
        let src_index = PckIndex::open(&src).unwrap();
        assert_ne!(src_index.header().dir_offset % 16, 0);

        patch_pck(&src, &dst, b"ja").unwrap();
        verify_pck(&dst).unwrap();
        let index = PckIndex::open(&dst).unwrap();
        for name in [PROJECT_BINARY_PATH, JA_PCK_PATH] {
            assert_eq!(index.find_entry(name).unwrap().offset % 16, 0);
        }
        let _ = fs::remove_dir_all(dir);
    }
}
