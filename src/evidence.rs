use crate::{
    config::{Config, inside, output_dir},
    model::{Completeness, Run, Status},
};
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn hash_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut bytes = [0u8; 65536];
    loop {
        let n = file.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hasher.update(&bytes[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
/// Top-level directory that input fingerprinting skips, alongside the
/// evidence directory passed to [`fingerprint`] as `excluded`. This is the
/// single definition of that exclusion: fingerprinting uses it below, and
/// the guideline-registry location guards in `config::Config::validate`
/// and `guidelines::load` use it too, so a registry can never sit in a
/// place whose changes fingerprinting would not detect. Only the
/// top-level entry is excluded; a nested directory of the same name is
/// fingerprinted.
pub(crate) const FINGERPRINT_EXCLUDED_TOP_LEVEL: &str = ".git";

/// True when `rel` (relative to the project root) is the excluded
/// top-level directory or sits under it.
pub(crate) fn is_fingerprint_excluded_top_level(rel: &Path) -> bool {
    rel.components()
        .next()
        .is_some_and(|c| c.as_os_str() == FINGERPRINT_EXCLUDED_TOP_LEVEL)
}
pub fn fingerprint(root: &Path, excluded: &Path) -> Result<BTreeMap<String, String>> {
    fn walk(
        root: &Path,
        dir: &Path,
        excluded: &Path,
        out: &mut Vec<(String, PathBuf)>,
    ) -> Result<()> {
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            anyhow::ensure!(
                !crate::runner::cancelled(),
                "request cancelled during fingerprinting"
            );
            let p = e.path();
            let rel = p.strip_prefix(root)?;
            if p.starts_with(excluded) || is_fingerprint_excluded_top_level(rel) {
                continue;
            }
            let meta = fs::symlink_metadata(&p)?;
            if meta.file_type().is_symlink() {
                bail!(
                    "input symlinks require explicit resolution: {}",
                    p.display()
                )
            }
            if meta.is_dir() {
                walk(root, &p, excluded, out)?
            } else if meta.is_file() {
                out.push((rel.to_string_lossy().into_owned(), p));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, root, excluded, &mut files)?;
    // Hashing dominates fingerprinting of large trees, so files are hashed concurrently.
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let hashes = crate::runner::parallel(&files, jobs, |_, (_, p)| hash_file(p));
    anyhow::ensure!(
        !crate::runner::cancelled(),
        "request cancelled during fingerprinting"
    );
    files
        .into_iter()
        .zip(hashes)
        .map(|((rel, _), hash)| {
            let hash = hash.context("request cancelled during fingerprinting")??;
            Ok((rel, hash))
        })
        .collect()
}
pub fn begin(root: &Path, c: &Config, operation: &str) -> Result<(Run, PathBuf)> {
    let base = output_dir(root, &c.evidence.directory)?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = format!(
        "RUN-{}-{}-{}",
        now(),
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let dir = base.join(&id);
    fs::create_dir(&dir)?;
    // A run that cannot start has no manifest or inventory. Remove its
    // directory so one failed start (an unresolved symlink, a cancelled
    // fingerprint) does not leave every later listing and consolidated report
    // incomplete.
    match start(root, c, operation, &base, &dir, id) {
        Ok(run) => Ok((run, dir)),
        Err(e) => match fs::remove_dir_all(&dir) {
            Ok(()) => Err(e),
            // Keep the startup error as the cause and name the leftover.
            Err(cleanup) => Err(e.context(format!(
                "run could not start and its directory {} could not be removed ({cleanup})",
                dir.display()
            ))),
        },
    }
}
fn start(
    root: &Path,
    c: &Config,
    operation: &str,
    base: &Path,
    dir: &Path,
    id: String,
) -> Result<Run> {
    fs::create_dir(dir.join("raw"))?;
    let inputs = fingerprint(root, base)?;
    write_new(&dir.join("config.json"), &serde_json::to_vec_pretty(c)?)?;
    let mut run=Run{schema_version:1,configuration:serde_json::to_value(c)?,verification:crate::verification::context(),toolkit:serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"executable_sha256":hash_file(&std::env::current_exe()?)?,"host_arch":std::env::consts::ARCH}),id,operation:operation.into(),project:c.project.name.clone(),status:Status::Incomplete,complete:false,completeness:Completeness::default(),started_unix_ms:now(),completed_unix_ms:0,inputs,executions:Vec::new(),findings:Vec::new(),properties:Vec::new(),limitations:vec!["Automated evidence for human review; no certification or compliance approval.".into(),"MISRA coverage, formal verification, traceability and structural coverage are not established by static analysis.".into(),"System headers/toolchain dependencies are not yet fingerprinted; replay requires the same reference environment.".into()],git:None};
    if c.coding.c.is_some() || c.coding.cpp.is_some() {
        crate::misra::drafts(root, c, &run)?;
    }
    if let Some(path) = &c.evidence.reviews {
        let bytes = fs::read(inside(root, path)?)?;
        let records: Vec<crate::misra::Review> = serde_yaml::from_slice(&bytes)?;
        for review in &records {
            crate::misra::review_valid(root, review)?;
        }
        write_new(
            &dir.join("human-reviews.json"),
            &serde_json::to_vec_pretty(
                &serde_json::json!({"origin":"supplied external process; not authenticated or approved by toolkit","records":records}),
            )?,
        )?;
    }
    if let Some(git) = crate::discovery::executable("git", &c.tools.allowlist) {
        let mut values = serde_json::Map::new();
        for (name, args) in [
            ("commit", vec!["rev-parse".to_string(), "HEAD".into()]),
            (
                "dirty",
                vec![
                    "--no-optional-locks".into(),
                    "-c".into(),
                    "core.fsmonitor=false".into(),
                    "status".into(),
                    "--porcelain=v1".into(),
                    "--untracked-files=all".into(),
                ],
            ),
        ] {
            match crate::runner::execute(
                &git,
                &args,
                root,
                dir,
                10,
                c.tools.memory_mb,
                c.tools.require_filesystem_isolation,
            ) {
                Ok(e) => {
                    if e.failure.is_none() {
                        values.insert(
                            name.into(),
                            if name == "dirty" {
                                serde_json::json!(!e.stdout.trim().is_empty())
                            } else {
                                serde_json::json!(e.stdout.trim())
                            },
                        );
                    }
                    run.record(e);
                }
                Err(e) => run
                    .limitations
                    .push(format!("Git metadata unavailable: {e}")),
            }
        }
        if !values.is_empty() {
            run.git = Some(serde_json::Value::Object(values));
        }
    }
    Ok(run)
}
pub fn finish(root: &Path, c: &Config, dir: &Path, mut run: Run) -> Result<Run> {
    let changed = if crate::runner::cancelled() {
        run.limitations
            .push("Execution cancelled; final input stability could not be established".into());
        true
    } else {
        fingerprint(root, &root.join(&c.evidence.directory))? != run.inputs
    };
    if changed {
        run.status = Status::Incomplete;
        run.complete = false;
        run.limitations
            .push("Inputs changed during execution".into());
    }
    if !run.verification.is_null() {
        write_new(
            &dir.join("verification.json"),
            &serde_json::to_vec_pretty(&run.verification)?,
        )?;
        if let Some(assumptions) = run.verification["harness"]["input_assumptions"].as_array() {
            for p in &mut run.properties {
                for assumption in assumptions.iter().filter_map(|s| s.as_str()) {
                    p.assumptions.push(format!(
                        "User-supplied harness assumption (not approved by this tool): {assumption}"
                    ));
                }
            }
        }
    }
    if c.coding.c.is_some() || c.coding.cpp.is_some() {
        let drafts = crate::misra::drafts(root, c, &run)?;
        write_new(
            &dir.join("misra-drafts.json"),
            &serde_json::to_vec_pretty(&drafts)?,
        )?;
    }
    for finding in &mut run.findings {
        finding.schema_version = 1;
        finding.run_id = run.id.clone();
        finding.category = if finding.tool == "safety-trace" {
            "traceability-gap"
        } else if finding.tool == "llvm-cov-19" {
            "structural-coverage"
        } else if finding.rule_id.starts_with("port-hazard-") {
            "port-hazard"
        } else {
            "static-diagnostic"
        }
        .into();
    }
    // Guideline tags and carry-across. A registry that fails validation
    // leaves the run incomplete rather than silently untagged.
    match crate::guidelines::load(root, c) {
        Ok(registries) => {
            let carry = crate::guidelines::annotate(&registries, &mut run);
            if carry["findings"].as_array().is_some_and(|f| !f.is_empty()) {
                write_new(
                    &dir.join("guideline-carry.json"),
                    &serde_json::to_vec_pretty(&carry)?,
                )?;
            }
        }
        Err(e) => {
            run.status = Status::Incomplete;
            run.complete = false;
            run.limitations
                .push(format!("Guideline registry invalid: {e:#}"));
        }
    }
    run.completed_unix_ms = now();
    write_new(
        &dir.join("findings.json"),
        &serde_json::to_vec_pretty(&run.findings)?,
    )?;
    write_new(
        &dir.join("manifest.json"),
        &serde_json::to_vec_pretty(&run)?,
    )?;
    write_new(
        &dir.join("report.md"),
        crate::report::markdown(&run).as_bytes(),
    )?;
    let mut hashes = BTreeMap::new();
    collect_hashes(dir, dir, &mut hashes)?;
    write_new(
        &dir.join("evidence.json"),
        &serde_json::to_vec_pretty(&hashes)?,
    )?;
    Ok(run)
}
fn collect_hashes(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        let m = fs::symlink_metadata(&p)?;
        if m.file_type().is_symlink() {
            bail!("evidence symlink")
        };
        if m.is_dir() {
            collect_hashes(root, &p, out)?
        } else {
            out.insert(
                p.strip_prefix(root)?.to_string_lossy().into_owned(),
                hash_file(&p)?,
            );
        }
    }
    Ok(())
}
pub fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}
pub fn load(root: &Path, c: &Config, id: &str) -> Result<Run> {
    if !id.starts_with("RUN-") || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("invalid run ID")
    }
    let dir = inside(root, &c.evidence.directory.join(id))?;
    let hashes: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(dir.join("evidence.json"))?)?;
    let mut actual = BTreeMap::new();
    collect_hashes(&dir, &dir, &mut actual)?;
    actual.remove("evidence.json");
    if actual != hashes {
        bail!("evidence integrity verification failed")
    }
    Ok(serde_json::from_slice(&fs::read(
        dir.join("manifest.json"),
    )?)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dirty_files_hashed() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("untracked.c"), "a").unwrap();
        let a = fingerprint(t.path(), &t.path().join(".safety")).unwrap();
        fs::write(t.path().join("untracked.c"), "b").unwrap();
        assert_ne!(a, fingerprint(t.path(), &t.path().join(".safety")).unwrap());
    }
    #[test]
    fn fingerprint_cancelled_after_workers_finish() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("input.c"), "int x;").unwrap();
        let caller = std::thread::current().id();
        let checks = AtomicUsize::new(0);
        let result = crate::runner::with_cancellation(
            // Allow traversal and every worker check; cancel when the caller checks again.
            move || {
                std::thread::current().id() == caller && checks.fetch_add(1, Ordering::Relaxed) > 0
            },
            || fingerprint(t.path(), &t.path().join(".safety")),
        );
        assert_eq!(
            result.unwrap_err().to_string(),
            "request cancelled during fingerprinting"
        );
    }
    #[test]
    fn failed_start_leaves_no_run_directory() {
        let t = tempfile::tempdir().unwrap();
        let c = Config::new("x".into());
        std::os::unix::fs::symlink("/etc/hostname", t.path().join("link")).unwrap();
        let error = begin(t.path(), &c, "test").unwrap_err().to_string();
        assert!(error.contains("input symlinks"), "{error}");
        let runs = t.path().join(&c.evidence.directory);
        assert_eq!(fs::read_dir(&runs).unwrap().count(), 0);
        fs::remove_file(t.path().join("link")).unwrap();
        let (r, d) = begin(t.path(), &c, "test").unwrap();
        finish(t.path(), &c, &d, r).unwrap();
        assert_eq!(fs::read_dir(&runs).unwrap().count(), 1);
    }
    #[test]
    fn tamper() {
        let t = tempfile::tempdir().unwrap();
        let c = Config::new("x".into());
        let (r, d) = begin(t.path(), &c, "test").unwrap();
        let r = finish(t.path(), &c, &d, r).unwrap();
        load(t.path(), &c, &r.id).unwrap();
        fs::write(d.join("findings.json"), "[] altered").unwrap();
        assert!(load(t.path(), &c, &r.id).is_err());
    }
}
