# melvor2-ja — Melvor Idle 2 日本語化パッチ

[Melvor Idle 2: A RuneScape Adventure](https://store.steampowered.com/app/3218350/)（確認済みバージョン: `0.11.9-alpha.7` / Godot 4.8）に日本語ロケール（`res://Locale/ja.po`）を追加する非公式パッチツールです。

- **単体実行バイナリ（Python 不要）**: Windows / macOS / Linux（Steam Deck）対応
- **Steam 自動検出＆外部バックアップ**: ゲームフォルダ外に安全にバックアップし、いつでも元に戻せます
- **アップデート耐性・クリーンルーム設計**: 配布物にはゲームの英語原文やアセットを一切含めず、SHA-256 ハッシュキーの日本語差分辞書から利用者手元の `Melvor2.pck` 内 `Locale/en_GB.po` を元に `Locale/ja.po` を動的生成します（ゲーム更新後に新規追加された文字列のみ英語でフォールバックします）

---

## 使い方（利用者向け）

> 事前にゲームを終了してから実行してください。

### Windows
1. Releases から `melvor2-ja-v*-windows-x64.zip` をダウンロードし、展開します。
2. `melvor2-ja.exe` をダブルクリックします。
3. メニューから **`1. 日本語化を適用`** を選択します。

### macOS（Apple Silicon / Intel 共通）
1. Releases から `melvor2-ja-v*-macos-universal.tar.gz` をダウンロードし、展開します。
2. 未署名バイナリのため、必要に応じてターミナルで quarantine 属性を解除します:
   ```bash
   xattr -d com.apple.quarantine ./melvor2-ja ./install-mac.command
   ```
3. `install-mac.command` をダブルクリック（またはターミナルで `./melvor2-ja` を実行）し、メニューから **`1. 日本語化を適用`** を選択します。

### Linux / Steam Deck
1. Releases から `melvor2-ja-v*-linux-x64.tar.gz` をダウンロードし、展開します。
2. ターミナルで以下を実行します:
   ```bash
   chmod +x ./melvor2-ja
   ./melvor2-ja
   ```

### 言語の切り替え
- 日本語環境の OS では起動時に自動で日本語（`ja`）が選択されます。
- 初回セットアップやゲーム内の設定（`Settings` / `設定` → `Language` / `言語`）から **`Japanese`** を選択できます。

---

## コマンドライン（CLI）オプション

```bash
# 状態確認（ゲームパス・バージョン・パッチ適用状況・バックアップ有無）
melvor2-ja status [--pck <path>]

# 日本語化を適用（Steam 自動検出、確認スキップ可）
melvor2-ja install [--pck <path>] [--dict <ja_dict.json>] [--yes]

# 元の英語状態へ復元（ゲーム更新後の誤上書きを防止）
melvor2-ja restore [--pck <path>] [--force]
```

`--pck` には `Melvor2.pck` のパス、`Melvor2.app`、または `Melvor Idle 2` フォルダを指定できます。

### Steam アップデート後・アンインストール方法
- ゲームのアップデートで英語に戻った場合は、再度 `melvor2-ja install` を実行してください。新しい `Melvor2.pck` を自動でバックアップした上で、`ja.po` を再生成して適用します。
- 元に戻すには `melvor2-ja restore` を実行するか、Steam の「インストール済みファイル」→「ゲームファイルの整合性を確認」を行ってください。
- バックアップの保存先:
  - Windows: `%LOCALAPPDATA%\melvor2-ja-patcher\backups\`
  - macOS: `~/Library/Application Support/melvor2-ja-patcher/backups/`
  - Linux: `~/.local/share/melvor2-ja-patcher/backups/`

---

## 翻訳の改善・コントリビュート

翻訳規約と統一用語集は [docs/glossary.md](docs/glossary.md) をご覧ください。

本リポジトリの `data/ja_dict.json` には英語原文（`msgid`）を含めていません。翻訳を編集する場合は、ご自身のゲーム環境からローカルで `.po` を生成して編集し、PR にはハッシュ化後の `data/ja_dict.json` のみをコミットしてください。

```bash
# 1. 手元の Melvor2.pck から編集用 ja.po を生成（Git にコミットしないこと）
melvor2-ja export-po --pck "<Melvor2.pckのパス>" --out ./ja.po

# 2. Poedit 等で ja.po を編集後、クリーンルーム形式の ja_dict.json へ変換
melvor2-ja import-po --po ./ja.po --out ./data/ja_dict.json
```

### 開発・ビルド（Rust）
```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

---

## 免責事項・著作権について
- 本プロジェクトは非公式のファンメイドツールであり、Games By Malcs Pty Ltd および Jagex とは一切関係ありません。
- 本リポジトリにはゲームの実行ファイル・アセット・原文テキスト（`msgid`）・中国語訳などは一切含まれていません。
- 適用ツールの利用は自己責任でお願いします。
- ライセンス: [MIT License](LICENSE)
