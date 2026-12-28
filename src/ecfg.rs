//! Reader/writer for Godot's binary `project.binary` (`ECFG`) container.

pub const TRANSLATIONS_KEY: &str = "internationalization/locale/translations";
pub const VERSION_KEY: &str = "application/config/version";
pub const SUBVERSION_KEY: &str = "application/config/subversion";
pub const JA_RES_PATH: &str = "res://Locale/ja.po";

/// Godot Variant type for `String`.
pub const VARIANT_STRING: u32 = 4;
/// Godot Variant type for `PackedStringArray`.
pub const VARIANT_PACKED_STRING_ARRAY: u32 = 34;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcfgEntry {
    pub key: String,
    pub value: Vec<u8>,
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    let end = pos
        .checked_add(4)
        .ok_or_else(|| "ECFG: オフセットがオーバーフローしました".to_string())?;
    if end > data.len() {
        return Err(format!("ECFG: {} バイト目で u32 を読み取れません", *pos));
    }
    let value = u32::from_le_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
    *pos = end;
    Ok(value)
}

/// Parse an `ECFG` blob into its ordered key/value entries.
///
/// Layout: `b"ECFG"`, `<u32 count>`, then per entry
/// `<u32 klen><key utf8><u32 vlen><value bytes>`.
pub fn parse(pb: &[u8]) -> Result<Vec<EcfgEntry>, String> {
    if pb.len() < 8 || &pb[..4] != b"ECFG" {
        return Err("ECFG: マジックが ECFG ではありません".to_string());
    }
    let mut pos = 4usize;
    let count = read_u32(pb, &mut pos)? as usize;
    let mut entries = Vec::new();
    for i in 0..count {
        let klen = read_u32(pb, &mut pos)? as usize;
        let kend = pos
            .checked_add(klen)
            .ok_or_else(|| "ECFG: キー長がオーバーフローしました".to_string())?;
        if kend > pb.len() {
            return Err(format!("ECFG: エントリ {i} のキーが範囲外です"));
        }
        let key = std::str::from_utf8(&pb[pos..kend])
            .map_err(|e| format!("ECFG: エントリ {i} のキーが UTF-8 ではありません: {e}"))?
            .to_string();
        pos = kend;

        let vlen = read_u32(pb, &mut pos)? as usize;
        let vend = pos
            .checked_add(vlen)
            .ok_or_else(|| "ECFG: 値長がオーバーフローしました".to_string())?;
        if vend > pb.len() {
            return Err(format!("ECFG: エントリ {i} の値が範囲外です"));
        }
        let value = pb[pos..vend].to_vec();
        pos = vend;
        entries.push(EcfgEntry { key, value });
    }
    if pos != pb.len() {
        return Err(format!(
            "ECFG: 末尾に {} バイトの余剰データがあります",
            pb.len() - pos
        ));
    }
    Ok(entries)
}

/// Encode ordered entries back into an `ECFG` blob.
pub fn encode(entries: &[EcfgEntry]) -> Result<Vec<u8>, String> {
    let count =
        u32::try_from(entries.len()).map_err(|_| "ECFG: エントリ数が多すぎます".to_string())?;
    let mut out = Vec::new();
    out.extend_from_slice(b"ECFG");
    out.extend_from_slice(&count.to_le_bytes());
    for entry in entries {
        let key_bytes = entry.key.as_bytes();
        let klen =
            u32::try_from(key_bytes.len()).map_err(|_| "ECFG: キーが長すぎます".to_string())?;
        let vlen =
            u32::try_from(entry.value.len()).map_err(|_| "ECFG: 値が長すぎます".to_string())?;
        out.extend_from_slice(&klen.to_le_bytes());
        out.extend_from_slice(key_bytes);
        out.extend_from_slice(&vlen.to_le_bytes());
        out.extend_from_slice(&entry.value);
    }
    Ok(out)
}

/// Decode a Godot `PackedStringArray` variant payload.
///
/// Layout: `<u32 34><u32 count>`, then each string as
/// `<u32 slen incl. NUL><utf8 bytes + NUL><padding to 4 bytes>`.
pub fn decode_packed_string_array(val: &[u8]) -> Result<Vec<String>, String> {
    let mut pos = 0usize;
    let vtype = read_u32(val, &mut pos)?;
    if vtype != VARIANT_PACKED_STRING_ARRAY {
        return Err(format!(
            "PackedStringArray を期待しましたが variant type {vtype} でした"
        ));
    }
    let count = read_u32(val, &mut pos)? as usize;
    let mut out = Vec::new();
    for i in 0..count {
        let slen = read_u32(val, &mut pos)? as usize;
        let end = pos
            .checked_add(slen)
            .ok_or_else(|| "PackedStringArray: 文字列長がオーバーフローしました".to_string())?;
        if end > val.len() {
            return Err(format!("PackedStringArray: 文字列 {i} が範囲外です"));
        }
        let raw = &val[pos..end];
        let mut trim_end = raw.len();
        while trim_end > 0 && raw[trim_end - 1] == 0 {
            trim_end -= 1;
        }
        let text = std::str::from_utf8(&raw[..trim_end])
            .map_err(|e| format!("PackedStringArray: 文字列 {i} が UTF-8 ではありません: {e}"))?
            .to_string();
        let pad = (4 - (slen % 4)) % 4;
        let next = end
            .checked_add(pad)
            .ok_or_else(|| "PackedStringArray: パディングがオーバーフローしました".to_string())?;
        if next > val.len() {
            return Err(format!(
                "PackedStringArray: 文字列 {i} のパディングが範囲外です"
            ));
        }
        if val[end..next].iter().any(|&b| b != 0) {
            return Err(format!(
                "PackedStringArray: 文字列 {i} のパディングが 0 ではありません"
            ));
        }
        pos = next;
        out.push(text);
    }
    if pos != val.len() {
        return Err(format!(
            "PackedStringArray: 末尾に {} バイトの余剰データがあります",
            val.len() - pos
        ));
    }
    Ok(out)
}

/// Encode strings as a Godot `PackedStringArray` variant payload.
pub fn encode_packed_string_array(strings: &[String]) -> Result<Vec<u8>, String> {
    let count = u32::try_from(strings.len())
        .map_err(|_| "PackedStringArray: 文字列が多すぎます".to_string())?;
    let mut out = Vec::new();
    out.extend_from_slice(&VARIANT_PACKED_STRING_ARRAY.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    for s in strings {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        let slen = u32::try_from(bytes.len())
            .map_err(|_| "PackedStringArray: 文字列が長すぎます".to_string())?;
        out.extend_from_slice(&slen.to_le_bytes());
        out.extend_from_slice(&bytes);
        let pad = (4 - (bytes.len() % 4)) % 4;
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    Ok(out)
}

/// Read `internationalization/locale/translations` from `project.binary`.
pub fn read_translations(pb: &[u8]) -> Result<Vec<String>, String> {
    let entries = parse(pb)?;
    let entry = entries
        .iter()
        .find(|e| e.key == TRANSLATIONS_KEY)
        .ok_or_else(|| format!("ECFG: {TRANSLATIONS_KEY} が見つかりません"))?;
    decode_packed_string_array(&entry.value)
}

/// Add `res_path` to `internationalization/locale/translations`.
///
/// Idempotent: if `res_path` is already registered, the entry is left intact.
/// The patched blob is parsed again to verify the round-trip.
pub fn add_translation(pb: &[u8], res_path: &str) -> Result<Vec<u8>, String> {
    let mut entries = parse(pb)?;
    let original_count = entries.len();

    let entry = entries
        .iter_mut()
        .find(|e| e.key == TRANSLATIONS_KEY)
        .ok_or_else(|| format!("ECFG: {TRANSLATIONS_KEY} が見つかりません"))?;
    let mut locales = decode_packed_string_array(&entry.value)?;
    if !locales.iter().any(|l| l == res_path) {
        locales.push(res_path.to_string());
    }
    entry.value = encode_packed_string_array(&locales)?;

    let patched = encode(&entries)?;

    // Round-trip verification.
    let round_trip = parse(&patched)?;
    if round_trip.len() != original_count {
        return Err("ECFG: パッチ後のエントリ数が一致しません".to_string());
    }
    if round_trip != entries {
        return Err("ECFG: パッチ後の往復検証に失敗しました".to_string());
    }
    let verified = read_translations(&patched)?;
    if !verified.iter().any(|l| l == res_path) {
        return Err(format!("ECFG: パッチ後に {res_path} が登録されていません"));
    }
    Ok(patched)
}

fn decode_string_variant(val: &[u8]) -> Result<String, String> {
    let mut pos = 0usize;
    let vtype = read_u32(val, &mut pos)?;
    if vtype != VARIANT_STRING {
        return Err(format!(
            "String を期待しましたが variant type {vtype} でした"
        ));
    }
    let slen = read_u32(val, &mut pos)? as usize;
    let end = pos
        .checked_add(slen)
        .ok_or_else(|| "ECFG: 文字列長がオーバーフローしました".to_string())?;
    if end > val.len() {
        return Err("ECFG: 文字列が範囲外です".to_string());
    }
    let mut raw = &val[pos..end];
    while raw.last() == Some(&0) {
        raw = &raw[..raw.len() - 1];
    }
    let text = std::str::from_utf8(raw)
        .map_err(|e| format!("ECFG: 文字列が UTF-8 ではありません: {e}"))?;
    Ok(text.to_string())
}

/// Read the game version from `application/config/version` and the optional
/// `application/config/subversion`, e.g. `"0.11.9-alpha.7"`.
pub fn read_game_version(pb: &[u8]) -> Option<String> {
    let entries = parse(pb).ok()?;
    let version = entries
        .iter()
        .find(|e| e.key == VERSION_KEY)
        .and_then(|e| decode_string_variant(&e.value).ok())?;
    let subversion = entries
        .iter()
        .find(|e| e.key == SUBVERSION_KEY)
        .and_then(|e| decode_string_variant(&e.value).ok())
        .unwrap_or_default();
    if subversion.is_empty() {
        if version.is_empty() {
            None
        } else {
            Some(version)
        }
    } else if version.is_empty() {
        Some(subversion)
    } else {
        Some(format!("{version}-{subversion}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string_variant(s: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&VARIANT_STRING.to_le_bytes());
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
        let pad = (4 - ((8 + s.len()) % 4)) % 4;
        out.extend(std::iter::repeat_n(0u8, pad));
        out
    }

    fn sample_project_binary() -> Vec<u8> {
        let entries = vec![
            EcfgEntry {
                key: "application/config/name".to_string(),
                value: string_variant("Synthetic Game"),
            },
            EcfgEntry {
                key: VERSION_KEY.to_string(),
                value: string_variant("0.11.9"),
            },
            EcfgEntry {
                key: SUBVERSION_KEY.to_string(),
                value: string_variant("alpha.7"),
            },
            EcfgEntry {
                key: TRANSLATIONS_KEY.to_string(),
                value: encode_packed_string_array(&[
                    "res://Locale/en_GB.po".to_string(),
                    "res://Locale/fr.po".to_string(),
                    "res://Locale/zh_TW.po".to_string(),
                ])
                .unwrap(),
            },
        ];
        encode(&entries).unwrap()
    }

    #[test]
    fn parses_and_encodes_ecfg_roundtrip() {
        let pb = sample_project_binary();
        let entries = parse(&pb).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].key, "application/config/name");
        assert_eq!(encode(&entries).unwrap(), pb);
    }

    #[test]
    fn rejects_bad_magic_and_trailing_bytes() {
        let pb = sample_project_binary();
        let mut bad = pb.clone();
        bad[0] = b'X';
        assert!(parse(&bad).is_err());

        let mut extra = pb.clone();
        extra.extend_from_slice(&[0, 0, 0, 0]);
        let err = parse(&extra).unwrap_err();
        assert!(err.contains("余剰"));
    }

    #[test]
    fn rejects_truncated_values() {
        let pb = sample_project_binary();
        assert!(parse(&pb[..pb.len() - 1]).is_err());
        assert!(parse(b"ECFG\x01\x00").is_err());
    }

    #[test]
    fn packed_string_array_roundtrip_and_padding() {
        // Lengths 4, 5, 8 exercise "no extra 4 zero bytes when len % 4 == 0".
        for strings in [
            vec!["abc".to_string(), "abcd".to_string(), "abcdefg".to_string()],
            vec![
                "a".to_string(),
                "ab".to_string(),
                "abc".to_string(),
                "abcd".to_string(),
            ],
            vec![],
        ] {
            let encoded = encode_packed_string_array(&strings).unwrap();
            assert_eq!(decode_packed_string_array(&encoded).unwrap(), strings);
            // Whole payload length is always a multiple of 4.
            assert_eq!(encoded.len() % 4, 0);
        }

        let one = encode_packed_string_array(&["abcd".to_string()]).unwrap();
        // 8 byte header + 4 byte slen + 4 bytes "abcd" + 1 NUL + 3 pad = 20
        assert_eq!(one.len(), 20);
        assert!(decode_packed_string_array(&[0u8; 8]).is_err());
    }

    #[test]
    fn adds_translation_idempotently() {
        let pb = sample_project_binary();
        let once = add_translation(&pb, JA_RES_PATH).unwrap();
        let twice = add_translation(&once, JA_RES_PATH).unwrap();
        assert_eq!(once, twice);

        let locales = read_translations(&once).unwrap();
        assert_eq!(
            locales,
            vec![
                "res://Locale/en_GB.po".to_string(),
                "res://Locale/fr.po".to_string(),
                "res://Locale/zh_TW.po".to_string(),
                JA_RES_PATH.to_string(),
            ]
        );
        // Order and non-translation entries are preserved.
        let before = parse(&pb).unwrap();
        let after = parse(&once).unwrap();
        assert_eq!(before.len(), after.len());
        assert_eq!(before[0], after[0]);
        assert_eq!(before[1], after[1]);
    }

    #[test]
    fn add_translation_requires_target_key() {
        let pb = encode(&[EcfgEntry {
            key: "application/config/name".to_string(),
            value: string_variant("Synthetic Game"),
        }])
        .unwrap();
        assert!(add_translation(&pb, JA_RES_PATH).is_err());
    }

    #[test]
    fn reads_game_version_with_and_without_subversion() {
        let pb = sample_project_binary();
        assert_eq!(read_game_version(&pb).as_deref(), Some("0.11.9-alpha.7"));

        let no_sub = encode(&[EcfgEntry {
            key: VERSION_KEY.to_string(),
            value: string_variant("1.2.3"),
        }])
        .unwrap();
        assert_eq!(read_game_version(&no_sub).as_deref(), Some("1.2.3"));

        let no_version = encode(&[EcfgEntry {
            key: "application/config/name".to_string(),
            value: string_variant("Synthetic Game"),
        }])
        .unwrap();
        assert_eq!(read_game_version(&no_version), None);
    }

    #[test]
    fn string_variant_strips_trailing_nul() {
        let mut val = Vec::new();
        val.extend_from_slice(&VARIANT_STRING.to_le_bytes());
        val.extend_from_slice(&4u32.to_le_bytes());
        val.extend_from_slice(b"abc\0");
        assert_eq!(decode_string_variant(&val).unwrap(), "abc");

        let bad_type = [0u8; 8];
        assert!(decode_string_variant(&bad_type).is_err());
    }
}
