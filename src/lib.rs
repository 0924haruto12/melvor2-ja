//! Unofficial Melvor Idle 2 Japanese localization patcher.
//!
//! The crate contains no English source strings (`msgid`) and no game assets.
//! Translations live in `data/ja_dict.json`, keyed by the first 32 hex chars of
//! `SHA-256(msgctxt + "\0" + msgid)`.

pub mod backup;
pub mod dict;
pub mod ecfg;
pub mod embedded;
pub mod overlay;
pub mod pck;
pub mod po;
pub mod steam;

#[cfg(test)]
pub(crate) fn test_temp_dir(tag: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "melvor2-ja-{tag}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
