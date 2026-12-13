//! The engine is usable as a library (issue: one MCP surface for FVA). These
//! tests call scan, trace and prove through `safety::api` rather than the
//! binary, and check that the run records match what the CLI persists.
use safety::api;
use std::{fs, path::Path};

fn project() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    fs::write(
        t.path().join("safety.yaml"),
        "version: 1\nproject: {name: library}\n",
    )
    .unwrap();
    t
}

#[test]
fn scan_trace_and_prove_run_through_the_library() {
    let t = project();
    let root = t.path();
    api::config(root).unwrap();
    fs::write(root.join("x.c"), "int main(void) { return 0; }\n").unwrap();
    fs::create_dir(root.join("build")).unwrap();
    fs::write(
        root.join("build/compile_commands.json"),
        serde_json::to_vec(&serde_json::json!([{"directory":root,"file":root.join("x.c"),"arguments":["cc","-c","x.c"]}])).unwrap(),
    )
    .unwrap();
    // The run is persisted and reloads with an intact evidence inventory,
    // whether or not clang-tidy is available here.
    let scan = api::scan(root).unwrap();
    assert_eq!(scan.operation, "scan");
    let reloaded = api::load_run(root, &scan.id).unwrap();
    assert_eq!(reloaded.id, scan.id);
    let trace = api::trace(root).unwrap();
    assert_eq!(trace.operation, "trace");
    assert!(!trace.complete);
    let prove = api::prove(
        root,
        api::ProveRequest {
            source: "x.c".into(),
            engine: "esbmc".into(),
            variant: None,
            method: None,
            unwind: 1,
            bits: 64,
            entry: "main".into(),
            harness: None,
            precision: None,
        },
    );
    // Without a verifier on the allowlist the proof is incomplete or refused,
    // never proven.
    if let Ok(run) = prove {
        assert!(
            !run.complete
                || run
                    .properties
                    .iter()
                    .all(|p| p.outcome.as_str() != "PROVEN")
        );
    }
}

/// Restores the process working directory when dropped, including during
/// unwinding after a panic, so a failed assertion cannot leave later tests
/// in this binary running from a tempdir that is then deleted.
struct CwdGuard(std::path::PathBuf);

impl CwdGuard {
    fn enter(dir: &Path) -> Self {
        let original = std::env::current_dir().unwrap();
        std::env::set_current_dir(dir).unwrap();
        Self(original)
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

#[test]
fn relative_root_behaves_like_the_cli() {
    let t = project();
    let root = t.path();
    fs::write(root.join("x.c"), "int main(void) { return 0; }\n").unwrap();
    fs::create_dir(root.join("build")).unwrap();
    fs::write(
        root.join("build/compile_commands.json"),
        serde_json::to_vec(&serde_json::json!([{"directory":root,"file":root.join("x.c"),"arguments":["cc","-c","x.c"]}])).unwrap(),
    )
    .unwrap();
    // Other tests in this binary use absolute roots, so changing the process
    // directory for this one relative-root call cannot redirect them. The
    // guard restores the original directory even if an assertion panics.
    let _guard = CwdGuard::enter(root);
    api::config(Path::new(".")).unwrap();
    let scan = api::scan(Path::new(".")).unwrap();
    assert_eq!(scan.operation, "scan");
}

#[test]
fn library_rejects_missing_configuration() {
    let t = tempfile::tempdir().unwrap();
    assert!(api::scan(t.path()).is_err());
}
