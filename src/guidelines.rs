//! Guideline registries: coding, safety and security guidelines described as
//! data (identifiers, our own short summaries and reviewed check mappings),
//! used to tag findings with guideline IDs and to follow legacy C/C++
//! findings to their Rust equivalents.
//!
//! Standards text is copyrighted: registries hold identifiers, original
//! summaries and links only. A mapping records our reading of a guideline and
//! never establishes compliance. Bundled registries cover openly published
//! sources (CWE, SEI CERT, the Safety-Critical Rust Coding Guidelines and the
//! ANSSI secure Rust guide); licensed editions (for example MISRA C:2025 or
//! MISRA C:2025 Addendum 6) are supplied by the project through
//! `coding.guideline_registries` from its own licensed copy.
use crate::{
    config::{Config, inside},
    model::Run,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Registries bundled with the toolkit, applied to every run.
pub const BUNDLED: [(&str, &str); 5] = [
    (
        "profiles/guidelines/cwe.yaml",
        include_str!("../profiles/guidelines/cwe.yaml"),
    ),
    (
        "profiles/guidelines/cert-c.yaml",
        include_str!("../profiles/guidelines/cert-c.yaml"),
    ),
    (
        "profiles/guidelines/scrc.yaml",
        include_str!("../profiles/guidelines/scrc.yaml"),
    ),
    (
        "profiles/guidelines/anssi-rust.yaml",
        include_str!("../profiles/guidelines/anssi-rust.yaml"),
    ),
    (
        "profiles/guidelines/port-carry.yaml",
        include_str!("../profiles/guidelines/port-carry.yaml"),
    ),
];

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    /// Tag prefix, for example `CWE`, `CERT-C`, `SCRC`, `ANSSI-RUST` or
    /// `MISRA-C:2025`.
    pub scheme: String,
    pub title: String,
    /// Where the identifiers come from: a URL and revision, or a licensed copy.
    pub source: String,
    /// Licence or reuse terms of the source, as understood by the reviewer.
    pub licence: String,
    /// True only when every guideline of the source is listed.
    pub inventory_complete: bool,
    pub review: MappingReview,
    #[serde(default)]
    pub guidelines: Vec<Guideline>,
    #[serde(default)]
    pub carry_across: Vec<Carry>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappingReview {
    pub reviewed_by: String,
    pub timestamp: String,
    pub basis: String,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    Partial,
    Manual,
    NotImplemented,
    NotApplicable,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guideline {
    pub id: String,
    /// Original short summary; never the guideline's own text.
    pub summary: String,
    #[serde(default)]
    pub category: Option<String>,
    pub coverage: Coverage,
    /// Tool check identifiers (clang-tidy checks, Clippy or rustc lints). A
    /// trailing `*` matches a prefix.
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub test_evidence: Vec<String>,
    /// Set while the mapping is our reading and has not been checked against
    /// the source text.
    #[serde(default)]
    pub verify: bool,
}
/// How a legacy C/C++ guideline or check carries across a port to Rust.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carry {
    /// Legacy guideline or check, for example `MISRA-C:2012:Rule 15.1`.
    pub legacy: String,
    /// C/C++ checks whose findings this record covers. When empty and the
    /// legacy guideline is a MISRA C:2012 guideline, the bundled profile's
    /// automated checks for that guideline are used.
    #[serde(default)]
    pub legacy_checks: Vec<String>,
    /// Rust guideline tags or Rust checks that take over the concern.
    #[serde(default)]
    pub rust: Vec<String>,
    /// Why the concern does not apply to Rust.
    #[serde(default)]
    pub not_applicable: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub verify: bool,
}

impl Registry {
    pub fn tag(&self, id: &str) -> String {
        if id.starts_with(&format!("{}-", self.scheme)) {
            id.to_string()
        } else {
            format!("{}:{id}", self.scheme)
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.scheme.is_empty() && !self.scheme.contains(char::is_whitespace),
            "registry scheme must be a non-empty token"
        );
        ensure!(
            !self.title.trim().is_empty()
                && !self.source.trim().is_empty()
                && !self.licence.trim().is_empty()
                && !self.review.reviewed_by.trim().is_empty()
                && !self.review.timestamp.trim().is_empty()
                && !self.review.basis.trim().is_empty(),
            "{}: registry needs title, source, licence and review record",
            self.scheme
        );
        ensure!(
            !self.guidelines.is_empty()
                || !self.carry_across.is_empty()
                || !self.inventory_complete,
            "{}: complete inventory has no guidelines",
            self.scheme
        );
        let mut ids = BTreeSet::new();
        for g in &self.guidelines {
            ensure!(
                !g.id.trim().is_empty() && ids.insert(&g.id),
                "{}: empty or duplicate guideline {}",
                self.scheme,
                g.id
            );
            ensure!(
                !g.summary.trim().is_empty(),
                "{}: guideline {} needs an original summary",
                self.scheme,
                g.id
            );
            match g.coverage {
                Coverage::Partial => ensure!(
                    !g.checks.is_empty() && !g.limitations.is_empty(),
                    "{}: partial guideline {} needs checks and limitations",
                    self.scheme,
                    g.id
                ),
                _ => ensure!(
                    g.checks.is_empty(),
                    "{}: guideline {} lists checks but is not partial",
                    self.scheme,
                    g.id
                ),
            }
            ensure!(
                g.checks.iter().all(|c| !c.is_empty()),
                "{}: empty check identifier",
                self.scheme
            );
        }
        for c in &self.carry_across {
            ensure!(
                !c.legacy.trim().is_empty(),
                "{}: carry-across record needs a legacy guideline",
                self.scheme
            );
            let not_applicable = c
                .not_applicable
                .as_deref()
                .is_some_and(|r| !r.trim().is_empty());
            ensure!(
                c.rust.is_empty() == not_applicable && c.not_applicable.is_some() == not_applicable,
                "{}: carry-across record for {} needs either Rust equivalents or a not-applicable reason",
                self.scheme,
                c.legacy
            );
        }
        Ok(())
    }
}

fn matches(pattern: &str, check: &str) -> bool {
    pattern == check
        || pattern
            .strip_suffix('*')
            .is_some_and(|prefix| check.starts_with(prefix))
}

/// Bundled registries followed by those the project configures.
pub fn load(root: &Path, c: &Config) -> Result<Vec<(String, Registry)>> {
    let mut out = Vec::new();
    for (name, text) in BUNDLED {
        let r: Registry =
            serde_yaml::from_str(text).with_context(|| format!("bundled registry {name}"))?;
        out.push((name.to_string(), r));
    }
    for path in &c.coding.guideline_registries {
        let data = crate::config::read_bounded(&inside(root, path)?, 4 * 1024 * 1024)?;
        let r: Registry = serde_yaml::from_slice(&data)
            .with_context(|| format!("guideline registry {}", path.display()))?;
        for g in &r.guidelines {
            for evidence in &g.test_evidence {
                inside(root, Path::new(evidence))?;
            }
        }
        out.push((path.display().to_string(), r));
    }
    let mut schemes = BTreeSet::new();
    for (name, r) in &out {
        r.validate().with_context(|| name.clone())?;
        ensure!(
            r.guidelines.is_empty() || schemes.insert(r.scheme.clone()),
            "{name}: guideline scheme {} is defined twice",
            r.scheme
        );
    }
    Ok(out)
}

/// Guideline tags for each check, from every loaded registry.
pub fn tags_for(registries: &[(String, Registry)], check: &str) -> Vec<String> {
    let mut tags = BTreeSet::new();
    for (_, r) in registries {
        for g in &r.guidelines {
            if g.checks.iter().any(|p| matches(p, check)) {
                tags.insert(r.tag(&g.id));
            }
        }
    }
    tags.into_iter().collect()
}

fn legacy_checks(carry: &Carry) -> Vec<String> {
    if !carry.legacy_checks.is_empty() {
        return carry.legacy_checks.clone();
    }
    carry
        .legacy
        .strip_prefix("MISRA-C:2012:")
        .map(crate::misra::c2012_checks)
        .unwrap_or_default()
}

fn is_rust(tool: &str) -> bool {
    matches!(
        tool,
        "clippy" | "rustc" | "kani" | "verus" | "esbmc" | "lean"
    ) || tool.starts_with("rust")
}

/// Tag findings with guideline IDs and, for C/C++ findings, describe how each
/// carries across to Rust. Returns the carry-across record for the run.
pub fn annotate(registries: &[(String, Registry)], run: &mut Run) -> Value {
    for f in &mut run.findings {
        f.tags = tags_for(registries, &f.rule_id);
    }
    let carries: Vec<(&Registry, &Carry, Vec<String>)> = registries
        .iter()
        .flat_map(|(_, r)| r.carry_across.iter().map(move |c| (r, c, legacy_checks(c))))
        .collect();
    let mut entries = Vec::new();
    let mut by_status: BTreeMap<&str, usize> = BTreeMap::new();
    for f in run.findings.iter().filter(|f| !is_rust(&f.tool)) {
        let mapped: Vec<_> = carries
            .iter()
            .filter(|(_, _, checks)| checks.iter().any(|p| matches(p, &f.rule_id)))
            .map(|(r, c, _)| {
                json!({"registry":r.scheme,"legacy":c.legacy,"rust":c.rust,"not_applicable":c.not_applicable,"note":c.note,"verify":c.verify})
            })
            .collect();
        let status = if mapped.is_empty() {
            "unmapped"
        } else if mapped.iter().all(|m| !m["not_applicable"].is_null()) {
            "not_applicable"
        } else {
            "mapped"
        };
        *by_status.entry(status).or_default() += 1;
        entries.push(json!({"finding":f.id,"rule_id":f.rule_id,"file":f.file,"line":f.line,"status":status,"carry_across":mapped}));
    }
    json!({"status":"draft_for_human_review","registries":registries.iter().map(|(name, r)| json!({"name":name,"scheme":r.scheme,"carry_across":r.carry_across.len()})).collect::<Vec<_>>(),"by_status":by_status,"findings":entries,"note":"Carry-across records are reviewed readings of how a legacy concern maps to Rust; they do not establish that the Rust code meets any guideline."})
}

/// Inventory and coverage of every loaded registry, for review.
pub fn inventory(registries: &[(String, Registry)]) -> Value {
    let list: Vec<_> = registries
        .iter()
        .map(|(name, r)| {
            let mut by_coverage: BTreeMap<String, usize> = BTreeMap::new();
            for g in &r.guidelines {
                *by_coverage
                    .entry(serde_json::to_value(g.coverage).unwrap().as_str().unwrap().to_string())
                    .or_default() += 1;
            }
            json!({"name":name,"scheme":r.scheme,"title":r.title,"source":r.source,"licence":r.licence,"inventory_complete":r.inventory_complete,"review":r.review,"guidelines":r.guidelines.len(),"by_coverage":by_coverage,"to_verify":r.guidelines.iter().filter(|g| g.verify).count() + r.carry_across.iter().filter(|c| c.verify).count(),"carry_across":r.carry_across.len()})
        })
        .collect();
    json!({"registries":list,"compliance":"not_established; mappings are partial readings awaiting independent review"})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bundled() -> Vec<(String, Registry)> {
        BUNDLED
            .iter()
            .map(|(n, t)| (n.to_string(), serde_yaml::from_str(t).unwrap()))
            .collect()
    }
    #[test]
    fn bundled_registries_validate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (name, r) in bundled() {
            r.validate().unwrap();
            assert!(
                r.review.reviewed_by.contains("independent review pending"),
                "{name}"
            );
            for g in &r.guidelines {
                for path in &g.test_evidence {
                    assert!(root.join(path).is_file(), "{name}: {path}");
                }
                // Every partial mapping cites fixtures that exercise one of its checks.
                if g.coverage == Coverage::Partial {
                    assert!(!g.test_evidence.is_empty(), "{name}: {}", g.id);
                    let text: String = g
                        .test_evidence
                        .iter()
                        .map(|p| std::fs::read_to_string(root.join(p)).unwrap())
                        .collect();
                    assert!(
                        g.checks
                            .iter()
                            .any(|c| text.contains(c.trim_end_matches('*'))),
                        "{name}: {} evidence does not name its checks",
                        g.id
                    );
                }
            }
        }
    }
    #[test]
    fn scrc_registry_matches_upstream_inventory() {
        let r: Registry = serde_yaml::from_str(BUNDLED[2].1).unwrap();
        assert_eq!(r.scheme, "SCRC");
        assert!(r.guidelines.iter().all(|g| g.id.starts_with("gui_")));
        assert_eq!(r.guidelines.len(), 25);
    }
    #[test]
    fn tags_and_prefix_patterns() {
        let r = bundled();
        assert_eq!(
            tags_for(&r, "safety-unsafe-library-call"),
            ["CERT-C:MSC24-C", "CWE-242"]
        );
        assert!(
            tags_for(&r, "clippy::arithmetic_side_effects")
                .contains(&"ANSSI-RUST:LANG-ARITH".to_string())
        );
        assert!(tags_for(&r, "port-hazard-type-punning").contains(&"CWE-198".to_string()));
        assert!(tags_for(&r, "no-such-check").is_empty());
    }
    #[test]
    fn invalid_registries_are_rejected() {
        let base = "scheme: X\ntitle: t\nsource: s\nlicence: l\ninventory_complete: false\nreview: {reviewed_by: r, timestamp: t, basis: b}\n";
        let ok: Registry = serde_yaml::from_str(&format!(
            "{base}guidelines: [{{id: A, summary: s, coverage: manual}}]"
        ))
        .unwrap();
        ok.validate().unwrap();
        for bad in [
            "guidelines: [{id: A, summary: s, coverage: partial, checks: [c]}]",
            "guidelines: [{id: A, summary: s, coverage: manual, checks: [c]}]",
            "guidelines: [{id: A, summary: s, coverage: manual}, {id: A, summary: s, coverage: manual}]",
            "guidelines: [{id: A, summary: '', coverage: manual}]",
            "carry_across: [{legacy: L}]",
            "carry_across: [{legacy: L, rust: [x], not_applicable: because}]",
            "carry_across: [{legacy: L, not_applicable: ' '}]",
        ] {
            let r: Registry = serde_yaml::from_str(&format!("{base}{bad}")).unwrap();
            assert!(r.validate().is_err(), "{bad}");
        }
        assert!(serde_yaml::from_str::<Registry>(&format!("{base}text: copied")).is_err());
    }
    #[test]
    fn legacy_misra_findings_follow_to_rust() {
        let mut r = bundled();
        r.push((
            "project.yaml".into(),
            serde_yaml::from_str("scheme: MISRA-C-ADD6\ntitle: t\nsource: s\nlicence: l\ninventory_complete: false\nreview: {reviewed_by: r, timestamp: t, basis: b}\ncarry_across:\n  - {legacy: 'MISRA-C:2012:Rule 15.1', not_applicable: 'reason'}\n").unwrap(),
        ));
        let finding = |rule: &str, tool: &str| {
            serde_json::from_value::<crate::model::Finding>(json!({"id":rule,"tool":tool,"rule_id":rule,"file":"a.c","line":1,"column":1,"severity":"warning","message":"m","build_variant":"V","outcome":"DIAGNOSTIC","native_references":[]})).unwrap()
        };
        let mut run: Run = serde_json::from_value(json!({"schema_version":1,"id":"RUN-1","operation":"scan","project":"p","status":"findings","complete":true,"completeness":{"total":0,"analyzed":0,"failed":0,"excluded":0,"unsupported":0,"build_variants":[]},"started_unix_ms":0,"completed_unix_ms":0,"inputs":{},"executions":[],"findings":[],"limitations":[],"git":null})).unwrap();
        run.findings = vec![
            finding("misra-c2012-rule-15-1", "clang-tidy-19"),
            finding("port-hazard-char-signedness", "clang-tidy-19"),
            finding("clang-analyzer-core.NullDereference", "clang-tidy-19"),
            finding("clippy::unwrap_used", "clippy"),
        ];
        let carry = annotate(&r, &mut run);
        let status: Vec<_> = carry["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["status"].as_str().unwrap())
            .collect();
        assert_eq!(status, ["not_applicable", "mapped", "unmapped"]);
        assert!(
            run.findings[3]
                .tags
                .contains(&"ANSSI-RUST:LANG-LIMIT-PANIC".to_string())
        );
    }
}
