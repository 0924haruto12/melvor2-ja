use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use flate2::write::GzEncoder;
use flate2::Compression;

fn main() {
    println!("cargo:rerun-if-changed=data/ja_dict.json");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let src = manifest_dir.join("data").join("ja_dict.json");

    let raw = fs::read(&src).unwrap_or_else(|e| panic!("failed to read {}: {e}", src.display()));

    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(&raw)
        .expect("failed to compress ja_dict.json");
    let compressed = encoder.finish().expect("failed to finish gzip stream");

    let dst = out_dir.join("ja_dict.json.gz");
    let mut f = File::create(&dst).expect("failed to create ja_dict.json.gz");
    f.write_all(&compressed)
        .expect("failed to write ja_dict.json.gz");
    f.flush().expect("failed to flush ja_dict.json.gz");
}
