# melvor2-ja — Melvor Idle 2 日本語化パッチ

[Melvor Idle 2: A RuneScape Adventure](https://store.steampowered.com/app/3218350/)（確認済みバージョン: `0.11.9-alpha.7` / Godot 4.8）に日本語ロケール（`res://Locale/ja.po`）を追加する非公式パッチツールです。

> [!WARNING]
> **Windows 版は現在使えません。** Windows 版のゲームは、データが `Melvor2.pck` ではなく `Melvor2.exe` に埋め込まれています。このツールは対象を見つけられず、エラーで止まります（2026-12-29 に v1.1.1 を実際のゲームで確認。v1.1.0 も同じ仕組みです）。ゲームのファイルは変更されません。対応版を準備しています。
>
> Linux / Steam Deck 版は、実際のゲームではまだ確認していません。同じ理由で使えない可能性があります。

- **単体実行バイナリ（Python 不要）**: macOS で動作確認済みです。Windows は現在使えません。Linux（Steam Deck）は未確認です
- **Steam 自動検出＆外部バックアップ**: ゲームフォルダ外に安全にバックアップし、いつでも元に戻せます
- **アイテム名は日英併記**: `鉄のブーツ(Iron Boots)` の形で表示するので、英語の攻略情報と照らし合わせられます（食べ物は日本語だけです）
- **英語原文を含まない辞書**: 配布物にはゲームの英語原文やアセットを含めていません。原文の SHA-256 ハッシュをキーにした日本語の辞書と、手元の `Melvor2.pck` にある `Locale/en_GB.po` から `Locale/ja.po` を作ります。ゲーム更新で新しく増えた文章は、辞書に訳が入るまで英語のまま表示されます

---

## 使い方（利用者向け）

> 事前にゲームを終了してから実行してください。

> 元の `Melvor2.pck`（約 550 MB）を丸ごとバックアップするため、その分の容量を使い続けます。適用中は、一時ファイル用にゲームのあるドライブにもさらに約 550 MB の空きが必要です。

### Windows
**現在使えません。** 対応版の公開後は、次の手順で使えるようになる予定です。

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

### アイテム名の表示
- アイテム・装備・道具の名前と、それらを作るレシピ・買うショップの項目は `鉄のブーツ(Iron Boots)` の形で表示します。英語名は、適用時に手元のゲームから取り出して付けます。
- 食べ物は `サーモン寿司` のように日本語だけで表示します。戦闘で食べ物を選ぶ一覧の幅が狭く、英語を付けると回復量やボタンが見えなくなるためです。
- 敵・場所・スキル・ショップの強化項目などは日本語だけです。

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
- ゲームに公式の日本語データなど、このツール以外の日本語データが入っている場合は、上書きせずに中止します。
- macOS では、日本語化した状態だと `Melvor2.app` の署名検証（`codesign --verify`）が失敗します。アプリ内の `Melvor2.pck` を書き換えるためで、復元すれば元に戻ります。
- バックアップの保存先（不要になったら、復元後にフォルダごと削除できます）:
  - Windows: `%LOCALAPPDATA%\melvor2-ja-patcher\backups\`
  - macOS: `~/Library/Application Support/melvor2-ja-patcher/backups/`
  - Linux: `~/.local/share/melvor2-ja-patcher/backups/`

---

## 翻訳の改善・コントリビュート

翻訳規約と統一用語集は [docs/glossary.md](docs/glossary.md) をご覧ください。

本リポジトリの `data/ja_dict.json` には英語原文（`msgid`）を含めていません。翻訳を編集する場合は、ご自身のゲーム環境からローカルで `.po` を生成して編集し、PR にはハッシュ化後の `data/ja_dict.json` のみをコミットしてください。

```bash
# 1. 手元の Melvor2.pck から編集用 ja.po を生成（英語原文を含むので Git にコミットしないこと）
melvor2-ja export-po --pck "<Melvor2.pckのパス>" --out ./ja.po

# 2. Poedit 等で ja.po を編集した後、訳を ja_dict.json へ反映
melvor2-ja import-po --po ./ja.po --out ./data/ja_dict.json
```

- `import-po` は既存の辞書に訳を反映します。`ja.po` に訳が無い項目は、辞書の訳をそのまま残します。
- 要確認（fuzzy）の印が付いた訳は取り込みません。
- `{0}` などのプレースホルダーが原文と合わない訳があると、辞書を書き換えずに中止します。
- アイテム名の訳は日本語だけを書いてください。英語名は適用時にツールが付けます。

### 開発・ビルド（Rust）
```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

---

## 免責事項・著作権について
- 本プロジェクトは非公式のファンメイドツールであり、Games By Malcs Pty Ltd および Jagex とは一切関係ありません。
- 本リポジトリには、ゲームの実行ファイル・アセット・原文テキスト（`msgid`）・公式の他言語訳は含まれていません。
- ただし、`data/ja_dict.json` の日本語訳はゲームの文章を翻訳したものなので、原文の権利者の権利が及びます。原文を含めないことは、公開や配布の許諾を得たことにはなりません。このリポジトリは権利者の許諾を得ていません。公開・再配布する前に、権利者へ確認してください。
- 適用ツールの利用は自己責任でお願いします。

### ライセンス
- ツールのコードは [MIT License](LICENSE) です。
- `data/ja_dict.json` はゲームの文章を翻訳したもので、原文の権利は権利者にあります。このため MIT License の対象には含めていません。このツールで使うことと、翻訳の改善を提案することは歓迎します。
