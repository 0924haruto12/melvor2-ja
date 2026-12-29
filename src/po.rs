//! GNU gettext `.po` parser/writer and hash-keyed Japanese PO builder.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::dict::JaDict;

/// A single PO entry. Comments keep their original `#` prefix.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoEntry {
    /// Translator comments (`# ...`).
    pub translator_comments: Vec<String>,
    /// Ordered `#:` (source references) and `#.` (extracted comments) lines.
    pub comments: Vec<String>,
    /// Flag comments (`#, ...`), e.g. `#, fuzzy`.
    pub flags: Vec<String>,
    pub msgctxt: Option<String>,
    pub msgid: String,
    pub msgid_plural: Option<String>,
    pub msgstr: String,
    pub msgstr_plural: BTreeMap<u32, String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildStats {
    pub total: usize,
    pub translated: usize,
    pub missing: usize,
}

impl BuildStats {
    pub fn coverage_pct(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            (self.translated as f64) * 100.0 / (self.total as f64)
        }
    }
}

/// Lowercase hex first 32 characters of `SHA-256(msgctxt + "\0" + msgid)`.
pub fn entry_hash(msgctxt: Option<&str>, msgid: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(msgctxt.unwrap_or("").as_bytes());
    hasher.update([0u8]);
    hasher.update(msgid.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex.truncate(32);
    hex
}

/// Single-pass unescape of PO string contents (`\n`, `\t`, `\r`, `\"`, `\\`).
pub fn unescape_po(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => return Err("PO: 文字列の末尾にバックスラッシュがあります".to_string()),
        }
    }
    Ok(out)
}

/// Escape a string for a PO quoted literal.
pub fn escape_po(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn parse_quoted(fragment: &str) -> Result<String, String> {
    let frag = fragment.trim();
    let mut chars = frag.chars();
    if chars.next() != Some('"') {
        return Err("PO: 文字列が引用符で始まっていません".to_string());
    }
    let mut raw = String::new();
    let mut escaped = false;
    let mut closed = false;
    for c in chars.by_ref() {
        if escaped {
            raw.push('\\');
            raw.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            closed = true;
            break;
        } else {
            raw.push(c);
        }
    }
    if !closed {
        return Err("PO: 文字列の引用符が閉じられていません".to_string());
    }
    if escaped {
        return Err("PO: 文字列の末尾にバックスラッシュがあります".to_string());
    }
    let rest: String = chars.collect();
    if !rest.trim().is_empty() {
        return Err("PO: 文字列の後に余分なデータがあります".to_string());
    }
    unescape_po(&raw)
}

fn starts_with_whitespace(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_whitespace())
}

fn strip_keyword<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(keyword)?;
    if rest.is_empty() {
        Some("")
    } else if starts_with_whitespace(rest) {
        Some(rest.trim_start())
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Msgctxt,
    Msgid,
    MsgidPlural,
    Msgstr,
    MsgstrPlural(u32),
}

fn flush_entry(cur: &mut PoEntry, has_msgid: &mut bool, entries: &mut Vec<PoEntry>) {
    if *has_msgid {
        entries.push(std::mem::take(cur));
        *has_msgid = false;
    }
}

/// Parse a GNU gettext `.po` document (strips optional leading UTF-8 BOM).
pub fn parse_po(text: &str) -> Result<Vec<PoEntry>, String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut entries = Vec::new();
    let mut cur = PoEntry::default();
    let mut has_msgid = false;
    let mut field: Option<Field> = None;

    for (line_idx, raw_line) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            flush_entry(&mut cur, &mut has_msgid, &mut entries);
            field = None;
            continue;
        }

        if line.starts_with('#') {
            flush_entry(&mut cur, &mut has_msgid, &mut entries);
            field = None;
            if line.starts_with("#:") || line.starts_with("#.") {
                cur.comments.push(line.to_string());
            } else if line.starts_with("#,") {
                cur.flags.push(line.to_string());
            } else if line.starts_with("#~") || line.starts_with("#|") {
                // Obsolete entries and previous-msgid hints are ignored.
            } else {
                cur.translator_comments.push(line.to_string());
            }
            continue;
        }

        if line.starts_with('"') {
            let value = parse_quoted(line).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            match field {
                Some(Field::Msgctxt) => match cur.msgctxt.as_mut() {
                    Some(ctx) => ctx.push_str(&value),
                    None => return Err(format!("PO {line_no} 行目: msgctxt がありません")),
                },
                Some(Field::Msgid) => cur.msgid.push_str(&value),
                Some(Field::MsgidPlural) => cur
                    .msgid_plural
                    .get_or_insert_with(String::new)
                    .push_str(&value),
                Some(Field::Msgstr) => cur.msgstr.push_str(&value),
                Some(Field::MsgstrPlural(idx)) => {
                    cur.msgstr_plural.entry(idx).or_default().push_str(&value);
                }
                None => return Err(format!("PO {line_no} 行目: 孤立した文字列行です")),
            }
            continue;
        }

        // A new header keyword ends any preceding entry that lacked a blank separator.
        if has_msgid
            && (strip_keyword(line, "msgctxt").is_some() || strip_keyword(line, "msgid").is_some())
        {
            flush_entry(&mut cur, &mut has_msgid, &mut entries);
        }

        if let Some(rest) = strip_keyword(line, "msgctxt") {
            let value = parse_quoted(rest).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            cur.msgctxt = Some(value);
            field = Some(Field::Msgctxt);
        } else if let Some(rest) = strip_keyword(line, "msgid_plural") {
            let value = parse_quoted(rest).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            cur.msgid_plural = Some(value);
            field = Some(Field::MsgidPlural);
        } else if let Some(rest) = strip_keyword(line, "msgid") {
            let value = parse_quoted(rest).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            cur.msgid = value;
            has_msgid = true;
            field = Some(Field::Msgid);
        } else if let Some(after_bracket) = line.strip_prefix("msgstr[") {
            let close = after_bracket
                .find(']')
                .ok_or_else(|| format!("PO {line_no} 行目: msgstr[ の ] がありません"))?;
            let idx_str = &after_bracket[..close];
            let idx: u32 = idx_str
                .parse()
                .map_err(|_| format!("PO {line_no} 行目: msgstr の添字が不正です"))?;
            let after = &after_bracket[close + 1..];
            if !after.is_empty() && !starts_with_whitespace(after) {
                return Err(format!("PO {line_no} 行目: msgstr[{idx}] の書式が不正です"));
            }
            let rest = after.trim_start();
            let value = parse_quoted(rest).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            cur.msgstr_plural.insert(idx, value);
            field = Some(Field::MsgstrPlural(idx));
        } else if let Some(rest) = strip_keyword(line, "msgstr") {
            let value = parse_quoted(rest).map_err(|e| format!("PO {line_no} 行目: {e}"))?;
            cur.msgstr = value;
            field = Some(Field::Msgstr);
        } else {
            return Err(format!("PO {line_no} 行目: 解釈できない行です"));
        }
    }
    flush_entry(&mut cur, &mut has_msgid, &mut entries);
    Ok(entries)
}

fn format_po_field(keyword: &str, value: &str) -> String {
    if !value.contains('\n') {
        return format!("{keyword} \"{}\"", escape_po(value));
    }
    let parts: Vec<&str> = value.split('\n').collect();
    let mut lines = vec![format!("{keyword} \"\"")];
    for (i, part) in parts.iter().enumerate() {
        let suffix = if i + 1 < parts.len() { "\\n" } else { "" };
        if !part.is_empty() || !suffix.is_empty() {
            lines.push(format!("\"{}{}\"", escape_po(part), suffix));
        }
    }
    lines.join("\n")
}

/// Format one PO entry (comments, keywords, translations).
pub fn format_entry(entry: &PoEntry) -> String {
    let mut lines = Vec::new();
    lines.extend(entry.translator_comments.iter().cloned());
    lines.extend(entry.comments.iter().cloned());
    lines.extend(entry.flags.iter().cloned());
    if let Some(ctx) = &entry.msgctxt {
        lines.push(format_po_field("msgctxt", ctx));
    }
    lines.push(format_po_field("msgid", &entry.msgid));
    if let Some(plural) = &entry.msgid_plural {
        lines.push(format_po_field("msgid_plural", plural));
    }
    if entry.msgid_plural.is_some() || !entry.msgstr_plural.is_empty() {
        for (idx, value) in &entry.msgstr_plural {
            lines.push(format_po_field(&format!("msgstr[{idx}]"), value));
        }
    } else {
        lines.push(format_po_field("msgstr", &entry.msgstr));
    }
    lines.join("\n")
}

/// Format a full PO document.
pub fn format_po(entries: &[PoEntry]) -> String {
    let blocks: Vec<String> = entries.iter().map(format_entry).collect();
    if blocks.is_empty() {
        String::new()
    } else {
        format!("{}\n", blocks.join("\n\n"))
    }
}

/// First line of every `ja.po` this tool has ever generated.
const JA_TITLE_COMMENT: &str = "# Japanese translation for Melvor Idle 2";
/// `X-Generator` value prefix that identifies a `ja.po` generated by this tool.
const JA_GENERATOR: &str = "X-Generator: melvor2-ja";
const JA_HEADER_MSGSTR: &str = "Project-Id-Version: Melvor2\nLanguage: ja\nMIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: 8bit\nPlural-Forms: nplurals=1; plural=0;\n";

/// Whether `bytes` is a `ja.po` generated by this tool, as opposed to one
/// shipped with the game. v1.0.0 wrote only the title comment.
pub fn is_generated_ja_po(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
    let head = head.strip_prefix('\u{FEFF}').unwrap_or(&head);
    head.lines().next().map(str::trim_end) == Some(JA_TITLE_COMMENT) || head.contains(JA_GENERATOR)
}

/// How item names are written into the generated `ja.po`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemNames {
    /// Japanese only. Used for translators' `export-po`.
    Japanese,
    /// `鉄のブーツ(Iron Boots)`, except for [`JaDict::japanese_only`] names.
    /// Used for the installed `ja.po`.
    JapaneseWithEnglish,
}

/// Shop tools that the game does not register as items.
const TOOL_SUFFIXES: &[&str] = &[
    "Axe",
    "Pickaxe",
    "Anvil",
    "Cookstation",
    "Fire Pit",
    "Fishing Rod",
    "Tracking Stick",
    "Binoculars",
    "Animal Whistle",
    "Spirit Lantern",
    "Telescope",
    "Slayer Permit",
    "Axe Head",
    "Axe Handle",
    "Axe Binding",
    "Pickaxe Head",
    "Pickaxe Handle",
    "Pickaxe Binding",
    "Reel",
    "Fishing Pole",
    "Fishing Line",
    "Coating",
];

fn has_word_suffix(name: &str, suffix: &str) -> bool {
    name.strip_suffix(suffix)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with(' '))
}

/// Names of the game data fields an entry is used for, taken from extracted
/// comments such as `#. TRANSLATORS: Item.DisplayName`.
fn source_fields(entry: &PoEntry) -> impl Iterator<Item = &str> {
    entry.comments.iter().filter_map(|c| {
        let note = c.strip_prefix("#.")?.trim();
        Some(note.strip_prefix("TRANSLATORS:").unwrap_or(note).trim())
    })
}

/// Decides which PO entries are item names.
struct ItemNameMatcher {
    item_names: HashSet<String>,
}

impl ItemNameMatcher {
    fn new(entries: &[PoEntry]) -> Self {
        let item_names = entries
            .iter()
            .filter(|e| source_fields(e).any(|f| f == "Item.DisplayName"))
            .map(|e| e.msgid.clone())
            .collect();
        Self { item_names }
    }

    fn is_item_name(&self, entry: &PoEntry) -> bool {
        source_fields(entry).any(|field| match field {
            "Item.DisplayName" | "ArtisanRecipe.DisplayName" => true,
            "ShopPurchase.DisplayName" => {
                self.item_names.contains(&entry.msgid)
                    || TOOL_SUFFIXES
                        .iter()
                        .any(|suffix| has_word_suffix(&entry.msgid, suffix))
            }
            // Recipes are usually named after the item they produce.
            _ => field.ends_with("Recipe.DisplayName") && self.item_names.contains(&entry.msgid),
        })
    }
}

fn english_suffix(msgid: &str) -> String {
    format!("({msgid})")
}

/// Remove an English item name added by [`ItemNames::JapaneseWithEnglish`].
pub fn strip_english_suffix<'a>(msgid: &str, translation: &'a str) -> &'a str {
    match translation.strip_suffix(&english_suffix(msgid)) {
        Some(ja) if !ja.trim().is_empty() => ja,
        _ => translation,
    }
}

/// Build a Japanese `ja.po` from an `en_GB.po` source and a hash-keyed dictionary.
///
/// All `#,` flag comments (including `#, fuzzy`) are dropped. `#:`/`#.`
/// comments, `msgctxt`, `msgid` and `msgid_plural` are preserved. Unknown or
/// newly added strings get an empty `msgstr`/`msgstr[0]`.
///
/// English item names come from the user's own `en_GB.po`, never from `dict`.
pub fn build_ja_po(
    en_po_text: &str,
    dict: &JaDict,
    item_names: ItemNames,
) -> Result<(String, BuildStats), String> {
    let entries = parse_po(en_po_text)?;
    let matcher = ItemNameMatcher::new(&entries);
    let mut blocks: Vec<String> = Vec::new();

    let header_msgstr = format!(
        "{JA_HEADER_MSGSTR}{JA_GENERATOR} {}\n",
        env!("CARGO_PKG_VERSION")
    );
    let header_block = format!(
        "{JA_TITLE_COMMENT}\n{}\n{}",
        format_po_field("msgid", ""),
        format_po_field("msgstr", &header_msgstr)
    );
    blocks.push(header_block);

    let mut stats = BuildStats::default();
    for entry in entries {
        if entry.msgctxt.is_none() && entry.msgid.is_empty() {
            // PO header entry: replaced with the Japanese header above.
            continue;
        }
        stats.total += 1;
        let key = entry_hash(entry.msgctxt.as_deref(), &entry.msgid);
        let translation = dict
            .entries
            .get(&key)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let msgstr = match translation {
            Some(text) => {
                stats.translated += 1;
                if item_names == ItemNames::JapaneseWithEnglish
                    && !dict.japanese_only.contains(&key)
                    && !text.contains(&entry.msgid)
                    && matcher.is_item_name(&entry)
                {
                    format!("{text}{}", english_suffix(&entry.msgid))
                } else {
                    text.to_string()
                }
            }
            None => {
                stats.missing += 1;
                String::new()
            }
        };

        let mut lines: Vec<String> = entry.comments.clone();
        if let Some(ctx) = &entry.msgctxt {
            lines.push(format_po_field("msgctxt", ctx));
        }
        lines.push(format_po_field("msgid", &entry.msgid));
        if let Some(plural) = &entry.msgid_plural {
            lines.push(format_po_field("msgid_plural", plural));
            lines.push(format_po_field("msgstr[0]", &msgstr));
        } else {
            lines.push(format_po_field("msgstr", &msgstr));
        }
        blocks.push(lines.join("\n"));
    }

    Ok((format!("{}\n", blocks.join("\n\n")), stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC_PO: &str = r#"# Translator header comment
msgid ""
msgstr ""
"Project-Id-Version: Synthetic\n"
"Language: en_GB\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

#. extracted note
#: scenes/a.tscn
#, fuzzy
msgctxt "menu"
msgid "Start"
msgstr "Begin"

#: scenes/b.tscn
msgid ""
"Line one\n"
"Line "
"continued \"quoted\" \\ slash\ttab"
msgstr "L1\nL2"

#: scenes/c.tscn
msgid "One item"
msgid_plural "{count} items"
msgstr[0] "One item"
msgstr[1] "{count} items"
"#;

    #[test]
    fn entry_hash_uses_msgctxt_nul_msgid_and_truncates_32_hex() {
        // SHA-256("\0Hello") truncated to 32 lowercase hex chars.
        let h = entry_hash(Some("menu"), "Start");
        assert_eq!(h.len(), 32);
        assert!(h
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_eq!(h, "e928c898551000d1e68c7a4f9e4d0aaa");
        assert_eq!(entry_hash(None, "Start"), entry_hash(Some(""), "Start"));
        assert_ne!(entry_hash(Some("menu"), "Start"), entry_hash(None, "Start"));
        assert_eq!(
            entry_hash(None, "Hello"),
            "90b626dbb1e994c962942db2b3b16d97"
        );
    }

    #[test]
    fn parses_multiline_comments_context_and_plurals() {
        let entries = parse_po(SYNTHETIC_PO).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].msgid, "");
        assert!(entries[0].msgstr.contains("Language: en_GB"));

        let start = &entries[1];
        assert_eq!(
            start.comments,
            vec!["#. extracted note", "#: scenes/a.tscn"]
        );
        assert_eq!(start.flags, vec!["#, fuzzy"]);
        assert_eq!(start.msgctxt.as_deref(), Some("menu"));
        assert_eq!(start.msgid, "Start");
        assert_eq!(start.msgstr, "Begin");

        let multi = &entries[2];
        assert_eq!(
            multi.msgid,
            "Line one\nLine continued \"quoted\" \\ slash\ttab"
        );
        assert_eq!(multi.msgstr, "L1\nL2");

        let plural = &entries[3];
        assert_eq!(plural.msgid_plural.as_deref(), Some("{count} items"));
        assert_eq!(
            plural.msgstr_plural.get(&0).map(String::as_str),
            Some("One item")
        );
        assert_eq!(
            plural.msgstr_plural.get(&1).map(String::as_str),
            Some("{count} items")
        );
    }

    #[test]
    fn unescape_is_single_pass() {
        assert_eq!(unescape_po(r"\\n").unwrap(), "\\n");
        assert_eq!(unescape_po(r#"\n\t\r\"\\"#).unwrap(), "\n\t\r\"\\");
        assert_eq!(escape_po("\n\t\r\"\\"), r#"\n\t\r\"\\"#);
    }

    #[test]
    fn format_po_roundtrips() {
        let entries = parse_po(SYNTHETIC_PO).unwrap();
        let formatted = format_po(&entries);
        let reparsed = parse_po(&formatted).unwrap();
        assert_eq!(entries, reparsed);
    }

    #[test]
    fn rejects_malformed_po() {
        assert!(parse_po("msgid \"unterminated\nmsgstr \"\"\n").is_err());
        assert!(parse_po("\"orphan\"\n").is_err());
        assert!(parse_po("bogus \"x\"\n").is_err());
        assert!(parse_po("msgstr[x] \"a\"\n").is_err());
    }

    #[test]
    fn build_ja_po_strips_flags_preserves_comments_and_fills_translations() {
        let mut dict = JaDict::empty_for_tests();
        dict.entries
            .insert(entry_hash(Some("menu"), "Start"), "開始".to_string());
        dict.entries
            .insert(entry_hash(None, "One item"), "1個".to_string());

        let (ja_po, stats) = build_ja_po(SYNTHETIC_PO, &dict, ItemNames::Japanese).unwrap();
        assert_eq!(
            stats,
            BuildStats {
                total: 3,
                translated: 2,
                missing: 1
            }
        );
        assert!((stats.coverage_pct() - 66.666_666).abs() < 0.01);
        assert!(!ja_po.contains("#,"));
        assert!(!ja_po.contains("fuzzy"));

        let entries = parse_po(&ja_po).unwrap();
        let header = &entries[0];
        assert_eq!(header.msgid, "");
        assert!(header.msgstr.contains("Language: ja\n"));
        assert!(header
            .msgstr
            .contains("Plural-Forms: nplurals=1; plural=0;\n"));

        let start = &entries[1];
        assert_eq!(
            start.comments,
            vec!["#. extracted note", "#: scenes/a.tscn"]
        );
        assert!(start.flags.is_empty());
        assert_eq!(start.msgctxt.as_deref(), Some("menu"));
        assert_eq!(start.msgstr, "開始");

        // Multiline msgid preserved; unknown translation is empty.
        let multi = &entries[2];
        assert_eq!(
            multi.msgid,
            "Line one\nLine continued \"quoted\" \\ slash\ttab"
        );
        assert_eq!(multi.msgstr, "");

        // Plural entry only carries msgstr[0] (Japanese nplurals=1).
        let plural = &entries[3];
        assert_eq!(plural.msgid_plural.as_deref(), Some("{count} items"));
        assert_eq!(
            plural.msgstr_plural.get(&0).map(String::as_str),
            Some("1個")
        );
        assert!(!plural.msgstr_plural.contains_key(&1));
    }

    #[test]
    fn build_ja_po_handles_new_unknown_strings_with_empty_msgstr() {
        let dict = JaDict::empty_for_tests();
        let src = "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Brand new string\"\nmsgstr \"\"\n";
        let (ja_po, stats) = build_ja_po(src, &dict, ItemNames::Japanese).unwrap();
        assert_eq!(
            stats,
            BuildStats {
                total: 1,
                translated: 0,
                missing: 1
            }
        );
        assert!(ja_po.contains("msgid \"Brand new string\"\nmsgstr \"\""));
    }

    fn named(comment: &str, msgid: &str, plural: bool) -> String {
        let mut block = format!("#. TRANSLATORS: {comment}\n");
        if plural {
            block.push_str(&format!(
                "msgctxt \"PluralName\"\nmsgid \"{msgid}\"\nmsgid_plural \"{msgid}s\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n\n"
            ));
        } else {
            block.push_str(&format!("msgid \"{msgid}\"\nmsgstr \"\"\n\n"));
        }
        block
    }

    #[test]
    fn item_names_get_their_english_name_only_when_requested() {
        let cases = [
            // (comment, plural entry, msgid, dictionary text, installed text)
            (
                "Item.DisplayName",
                true,
                "Foo Boots",
                "フーのブーツ",
                "フーのブーツ(Foo Boots)",
            ),
            (
                "CookingRecipe.DisplayName",
                false,
                "Foo Boots",
                "フーのブーツ",
                "フーのブーツ(Foo Boots)",
            ),
            (
                "ArtisanRecipe.DisplayName",
                false,
                "Foo Set",
                "フー一式",
                "フー一式(Foo Set)",
            ),
            (
                "ShopPurchase.DisplayName",
                false,
                "Foo Pickaxe",
                "フーのつるはし",
                "フーのつるはし(Foo Pickaxe)",
            ),
            // Not items: shop upgrades, unrelated recipes, enemies, look-alike suffixes.
            (
                "ShopPurchase.DisplayName",
                false,
                "Foo Slots",
                "フー枠",
                "フー枠",
            ),
            (
                "ShopPurchase.DisplayName",
                false,
                "FooReel",
                "フーリール",
                "フーリール",
            ),
            (
                "ThievingRecipe.DisplayName",
                false,
                "Foo Merchant",
                "フー商人",
                "フー商人",
            ),
            ("Enemy.DisplayName", false, "Foo Wolf", "フー狼", "フー狼"),
            // Marked as Japanese-only (food), both as an item and as its recipe.
            (
                "Item.DisplayName",
                true,
                "Foo Stew",
                "フーのシチュー",
                "フーのシチュー",
            ),
            (
                "CookingRecipe.DisplayName",
                false,
                "Foo Stew",
                "フーのシチュー",
                "フーのシチュー",
            ),
            // Already contains the English name.
            ("Item.DisplayName", true, "XP", "XP", "XP"),
        ];
        let mut dict = JaDict::empty_for_tests();
        let mut src = String::from("msgid \"\"\nmsgstr \"\"\n\n");
        for (comment, plural, msgid, ja, _) in cases {
            src.push_str(&named(comment, msgid, plural));
            let ctx = plural.then_some("PluralName");
            dict.entries.insert(entry_hash(ctx, msgid), ja.to_string());
        }
        for ctx in [None, Some("PluralName")] {
            dict.japanese_only.insert(entry_hash(ctx, "Foo Stew"));
        }
        // An untranslated item stays empty instead of becoming "(English)".
        src.push_str(&named("Item.DisplayName", "Foo Unknown", true));

        let text_of = |po: &str| -> Vec<String> {
            parse_po(po).unwrap()[1..]
                .iter()
                .map(|e| match e.msgid_plural {
                    Some(_) => e.msgstr_plural[&0].clone(),
                    None => e.msgstr.clone(),
                })
                .collect()
        };
        let (installed, _) = build_ja_po(&src, &dict, ItemNames::JapaneseWithEnglish).unwrap();
        let (exported, _) = build_ja_po(&src, &dict, ItemNames::Japanese).unwrap();
        let mut want_installed: Vec<&str> = cases.iter().map(|c| c.4).collect();
        let mut want_exported: Vec<&str> = cases.iter().map(|c| c.3).collect();
        want_installed.push("");
        want_exported.push("");
        assert_eq!(text_of(&installed), want_installed);
        assert_eq!(text_of(&exported), want_exported);
    }

    #[test]
    fn strip_english_suffix_undoes_the_installed_form() {
        assert_eq!(
            strip_english_suffix("Foo Boots", "フーのブーツ(Foo Boots)"),
            "フーのブーツ"
        );
        assert_eq!(
            strip_english_suffix("Foo Boots", "フーのブーツ"),
            "フーのブーツ"
        );
        assert_eq!(
            strip_english_suffix("Foo Boots", "(Foo Boots)"),
            "(Foo Boots)"
        );
    }

    #[test]
    fn recognises_only_its_own_ja_po() {
        let dict = JaDict::empty_for_tests();
        let (ours, _) = build_ja_po("", &dict, ItemNames::JapaneseWithEnglish).unwrap();
        assert!(is_generated_ja_po(ours.as_bytes()));
        // v1.0.0 output had no X-Generator header.
        assert!(is_generated_ja_po(
            b"# Japanese translation for Melvor Idle 2\nmsgid \"\"\nmsgstr \"\"\n"
        ));
        // Still recognised after a PO editor rewrote the comments.
        assert!(is_generated_ja_po(
            b"msgid \"\"\nmsgstr \"\"\n\"X-Generator: melvor2-ja 1.1.0\\n\"\n"
        ));
        for official in [
            "#\nmsgid \"\"\nmsgstr \"\"\n\"Language: ja\\n\"\n\"X-Generator: Poedit 3.10\\n\"\n",
            "# LANGUAGE translation for Melvor2 for the following files:\nmsgid \"\"\nmsgstr \"\"\n",
            "",
        ] {
            assert!(!is_generated_ja_po(official.as_bytes()), "{official}");
        }
    }
}
