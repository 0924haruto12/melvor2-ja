//! Hash-keyed Japanese translation dictionary.
//!
//! `ja_dict.json` stores only SHA-256-derived keys and Japanese translations;
//! it never contains English `msgid` text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::io::Write;

use crate::{backup, po};

pub const FORMAT_VERSION: u32 = 1;
pub const LOCALE: &str = "ja";
pub const PLURAL_FORMS: &str = "nplurals=1; plural=0;";
pub const HASH_ALGORITHM: &str = "sha256-hex-32(msgctxt + '\\0' + msgid)";

const EMBEDDED_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ja_dict.json.gz"));

const BBCODE_TAGS: &[&str] = &[
    "b",
    "i",
    "u",
    "br",
    "url",
    "color",
    "img",
    "center",
    "right",
    "ul",
    "font_size",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JaDict {
    pub format_version: u32,
    pub locale: String,
    pub plural_forms: String,
    pub source_game_version: String,
    pub hash_algorithm: String,
    /// Keys of item names that never get their English name appended, because
    /// the game shows them in a list too narrow for both languages (food).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub japanese_only: BTreeSet<String>,
    pub entries: BTreeMap<String, String>,
}

impl JaDict {
    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != FORMAT_VERSION {
            return Err(format!(
                "未対応の辞書フォーマット版です: {} (期待値 {FORMAT_VERSION})",
                self.format_version
            ));
        }
        if self.locale != LOCALE {
            return Err(format!(
                "辞書のロケールが不正です: {} (期待値 {LOCALE})",
                self.locale
            ));
        }
        if self.hash_algorithm != HASH_ALGORITHM {
            return Err(format!(
                "辞書のハッシュ方式が不正です: {} (期待値 {HASH_ALGORITHM})",
                self.hash_algorithm
            ));
        }
        Ok(())
    }

    fn empty() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            locale: LOCALE.to_string(),
            plural_forms: PLURAL_FORMS.to_string(),
            source_game_version: String::new(),
            hash_algorithm: HASH_ALGORITHM.to_string(),
            japanese_only: BTreeSet::new(),
            entries: BTreeMap::new(),
        }
    }

    pub fn lookup(&self, msgctxt: Option<&str>, msgid: &str) -> Option<&str> {
        let key = po::entry_hash(msgctxt, msgid);
        self.entries.get(&key).map(String::as_str)
    }

    #[cfg(test)]
    pub fn empty_for_tests() -> Self {
        Self::empty()
    }
}

/// Load the embedded gzip-compressed `ja_dict.json` built by `build.rs`.
pub fn load_embedded() -> Result<JaDict, String> {
    let decoder = GzDecoder::new(EMBEDDED_GZ);
    let dict: JaDict = serde_json::from_reader(decoder)
        .map_err(|e| format!("組み込み辞書の読み込みに失敗しました: {e}"))?;
    dict.validate()?;
    Ok(dict)
}

/// Load a `ja_dict.json` file from disk.
pub fn load_from_file<P: AsRef<Path>>(path: P) -> Result<JaDict, String> {
    let path = path.as_ref();
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|e| format!("辞書を開けません ({}): {e}", path.display()))?
        .read_to_string(&mut text)
        .map_err(|e| format!("辞書を読み込めません ({}): {e}", path.display()))?;
    let dict: JaDict = serde_json::from_str(&text)
        .map_err(|e| format!("辞書の JSON が不正です ({}): {e}", path.display()))?;
    dict.validate()?;
    Ok(dict)
}

/// Check basic SmartFormat-style `{`/`}` balance (ignoring escaped `{{`/`}}`).
fn braces_balanced(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        match chars[i] {
            '{' => {
                if i + 1 < n && chars[i + 1] == '{' {
                    i += 2;
                    continue;
                }
                let mut depth = 1usize;
                let mut j = i + 1;
                while j < n && depth > 0 {
                    if chars[j] == '{' {
                        depth += 1;
                    } else if chars[j] == '}' {
                        depth -= 1;
                    }
                    j += 1;
                }
                if depth != 0 {
                    return false;
                }
                i = j;
            }
            '}' => {
                if i + 1 < n && chars[i + 1] == '}' {
                    i += 2;
                    continue;
                }
                return false;
            }
            _ => i += 1,
        }
    }
    true
}

fn parse_bbcode_tag(inner: &str) -> Option<(String, bool)> {
    let inner = inner.trim();
    if inner.is_empty() {
        return None;
    }
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, inner),
    };
    let rest = rest.trim_start();
    let name_end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if name_end == 0 {
        return None;
    }
    let name = rest[..name_end].to_ascii_lowercase();
    let after = &rest[name_end..];
    if closing {
        if !after.trim().is_empty() {
            return None;
        }
    } else if !(after.is_empty()
        || after.starts_with('=')
        || after.chars().next().is_some_and(|c| c.is_whitespace()))
    {
        return None;
    }
    Some((name, closing))
}

fn bbcode_balanced(s: &str) -> bool {
    let mut stack: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < s.len() {
        if s.as_bytes()[i] == b'[' {
            if let Some(rel) = s[i + 1..].find(']') {
                let inner = &s[i + 1..i + 1 + rel];
                if let Some((name, closing)) = parse_bbcode_tag(inner) {
                    if BBCODE_TAGS.contains(&name.as_str()) {
                        if closing {
                            if stack.last().map(String::as_str) != Some(name.as_str()) {
                                return false;
                            }
                            stack.pop();
                        } else {
                            stack.push(name);
                        }
                    }
                }
                i = i + 1 + rel + 1;
                continue;
            }
        }
        let ch_len = s[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len;
    }
    stack.is_empty()
}

/// SmartFormat formatters whose arguments are display text to be translated.
const TEXT_FORMATTERS: &[&str] = &[
    "cond",
    "conditional",
    "choose",
    "plural",
    "list",
    "isnull",
    "ismatch",
];

/// Collect the placeholders of a brace-balanced string.
///
/// `{0:N0}` is collected as is. For formatters that carry display text only
/// the selector and formatter name are kept (`{Value:cond:<0?a|>=0?b}` becomes
/// `Value:cond:`), and placeholders nested in that text are collected too.
fn collect_placeholders(s: &str, out: &mut Vec<String>) {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if matches!(&bytes[i..bytes.len().min(i + 2)], b"{{" | b"}}") {
            i += 2;
            continue;
        }
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let mut depth = 1usize;
        let mut end = i + 1;
        while end < bytes.len() && depth > 0 {
            match bytes[end] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        // Braces are ASCII, so these byte offsets are char boundaries.
        let inner = &s[i + 1..end - usize::from(depth == 0)];
        let text_argument = inner.split_once(':').and_then(|(selector, format)| {
            let (formatter, text) = format.split_once(':')?;
            let name = formatter.split('(').next().unwrap_or(formatter);
            TEXT_FORMATTERS
                .contains(&name)
                .then(|| (format!("{selector}:{formatter}:"), text))
        });
        match text_argument {
            Some((placeholder, text)) => {
                out.push(placeholder);
                collect_placeholders(text, out);
            }
            None => out.push(inner.to_string()),
        }
        i = end;
    }
}

fn placeholders(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    collect_placeholders(s, &mut out);
    out.sort();
    out
}

/// Reject a translation that drops, adds or alters a placeholder. Japanese has
/// one plural form, so it may follow either the singular or the plural source.
/// Sources with unbalanced braces (some game strings) cannot be compared.
fn validate_placeholders(entry: &po::PoEntry, translation: &str) -> Result<(), String> {
    let sources: Vec<&str> = std::iter::once(entry.msgid.as_str())
        .chain(entry.msgid_plural.as_deref())
        .collect();
    if sources.iter().any(|source| !braces_balanced(source)) {
        return Ok(());
    }
    let actual = placeholders(translation);
    if sources.iter().any(|source| placeholders(source) == actual) {
        return Ok(());
    }
    let show = |list: &[String]| {
        if list.is_empty() {
            "なし".to_string()
        } else {
            list.iter()
                .map(|p| format!("{{{p}}}"))
                .collect::<Vec<_>>()
                .join(" ")
        }
    };
    Err(format!(
        "プレースホルダーが原文と一致しません (原文: {} / 訳文: {})",
        show(&placeholders(sources[0])),
        show(&actual)
    ))
}

/// Reject markup breakage introduced by a translation. If the source string is
/// already unbalanced (some game strings are), only the source-equivalent
/// leniency applies and the translation is accepted.
fn validate_markup(source: &str, translation: &str) -> Result<(), String> {
    if braces_balanced(source) && !braces_balanced(translation) {
        return Err("SmartFormat の波括弧 { } の対応が取れていません".to_string());
    }
    if bbcode_balanced(source) && !bbcode_balanced(translation) {
        return Err("BBCode タグの対応が取れていません".to_string());
    }
    Ok(())
}

/// What [`import_from_po`] did with each entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    /// Dictionary entries that the PO does not translate; kept as they were.
    pub kept: usize,
    /// Entries marked `#, fuzzy`, which are not imported.
    pub fuzzy_skipped: usize,
}

fn is_fuzzy(entry: &po::PoEntry) -> bool {
    entry
        .flags
        .iter()
        .flat_map(|line| line.trim_start_matches("#,").split(','))
        .any(|flag| flag.trim() == "fuzzy")
}

/// Merge an edited `.po` file into the `ja_dict.json` at `out_json_path`,
/// creating it if it does not exist.
///
/// The header, empty translations and fuzzy entries are skipped, and entries
/// of the existing dictionary that the PO does not translate are kept. Hash
/// collisions (or duplicate keys with conflicting content) abort the import.
/// Markup balance and placeholders are checked before writing; the output JSON
/// contains no `msgid`.
pub fn import_from_po<P: AsRef<Path>, Q: AsRef<Path>>(
    po_path: P,
    out_json_path: Q,
) -> Result<(JaDict, ImportStats), String> {
    let po_path = po_path.as_ref();
    let out_json_path = out_json_path.as_ref();

    let text = fs::read_to_string(po_path)
        .map_err(|e| format!("PO を読み込めません ({}): {e}", po_path.display()))?;
    let entries = po::parse_po(&text)?;

    // A broken existing dictionary is an error: replacing it would lose data.
    let mut dict = if out_json_path.exists() {
        load_from_file(out_json_path)?
    } else {
        JaDict::empty()
    };
    let existing_count = dict.entries.len();
    let mut stats = ImportStats::default();
    // Local-only collision tracking; never serialized.
    let mut seen: HashMap<String, (Option<String>, String, String)> = HashMap::new();

    for entry in entries {
        if entry.msgctxt.is_none() && entry.msgid.is_empty() {
            continue;
        }
        let msgstr = if entry.msgid_plural.is_some() {
            entry
                .msgstr_plural
                .get(&0)
                .map(String::as_str)
                .unwrap_or_default()
        } else {
            entry.msgstr.as_str()
        };
        if msgstr.trim().is_empty() {
            continue;
        }
        if is_fuzzy(&entry) {
            stats.fuzzy_skipped += 1;
            continue;
        }
        let translation = po::strip_english_suffix(&entry.msgid, msgstr).to_string();

        let key = po::entry_hash(entry.msgctxt.as_deref(), &entry.msgid);
        validate_markup(&entry.msgid, &translation)
            .and_then(|()| validate_placeholders(&entry, &translation))
            .map_err(|e| format!("訳文の検証に失敗しました (key={key}): {e}"))?;

        if let Some((prev_ctx, prev_id, prev_tr)) = seen.get(&key) {
            if prev_ctx != &entry.msgctxt || prev_id != &entry.msgid || prev_tr != &translation {
                return Err(format!(
                    "ハッシュ衝突（または同一キーで異なる訳文）を検出しました: key={key}"
                ));
            }
            continue;
        }
        seen.insert(
            key.clone(),
            (entry.msgctxt, entry.msgid, translation.clone()),
        );
        match dict.entries.insert(key, translation.clone()) {
            None => stats.added += 1,
            Some(old) if old == translation => stats.unchanged += 1,
            Some(_) => stats.updated += 1,
        }
    }
    stats.kept = existing_count - stats.updated - stats.unchanged;

    let json = serde_json::to_string_pretty(&dict)
        .map_err(|e| format!("辞書の JSON 変換に失敗しました: {e}"))?;
    if let Some(parent) = out_json_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("出力先フォルダを作成できません ({}): {e}", parent.display())
            })?;
        }
    }
    let tmp = backup::temp_sibling(out_json_path, "dict");
    let write = || -> Result<(), String> {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("一時ファイルを作成できません ({}): {e}", tmp.display()))?;
        f.write_all(format!("{json}\n").as_bytes())
            .map_err(|e| format!("一時ファイルを書き込めません ({}): {e}", tmp.display()))?;
        f.flush()
            .map_err(|e| format!("一時ファイルをフラッシュできません: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("一時ファイルを同期できません: {e}"))?;
        Ok(())
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    backup::replace_file(&tmp, out_json_path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("辞書を書き込めません ({}): {e}", out_json_path.display())
    })?;

    Ok((dict, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "melvor2-ja-dict-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn embedded_dictionary_loads_and_matches_schema() {
        let dict = load_embedded().unwrap();
        assert_eq!(dict.format_version, 1);
        assert_eq!(dict.locale, "ja");
        assert_eq!(dict.plural_forms, "nplurals=1; plural=0;");
        assert!(!dict.source_game_version.is_empty());
        assert_eq!(
            dict.hash_algorithm,
            "sha256-hex-32(msgctxt + '\\0' + msgid)"
        );
        assert!(dict.entries.len() > 10_000);
        for (k, v) in &dict.entries {
            assert_eq!(k.len(), 32, "key length");
            assert!(k
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
            assert!(!v.is_empty(), "empty translation for {k}");
        }
        assert!(!dict.japanese_only.is_empty());
        for k in &dict.japanese_only {
            let name = dict.entries.get(k).expect("japanese_only key has a name");
            // Longer names push the buttons out of the food list.
            assert!(name.chars().count() <= 9, "food name too long: {name}");
        }
    }

    #[test]
    fn loads_from_file_roundtrip() {
        let dir = temp_dir("load");
        let path = dir.join("ja_dict.json");
        let mut dict = JaDict::empty_for_tests();
        dict.source_game_version = "9.9.9".to_string();
        dict.entries.insert(
            "0123456789abcdef0123456789abcdef".to_string(),
            "テスト".to_string(),
        );
        fs::write(&path, serde_json::to_string_pretty(&dict).unwrap()).unwrap();

        let loaded = load_from_file(&path).unwrap();
        assert_eq!(loaded, dict);
        assert_eq!(loaded.lookup(None, "anything"), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_from_po_writes_clean_sorted_dictionary() {
        let dir = temp_dir("import");
        let po_path = dir.join("sample.po");
        let out_path = dir.join("out.json");
        let po_text = concat!(
            "msgid \"\"\nmsgstr \"\"\n",
            "\"Language: ja\\n\"\n\n",
            "#: scenes/a.tscn\n",
            "msgid \"SYNTHETIC_ALPHA\"\nmsgstr \"アルファ\"\n\n",
            "#. note\n",
            "msgctxt \"ctx\"\nmsgid \"SYNTHETIC_BETA\"\nmsgstr \"ベータ\"\n\n",
            "msgid \"SYNTHETIC_PLURAL\"\nmsgid_plural \"SYNTHETIC_PLURALS\"\n",
            "msgstr[0] \"複数\"\nmsgstr[1] \"複数\"\n\n",
            "msgid \"SYNTHETIC_EMPTY\"\nmsgstr \"\"\n\n",
            "msgid \"SYNTHETIC_WHITESPACE\"\nmsgstr \"   \"\n",
        );
        fs::write(&po_path, po_text).unwrap();

        let (dict, stats) = import_from_po(&po_path, &out_path).unwrap();
        assert_eq!(dict.entries.len(), 3);
        assert_eq!(stats.added, 3);
        let keys: Vec<&String> = dict.entries.keys().collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);

        assert_eq!(
            dict.entries
                .get(&po::entry_hash(None, "SYNTHETIC_ALPHA"))
                .map(String::as_str),
            Some("アルファ")
        );
        assert_eq!(
            dict.entries
                .get(&po::entry_hash(Some("ctx"), "SYNTHETIC_BETA"))
                .map(String::as_str),
            Some("ベータ")
        );
        assert_eq!(
            dict.entries
                .get(&po::entry_hash(None, "SYNTHETIC_PLURAL"))
                .map(String::as_str),
            Some("複数")
        );
        assert!(!dict
            .entries
            .contains_key(&po::entry_hash(None, "SYNTHETIC_EMPTY")));
        assert!(!dict
            .entries
            .contains_key(&po::entry_hash(None, "SYNTHETIC_WHITESPACE")));

        let written = fs::read_to_string(&out_path).unwrap();
        // Zero msgid text and zero context text in the serialized dictionary.
        assert!(!written.contains("SYNTHETIC"));
        assert!(!written.contains("\"ctx\""));
        let reparsed: JaDict = serde_json::from_str(&written).unwrap();
        assert_eq!(reparsed, dict);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_from_po_rejects_unbalanced_markup() {
        let dir = temp_dir("markup");
        let po_path = dir.join("bad.po");
        let out_path = dir.join("out.json");

        fs::write(
            &po_path,
            "msgid \"Hello {name}\"\nmsgstr \"こんにちは {name\"\n",
        )
        .unwrap();
        assert!(import_from_po(&po_path, &out_path).is_err());

        fs::write(
            &po_path,
            "msgid \"Hello [b]world[/b]\"\nmsgstr \"こんにちは [b]世界\"\n",
        )
        .unwrap();
        assert!(import_from_po(&po_path, &out_path).is_err());

        // Balanced markup is accepted.
        fs::write(
            &po_path,
            "msgid \"Hello [b]{name}[/b] [color=#fff]x[/color]\"\nmsgstr \"やあ [b]{name}[/b] [color=#fff]x[/color]\"\n",
        )
        .unwrap();
        import_from_po(&po_path, &out_path).unwrap();

        // Source already unbalanced: translation mirroring it is accepted.
        fs::write(
            &po_path,
            "msgid \"[color=red]Hello\"\nmsgstr \"[color=red]こんにちは\"\n",
        )
        .unwrap();
        import_from_po(&po_path, &out_path).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_from_po_rejects_conflicting_duplicate_key() {
        let dir = temp_dir("collision");
        let po_path = dir.join("dup.po");
        let out_path = dir.join("out.json");
        fs::write(
            &po_path,
            concat!(
                "msgid \"SYNTHETIC_DUP\"\nmsgstr \"一つ目\"\n\n",
                "msgid \"SYNTHETIC_DUP\"\nmsgstr \"二つ目\"\n",
            ),
        )
        .unwrap();
        let err = import_from_po(&po_path, &out_path).unwrap_err();
        assert!(err.contains("ハッシュ衝突"));
        assert!(!err.contains("SYNTHETIC_DUP"));
        assert!(!out_path.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_merges_into_the_existing_dictionary() {
        let dir = temp_dir("merge");
        let po_path = dir.join("edit.po");
        let out_path = dir.join("ja_dict.json");
        let key = |msgid: &str| po::entry_hash(None, msgid);

        let mut existing = JaDict::empty_for_tests();
        existing.source_game_version = "1.2.3".to_string();
        existing.japanese_only.insert(key("SYNTHETIC_SAME"));
        for (msgid, ja) in [
            ("SYNTHETIC_SAME", "同じ"),
            ("SYNTHETIC_EDITED", "古い訳"),
            ("SYNTHETIC_CLEARED", "消された訳"),
            ("SYNTHETIC_FUZZY", "確認済みの訳"),
            ("SYNTHETIC_NOT_IN_PO", "POに無い訳"),
        ] {
            existing.entries.insert(key(msgid), ja.to_string());
        }
        fs::write(&out_path, serde_json::to_string_pretty(&existing).unwrap()).unwrap();
        fs::write(
            &po_path,
            concat!(
                "msgid \"SYNTHETIC_SAME\"\nmsgstr \"同じ\"\n\n",
                "msgid \"SYNTHETIC_EDITED\"\nmsgstr \"新しい訳\"\n\n",
                "msgid \"SYNTHETIC_CLEARED\"\nmsgstr \"\"\n\n",
                "#, csharp-format, fuzzy\n",
                "msgid \"SYNTHETIC_FUZZY\"\nmsgstr \"推測の訳\"\n\n",
                "msgid \"SYNTHETIC_NEW\"\nmsgstr \"追加(SYNTHETIC_NEW)\"\n",
            ),
        )
        .unwrap();

        let (dict, stats) = import_from_po(&po_path, &out_path).unwrap();
        assert_eq!(
            stats,
            ImportStats {
                added: 1,
                updated: 1,
                unchanged: 1,
                kept: 3,
                fuzzy_skipped: 1,
            }
        );
        let mut expected = existing.clone();
        expected
            .entries
            .insert(key("SYNTHETIC_EDITED"), "新しい訳".to_string());
        // The English item name of an installed ja.po never reaches the dictionary.
        expected
            .entries
            .insert(key("SYNTHETIC_NEW"), "追加".to_string());
        assert_eq!(dict, expected);
        assert_eq!(load_from_file(&out_path).unwrap(), expected);

        // A damaged dictionary is reported and left untouched.
        fs::write(&out_path, "{ broken").unwrap();
        assert!(import_from_po(&po_path, &out_path).is_err());
        assert_eq!(fs::read_to_string(&out_path).unwrap(), "{ broken");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn placeholder_check_compares_source_and_translation() {
        let check = |msgid: &str, plural: Option<&str>, ja: &str| {
            let entry = po::PoEntry {
                msgid: msgid.to_string(),
                msgid_plural: plural.map(str::to_string),
                ..Default::default()
            };
            validate_placeholders(&entry, ja).is_ok()
        };
        // Reordering is fine; renaming, dropping, adding or reformatting is not.
        assert!(check("{0} of {1:N0}", None, "{1:N0}中の{0}"));
        assert!(!check("Hello {0}", None, "こんにちは {1}"));
        assert!(!check("Hello {0}", None, "こんにちは"));
        assert!(!check("Hello", None, "こんにちは {0}"));
        assert!(!check("{0:N0}", None, "{0:N1}"));
        assert!(!check("{0} {0}", None, "{0}"));
        // Text inside conditional formatters is translatable.
        let cond = "{Value:cond:<0?Less {Name}|>=0?More}";
        assert!(check(cond, None, "{Value:cond:<0?{Name}が減少|>=0?増加}"));
        assert!(!check(cond, None, "{Value:cond:<0?減少|>=0?増加}"));
        assert!(!check(cond, None, "{Other:cond:<0?{Name}|>=0?増加}"));
        // Formats without display text must match exactly.
        assert!(!check("{0:time:d s auto}", None, "{0:time:日 秒 auto}"));
        // One Japanese form may follow the singular or the plural.
        assert!(check("One item", Some("{0} items"), "{0}個"));
        assert!(check("One item", Some("{0} items"), "1個"));
        assert!(!check("One item", Some("{0} items"), "{1}個"));
        // Escaped braces are literal text; a broken source cannot be compared.
        assert!(check("{{x}} {0}", None, "{0} {{ほげ}}"));
        assert!(check("Icon}[/img] {0}", None, "{Icon}[/img] {0}"));
    }

    #[test]
    fn markup_helpers_handle_escaped_braces_and_attributes() {
        assert!(braces_balanced("{{literal}} {0:N0}"));
        assert!(braces_balanced("{{{0}}}"));
        assert!(!braces_balanced("{unclosed"));
        assert!(!braces_balanced("extra}"));
        assert!(bbcode_balanced("[img height=1em]a[/img]"));
        assert!(bbcode_balanced("[color=#ff0000][b]x[/b][/color]"));
        assert!(!bbcode_balanced("[b]x[i]y[/b][/i]"));
        assert!(!bbcode_balanced("[ul][b]x[/ul]"));
        assert!(bbcode_balanced("[Player Name] [url=x]y[/url]"));
    }
}
