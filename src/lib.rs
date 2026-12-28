//! Clean-room Melvor Idle 2 Japanese localization patcher.
//!
//! The crate contains no English source strings (`msgid`) and no game assets.
//! Translations live in `data/ja_dict.json`, keyed by the first 32 hex chars of
//! `SHA-256(msgctxt + "\0" + msgid)`.

pub mod backup;
pub mod dict;
pub mod ecfg;
pub mod pck;
pub mod po;
pub mod steam;
