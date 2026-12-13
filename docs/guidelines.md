# Guideline registries, finding tags and Rust carry-across

Safety, coding and security standards are described as data, not code. A
guideline registry lists a source's guideline identifiers, short summaries and
the tool checks that give partial evidence for each, together with how legacy
C/C++ concerns carry across to Rust. Findings are tagged with the guideline
IDs their check maps to, and a run's `guideline-carry.json` follows each C/C++
finding to its Rust equivalent or records why it does not apply.

**Licensing.** Standards text is copyrighted. Registries hold identifiers, our
own short summaries and links; never reproduced clauses or tables. Titles are
reused only where the source's licence allows it (SCRC: MIT OR Apache-2.0;
ANSSI: Licence Ouverte 2.0), with attribution. Statements about what a
standard requires are our reading and are marked `verify: true` until checked
against the source text. Nothing in a registry, tag or carry-across record
establishes compliance.

## Bundled registries

| File | Scheme (tag prefix) | Source | Inventory | Mapped |
| --- | --- | --- | --- | --- |
| `profiles/guidelines/cwe.yaml` | `CWE` (tags such as `CWE-476`) | MITRE CWE list | Selected entries | 14 entries, toolkit, analyzer, port-hazard and Clippy checks |
| `profiles/guidelines/cert-c.yaml` | `CERT-C` | SEI CERT C Coding Standard | Selected rules | 11 rules, all `verify` |
| `profiles/guidelines/scrc.yaml` | `SCRC` | Safety-Critical Rust Coding Guidelines, commit `e88b43a` | All 25 upstream guidelines (two upstream example placeholders omitted) | 6 partial (Clippy), 19 manual |
| `profiles/guidelines/anssi-rust.yaml` | `ANSSI-RUST` | ANSSI secure Rust guide, commit `3f9e2e2` | All 61 rules and recommendations | 7 partial (Clippy, rustc), 54 manual |
| `profiles/guidelines/port-carry.yaml` | `SAFETY-PORT` | This toolkit | Carry-across only | 10 toolkit and port-hazard checks |

Every mapping records `reviewed_by: Implementation author (AI-assisted);
independent review pending`. `safety guidelines --path <project>` prints every
loaded registry with its coverage counts and the number of entries still
marked `verify`.

Test evidence:

- C/C++ mappings cite the MISRA, policy and port-hazard known-answer fixtures
  that exercise the mapped check.
- Rust mappings cite `tests/fixtures/rust-guidelines`, run by the
  `rust_guidelines` Cargo test with the installed Clippy. Every line marked
  `EXPECT:` must receive exactly the listed lints and no other line any, and
  every Clippy or rustc lint a bundled registry maps must appear in the
  fixture. The SCRC guidelines are tied to the Ferrocene Language
  Specification (`fls` identifiers upstream); our mappings are to lints, not
  to FLS paragraphs.

## Finding tags

Every run finishes by loading the bundled registries and any listed under
`coding.guideline_registries`, then sets each finding's `tags` to the
guideline IDs whose `checks` match its `rule_id` (a trailing `*` matches a
prefix) and whose `message_contains` substrings, if any, all occur in the
finding's message. That narrowing matters when one check reports different
callees: `safety-unsafe-library-call` reports both `gets` and `longjmp`, but
only a message naming `gets` is tagged `CERT-C:MSC24-C` or `CWE-242`; a
`longjmp` finding gets neither. Tags appear in `findings.json`, SARIF
`properties.tags` and MCP finding records. A registry that fails validation leaves the run
`incomplete` with the reason in `limitations`; it never silently drops tags.

Rust findings imported through `safety rust import` (for example Clippy's
`clippy::unwrap_used`) are tagged the same way, so `unsafe` blocks, panics,
arithmetic side effects and lint-visible suppressions are reported against the
SCRC and ANSSI identifiers.

## Carry-across from C/C++ to Rust

A registry's `carry_across` records say how a legacy guideline or check maps to
Rust: either `rust` (guideline tags or Rust checks that take over the concern)
or `not_applicable` with a reason, never both. `legacy_checks` lists the C/C++
checks whose findings the record covers; for a `MISRA-C:2012:<guideline>`
legacy ID with no `legacy_checks`, the bundled MISRA C:2012 profile's
`automated_checks` for that guideline are used.

For every legacy C/C++ finding (a clang-tidy diagnostic),
`guideline-carry.json` records `mapped`, `not_applicable` or `unmapped` with
the matching records. Rust findings, traceability gaps and structural
coverage findings are not legacy C/C++ diagnostics and are not inventoried
there. Unmapped C/C++ findings stay visible: the port plan must decide them.

## Project-supplied registries (licensed editions)

Licensed editions cannot be bundled. A project that holds a licence writes its
own registry from its copy and lists it:

```yaml
coding:
  guideline_registries:
    - assurance/misra-c-2025.yaml
    - assurance/misra-c-2025-add6.yaml
```

Paths are relative to the project; any `test_evidence` paths must exist in the
project. A project registry may not reuse a scheme that already defines
guidelines. A registry path under the configured evidence directory
(`evidence.directory`, default `.safety/runs`) or under a top-level `.git/`
directory is rejected: both are excluded from input fingerprinting, so a
registry there would escape the input-stability check. Templates are in
`examples/guideline-registries/`.

| Source | Status here | How to add it |
| --- | --- | --- |
| MISRA C:2025 | Not bundled: needs a licensed copy | Registry with scheme `MISRA-C:2025`; map each guideline to existing `misra-c2012-*` checks where the 2012-edition check still fits, and say in `limitations` where the 2025 edition differs |
| MISRA C++:2023 | Inventory in `profiles/misra-cpp-2023.yaml` still empty: needs a licensed copy | Supply the inventory through `coding.registries` (MISRA edition registry); map clang-tidy checks where they fit |
| AUTOSAR C++14 | Not bundled | Registry with scheme `AUTOSAR-CPP14` for projects that still cite these rule IDs |
| SEI CERT C++ | Not bundled | Registry with scheme `CERT-CPP` |
| MISRA C:2025 Addendum 6 (Rust) | Not bundled: needs a licensed copy | Registry with `carry_across` records from `MISRA-C:2012:<guideline>` (or `MISRA-C:2025:<guideline>` with `legacy_checks`) to Rust tags or a not-applicable reason |
| SAE JA1020 (Rust in critical systems) | Not bundled: needs a purchased copy | Registry with scheme `SAE-JA1020` [verify contents against the purchased text] |
| ISO/IEC TS 17961, ISO/IEC 24772 | Not bundled | Reporting-view registries mapping identifiers to existing checks, guided by published coverage addenda [verify licence terms] |

## Not yet implemented

- Toolchain qualification provenance (for example whether a Rust build used
  Ferrocene and which certificate scope applies) is not yet recorded by
  `safety rust import` [verify current certificates].
- Rust MC/DC coverage import waits on the Rust project's safety-critical
  coverage work; see [Rust roadmap](rust-roadmap.md).
- Dedicated `unsafe`, panic and suppression inventories (Rust roadmap section
  6.4) are not built; the corresponding lints are tagged when imported.
