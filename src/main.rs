use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use melvor2_ja::backup::PatchState;
use melvor2_ja::overlay::{self, OverlayState};
use melvor2_ja::pck::PckIndex;
use melvor2_ja::steam::GameData;
use melvor2_ja::{backup, dict, pck, po, steam};

#[derive(Parser, Debug)]
#[command(
    name = "melvor2-ja",
    version,
    about = "Melvor Idle 2 日本語化パッチ（非公式）"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 日本語化を適用する
    Install {
        /// ゲームフォルダ / Melvor2.exe / Melvor2.app / Melvor2.pck のパス
        #[arg(long)]
        pck: Option<PathBuf>,
        /// 使用する ja_dict.json（省略時は組み込み辞書）
        #[arg(long)]
        dict: Option<PathBuf>,
        /// 確認プロンプトをスキップする
        #[arg(long)]
        yes: bool,
    },
    /// 元の英語状態へ復元する
    Restore {
        /// ゲームフォルダ / Melvor2.exe / Melvor2.app / Melvor2.pck のパス
        #[arg(long)]
        pck: Option<PathBuf>,
        /// Steam 更新後の PCK でも強制的に復元する
        #[arg(long)]
        force: bool,
    },
    /// パッチの適用状況を表示する
    Status {
        /// ゲームフォルダ / Melvor2.exe / Melvor2.app / Melvor2.pck のパス
        #[arg(long)]
        pck: Option<PathBuf>,
    },
    /// 編集用の ja.po を書き出す
    ExportPo {
        /// ゲームフォルダ / Melvor2.exe / Melvor2.app / Melvor2.pck のパス
        #[arg(long)]
        pck: PathBuf,
        /// 出力先 ja.po
        #[arg(long)]
        out: PathBuf,
        /// 使用する ja_dict.json（省略時は組み込み辞書）
        #[arg(long)]
        dict: Option<PathBuf>,
    },
    /// 編集した ja.po の訳を ja_dict.json に反映する
    ImportPo {
        /// 入力 ja.po
        #[arg(long)]
        po: PathBuf,
        /// 反映先 ja_dict.json（無ければ新しく作る）
        #[arg(long)]
        out: PathBuf,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Some(command) => {
            if let Err(e) = run_command(command) {
                eprintln!("エラー: {e}");
                std::process::exit(1);
            }
        }
        None => run_menu(),
    }
}

fn run_command(command: Commands) -> Result<(), String> {
    match command {
        Commands::Install { pck, dict, yes } => run_install(pck.as_deref(), dict.as_deref(), yes),
        Commands::Restore { pck, force } => run_restore(pck.as_deref(), force),
        Commands::Status { pck } => run_status(pck.as_deref()),
        Commands::ExportPo {
            pck: pck_arg,
            out,
            dict,
        } => run_export_po(&pck_arg, &out, dict.as_deref()),
        Commands::ImportPo { po: po_path, out } => run_import_po(&po_path, &out),
    }
}

fn run_menu() {
    println!(
        "Melvor Idle 2 日本語化パッチ v{}",
        env!("CARGO_PKG_VERSION")
    );
    loop {
        println!();
        println!("1. 日本語化を適用");
        println!("2. 状態確認");
        println!("3. 元の英語状態へ復元");
        println!("0. 終了");
        print!("番号を選択してください: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        match line.trim() {
            "1" => {
                if let Err(e) = run_install(None, None, false) {
                    println!("エラー: {e}");
                }
            }
            "2" => {
                if let Err(e) = run_status(None) {
                    println!("エラー: {e}");
                }
            }
            "3" => {
                if let Err(e) = run_restore(None, false) {
                    println!("エラー: {e}");
                }
            }
            "0" => break,
            _ => println!("0〜3 の番号を入力してください。"),
        }
    }
    print!("Enterキーを押して終了...");
    let _ = io::stdout().flush();
    let mut wait = String::new();
    let _ = io::stdin().read_line(&mut wait);
}

fn confirm(prompt: &str) -> bool {
    print!("{prompt} [y/N]: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn resolve_target(arg: Option<&Path>) -> Result<GameData, String> {
    if let Some(path) = arg {
        return steam::resolve_game_data(path);
    }
    let mut found = steam::detect_game_data();
    if found.is_empty() {
        return Err(
            "Melvor Idle 2 が見つかりませんでした。--pck でゲームのフォルダを指定してください。"
                .to_string(),
        );
    }
    if found.len() > 1 {
        println!("複数の Melvor Idle 2 が見つかりました。最初のものを使用します:");
        for data in &found {
            println!("  - {}", data.path().display());
        }
    }
    Ok(found.swap_remove(0))
}

fn load_dict(dict_arg: Option<&Path>) -> Result<dict::JaDict, String> {
    match dict_arg {
        Some(path) => dict::load_from_file(path),
        None => dict::load_embedded(),
    }
}

fn read_en_po(index: &PckIndex) -> Result<String, String> {
    let bytes = index.read_entry_by_name(pck::EN_PCK_PATH)?;
    String::from_utf8(bytes)
        .map_err(|e| format!("{} が UTF-8 ではありません: {e}", pck::EN_PCK_PATH))
}

fn run_install(pck_arg: Option<&Path>, dict_arg: Option<&Path>, yes: bool) -> Result<(), String> {
    let data = resolve_target(pck_arg)?;
    println!("対象: {}", data.path().display());

    let ja_dict = load_dict(dict_arg)?;
    let dict_version = if ja_dict.source_game_version.is_empty() {
        "不明"
    } else {
        &ja_dict.source_game_version
    };
    println!(
        "辞書: {} エントリ (対象ゲームバージョン: {})",
        ja_dict.entries.len(),
        dict_version
    );

    let index = data.open_index()?;
    let (state, game_version) = match &data {
        GameData::Pck(path) => backup::inspect_patch_state(path, &index)?,
        GameData::Embedded { exe, .. } => match overlay::inspect(exe, &index)? {
            (OverlayState::Data(state), version) => (state, version),
            (OverlayState::ForeignOverride, _) => {
                return Err(format!(
                    "{} ({})",
                    overlay::FOREIGN_OVERRIDE_MESSAGE,
                    overlay::override_path(exe).display()
                ))
            }
        },
    };
    println!("ゲームバージョン: {game_version}");
    if state == PatchState::Foreign {
        return Err(backup::FOREIGN_JAPANESE_MESSAGE.to_string());
    }

    let en_text = read_en_po(&index)?;
    let (ja_po, stats) = po::build_ja_po(&en_text, &ja_dict, po::ItemNames::JapaneseWithEnglish)?;
    println!(
        "カバレッジ: {} / {} ({:.1}%)",
        stats.translated,
        stats.total,
        stats.coverage_pct()
    );
    println!("未翻訳 (英語フォールバック): {} 件", stats.missing);
    if stats.translated == 0 {
        return Err(
            "この辞書の訳は、このゲームの文章に1件も当てはまりません。辞書かゲームのバージョンが違います。"
                .to_string(),
        );
    }
    if stats.coverage_pct() < 80.0 {
        println!("警告: 訳の無い文章が多く、英語のまま残る部分が目立ちます。このツールの新しい版が出ていないか確認してください。");
    }

    match (&data, state) {
        (GameData::Pck(_), PatchState::Patched) => {
            println!("日本語化は既に適用されています。バックアップから再適用します。");
        }
        (GameData::Pck(_), PatchState::Partial) => {
            println!("前回の適用が途中で終わっています。バックアップから適用し直します。");
        }
        (GameData::Embedded { .. }, PatchState::Patched) => {
            println!("日本語化は既に適用されています。適用し直します。");
        }
        (GameData::Embedded { .. }, PatchState::Partial) => {
            println!("前回の適用が途中か、ゲームが更新されています。適用し直します。");
        }
        (_, PatchState::Clean | PatchState::Foreign) => {}
    }
    if !yes && !confirm("日本語化を適用しますか?") {
        println!("キャンセルしました。");
        return Ok(());
    }

    let pck_path = match &data {
        GameData::Pck(path) => path,
        GameData::Embedded { exe, .. } => {
            overlay::install(exe, &index, ja_po.as_bytes())?;
            println!("適用完了: 次の2つのファイルを置きました（ゲーム本体は変更していません）");
            println!("  - {}", overlay::po_path(exe).display());
            println!("  - {}", overlay::override_path(exe).display());
            println!("検証: OK");
            return Ok(());
        }
    };
    let result = backup::install(pck_path, ja_po.as_bytes())?;
    match result.mode {
        backup::InstallMode::FreshBackup => {
            println!(
                "バックアップを作成しました: {}",
                result.backup_path.display()
            );
        }
        backup::InstallMode::RepatchFromBackup => {
            println!(
                "クリーンなバックアップから再適用しました: {}",
                result.backup_path.display()
            );
        }
        backup::InstallMode::RepatchInPlace => {
            println!(
                "既存バックアップを保持したまま上書き再適用しました: {}",
                result.backup_path.display()
            );
        }
    }
    println!("適用完了: {}", pck_path.display());
    println!("ゲームバージョン: {}", result.meta.game_version);
    println!("検証: OK (project.binary / Locale/ja.po / Locale/en_GB.po)");
    Ok(())
}

fn state_label(state: PatchState) -> &'static str {
    match state {
        PatchState::Clean => "未適用",
        PatchState::Patched => "適用済み",
        PatchState::Partial => "不完全 (再適用を推奨)",
        PatchState::Foreign => {
            "このツールは未適用 (公式の日本語対応など、別の日本語データが入っています)"
        }
    }
}

fn run_status(pck_arg: Option<&Path>) -> Result<(), String> {
    let data = resolve_target(pck_arg)?;
    println!("対象: {}", data.path().display());

    let index = data.open_index()?;
    let header = index.header();
    println!(
        "PCK 形式: v{} / Godot {}.{}.{} / エントリ数 {}",
        header.version,
        header.major,
        header.minor,
        header.patch,
        index.entries().len()
    );

    let pck_path = match &data {
        GameData::Pck(path) => path,
        GameData::Embedded { exe, .. } => {
            let (state, game_version) = overlay::inspect(exe, &index)?;
            println!("ゲームバージョン: {game_version}");
            println!("適用方式: ファイルを置く方式 (ゲーム本体は変更しません)");
            match state {
                OverlayState::Data(state) => println!("日本語化: {}", state_label(state)),
                OverlayState::ForeignOverride => println!(
                    "日本語化: 未適用 (このツール以外が作った {} があるため、適用できません)",
                    overlay::OVERRIDE_NAME
                ),
            }
            return Ok(());
        }
    };
    let (state, game_version) = backup::inspect_patch_state(pck_path, &index)?;
    println!("ゲームバージョン: {game_version}");
    println!("日本語化: {}", state_label(state));

    match state {
        PatchState::Patched | PatchState::Partial => match pck::verify_pck(pck_path) {
            Ok(()) => println!("検証: OK"),
            Err(e) => println!("検証: NG ({e})"),
        },
        PatchState::Clean | PatchState::Foreign => println!("検証: 対象外"),
    }

    match backup::backup_dir_for(pck_path) {
        Ok(dir) => {
            let backup_pck = dir.join(backup::BACKUP_PCK_NAME);
            println!("バックアップ: {}", backup_pck.display());
            if backup_pck.is_file() {
                match backup::read_meta_from(&dir) {
                    Ok(Some(meta)) => {
                        println!("  バックアップ元バージョン: {}", meta.game_version);
                        println!("  元の SHA-256: {}", meta.original_sha256);
                        println!(
                            "  適用後の SHA-256: {}",
                            meta.patched_sha256.as_deref().unwrap_or("(未記録)")
                        );
                        println!("  作成ツールバージョン: {}", meta.patcher_version);
                        if let Ok(current) = backup::sha256_file(pck_path) {
                            let relation =
                                if meta.patched_sha256.as_deref() == Some(current.as_str()) {
                                    "適用後の PCK と一致"
                                } else if current == meta.original_sha256 {
                                    "未適用（元の PCK）と一致"
                                } else {
                                    "不一致（Steam アップデート等で更新された可能性）"
                                };
                            println!("  現在の PCK: {relation}");
                        }
                    }
                    Ok(None) => println!("  (バックアップ情報なし)"),
                    Err(e) => println!("  バックアップ情報が不正です: {e}"),
                }
            } else {
                println!("  バックアップはありません");
            }
        }
        Err(e) => println!("バックアップ情報を取得できません: {e}"),
    }
    Ok(())
}

fn run_restore(pck_arg: Option<&Path>, force: bool) -> Result<(), String> {
    let data = match pck_arg {
        Some(path) => steam::resolve_game_data_for_restore(path)?,
        None => resolve_target(None)?,
    };
    println!("対象: {}", data.path().display());
    let pck_path = match data {
        GameData::Pck(path) => path,
        GameData::Embedded { exe, .. } => {
            let removed = overlay::remove(&exe)?;
            if removed.is_empty() {
                println!("すでに元の英語状態です。");
            } else {
                println!("元の英語状態へ戻しました。削除したファイル:");
                for path in removed {
                    println!("  - {}", path.display());
                }
            }
            return Ok(());
        }
    };
    let result = backup::restore(&pck_path, force)?;
    match result.outcome {
        backup::RestoreOutcome::Restored => {
            println!("元の英語状態へ復元しました: {}", pck_path.display());
            println!("バックアップ元: {}", result.backup_path.display());
        }
        backup::RestoreOutcome::AlreadyOriginal => {
            println!("すでに元の英語状態です: {}", pck_path.display());
        }
    }
    Ok(())
}

fn run_export_po(pck_arg: &Path, out: &Path, dict_arg: Option<&Path>) -> Result<(), String> {
    let data = steam::resolve_game_data(pck_arg)?;
    println!("対象: {}", data.path().display());
    let ja_dict = load_dict(dict_arg)?;
    let index = data.open_index()?;
    let en_text = read_en_po(&index)?;
    // Item names stay Japanese-only here so that English never reaches the dictionary.
    let (ja_po, stats) = po::build_ja_po(&en_text, &ja_dict, po::ItemNames::Japanese)?;

    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("出力先フォルダを作成できません ({}): {e}", parent.display())
            })?;
        }
    }
    fs::write(out, ja_po.as_bytes())
        .map_err(|e| format!("PO を書き込めません ({}): {e}", out.display()))?;
    println!("PO を書き出しました: {}", out.display());
    println!(
        "カバレッジ: {} / {} ({:.1}%)",
        stats.translated,
        stats.total,
        stats.coverage_pct()
    );
    println!("未翻訳 (英語のまま出力): {} 件", stats.missing);
    Ok(())
}

fn run_import_po(po_path: &Path, out: &Path) -> Result<(), String> {
    let (ja_dict, stats) = dict::import_from_po(po_path, out)?;
    println!("辞書を書き出しました: {}", out.display());
    println!(
        "追加 {} 件 / 変更 {} 件 / 変更なし {} 件 / PO に訳が無いため元の訳を保持 {} 件",
        stats.added, stats.updated, stats.unchanged, stats.kept
    );
    if stats.fuzzy_skipped > 0 {
        println!(
            "警告: 要確認 (fuzzy) の付いた {} 件は取り込んでいません。訳を確認して印を外してから、もう一度実行してください。",
            stats.fuzzy_skipped
        );
    }
    println!("エントリ数: {}", ja_dict.entries.len());
    Ok(())
}
