use crate::{
    config::Config,
    discovery, evidence, findings,
    model::{Run, Status},
    runner,
};
use anyhow::{Result, bail};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
const CHECKS: &str = "-*,clang-analyzer-*,bugprone-sizeof-expression,bugprone-integer-division,bugprone-suspicious-semicolon";
/// Checks the configured SafetyMisra module must register before scan may
/// record them as enabled: the three `safety-*` checks (module.json lists
/// them individually) and the nine `port-hazard-*` checks registered in
/// `clang/src/PortHazard.cpp`. `misra-c2012-*` is verified as a non-empty
/// family only; its guideline names belong to `profiles/misra-c-2012.yaml`,
/// which this adapter does not duplicate.
const SAFETY_CHECKS: &[&str] = &[
    "safety-prohibited-goto",
    "safety-unsafe-library-call",
    "safety-repeated-macro-parameter",
];
const PORT_HAZARD_CHECKS: &[&str] = &[
    "port-hazard-type-punning",
    "port-hazard-raw-record-io",
    "port-hazard-bit-field",
    "port-hazard-char-signedness",
    "port-hazard-long-double",
    "port-hazard-packing",
    "port-hazard-aix-api",
    "port-hazard-platform-conditional",
    "port-hazard-integer-model",
];
/// Requested module checks absent from `--list-checks` output.
fn missing_module_checks(listed: &str) -> Vec<String> {
    let tokens: HashSet<&str> = listed.split_whitespace().collect();
    let mut missing: Vec<String> = SAFETY_CHECKS
        .iter()
        .chain(PORT_HAZARD_CHECKS)
        .filter(|c| !tokens.contains(**c))
        .map(|c| (*c).to_string())
        .collect();
    if !tokens.iter().any(|t| t.starts_with("misra-c2012-")) {
        missing.push("misra-c2012-*".into());
    }
    missing
}
pub fn scan(root: &Path, c: &Config) -> Result<Run> {
    let units = discovery::database(root, &c.build.compile_commands)?;
    let (mut run, dir) = evidence::begin(root, c, "scan")?;
    run.completeness.total = units.len();
    run.completeness.build_variants = units.iter().map(|u| u.variant.clone()).collect();
    let tool = discovery::executable("clang-tidy-19", &c.tools.allowlist);
    if !c.tools.clang || tool.is_none() {
        run.completeness.failed = units.len();
        run.limitations
            .push("Clang analysis disabled, unavailable, or not allowlisted".into());
        return evidence::finish(root, c, &dir, run);
    }
    let tool = tool.unwrap();
    let version = runner::execute(
        &tool,
        &["--version".into()],
        root,
        &dir,
        c.tools.timeout_seconds,
        c.tools.memory_mb,
        c.tools.require_filesystem_isolation,
    );
    match version {
        Ok(v) => {
            let release = (v.failure.is_none())
                .then(|| discovery::llvm_release(&v.stdout))
                .flatten();
            run.record(v);
            let Some(release) = release else {
                run.completeness.unsupported = units.len();
                run.limitations
                    .push("Requires LLVM 19.1.0 or a later 19.1.x release".into());
                return evidence::finish(root, c, &dir, run);
            };
            run.limitations.extend(discovery::reference_note(
                "LLVM",
                &release,
                discovery::LLVM_REFERENCE,
            ));
        }
        Err(e) => {
            run.completeness.failed = units.len();
            run.limitations.push(format!("Tool startup failure: {e}"));
            return evidence::finish(root, c, &dir, run);
        }
    }
    let module = if let Some(path) = &c.tools.clang_module {
        if !path.is_file() {
            run.completeness.failed = units.len();
            run.limitations
                .push("Configured native module unavailable".into());
            return evidence::finish(root, c, &dir, run);
        }
        let hash = evidence::hash(&fs::read(path)?);
        // Probe the loaded module with --list-checks (the mechanism doctor
        // uses in discovery.rs) before recording any check as enabled: a
        // stale module still loads, but registers none of the newer checks
        // (for example no port-hazard-*), and clang-tidy silently enables
        // none of a missing --checks family.
        let probe = runner::execute(
            &tool,
            &[
                format!("--load={}", path.display()),
                "--checks=-*,safety-*,port-hazard-*,misra-c2012-*".into(),
                "--list-checks".into(),
            ],
            root,
            &dir,
            c.tools.timeout_seconds,
            c.tools.memory_mb,
            c.tools.require_filesystem_isolation,
        );
        let missing = match probe {
            Ok(e) => {
                let listed = format!("{}\n{}", e.stdout, e.stderr);
                let failed = e.failure.is_some();
                run.record(e);
                if failed {
                    missing_module_checks("")
                } else {
                    missing_module_checks(&listed)
                }
            }
            Err(e) => {
                // No checks were listed, so every requested check is missing.
                // Falling through records the same module.json (checks: [],
                // full missing list) and fail-closed counts as the
                // Ok-but-missing branch below, instead of returning a run
                // with no module evidence at all.
                run.limitations
                    .push(format!("Configured native module could not be probed: {e}"));
                missing_module_checks("")
            }
        };
        if !missing.is_empty() {
            let limitation = format!(
                "Configured native module did not register requested checks [{}]; recorded as not enabled and scan marked incomplete; rebuild the module against this clang-tidy",
                missing.join(", ")
            );
            evidence::write_new(
                &dir.join("module.json"),
                &serde_json::to_vec_pretty(
                    &serde_json::json!({"path":path,"sha256":hash,"checks":[],"missing":missing,"misra_mapping":"partial; independent review pending"}),
                )?,
            )?;
            run.completeness.failed = units.len();
            run.limitations.push(limitation);
            return evidence::finish(root, c, &dir, run);
        }
        evidence::write_new(
            &dir.join("module.json"),
            &serde_json::to_vec_pretty(
                &serde_json::json!({"path":path,"sha256":hash,"checks":["safety-prohibited-goto","safety-unsafe-library-call","safety-repeated-macro-parameter","port-hazard-*","misra-c2012-*"],"misra_mapping":"partial; independent review pending"}),
            )?,
        )?;
        run.limitations
            .push("Original project-policy, AIX-to-Linux port-hazard and MISRA C:2012 checks enabled; MISRA mappings are partial and await independent review".into());
        Some(path)
    } else {
        None
    };
    let analyze = |i: usize, u: &discovery::Unit| -> Result<Outcome> {
        if !u.unsupported.is_empty() {
            return Ok(Outcome::Unsupported);
        }
        let work = dir.join(format!("unit-{i}"));
        fs::create_dir(&work)?;
        let command = serde_json::json!([{"directory":u.directory,"file":u.file,"arguments":std::iter::once(u.compiler.clone()).chain(u.arguments.clone()).collect::<Vec<_>>()}]);
        evidence::write_new(
            &work.join("compile_commands.json"),
            &serde_json::to_vec_pretty(&command)?,
        )?;
        let fixes = work.join("diagnostics.yaml");
        let mut args = vec![
            format!("-p={}", work.display()),
            format!("--checks={CHECKS}"),
            "--config={InheritParentConfig: false, HeaderFilterRegex: '.*'}".into(),
            format!("--export-fixes={}", fixes.display()),
            "--quiet".into(),
            u.file.display().to_string(),
        ];
        if let Some(path) = module {
            args[1] = format!("--checks={CHECKS},safety-*,port-hazard-*,misra-c2012-*");
            args.insert(0, format!("--load={}", path.display()));
        }
        let mut out = Analyzed::default();
        match runner::execute(
            &tool,
            &args,
            &u.directory,
            &dir,
            c.tools.timeout_seconds,
            c.tools.memory_mb,
            c.tools.require_filesystem_isolation,
        ) {
            Ok(e) => {
                let reference = format!("raw/clang-{i}.log");
                evidence::write_new(
                    &dir.join(&reference),
                    format!("{}\n{}", e.stdout, e.stderr).as_bytes(),
                )?;
                out.failed = e.failure.is_some();
                if fixes.exists() {
                    match findings::parse(&fs::read(&fixes)?, &u.variant, &reference, &u.directory)
                    {
                        Ok(f) => {
                            out.failed |= f.iter().any(|d| d.rule_id == "clang-diagnostic-error");
                            out.findings = f
                        }
                        Err(err) => {
                            out.failed = true;
                            out.limitations.push(err.to_string())
                        }
                    }
                } else if !e.stdout.trim().is_empty() || !e.stderr.trim().is_empty() {
                    out.failed = true;
                    out.limitations.push(format!(
                        "No structured diagnostics export for {}",
                        u.file.display()
                    ));
                }
                out.execution = Some(e);
            }
            Err(e) => {
                out.failed = true;
                out.limitations.push(format!("{}: {e}", u.file.display()))
            }
        }
        Ok(Outcome::Analyzed(Box::new(out)))
    };
    // Results are merged in unit order so evidence does not depend on scheduling.
    let outcomes = runner::parallel(&units, c.tools.jobs, analyze);
    let mut cancelled = 0;
    // Diagnostics located in an included file are reported by every unit that
    // includes it. Units with the same compile configuration see the same
    // header, so attribute those findings to the first such unit's variant;
    // correlate() then merges those with identical content (location, rule and
    // message) and keeps every unit's native reference. Clang analyzer findings
    // are path-sensitive (a header function analysed through different callers),
    // so they always keep the variant of the unit that reported them.
    let mut representative: HashMap<String, String> = HashMap::new();
    let mut canonical: HashMap<String, Option<PathBuf>> = HashMap::new();
    for (u, outcome) in units.iter().zip(outcomes) {
        match outcome.transpose()? {
            None => cancelled += 1,
            Some(Outcome::Unsupported) => {
                run.completeness.unsupported += 1;
                run.limitations.extend(
                    u.unsupported
                        .iter()
                        .map(|p| format!("{} {}: {p}", u.file.display(), u.variant)),
                );
            }
            Some(Outcome::Analyzed(out)) => {
                if out.failed {
                    run.completeness.failed += 1
                } else {
                    run.completeness.analyzed += 1
                }
                let config = configuration_key(u);
                let first = representative
                    .entry(config)
                    .or_insert_with(|| u.variant.clone())
                    .clone();
                let source = u.file.canonicalize().ok();
                for mut f in out.findings {
                    let located = canonical
                        .entry(f.file.clone())
                        .or_insert_with(|| Path::new(&f.file).canonicalize().ok());
                    if located.is_some()
                        && *located != source
                        && first != u.variant
                        && !f.rule_id.starts_with("clang-analyzer-")
                    {
                        f.build_variant = first.clone();
                    }
                    run.findings.push(f);
                }
                run.limitations.extend(out.limitations);
                if let Some(e) = out.execution {
                    run.record(e);
                }
            }
        }
    }
    if cancelled > 0 {
        run.completeness.failed += cancelled;
        run.limitations
            .push("Remaining translation units cancelled".into());
    }
    let before = run.findings.len();
    run.findings = findings::correlate(run.findings, root);
    // Count findings actually collapsed into an identical one, not variant
    // reassignments: a reassigned finding with a different message stays.
    let merged = before - run.findings.len();
    if merged > 0 {
        run.limitations.push(format!(
            "{merged} repeated findings were merged into identical findings (same location, rule and message; included-file findings from units with identical compile configurations), {before} before merging and {} after; each merged finding lists every reporting unit log in native_references",
            run.findings.len()
        ));
    }
    run.complete = run.completeness.complete();
    if c.coding.c.is_some() || c.coding.cpp.is_some() {
        run.complete = false;
        run.limitations.push("Configured MISRA edition has only partial, independently unreviewed automated mappings and manual guidelines; guideline verification remains incomplete".into());
    }
    run.status = if !run.complete {
        Status::Incomplete
    } else if !run.findings.is_empty() {
        Status::Findings
    } else {
        Status::Passed
    };
    evidence::finish(root, c, &dir, run)
}
/// Compile configuration of a unit: everything except its own source file and
/// output path, so units differing only in which file they compile share it.
fn configuration_key(u: &discovery::Unit) -> String {
    let source = u.file.canonicalize().ok();
    let mut skip_next = false;
    let flags: Vec<&str> = u
        .arguments
        .iter()
        .filter(|a| {
            if std::mem::take(&mut skip_next) {
                return false;
            }
            if a.as_str() == "-o" {
                skip_next = true;
                return false;
            }
            let path = u.directory.join(a.as_str());
            !(a.starts_with("-o") || (source.is_some() && path.canonicalize().ok() == source))
        })
        .map(String::as_str)
        .collect();
    format!(
        "{}\0{}\0{}",
        u.directory.display(),
        u.compiler,
        flags.join("\0")
    )
}
enum Outcome {
    Unsupported,
    Analyzed(Box<Analyzed>),
}
#[derive(Default)]
struct Analyzed {
    failed: bool,
    findings: Vec<crate::model::Finding>,
    limitations: Vec<String>,
    execution: Option<crate::model::Execution>,
}
pub fn profile_check(profile: Option<&str>) -> Result<()> {
    if profile.is_some_and(|p| p != "misra-c-2012" && p != "misra-cpp-2023") {
        bail!("unknown MISRA profile")
    };
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    const COMPLETE: &str = "Enabled checks:\n  safety-prohibited-goto\n  safety-unsafe-library-call\n  safety-repeated-macro-parameter\n  port-hazard-type-punning\n  port-hazard-raw-record-io\n  port-hazard-bit-field\n  port-hazard-char-signedness\n  port-hazard-long-double\n  port-hazard-packing\n  port-hazard-aix-api\n  port-hazard-platform-conditional\n  port-hazard-integer-model\n  misra-c2012-rule-15-1\n";
    #[test]
    fn complete_module_has_no_missing_checks() {
        assert!(missing_module_checks(COMPLETE).is_empty());
    }
    #[test]
    fn stale_module_without_port_hazards_is_missing_all_nine() {
        // A module built before the port-hazard checks were added still
        // registers safety-* and misra-c2012-*, but no port-hazard-*.
        let stale = COMPLETE
            .lines()
            .filter(|l| !l.contains("port-hazard-"))
            .collect::<Vec<_>>()
            .join("\n");
        let missing = missing_module_checks(&stale);
        assert_eq!(
            missing
                .iter()
                .filter(|m| m.starts_with("port-hazard-"))
                .count(),
            9,
            "{missing:?}"
        );
        assert!(missing.iter().all(|m| m.starts_with("port-hazard-")));
    }
    #[test]
    fn empty_listing_is_missing_every_requested_check() {
        let missing = missing_module_checks("");
        assert!(missing.contains(&"safety-prohibited-goto".to_string()));
        assert!(missing.contains(&"port-hazard-long-double".to_string()));
        assert!(missing.contains(&"misra-c2012-*".to_string()));
    }
    #[test]
    fn missing_misra_family_is_reported_as_wildcard() {
        let listed = COMPLETE
            .lines()
            .filter(|l| !l.contains("misra-c2012-"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(missing_module_checks(&listed), ["misra-c2012-*"]);
    }
}
