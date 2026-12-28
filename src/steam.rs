//! Steam library discovery and `Melvor2.pck` path resolution.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const GAME_DIR_NAME: &str = "Melvor Idle 2";
pub const GAME_PCK_NAME: &str = "Melvor2.pck";
pub const APP_BUNDLE_PCK: &str = "Melvor2.app/Contents/Resources/Melvor2.pck";

/// Unescape VDF string contents: `\\` -> `\`, `\"` -> `"`.
pub fn unescape_vdf(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn tokenize_vdf_line(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' {
            chars.next();
            let mut raw = String::new();
            let mut closed = false;
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    raw.push('\\');
                    if let Some(next) = chars.next() {
                        raw.push(next);
                    }
                } else if ch == '"' {
                    closed = true;
                    break;
                } else {
                    raw.push(ch);
                }
            }
            if closed {
                tokens.push(unescape_vdf(&raw));
            }
        } else if c == '{' || c == '}' {
            tokens.push(c.to_string());
            chars.next();
        } else {
            let mut word = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() || ch == '"' || ch == '{' || ch == '}' {
                    break;
                }
                word.push(ch);
                chars.next();
            }
            tokens.push(word);
        }
    }
    tokens
}

/// Extract `"path" "..."` entries from `libraryfolders.vdf` content.
pub fn parse_library_folders(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for line in content.lines() {
        let tokens = tokenize_vdf_line(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            let path = PathBuf::from(&tokens[1]);
            if !path.as_os_str().is_empty() && seen.insert(path.clone()) {
                paths.push(path);
            }
        }
    }
    paths
}

#[cfg(windows)]
fn reg_query_path_powershell(ps_path: &str, value: &str) -> Option<PathBuf> {
    let script = format!(
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; (Get-ItemProperty -Path '{}' -Name '{}' -ErrorAction SilentlyContinue).'{}'",
        ps_path, value, value
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let val = text.trim().trim_matches('"');
    if val.is_empty() {
        None
    } else {
        Some(PathBuf::from(val))
    }
}

#[cfg(windows)]
fn reg_query_path(ps_path: &str, key: &str, value: &str) -> Option<PathBuf> {
    if let Some(path) = reg_query_path_powershell(ps_path, value) {
        return Some(path);
    }
    let output = std::process::Command::new("reg")
        .args(["query", key, "/v", value])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let line = line.trim();
        if let Some(pos) = line.find("REG_SZ") {
            let val = line[pos + "REG_SZ".len()..].trim().trim_matches('"');
            if !val.is_empty() {
                return Some(PathBuf::from(val));
            }
        }
    }
    None
}

fn dedupe_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            out.push(path);
        }
    }
    out
}

/// Candidate Steam root directories for the current platform.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    #[cfg(windows)]
    {
        if let Some(p) = reg_query_path(
            r"HKCU:\Software\Valve\Steam",
            r"HKCU\Software\Valve\Steam",
            "SteamPath",
        ) {
            roots.push(p);
        }
        if let Some(p) = reg_query_path(
            r"HKLM:\SOFTWARE\WOW6432Node\Valve\Steam",
            r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ) {
            roots.push(p);
        }
        roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            roots.push(
                home.join("Library")
                    .join("Application Support")
                    .join("Steam"),
            );
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join(".local").join("share").join("Steam"));
            roots.push(home.join(".steam").join("steam"));
            roots.push(home.join(".steam").join("debian-installation"));
            roots.push(
                home.join(".var")
                    .join("app")
                    .join("com.valvesoftware.Steam")
                    .join(".local")
                    .join("share")
                    .join("Steam"),
            );
        }
    }

    dedupe_paths(roots)
}

fn libraries_from_root(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_path_buf()];
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&vdf) {
        libs.extend(parse_library_folders(&content));
    }
    dedupe_paths(libs)
}

fn pck_candidates_in_library(library: &Path) -> Vec<PathBuf> {
    let game_dir = library.join("steamapps").join("common").join(GAME_DIR_NAME);
    vec![game_dir.join(GAME_PCK_NAME), game_dir.join(APP_BUNDLE_PCK)]
}

fn detect_in_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        for library in libraries_from_root(root) {
            for candidate in pck_candidates_in_library(&library) {
                if candidate.is_file() {
                    let key = fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
                    if seen.insert(key) {
                        found.push(candidate);
                    }
                }
            }
        }
    }
    found
}

/// Detect existing `Melvor2.pck` files across all known Steam libraries.
pub fn detect_pck_paths() -> Vec<PathBuf> {
    detect_in_roots(&steam_roots())
}

/// Resolve a `.pck` file, `Melvor2.app` bundle, or game directory to `Melvor2.pck`.
pub fn resolve_pck_path(input: &Path) -> Result<PathBuf, String> {
    if input.is_file() {
        let is_pck = input
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pck"));
        if is_pck {
            return Ok(input.to_path_buf());
        }
        return Err(format!("PCK ファイルではありません: {}", input.display()));
    }
    if input.is_dir() {
        let candidates = [
            // Melvor2.app bundle itself
            input.join("Contents").join("Resources").join(GAME_PCK_NAME),
            // Game directory on Windows/Linux (or generic)
            input.join(GAME_PCK_NAME),
            // Game directory on macOS containing Melvor2.app
            input
                .join("Melvor2.app")
                .join("Contents")
                .join("Resources")
                .join(GAME_PCK_NAME),
        ];
        for candidate in candidates {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        return Err(format!(
            "指定されたフォルダ内に {GAME_PCK_NAME} が見つかりません: {}",
            input.display()
        ));
    }
    Err(format!("指定されたパスが存在しません: {}", input.display()))
}

/// Resolve a `.pck` path for `restore`, allowing the target `.pck` to be missing
/// or corrupted so it can be recovered from backup.
pub fn resolve_pck_path_allow_missing(input: &Path) -> Result<PathBuf, String> {
    if let Ok(resolved) = resolve_pck_path(input) {
        return Ok(resolved);
    }
    let is_pck = input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pck"));
    if is_pck {
        return Ok(input.to_path_buf());
    }
    if input.is_dir() {
        let is_app = input
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("Melvor2.app"));
        if is_app {
            return Ok(input.join("Contents").join("Resources").join(GAME_PCK_NAME));
        }
        if input.join("Melvor2.app").is_dir() {
            return Ok(input.join(APP_BUNDLE_PCK));
        }
        return Ok(input.join(GAME_PCK_NAME));
    }
    Err(format!("指定されたパスが存在しません: {}", input.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "melvor2-ja-steam-{}-{}-{}",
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
    fn parses_library_folders_with_escapes() {
        let vdf = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\\Program Files (x86)\\Steam"
        "label"     ""
        "apps"
        {
            "228980"    "1234"
        }
    }
    "1"
    {
        "path"      "/home/user/My \"Quoted\" Library/Steam"
        "apps"
        {
        }
    }
    "2"
    {
        "Path"      "D:\\SteamLibrary"
    }
}
"#;
        let paths = parse_library_folders(vdf);
        assert_eq!(
            paths,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from("/home/user/My \"Quoted\" Library/Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
        assert!(parse_library_folders("").is_empty());
    }

    #[test]
    fn unescape_vdf_handles_backslash_and_quote() {
        assert_eq!(unescape_vdf(r"C:\\Games\\Steam"), r"C:\Games\Steam");
        assert_eq!(unescape_vdf(r#"a\"b"#), "a\"b");
        assert_eq!(unescape_vdf(r"plain/path"), "plain/path");
    }

    #[test]
    fn resolves_pck_app_bundle_and_game_dir() {
        let dir = temp_dir("resolve");
        let game_dir = dir.join("Melvor Idle 2");
        let bundle = game_dir.join("Melvor2.app");
        let resources = bundle.join("Contents").join("Resources");
        fs::create_dir_all(&resources).unwrap();
        let pck = resources.join("Melvor2.pck");
        fs::write(&pck, b"fake").unwrap();

        assert_eq!(resolve_pck_path(&pck).unwrap(), pck);
        assert_eq!(resolve_pck_path(&bundle).unwrap(), pck);
        assert_eq!(resolve_pck_path(&game_dir).unwrap(), pck);

        // Direct PCK layout (e.g. Windows/Linux).
        let direct_dir = dir.join("direct-game");
        fs::create_dir_all(&direct_dir).unwrap();
        let direct_pck = direct_dir.join("Melvor2.pck");
        fs::write(&direct_pck, b"fake").unwrap();
        assert_eq!(resolve_pck_path(&direct_dir).unwrap(), direct_pck);

        // Non-pck file and missing path are errors.
        let txt = dir.join("readme.txt");
        fs::write(&txt, b"x").unwrap();
        assert!(resolve_pck_path(&txt).is_err());
        assert!(resolve_pck_path(&dir.join("missing")).is_err());
        let empty = dir.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(resolve_pck_path(&empty).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn detects_pcks_across_libraries_and_deduplicates() {
        let dir = temp_dir("detect");
        let root = dir.join("Steam");
        let game = root.join("steamapps").join("common").join(GAME_DIR_NAME);
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join(GAME_PCK_NAME), b"root-pck").unwrap();

        let lib2 = dir.join("Library2");
        let game2 = lib2.join("steamapps").join("common").join(GAME_DIR_NAME);
        let resources2 = game2.join("Melvor2.app").join("Contents").join("Resources");
        fs::create_dir_all(&resources2).unwrap();
        fs::write(resources2.join(GAME_PCK_NAME), b"lib2-pck").unwrap();

        // A non-existent library entry should simply be skipped.
        let vdf = format!(
            "\"libraryfolders\"\n{{\n  \"0\"\n  {{\n    \"path\" \"{}\"\n  }}\n  \"1\"\n  {{\n    \"path\" \"{}\"\n  }}\n  \"2\"\n  {{\n    \"path\" \"{}\"\n  }}\n}}\n",
            root.display().to_string().replace('\\', "\\\\"),
            lib2.display().to_string().replace('\\', "\\\\"),
            dir.join("missing-library").display().to_string().replace('\\', "\\\\"),
        );
        fs::write(root.join("steamapps").join("libraryfolders.vdf"), vdf).unwrap();

        let found = detect_in_roots(&[root.clone(), root.clone()]);
        assert_eq!(
            found,
            vec![game.join(GAME_PCK_NAME), resources2.join(GAME_PCK_NAME)]
        );
        let _ = fs::remove_dir_all(dir);
    }
}
