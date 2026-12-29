# Melvor Idle 2 日本語化 用語集・翻訳規約

翻訳するときは、この用語集とフォーマット規約に従ってください。
意味の曖昧さを避け、ゲーム内の文脈に合った自然な日本語訳にしてください。

---

## 1. スタイル指針
- 自然で読みやすい日本語ゲームローカライズ文体にする。
- UIラベル・ボタン・スキル名・アイテム名は簡潔に体言止め／短い名詞句にする（末尾に句点「。」を付けない）。
- ツールチップ・モディファイア・説明文は明瞭で統一された表現にする。
- NPCのクエスト会話はキャラクターに合わせた自然な口調（です・ます／だ・である／砕けた口調など）にする。
- 半角英数字・パーセント・符号（`+5%`、`-10%`、`GP`、`XP`、`Lv`、`HP`）は原則半角で維持する。
- 元の英語にある `\n` 改行の数・意味を維持する。
- アイテム名は日本語だけを書く。ゲーム内の `鉄のブーツ(Iron Boots)` という表示の英語部分は、適用時にツールが付ける。
- 食べ物の名前には英語が付かない。選択一覧の幅が狭いので、訳は短くする（全角9文字以内）。新しい食べ物を訳したら、その項目のキーを `data/ja_dict.json` の `japanese_only` にも加える。
- レシピ名・ショップの項目名は、作れる・買えるアイテムの名前と同じ訳にする。
- 末尾のローマ数字や番号の前に空白を入れない（`ニワトリ小屋IV`、`スーパー伐採ポーションP1-A`）。
- 名前の後ろの `(u)` は `（強化）`、`(c)` は `（コレクション）`、`(Lit)` は `（点火済み）`、`(Damaged)` は `（破損）` と訳し、前の部分は基本のアイテム名と同じ訳にする。

---

## 2. 厳守すべき構文ルール（バリデーション対象）

### SmartFormat プレースホルダー `{...}`
- `{0}`, `{Value:+0.##%;-#.##%}`, `{LocalContext.Component.Entity.DisplayName}`, `{LocalContext.Recipe.DisplayName}`, `{Value:intervaltime:}`, `{Value:numbertime(ms):auto}`, `{Value:cond:<0?|>=0?+}` など、**すべての `{...}` の変数名・パス・書式指定子を完全一致で保持する**（日本語として自然な位置への語順入れ替えは可）。
- `{Value:cond:<0?Decreased|>=0?Increased}` のような条件分岐では、**演算子と区切り記号（`<0?`、`|>=0?`）をそのまま維持し、表示テキスト部分だけを翻訳する**。
  - 例: `{Value:cond:<0?Decreased|>=0?Increased}` → `{Value:cond:<0?減少|>=0?増加}`
- `{` と `}` の対応数を壊さない。

### BBCode タグ・特殊トークン `[...]`
- `[b]`, `[/b]`, `[i]`, `[/i]`, `[u]`, `[/u]`, `[br]`, `[color=#FFD16D]`, `[/color]`, `[img height=1.25em]res://Assets/Icons/Shop_64.png[/img]`, `[url=...]`, `[/url]` などのタグ・属性・画像パスを**完全一致・同じ個数・正しい入れ子**で保持する。
- `[Player Name]`、`[Companion Name]`、`[Talk]`、`[Complete]` などのゲーム内置換・制御トークンも**翻訳せず完全一致**で保持する。
- タグに囲まれた表示テキストのみ翻訳する。

### 簡体字・中国語混入の禁止
- `cp932`（JIS X 0208）外の簡体字専用漢字（例: `这`, `为`, `请`, `们`, `对`, `级`, `备`, `验`, `战`, `币`, `选`, `击`, `护`, `药`, `矿`, `鱼`, `树`, `猎`, `术`, `灵`, `储`, `库`, `图`, `鉴`, `进`, `显`, `确`, `认`, `关`, `闭`, `删`, `导`, `码`, `错`, `误`, `获`, `奖`, `励`, `经`, `历`, `时`, `间`, `钟`, `无`, `锁`, `伤`, `疗`, `复`, `减`, `机`, `随`, `单`, `双`, `质`, `额`, `总`, `计`, `长`, `强`, `轻`, `热`, `冻`, `烧`, `剑`, `锤`, `枪`, `链`, `锭`, `线`, `种`, `汤`, `饼`, `风`, `电`, `龙` など）を絶対に使わない。

---

## 3. 統一用語集

### 非戦闘スキル (Non-Combat Skills)
| English | 日本語 |
|---|---|
| Woodcutting | 伐採 |
| Fishing | 釣り |
| Firemaking | 火起こし |
| Cooking | 料理 |
| Mining | 採掘 |
| Smithing | 鍛冶 |
| Thieving | 盗み |
| Farming | 農業 |
| Fletching | 矢作り |
| Crafting | クラフト |
| Runecrafting | ルーンクラフト |
| Herblore | ハーブ学 |
| Agility | 敏捷性 |
| Astrology | 占星術 |
| Hunting | 狩猟 |
| Ranching | 牧畜 |
| Beastcrafting | 獣具加工 |

### 戦闘スキル (Combat Skills)
| English | 日本語 |
|---|---|
| Combat | 戦闘 |
| Attack | 攻撃 |
| Strength | 筋力 |
| Defence | 防御 |
| Hitpoints | ヒットポイント (略: HP) |
| Ranged | 遠隔 |
| Magic | 魔法 |
| Prayer | 祈り |
| Slayer | スレイヤー |

### 戦闘スタイル・スタンス・属性・ステータス
| English | 日本語 |
|---|---|
| Melee | 近接 |
| Ranged | 遠隔 |
| Magic | 魔法 |
| Stab | 突き |
| Slash | 斬撃 |
| Crush | 打撃 |
| Block | 防御（スタンス名） |
| Accurate | 精密 |
| Powerful | 強打 |
| Long-Range | 長距離 |
| Empowered | 強化 |
| Focused | 集中 |
| Neutral | 無属性 |
| Water | 水 |
| Earth | 土 |
| Fire | 火 |
| Air | 風 |
| Turn Interval | ターン間隔 |
| Maximum Ward | 最大ウォード |
| Ward | ウォード |
| Armour | アーマー |
| Lifesteal | ライフスティール |
| Max Hit | 最大ダメージ |
| Power Rating | 攻撃評価 |
| Protection Rating | 防御評価 |
| Normal Damage | 通常ダメージ |

### 通貨・基本システム・UI
| English | 日本語 |
|---|---|
| Gold Pieces / GP | ゴールド / GP |
| Slayer Coins | スレイヤーコイン |
| Prayer Points | 祈りポイント |
| Bank | バンク |
| Shop | ショップ |
| Quests | クエスト |
| Completion | コンプリート |
| Completion Log | コンプリート図鑑 |
| Mastery | マスタリー |
| Mastery Guild | マスタリーギルド |
| Toolbelt | ツールベルト |
| Loadout | ロードアウト |
| Auto Eat | 自動食事 |
| Auto Eat Threshold | 自動食事の閾値 |
| Auto Eat Limit | 自動食事の上限 |
| Auto Eat Efficiency | 自動食事の効率 |
| Input Preservation | 素材温存 |
| Output Doubling | 2倍獲得 |
| Cost Reduction | コスト軽減 |
| Action Interval | 行動間隔 |
| XP | XP |
| Offline Progress | オフライン進行 |
| Pet | ペット |
| Dungeon | ダンジョン |
| Set Bonus | セットボーナス |
| Imbuement | 付与効果 |

### マスタリーギルド区分・時間帯
| English | 日本語 |
|---|---|
| Novice | 見習い |
| Easy | 初級 |
| Adept | 熟練 |
| Intermediate | 中級 |
| Hard | 上級 |
| Expert | 達人 |
| Day | 昼 |
| Sunset | 夕暮れ |
| Night | 夜 |

### 装備部位・弾薬
| English | 日本語 |
|---|---|
| Helmet | 兜 |
| Cape | マント |
| Amulet | アミュレット |
| Ammo | 弾薬 |
| Weapon | 武器 |
| Torso | 胴防具 |
| Offhand | オフハンド |
| Legs | 脚防具 |
| Ring | 指輪 |
| Gloves / Glove | 手袋 |
| Boots | ブーツ |
| Arrows | 矢 |
| Bolts | ボルト |
| Javelins | ジャベリン |
| Throwing Knives | 投げナイフ |
| Thrown Hammers | 投げハンマー |
| Boomerangs | ブーメラン |

### 素材・ティア・木材
| English | 日本語 |
|---|---|
| Bronze | ブロンズ |
| Copper | 銅 |
| Tin | スズ |
| Iron | 鉄 |
| Coal | 石炭 |
| Steel | 鋼鉄 |
| Silver | 銀 |
| Gold | 金 |
| Mithril | ミスリル |
| Adamant / Adamantite | アダマント |
| Rune / Runite | ルーン |
| Dragon / Dragonite | ドラゴン |
| Meteorite | メテオライト |
| Titan | タイタン |
| Dawnsteel | ドーンスチール |
| Elderite | エルダライト |
| Kelsarin | ケルサリン |
| Oak | オーク |
| Willow | ヤナギ |
| Teak | チーク |
| Maple | カエデ |
| Mahogany | マホガニー |
| Yew | イチイ |
| Magic (Logs/Tree) | マジック |
| Redwood | レッドウッド |

### 固有名詞・揺れやすい言葉

#### 人物・種族・組織
| English | 日本語 |
|---|---|
| Morlin | モーリン |
| Magnavous | マグナヴォス |
| Whudgrath | ウドグラス |
| Zotty | ゾティ |
| Curo | クーロ |
| Kajc | カイク |
| Gloob | グルーブ |
| Jass | ジャス |
| Gol | ゴル |
| Petal | ペタル |
| Dixon | ディクソン |
| Hapren | ハプレン |
| Lira | リラ |
| Talm | タルム |
| Brunite | ブルナイト |
| Koganusan | コガヌサン |
| Oyadazminis | オヤダズミニス |
| Redilok | レディロック |
| Cintak | シンタク |
| Joshry | ジョシュリー |
| Soulsmith | ソウルスミス |
| Ringleader | 首領 |
| Golbin / Hobgolbin（原文の表記のまま） | ゴブリン / ホブゴブリン |
| Torag | トラーグ |
| Flamberian | フランベリア（人） |

#### 地名
| English | 日本語 |
|---|---|
| Azamire | アザミア |
| Melvor（作中の都市） | メルヴォー |
| Stoneway | ストーンウェイ |
| Clearwater | クリアウォーター |
| Respite | レスパイト |
| Heartroad | ハートロード |
| Broken Pass | ブロークンパス |
| Perilous Peaks | ペリラスピークス |
| Nalidasi | ナリダシ |
| Misty Keep | ミスティキープ |
| Ivory Athenaeum | 象牙の学術院 |
| Windswept Shores | 風吹きすさぶ岸辺 |
| Shallow Shores | 浅瀬の浜辺 |
| Desert Plains | 砂漠の平原 |
| Moonscarred Crater | 月痕のクレーター |
| Deep Mine | 深層鉱山 |
| Abyssal Vault | 深淵の宝物庫 |
| Palace Vault | 王宮の宝物庫 |
| Farmer's Market | 農民市場 |

#### 訳が揺れやすい言葉
| English | 日本語 |
|---|---|
| Category | カテゴリー |
| Modifier | 補正値 |
| Comfort | 快適さ |
| Stirring | 攪拌 |
| Food（人の食べ物） | 食料 |
| Food（牧畜の動物） | 餌 |
| Bait | 餌 |
| Junk | ゴミ |
| Grain Mill | 製粉所 |
| Bonfire | 焚き火 |
| Lantern | ランタン |
| Logs | 原木 |
| Bar(s)（アイテム） | インゴット |
| Pickaxe | つるはし |
| Heist | 強盗 |
| Rare Event | レアイベント |
| Astral | アストラル |
| Studded | スタッズ |
| Reinforced / Fortified（罠・狩猟道具） | 補強 / 強化 |
| Reinforced / Bolstered / Fortified（斧・つるはし・釣り竿の部品） | 補強 / 強化 / 堅固 |
| Early Access | 早期アクセス |

### 時間単位（この表の訳をそのまま使う）
| English | 日本語 |
|---|---|
| `{0} week` / `{0} weeks` | `{0}週間` |
| `{0} day` / `{0} days` | `{0}日` |
| `{0} hour` / `{0} hours` | `{0}時間` |
| `{0} minute` / `{0} minutes` | `{0}分` |
| `{0} second` / `{0} seconds` | `{0}秒` |
| `{0} millisecond` / `{0} milliseconds` | `{0}ミリ秒` |
| `{0}w` | `{0}週` |
| `{0}d` | `{0}日` |
| `{0}h` | `{0}時間` |
| `{0}m` | `{0}分` |
| `{0}s` | `{0}秒` |
| `{0}ms` | `{0}ms` |
| `less than {0}` | `{0}未満` |

### その他よく使う表現
- Options → オプション
- Settings → 設定
- Language → 言語
- Save / Local Save / Cloud Save → セーブ / ローカルセーブ / クラウドセーブ
- Load / Delete / Cancel / Confirm / Close / Back / OK → 読み込む / 削除 / キャンセル / 確定 / 閉じる / 戻る / OK
- Equipped / Unequip / Equip → 装備中 / 外す / 装備する
- Sell / Buy / Open / Upgrade → 売却 / 購入 / 開く / アップグレード
- Unlocked / Locked → 解放済み / 未解放
- Chance → 確率
- Interval → 間隔
- Experience → 経験値（省略可なら XP）
- Requirement(s) → 条件
- Reward(s) → 報酬
- Recipe(s) → レシピ
- Ingredient(s) → 素材
- Drop(s) → ドロップ
- Enemy / Enemies → 敵
- Damage → ダメージ
- Healing / Heal → 回復
- Health → HP
- Resistance → 耐性
- Bonus → ボーナス
- Effect → 効果
