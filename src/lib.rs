//! Library interface to the safety analysis engine.
//!
//! The `safety` binary is a thin command-line and MCP front end over this
//! crate. Other front ends (for example FVA's `fva-mcp`) can depend on the
//! library and call [`api::scan`], [`api::trace`] and [`api::prove`] directly.
//! The engine's guarantees apply whatever the caller: no automatic source
//! changes, no reused cached evidence, no hidden unsupported scope, and agent
//! reasoning is advisory only.
pub mod adapters;
pub mod config;
pub mod coverage;
pub mod discovery;
pub mod evidence;
pub mod findings;
pub mod guidelines;
pub mod mcp;
pub mod misra;
pub mod model;
pub mod report;
pub mod runner;
pub mod rust_import;
pub mod trace;
pub mod verification;

/// Stable entry points for library callers. Each loads `safety.yaml` from the
/// project root, performs one operation and returns the persisted run record
/// (also written under the configured evidence directory).
pub mod api {
    pub use crate::verification::Request as ProveRequest;
    use crate::{config::Config, model::Run};
    use anyhow::{Context, Result, ensure};
    use std::path::{Path, PathBuf};

    /// Canonicalize and validate the workspace root, exactly as the CLI
    /// does, so a relative root such as `.` works through the library too.
    /// `config::inside` compares canonicalized targets against this root.
    fn canonical_root(root: &Path) -> Result<PathBuf> {
        let p = root.canonicalize().context("workspace does not exist")?;
        ensure!(p.is_dir(), "workspace must be a directory");
        Ok(p)
    }
    /// Load and validate a project configuration.
    pub fn config(root: &Path) -> Result<Config> {
        Config::load(&canonical_root(root)?)
    }
    /// Static analysis of every configured C/C++ translation unit.
    pub fn scan(root: &Path) -> Result<Run> {
        let root = canonical_root(root)?;
        crate::adapters::clang::scan(&root, &Config::load(&root)?)
    }
    /// Requirements traceability analysis.
    pub fn trace(root: &Path) -> Result<Run> {
        let root = canonical_root(root)?;
        crate::trace::analyze(&root, &Config::load(&root)?)
    }
    /// Bounded or deductive proof of one source file or harness.
    pub fn prove(root: &Path, request: ProveRequest) -> Result<Run> {
        let root = canonical_root(root)?;
        crate::verification::verify(&root, &Config::load(&root)?, request)
    }
    /// Load a persisted run by identifier after checking its integrity.
    pub fn load_run(root: &Path, id: &str) -> Result<Run> {
        let root = canonical_root(root)?;
        crate::evidence::load(&root, &Config::load(&root)?, id)
    }
}
