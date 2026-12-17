# Review: packaging, i18n catalogs, CI and traceability tooling (M6 pre-implementation)

Reviewer: code-reviewer (static, read-only). Branch claude/m6-ux-interfaces-package. Scope: packaging/, scripts/, .github/workflows/ci.yml, locales/, tests/*.py, docs/traceability, docs/canon. Nothing was built or run except `python3 tests/test_package_sources.py` (OK) and `python3 tests/check_architecture.py` (OK, 17 packages). Not run here: check_traceability.py (it shells out to `cargo test --list`), cargo, Flatpak, Inno Setup, Windows, veraPDF.

## Summary

The i18n and traceability tooling is solid and fail-closed (fragment-per-feature catalogs, a Rust completeness test, a contract-driven matrix checker). The packaging layer is the weakest area: it is a development skeleton and FR-BUILD-02/03 gaps are larger than the M6 brief suggests. FR-I18N-05 is only half enforced by the CI step named for it. Two M5 carry-overs are already partly resolved in the tree, so the plan should re-baseline them before scheduling work.

## Findings

### Critical (must be addressed in the M6 plan)

**C1. CI "Translation catalogs" step checks syntax only; FR-I18N-05 completeness lives elsewhere and has holes.**
- .github/workflows/ci.yml:190-198 runs `msgfmt --check` per file. It does not fail on untranslated or fuzzy entries (no `--statistics` gate).
- Real completeness is the Rust test `the_catalogs_are_equivalent_and_cover_the_code` (apps/gui/src/i18n/mod.rs:~380, helpers 224-340). It catches: missing en/it/pot context, differing msgid, empty msgstr, wrong msgstr count, placeholder drift, duplicate context across fragments, contexts used in code but in no catalog. It does not catch: `#, fuzzy` entries (no "fuzzy" handling in i18n/*.rs), catalog entries no code uses (orphans), or a `msgstr` identical to `msgid` in Italian (copy-paste untranslated).
- The scan only walks apps/gui/src (contexts_in), so strings added under apps/cli, apps/mcp or crates are not covered, and FR-I18N-02's "no user-facing literal in domain or persistence" has no check at all.
- Fix: add a named CI step (e.g. "Catalog completeness (FR-I18N-05)") that runs the i18n test by name plus `msgattrib --only-fuzzy --no-obsolete` and `msgattrib --untranslated` and fails on non-empty output; extend the test with a fuzzy flag check and an orphan list. Name the test `fr_i18n_05_*` so the matrix row can cite it (see C3).

**C2. Packaged-install evidence cannot exist: no Flatpak job, no installer smoke test, no MC-01/MC-02 packaged gates.**
- ci.yml has no Flatpak build/lint job (grep: the only "flatpak" hit is the source-coverage step at ~line 173). The Windows job builds the installer (ci.yml:245-254) and uploads it but never installs, launches or uninstalls it. Run order: package.sh flatpak is never executed by CI.
- Matrix rule 4 (never PASS without a run) means these rows stay PARTIAL until a CI run exists; the jobs must be written blind, so keep them minimal and mark them `planned:ci-job:<name>` per the existing `_is_ci_job` convention (tests/check_traceability.py:292).
- Fix: add job `flatpak` (ubuntu-24.04: flatpak, flatpak-builder, elfutils, `cargo vendor --locked vendor`, `scripts/package.sh flatpak`, `flatpak build-bundle`, upload) and job `windows-install-smoke` (silent per-user install to a temp dir, run `wordlegger-cli --version`, silent uninstall, assert the data directory survives). Keep both `continue-on-error: false` but out of `needs:` for release gating until first green.

### Important (should fix)

**I1. Packaging artefacts are development-grade; FR-BUILD-02/03 requirements are unmet.**
- packaging/windows/wordlegger.iss:1-28: AppName "WordLegger (development)", no [Languages] (Italian default, FR-I18N-01), no VC++ runtime bundling (FR-BUILD-02 requires it; the MSVC build links the dynamic CRT unless `+crt-static` is set - verify in .cargo/config), no licence file (blocked by owner licence decision: mark not-releasable), no `[UninstallDelete]` policy statement (business data lives outside {app}, which is correct; state it and test it), no shortcut for CLI/MCP, no AppPublisher/AppVersion source of truth beyond Cargo.toml regex.
- packaging/flatpak/io.github.paolosantucci.WordLegger.json:11-16: finish-args are narrow (good) but there is no filesystem/portal strategy for the Business root and folder automation (FR-FILE, FR-TPL-18 portals), no `--talk-name` for notifications (FR-OTHER-05 desktop reminders; reminders via org.freedesktop.portal.Notification need no extra permission, confirm), no metainfo.xml, no icon, desktop entry lacks `Icon=`, `Comment=`, `StartupWMClass`, and no `MimeType`. flatpak-builder lint (`flatpak-builder-lint`) will fail on missing metainfo.
- sdk-extensions rust-stable is unpinned to the rust-toolchain.toml channel (comment in package.sh:36 says deliberate). Record the resulting version mismatch risk as NFR-08 evidence needed.
- Fix: mark both artefacts `not-releasable` in a header comment and in docs; add metainfo + icon only as placeholders flagged pending the licence/branding decision. Do not invent a licence string.

**I2. test_package_sources.py: the concat! issue is already worked around in source, but the test is still fragile.**
- Today the test passes: crates/backend-local/src/document_ports.rs:262-264 uses plain literals with a comment "the Flatpak source-coverage check cannot follow a path built with `concat!`". The M5 README entry ("fails on document_ports.rs") is stale; the plan should say "harden the test", not "fix a failure".
- Remaining weaknesses: INCLUDE regex (tests/test_package_sources.py:12) treats any non-literal first argument as "<computed include path>" and reports it missing; `concat!(env!("CARGO_MANIFEST_DIR"), "...")` and `include!`-less patterns would fail. RERUN regex ignores quoted paths with braces. It is Linux-only in CI (ci.yml:173) so the Windows-side tracked files are not checked (acceptable). `rglob` for directories passes untracked files only if they are in the allowlist: new top-level dirs (docs help content for FR-OTHER-06, new fixtures under tests/fixtures/*, new locales like `locales/*.mo`) must be added to list_flatpak_sources (scripts/package.sh:40-44) or the test fails.
- Fix: teach the extractor to join string literals inside `concat!(...)` (split on commas, accept only quoted literals, reject `env!` other than a documented allowlist) and add unit cases with fixture strings. This lets the i18n loader be generated with a macro (see I3) without tripping the test.

**I3. Catalog registration is triple-handwritten and will scale badly with M6's new fragments.**
- apps/gui/src/i18n/mod.rs:36-75 lists every fragment twice (ITALIAN, ENGLISH) with 19 `include_str!` lines each, plus a separate FEATURES list. Expect new fragments for grid, dashboard, calendar, knowledgebase, time, import/export, help, proposals, migration: each adds 3 files, 2 include lines and a FEATURES entry (shotgun surgery, but guarded: `every_fragment_on_disk_is_loaded` fails if one is missed - keep that guard).
- Fix: a small `macro_rules!` that takes the feature names once and emits both arrays plus FEATURES, using `include_str!(concat!(...))`; only do this after I2 lands. Alternative: leave as is and accept the churn (KISS); either is defensible, but do not do the macro first.
- The shared wordlegger.po (559 messages, 2256 lines) and 18 fragments mean a duplicate-context check across all of them exists (good). New fragments must use unique msgctxt prefixes; document in locales/README.md.

**I4. Traceability: 67 PLANNED rows are the M6 work list, and the contract requires evidence discipline.**
- Matrix status counts: PASS 37, PARTIAL 145, PLANNED 67, FAIL 1 (parsed from requirement-test-matrix.md). All M6 FRs in scope are PLANNED except FR-MCP-01, FR-CAP-01 (PARTIAL) and FR-I18N-04 (PARTIAL, native Italian review OQ-17 pending).
- Every row must keep `rust:` names that exist in `cargo test -- --list` (tests/check_traceability.py:_rust_errors) and, from M4 on, carry the row id in the test name (README line 22). Name tests `fr_ux_02_*`, `fr_prop_01_*`, etc. from the start.
- New CI jobs referenced as `planned:` must follow _is_ci_job; check the exact accepted spelling before writing rows (tests/check_traceability.py:279-300).
- FIN-FX-T06 and the import acceptance IDs follow the `ACCEPTANCE_ROW` pattern (traceability_contract.py:57): confirm the id exists in the product spec before citing.
- The FAIL row: identify it first (NFR-01 batch preview 500 jobs > 2 s per README). It is a pre-existing defect that blocks the NFR-01 grid evidence and should be triaged in wave 2, not carried silently.

**I5. UI canon revision for OQ-16/OQ-28 collides with the canon's ratified status and with ID ambiguity.**
- docs/canon/ui-design-bible.md header: v0.6 "RATIFIED" (2026-12-12); the original v0.5 is preserved as ui-design-bible-v0.5-ratified.md. Decision (3) says new canon text is awaiting ratification. Any M6 amendment must be a clearly marked, unratified section (suggest §14.6 "Proposed amendments, awaiting ratification") and must not alter the ratified body; otherwise the ratification record (§18) becomes false.
- In the LP spec (docs/specs/lp-20261207-wordlegger-mvp-spec.md:426) OQ-16 means "design-system crate grows from tokens.json/components.json" and the path cited there (docs/canon/mockup/) does not exist (actual: docs/canon/mockups/ with PNGs only). In docs/traceability/canon-coverage-matrix.md OQ-16 and OQ-28 are used for "canon not revised; M5 built with existing components". OQ-28 and OQ-29 are not defined in the LP spec. Resolve the numbering in the SP-spec (define the IDs) before writing rows against them.
- Five canon rows are PARTIAL "Close in M5" and overdue (lines 71, 78, 80, 81, 94 of canon-coverage-matrix.md): FILE-01, TPL-03/14, TPL-12/13 (OQ-28 issuer identity/validator in V32, component C55), TPL-06/OTHER-19, TPL-18. M6 adds more (UX-05 grid V40/V54, OTHER-17 calendar V45, OTHER-16 help V93, UX-04 clone). _closing_errors (check_traceability.py:406) enforces a Close-in milestone per PARTIAL row: update to M6/M7 deliberately, with the owner-decision flag kept.

### Suggestion

**S1.** scripts/package.sh `package_windows` on non-Windows exits 3 after listing files; fine, but ci.yml:245 duplicates the ISCC lookup in PowerShell. Call `scripts/package.sh windows` from the Windows job (git-bash) so one code path is tested.
**S2.** ci.yml: three full-length checkout/toolchain/sqlite pin blocks are duplicated between native and cross-restore (ci.yml:30-120 vs 262-335). Extract a composite action only if M6 adds a third job needing them (Rule of Three: the Flatpak and install-smoke jobs would be the 3rd/4th consumers, so it becomes worthwhile).
**S3.** ci.yml timeout is 150 minutes for native; adding MC perf/accessibility gates inside it will worsen this. Put new gates in separate jobs.
**S4.** locales/README.md says "Formatting services and native Italian review are later work." Update after M6 to list the review-pending state so a release cannot ship it unnoticed (FR-I18N-05: "missing string is a release defect"; NFR-06 needs native review).
**S5.** check_architecture.py hard-codes EXPECTED_INTERNAL and ALLOWED_EXTERNAL per crate (lines 9-60). New crates or dependencies (calendar, xlsx/CSV import such as `csv` already in wl-persistence, an xlsx writer, markdown renderer, TO3000 import in wl-migration, which has an empty allowed set) will fail until the tables and licence inventory (docs/traceability/licence-inventory.md, 372 lines) are updated in the same change. The check also bans tokio/rmcp etc. from pure crates.

## What was done well

- The i18n gate is genuinely strong: the seeded-defect test (`a_seeded_defective_catalog_fails`) proves the checker detects what it claims, and `every_fragment_on_disk_is_loaded` removes the "forgot to register" failure mode.
- check_architecture.py and check_traceability.py are self-tested (tests/test_check_*.py, ~1,170 lines) and fail closed on unknown values, blank cells and missing test names; this makes M6's evidence rules enforceable rather than aspirational.
- package.sh stages only tracked build inputs plus vendor/ and rejects symlinks, which protects private data and matches the AGENTS.md rule on private references.

## Verdict

APPROVE WITH NOTES for starting M6 (pre-implementation baseline; no code under review is defective today). Treat C1 and C2 as plan-blocking items for the packaging and i18n waves.

## Spec Inputs

### Components and files that will be affected
- Packaging: packaging/windows/wordlegger.iss; packaging/flatpak/*.json and *.desktop (add metainfo, icon placeholders); scripts/package.sh (list_flatpak_sources at lines 40-44; new inputs must be added here).
- CI: .github/workflows/ci.yml (new jobs: flatpak, windows-install-smoke, catalog-completeness, MC-01/MC-02 packaged gates, perf/accessibility scripts); container.yml is unaffected unless tools are added (AGENTS.md: container changes need CONTAINER.md in sync; veraPDF stays out).
- i18n: locales/{it,en}/LC_MESSAGES/fragments/*.po, locales/fragments/*.pot, locales/wordlegger.pot, apps/gui/src/i18n/mod.rs (lists at 36-75), locales/README.md.
- Tooling: tests/test_package_sources.py, tests/check_architecture.py (dependency tables, CLI/registry coverage), tests/check_traceability.py + traceability_contract.py (only if new ID formats or CI-job spellings are needed), docs/traceability/{requirement-test-matrix,canon-coverage-matrix,licence-inventory}.md and README.md.
- Canon: docs/canon/ui-design-bible.md (amendment section only), canon-coverage-matrix rows listed in I5.

### Patterns to follow (and anti-patterns to avoid)
- Follow: one fragment per feature with a unique msgctxt prefix in it, en and pot; `defects()`-style pure checkers with seeded-defect tests; tests named `fr_<area>_<nn>_*`; plain-literal `include_str!` unless I2 is fixed first; fail-closed status words (PASS only with a recorded run and commit).
- Avoid: marking MC rows PASS from unexecuted CI jobs; editing the ratified canon body; adding crates without updating ALLOWED_EXTERNAL and the licence inventory; `concat!` include paths before the staging test understands them; hard-coding "(development)" in shipped names without a not-releasable marker; relying on `msgfmt --check` as a completeness gate.

### Integration constraints
- Catalog loader: single text domain merged from shared catalog plus fragments; contexts are dotted lower-case names (`is_context`); both languages use plural rule `n != 1`; placeholders are named `{name}`; CLI/MCP machine names and error codes are not localized (locales/README.md).
- Flatpak: offline build with vendored crates and the staged-tree allowlist; four executables (wordlegger, -cli, -mcp, -render-worker) installed by name; the desktop file path is fixed in package.sh.
- Windows: Inno Setup built only on native windows-2022, per-user, ISCC located by PATH or `%ProgramFiles(x86)%\Inno Setup 6`; the version comes from the first `version =` in Cargo.toml.
- Traceability: matrix columns and status vocabulary are defined in tests/traceability_contract.py; PASS requires command, recorded commit and evidence; `planned:` cells may name unbuilt tests or CI jobs.
- Architecture: GUI/CLI/MCP depend only on wl-backend-api and wl-backend-local (EXPECTED_INTERNAL); no SQL or money formulas in adapters; render-worker depends on wl-documents only.

### Tech debt that blocks or complicates the feature
1. test_package_sources.py cannot follow `concat!` (I2); resolve before any macro-generated include or new asset directory.
2. FR-I18N-05 gate is split between a syntax-only CI step and a Rust test without fuzzy/orphan/CLI-MCP coverage (C1).
3. No Flatpak or installer-run CI job exists (C2), so every packaging claim stays PARTIAL; manifests lack metainfo/icon/VC runtime/Italian language (I1).
4. Stale M5 notes: the concat! failure and possibly the CLI command/sample gaps are described as open in docs/traceability/README.md although check_architecture.py currently passes and document_ports.rs already uses literals. Re-verify the 57 missing samples and 4 CLI commands against `check_conformance_samples` and the registry-vs-CLI test before sizing the work (I could not confirm where the "reports them" check lives).
5. Canon numbering ambiguity (OQ-16/28/29) and the ratified-versus-amended status (I5); five canon rows overdue.
6. One FAIL row (NFR-01 500-job batch preview over 2 s) predates M6 and bears on the grid thresholds (OQ-17, assumed).
7. Handwritten fragment registry (I3).

### Test coverage baseline
- Matrix: 37 PASS, 145 PARTIAL, 67 PLANNED, 1 FAIL (rows of requirement-test-matrix.md). Canon matrix: 81 COVERED, 17 PARTIAL, 33 NO-UI (131 rows).
- Tooling tests exist and pass in CI: tests/test_check_architecture.py (548 lines), tests/test_check_traceability.py (622 lines), test_package_sources.py (1 test, passes now, not run on Windows).
- i18n: 559 messages in the shared catalog plus 18 fragments, en and it line-identical in length (equivalence enforced by test); no Rust test names carry `fr_i18n_01/02/03/05` yet.
- Not evidenced and out of reach here: Flatpak build, installer install/uninstall, physical Windows 11, veraPDF (PDF/A-2u), AccessKit/Narrator/Orca, 200% scaling, frame timing, offline strace (NFR-04/05). Record as PARTIAL with the exact CI job that will produce evidence.
- Open blockers to record, not resolve: licence decision, native Italian review (OQ-17/NFR-06), canon ratification of M6 amendments.
