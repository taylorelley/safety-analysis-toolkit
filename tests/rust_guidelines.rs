//! Known-answer test for the Clippy and rustc lints that the bundled Rust
//! guideline registries (profiles/guidelines) map to guideline IDs. Runs the
//! installed Clippy on tests/fixtures/rust-guidelines and requires every line
//! marked `EXPECT:` to receive exactly those lints and no other line to
//! receive any listed lint. A missing Clippy fails the test: an unverified
//! mapping is not a pass.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

#[test]
fn mapped_lints_fire_on_known_lines() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-guidelines");
    let source = std::fs::read_to_string(crate_dir.join("src/lib.rs")).unwrap();
    let lints: BTreeSet<String> = source
        .lines()
        .find_map(|l| l.strip_prefix("// LINTS: "))
        .unwrap()
        .split(',')
        .map(str::to_string)
        .collect();
    let mut expected: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (i, line) in source.lines().enumerate() {
        if let Some((_, list)) = line.split_once("// EXPECT: ") {
            expected.insert(i + 1, list.split(", ").map(str::to_string).collect());
        }
    }
    let target = tempfile::tempdir().unwrap();
    let mut command = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()));
    command
        .args([
            "clippy",
            "--offline",
            "--quiet",
            "--message-format=json",
            "--",
        ])
        .args(lints.iter().map(|l| format!("-W{l}")))
        .current_dir(&crate_dir)
        .env("CARGO_TARGET_DIR", target.path());
    let output = command.output().expect("cargo clippy must be installed");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut actual: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for line in String::from_utf8(output.stdout).unwrap().lines() {
        let message: serde_json::Value = serde_json::from_str(line).unwrap();
        if message["reason"] != "compiler-message" {
            continue;
        }
        let Some(code) = message["message"]["code"]["code"].as_str() else {
            continue;
        };
        if !lints.contains(code) {
            continue;
        }
        for span in message["message"]["spans"].as_array().unwrap() {
            if span["is_primary"] == true {
                actual
                    .entry(span["line_start"].as_u64().unwrap() as usize)
                    .or_default()
                    .insert(code.to_string());
            }
        }
    }
    assert_eq!(actual, expected);
    // Every listed lint is exercised by at least one line.
    let fired: BTreeSet<_> = expected.values().flatten().cloned().collect();
    assert_eq!(fired, lints);
    // Every lint a bundled registry maps is listed in the fixture.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles/guidelines");
    for name in ["scrc.yaml", "anssi-rust.yaml", "cwe.yaml"] {
        let registry: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(root.join(name)).unwrap()).unwrap();
        for g in registry["guidelines"].as_sequence().unwrap() {
            for check in g["checks"].as_sequence().into_iter().flatten() {
                let check = check.as_str().unwrap();
                if check.starts_with("clippy::") || check == "unsafe_code" {
                    assert!(lints.contains(check), "{name}: {check} has no fixture");
                }
            }
        }
    }
}
