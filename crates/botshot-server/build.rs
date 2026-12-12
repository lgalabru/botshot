//! Reads the pinned MTX revision from the workspace's `Cargo.toml`, so the server can report it
//! without depending on the crate that links MTX.

use std::path::Path;

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(&manifest).expect("the workspace Cargo.toml");
    let revision = text
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("mtx-core"))
        .find_map(|line| {
            let rest = &line[line.find("rev")? + 3..];
            let start = rest.find('"')? + 1;
            let end = start + rest[start..].find('"')?;
            Some(rest[start..end].to_string())
        })
        .expect("the workspace Cargo.toml pins mtx-core with `rev = \"...\"`");
    assert!(
        revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit()),
        "the MTX pin is not a full commit hash: {revision:?}"
    );
    println!("cargo:rustc-env=BOTSHOT_MTX_REV={revision}");
}
