use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub trace: Trace,
    pub project: Project,
    #[serde(default)]
    pub assurance: Option<Assurance>,
    #[serde(default)]
    pub coding: Coding,
    #[serde(default)]
    pub build: Build,
    #[serde(default)]
    pub tools: Tools,
    #[serde(default)]
    pub evidence: Evidence,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Trace {
    pub manifest: PathBuf,
}
impl Default for Trace {
    fn default() -> Self {
        Self {
            manifest: "trace.yaml".into(),
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub name: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assurance {
    pub standard: String,
    pub level: String,
}
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coding {
    #[serde(default)]
    pub registries: Vec<PathBuf>,
    /// Project-supplied guideline registries (for example MISRA C:2025 or
    /// MISRA C:2025 Addendum 6 from a licensed copy); see docs/guidelines.md.
    #[serde(default)]
    pub guideline_registries: Vec<PathBuf>,
    #[serde(default)]
    pub deviations: Option<PathBuf>,
    #[serde(default)]
    pub recategorization: Option<PathBuf>,
    pub c: Option<String>,
    pub cpp: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Build {
    pub variants: std::collections::BTreeMap<String, Vec<String>>,
    pub compile_commands: PathBuf,
}
impl Default for Build {
    fn default() -> Self {
        Self {
            compile_commands: "build/compile_commands.json".into(),
            variants: Default::default(),
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tools {
    pub clang_module: Option<PathBuf>,
    pub require_filesystem_isolation: bool,
    pub clang: bool,
    pub frama_c: bool,
    pub esbmc: bool,
    pub timeout_seconds: u64,
    pub memory_mb: u64,
    /// Translation units analysed concurrently; each analyzer keeps its own limits.
    pub jobs: usize,
    /// Wall-clock limit for one MCP tool call, read when the server starts.
    pub mcp_operation_seconds: u64,
    pub allowlist: Vec<PathBuf>,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            clang_module: None,
            require_filesystem_isolation: false,
            clang: true,
            frama_c: false,
            esbmc: false,
            timeout_seconds: 60,
            memory_mb: 2048,
            jobs: 1,
            mcp_operation_seconds: 300,
            allowlist: Vec::new(),
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Evidence {
    pub reviews: Option<PathBuf>,
    pub directory: PathBuf,
}
impl Default for Evidence {
    fn default() -> Self {
        Self {
            directory: ".safety/runs".into(),
            reviews: None,
        }
    }
}
impl Config {
    pub fn new(name: String) -> Self {
        Self {
            version: 1,
            trace: Trace::default(),
            project: Project { name },
            assurance: None,
            coding: Coding::default(),
            build: Build::default(),
            tools: Tools::default(),
            evidence: Evidence::default(),
        }
    }
    pub fn load(root: &Path) -> Result<Self> {
        let config: Self = serde_yaml::from_slice(
            &read_bounded(&inside(root, Path::new("safety.yaml"))?, 1024 * 1024)
                .context("read safety.yaml")?,
        )?;
        config.validate()?;
        Ok(config)
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != 1 {
            bail!("unsupported config version")
        }
        if self.project.name.trim().is_empty() {
            bail!("project name is empty")
        }
        if let Some(a) = &self.assurance {
            let valid = match a.standard.as_str() {
                "DO-178C" => ["A", "B", "C", "D", "E"].contains(&a.level.as_str()),
                "DO-278A" => ["AL1", "AL2", "AL3", "AL4", "AL5", "AL6"].contains(&a.level.as_str()),
                _ => false,
            };
            if !valid {
                bail!("invalid assurance standard/level")
            }
        }
        if self
            .coding
            .c
            .as_deref()
            .is_some_and(|v| v != "MISRA-C:2012")
            || self
                .coding
                .cpp
                .as_deref()
                .is_some_and(|v| v != "MISRA-CPP:2023")
        {
            bail!("unsupported coding edition")
        }
        for path in [
            &self.build.compile_commands,
            &self.evidence.directory,
            &self.trace.manifest,
        ] {
            relative(path)?;
        }
        if self.tools.timeout_seconds == 0
            || self.tools.timeout_seconds > 3600
            || !(128..=65536).contains(&self.tools.memory_mb)
            || !(1..=64).contains(&self.tools.jobs)
            || !(10..=86400).contains(&self.tools.mcp_operation_seconds)
        {
            bail!("invalid execution limits")
        }
        if let Some(module) = &self.tools.clang_module
            && (!module.is_absolute() || !self.tools.allowlist.contains(module))
        {
            bail!("clang_module must be an absolute path explicitly included in tools.allowlist")
        }
        if let Some(path) = &self.evidence.reviews {
            relative(path)?;
        }
        for path in self
            .coding
            .registries
            .iter()
            .chain(self.coding.guideline_registries.iter())
            .chain(self.coding.deviations.iter())
            .chain(self.coding.recategorization.iter())
        {
            relative(path)?;
        }
        // Evidence output and a top-level `.git/` directory are excluded
        // from input fingerprinting, so a guideline registry stored in
        // either place would escape the input-stability check entirely
        // (its hash is never recorded). The `.git` half shares its
        // definition with fingerprinting in evidence.rs.
        for path in &self.coding.guideline_registries {
            if path.starts_with(&self.evidence.directory) {
                bail!(
                    "guideline registry {} is under evidence directory {}; move it outside the evidence directory so it is fingerprinted",
                    path.display(),
                    self.evidence.directory.display()
                )
            }
            if crate::evidence::is_fingerprint_excluded_top_level(path) {
                bail!(
                    "guideline registry {} is under {}/, which is excluded from input fingerprinting; move it outside {}/ so it is fingerprinted",
                    path.display(),
                    crate::evidence::FINGERPRINT_EXCLUDED_TOP_LEVEL,
                    crate::evidence::FINGERPRINT_EXCLUDED_TOP_LEVEL
                )
            }
        }
        for (name, definitions) in &self.build.variants {
            anyhow::ensure!(
                !name.is_empty()
                    && name.len() <= 128
                    && !definitions.is_empty()
                    && definitions.iter().all(|d| !d.is_empty()),
                "invalid build variant grouping"
            );
        }
        for p in &self.tools.allowlist {
            if !p.is_absolute() {
                bail!("allowlist paths must be absolute")
            }
        }
        Ok(())
    }
}
pub fn relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        bail!(
            "path must be a nonempty relative path without traversal: {}",
            path.display()
        )
    }
    Ok(())
}
pub fn inside(root: &Path, path: &Path) -> Result<PathBuf> {
    let p = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let resolved = p
        .canonicalize()
        .with_context(|| format!("resolve {}", p.display()))?;
    if !resolved.starts_with(root) {
        bail!("path escapes workspace: {}", p.display())
    }
    Ok(resolved)
}
pub fn output_dir(root: &Path, path: &Path) -> Result<PathBuf> {
    relative(path)?;
    let mut p = root.to_path_buf();
    for part in path.components() {
        p.push(part);
        match fs::create_dir(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        let meta = fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            bail!("output path contains symlink or non-directory")
        }
    }
    Ok(p)
}
/// Bound untrusted structured input before parsing; reject device and pipe inputs.
pub fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = fs::File::open(path)?;
    anyhow::ensure!(file.metadata()?.is_file(), "input must be a regular file");
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= limit,
        "input exceeds configured parser limit"
    );
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation() {
        let mut c = Config::new("x".into());
        assert!(c.validate().is_ok());
        c.coding.c = Some("MISRA-C:2023".into());
        assert!(c.validate().is_err());
        c.coding.c = None;
        c.tools.jobs = 0;
        assert!(c.validate().is_err());
        c.tools.jobs = 1;
        c.assurance = Some(Assurance {
            standard: "DO-278A".into(),
            level: "C".into(),
        });
        assert!(c.validate().is_err());
    }
    #[test]
    fn guideline_registry_under_evidence_dir_is_rejected() {
        let mut c = Config::new("x".into());
        // Default evidence directory is .safety/runs, which fingerprinting
        // excludes; a registry there would escape input-stability checks.
        c.coding.guideline_registries = vec![PathBuf::from(".safety/runs/registry.yaml")];
        let error = c.validate().unwrap_err().to_string();
        assert!(error.contains("evidence"), "{error}");
        c.coding.guideline_registries = vec![PathBuf::from("assurance/registry.yaml")];
        assert!(c.validate().is_ok());
        // A sibling of the evidence directory is fingerprinted, so accepted.
        c.coding.guideline_registries = vec![PathBuf::from(".safety/registry.yaml")];
        assert!(c.validate().is_ok());
        c.evidence.directory = PathBuf::from("out/evidence");
        c.coding.guideline_registries = vec![PathBuf::from("out/evidence/reg.yaml")];
        assert!(c.validate().is_err());
    }
    #[test]
    fn guideline_registry_under_excluded_git_dir_is_rejected() {
        let mut c = Config::new("x".into());
        // Fingerprinting also excludes a top-level `.git/` directory, so a
        // registry there would escape input-stability checks just like one
        // under the evidence directory.
        c.coding.guideline_registries = vec![PathBuf::from(".git/registry.yaml")];
        let error = c.validate().unwrap_err().to_string();
        assert!(error.contains(".git"), "{error}");
        assert!(error.contains("fingerprint"), "{error}");
        c.coding.guideline_registries = vec![PathBuf::from(".git")];
        assert!(c.validate().is_err());
        // Near misses are fingerprinted, so they stay accepted. A nested
        // `.git/` is fingerprinted too: only the top-level directory is
        // excluded, matching fingerprinting exactly.
        for ok in [
            ".git2/registry.yaml",
            "agit/registry.yaml",
            "sub/.git/registry.yaml",
            "registry.yaml",
        ] {
            c.coding.guideline_registries = vec![PathBuf::from(ok)];
            assert!(c.validate().is_ok(), "{ok}");
        }
    }
    #[test]
    fn traversal() {
        assert!(relative(Path::new("../out")).is_err());
        assert!(relative(Path::new("/tmp")).is_err());
    }
    #[test]
    fn unknown_fields() {
        assert!(
            serde_yaml::from_str::<Config>("version: 1\nproject: {name: x}\ntools: {fix: true}")
                .is_err()
        );
    }
}
