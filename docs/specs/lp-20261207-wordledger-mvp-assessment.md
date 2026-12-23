# [LP-ASSESS] WordLedger MVP — current bootstrap vs product spec v0.18

```yaml
# metadata
project: wordledger
request_type: feature
assessed_modules: 4
```

**Date**: 2026-12-07
**Author**: orchestrator (direct read-only assessment)
**Initiative**: "Implement the WordLedger MVP specified in `docs/wordledger-product-spec-v0.18.md`"

> **Method note.** This assessment was performed directly by the orchestrator by reading the workspace, not by the three parallel `code-reviewer` agents the long-plan protocol prefers. The environment restarted repeatedly during the session and each delegated assessment either could not persist its artifact (subagents run read-only here) or was lost with the shutdown. The findings below are therefore first-hand and verifiable against the listed files. They should be re-validated by a fresh review before any milestone freeze.

---

> **Addendum, 2026-12-12.** The Phase 0 "no-go" statements below are out of date: the owner accepted Phase 0 with limitations on 2026-12-07. Commits since then change only the development container and its tooling, so the code findings were not re-derived.

---

## Module: workspace, crates and boundaries

**Path**: `/` (`Cargo.toml`, `crates/*`, `apps/*`, `tests/check_architecture.py`)

### Findings

The workspace is a genuine walking skeleton, not a mock-up. It has a locked dependency graph (`Cargo.lock`, 165 KB), a pinned toolchain, four executables and eleven library crates with a CI-enforced dependency-direction check. `docs/ARCHITECTURE.md` accurately describes the composition root and the two-database split.

What exists and is real:

- `wl-domain`: access modes, interfaces, `Capability`, `DemoRecord`, `PolicyRecord`, checked increment. No money, no entities, no identifiers.
- `wl-backend-api`: the `Backend` trait plus a separate `PolicyAdmin` trait. Caller identity is deliberately not a request parameter. Four stable error variants.
- `wl-backend-local`: binds an adapter to an interface identity and composes application, policy, persistence and platform paths; includes process-level tests.
- `wl-application`: a single `DemoService` that delegates to persistence.
- `wl-persistence`: WAL enforcement, `synchronous=FULL`, foreign keys, busy timeout, optimistic revision CAS, first-run race safety, `STRICT` tables, explicit refusal of a non-WAL store. This is production-grade shape at a one-table scale.
- `wl-authorization`: policy SQL, rollback-journal guard, revision history, fail-closed reads.
- `wl-documents`: the render-worker protocol and process boundary.
- `wl-platform`: development-only data directory with a constrained named profile.
- `wl-backup`, `wl-migration`, `wl-design-system`: two-line placeholder crates.

### Affected files

- `Cargo.toml` — workspace members `apps/*`, `crates/*`; pinned egui/typst/rusqlite/rmcp versions.
- `crates/domain/src/lib.rs` — the entire domain vocabulary today.
- `crates/backend-api/src/lib.rs` — the contract that every later milestone must extend.
- `crates/persistence/src/lib.rs` — connection policy and migration/version handling to generalise.
- `crates/authorization/src/lib.rs` — policy store and guard to extend for AUTH-01–05.
- `crates/backup/src/lib.rs`, `crates/migration/src/lib.rs`, `crates/design-system/src/lib.rs` — empty boundaries.
- `tests/check_architecture.py` — dependency-graph guard.

### Risks

- The `Backend` trait exposes only two demo methods; every real capability in §10.10 must be added without letting adapters bypass the boundary.
- `SCHEMA_VERSION = 1` is a hard-coded constant with a single `demo` table and no migration runner. DATA-01 requires versioned, forward-only migrations with a pre-migration verified backup.
- The persistence layer opens a connection per call; there is no pool, no transaction-owning service and no maintenance lock. That is fine for a counter and insufficient for GUI/CLI/MCP concurrency at 100k rows.

### Tech debt

- No migration runner, no schema checksum table, no rollback path.
- No fixture generator, manifest or oracle harness (FR-TEST in v0.18 has no implementation).
- No money type at all — not even the `rust_decimal` dependency the product spec assumes.

---

## Module: GUI, CLI, MCP and render worker

**Path**: `apps/*`

### Findings

- `apps/gui` (796 lines) is a real egui/eframe application: synthetic record view, revision-checked increment, and a Preferences surface with two independent three-option policy selectors. It calls the backend directly for business reads/writes and `PolicyAdmin` for policy. It performs short synchronous operations on the UI thread — acknowledged in `docs/BOOTSTRAP.md` as pre-production.
- `apps/cli` (53 lines) parses `demo show` / `demo increment`, emits one JSON record on stdout, stable error identifiers on stderr and the documented exit codes.
- `apps/mcp` (218 lines) is a real stdio server using `rmcp`, advertising `read_demo` and `increment_demo`, re-checking policy on every call, refusing startup when disabled.
- `apps/render-worker` (302 lines) reads a bounded JSON request, compiles one fixed bundled Typst template inside a virtual file system and writes PDF bytes to stdout. It does not link application, persistence or authorization crates.

### Affected files

- `apps/gui/src/main.rs` — synchronous backend calls on the UI thread; no grid, no forms, no documents UI.
- `apps/cli/src/main.rs` — two demo commands; no catalogue.
- `apps/mcp/src/main.rs` — two tools; no field allowlists, no Action Proposals.
- `apps/render-worker/src/main.rs` — fixed template, no PDF/A, no preview raster, no cancellation protocol.

### Risks

- The GUI's synchronous calls will not satisfy UX-05 (100k-row grid) or the "expensive work off the UI event loop" requirement in GUI-TECH-01.
- MCP has no capability registry, no per-field allowlist and no Action Proposal support; §10.10–10.14 are entirely unimplemented.
- The worker has no resource bounds, no restricted-package policy and no independent PDF/A validation; TPL-15 and TPL-12 are unimplemented.

### Tech debt

- No i18n infrastructure: `locales/` is a README, and labels are inline in the GUI.
- No design-system crate content; styling is ad hoc in the GUI.
- No process-level tests for GUI or worker cancellation.

---

## Module: requirements, canon and validation evidence

**Path**: `docs/`, `docs/canon/`, `docs/PHASE-0-VALIDATION.md`

### Findings

- `docs/wordledger-product-spec-v0.18.md` is authoritative and detailed (881 lines): egui + wgpu, unencrypted SQLite for MVP, SQLCipher + Option B deferred together, FIN-06–11, TPL-01–20, AUTH/ARCH-06–09, CAP/PROP, BUILD/TEST/DIST, WF three modes, FILE managed/linked, OTHER-01–20.
- `docs/PHASE-0-VALIDATION.md` records real evidence with per-area status. Readiness is **no-go** with three named gaps: clean Windows 11 install + VC++ runtime, spoken screen-reader behaviour, native-Windows idle CPU. Wine idle CPU fails (≈55 % of a core).
- `docs/canon/ui-design-bible.md` plus `docs/canon/mockup/` (tokens.json, components.json, views.json, seven PNGs including an Italian job editor) exist and are egui-era. They are a design input; no DS gate evidence is recorded in the repository.
- There are **no** LP or SP documents in this tree. `docs/specs/` and `docs/plans/` do not exist.

### Affected files

- `docs/wordledger-product-spec-v0.18.md` — requirements source.
- `docs/PHASE-0-VALIDATION.md` — the only acceptance evidence ledger.
- `docs/canon/ui-design-bible.md`, `docs/canon/mockup/*` — design canon and tokens.
- `docs/BOOTSTRAP.md` — explicit limitations list.
- `AGENTS.md` — development rules, status discipline.

### Risks

- Phase 0 is not closed; treating the skeleton as "done" would violate the project's own gate discipline.
- The canon is not traceable to v0.18 requirements (no coverage matrix), and the security/access screens in it predate the AUTH/PROP requirements.
- No requirement-to-test matrix exists, so MVP acceptance (v0.18 §12.3) has no scaffolding.

### Tech debt

- No `STATUS.yaml` history in this tree before this session; no plan archive.
- No licence decision, which blocks distribution (DIST-01/02).

---

## Module: delivery, packaging and CI

**Path**: `.github/workflows`, `packaging/`, `scripts/`

### Findings

- CI runs native Linux and native Windows jobs; `docs/PHASE-0-VALIDATION.md` records a passing hosted run and local `actionlint`/`shellcheck`.
- Packaging exists for Flatpak and Windows (Inno Setup); both install and run locally and under Wine, per the ledger.
- The Windows canonical release path (BUILD-06) is not yet the source of the tested artifacts; cross-compiled development executables are not release artifacts.

### Risks

- The final MVP gate requires a **physical Windows 11** machine; no VM is permitted. Availability is an owner dependency.
- Two `quick-xml` advisories remain through Typst citation parsing; acceptable only while the worker template stays fixed.

---

## Spec Inputs

### Affected files (consolidated)

| Module | File | Relevance |
|--------|------|-----------|
| workspace | `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | Pinned egui/eframe/wgpu, rusqlite, typst, rmcp; the baseline every milestone extends |
| workspace | `crates/backend-api/src/lib.rs` | The typed contract; grows to the §10.10 operation catalogue |
| workspace | `crates/persistence/src/lib.rs` | WAL/durability/version policy; needs a real migration runner |
| workspace | `crates/authorization/src/lib.rs` | Policy store and guard; AUTH-01–05 target |
| workspace | `crates/domain/src/lib.rs` | Only access modes and a demo record; needs money, entities, capabilities |
| workspace | `crates/{backup,migration,design-system}/src/lib.rs` | Empty boundaries to implement |
| apps | `apps/gui/src/main.rs` | Synchronous UI; no grid, forms, documents |
| apps | `apps/cli/src/main.rs`, `apps/mcp/src/main.rs` | Two demo operations each; catalogue absent |
| apps | `apps/render-worker/src/main.rs` | Fixed template; no PDF/A, preview, bounds |
| docs | `docs/wordledger-product-spec-v0.18.md` | Authoritative requirements |
| docs | `docs/PHASE-0-VALIDATION.md` | Gate ledger; accepted with limitations 2026-12-07 |
| docs | `docs/canon/ui-design-bible.md`, `docs/canon/mockup/*` | Design input and tokens |
| docs | `docs/BOOTSTRAP.md`, `AGENTS.md` | Known limitations and development rules |

### Key risks (consolidated)

| ID | Risk | Source module | Severity |
|----|------|---------------|----------|
| AR-01 | The accepted Phase 0 baseline could be read as evidence for MVP requirements | requirements | Medium |
| AR-02 | No money/FX/tax primitives; FIN-06–11 are the hardest requirements and have no foundation | workspace | High |
| AR-03 | Persistence has no migration runner or maintenance lock; DATA-01/BAK-09 unachievable as-is | workspace | High |
| AR-04 | The GUI performs synchronous backend calls and has no grid; UX-05 and GUI-TECH-01 fail at scale | apps | High |
| AR-05 | MCP exposes two tools with no capability registry, field allowlists or Action Proposals | apps | High |
| AR-06 | The render worker has no resource bounds or PDF/A validation; TPL-12/15 unimplemented | apps | High |
| AR-07 | No i18n infrastructure despite Italian-first being a release gate | apps | High |
| AR-08 | Canon has no v0.18 coverage matrix; security/access screens predate AUTH/PROP | requirements | Medium |
| AR-09 | No fixture generator/manifest/oracle harness; correctness claims would be unverifiable | workspace | High |
| AR-10 | Physical Windows 11 acceptance is owner-gated and cannot be automated | delivery | High |
| AR-11 | Source licence undecided; blocks distribution and SBOM claims | delivery | Medium |
| AR-12 | Two quick-xml advisories via Typst; fixed-template mitigation must hold | delivery | Low |

### Tech debt (prioritized)

| Priority | Item | Module | Rationale |
|----------|------|--------|-----------|
| 1 | Money/FX/tax/credit model + injected clock + property tests | domain | Blocks schema freeze and every financial milestone |
| 2 | Migration runner with checksums, forward-only upgrade, pre-migration backup | persistence | DATA-01 prerequisite |
| 3 | Fixture generator + manifest + `check` oracle + diagnostics CLI | workspace | Makes every later claim machine-checkable |
| 4 | Maintenance lock + staged publication + crash tests | persistence | BAK-09/DATA-03 |
| 5 | Backend catalogue: capabilities, field allowlists, revisions, idempotency | backend-api | CAP-01–04; unblocks CLI/MCP |
| 6 | i18n pipeline (catalogs, extraction, completeness CI) | apps/gui | I18N-01–05 |
| 7 | Async executor + paged grid model | apps/gui | UX-05/GUI-TECH-01 |
| 8 | Worker bounds, restricted World, PDF/A validation | apps/render-worker | TPL-12/15 |
| 9 | Canon coverage matrix against v0.18 | docs/canon | Design traceability |
| 10 | Licence decision and SBOM | delivery | DIST-01/02 |

### Integration points

- GUI/CLI/MCP ↔ `backend-api` ↔ `backend-local` ↔ application/persistence/authorization (ARCH-06–09).
- Render worker ↔ documents service over a bounded private protocol (TPL-02).
- Backup ↔ SQLite Backup API + ZIP + `age` (BAK-06/09).
- Migration ↔ CSV export and owner-assisted MDF/BAK procedure (MIG-01).
- Localization ↔ gettext catalogs for GUI labels, CLI/MCP diagnostics (I18N).
- Packaging ↔ Inno Setup and Flatpak from the same commit (BUILD-06/DIST-01).

### Proposed scope boundaries

- **In scope**: the whole MVP in v0.18 §1.1, sequenced by §12 steps 1–7; starting from the existing skeleton rather than rebuilding it.
- **Out of scope**: SQLCipher and the isolated local service (Option B) — first post-MVP security release; CAT, SYNC, COUNT, REP, CLOUD, CUSTOM; FatturaPA/SDI; multi-business.
- **Gated on owner input**: physical Windows 11 machine, sanitized TO3000 5D dataset, native Italian review, source licence, canon ratification.
