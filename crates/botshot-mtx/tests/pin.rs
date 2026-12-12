//! The pin must be one revision, everywhere: `MTX_REV`, `Cargo.toml` and `Cargo.lock`.

use botshot_mtx::MTX_REV;

const MTX_CRATES: [&str; 4] = ["mtx-core", "mtx-kit", "mtx-runtime", "mtx-grader"];

fn workspace_file(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn manifest_pins_every_mtx_crate_to_mtx_rev() {
    let manifest = workspace_file("Cargo.toml");
    for name in MTX_CRATES {
        let line = manifest
            .lines()
            .find(|l| l.trim_start().starts_with(name) && l.contains("machine-trading"))
            .unwrap_or_else(|| panic!("{name} is not declared in the workspace manifest"));
        assert!(
            line.contains(MTX_REV),
            "{name} is not pinned to MTX_REV: {line}"
        );
    }
}

#[test]
fn lockfile_resolves_every_mtx_crate_at_mtx_rev() {
    let lock = workspace_file("Cargo.lock");
    for name in MTX_CRATES {
        let header = format!("name = \"{name}\"");
        let entry = lock
            .split("[[package]]")
            .find(|p| p.lines().any(|l| l.trim() == header))
            .unwrap_or_else(|| panic!("{name} is missing from Cargo.lock"));
        assert!(
            entry.contains(MTX_REV),
            "{name} is locked to another revision:{entry}"
        );
    }
}
