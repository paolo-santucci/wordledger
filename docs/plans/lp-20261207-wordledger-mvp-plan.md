# [LP-PLAN] WordLedger MVP — implementation of product spec v0.18

```yaml
# metadata
project: wordledger
version: 1.1.0
supersedes: "lp-20261128-wordledger-product-spec-v0-6-plan.md (GTK4-era, archived in wordledger_old/)"
context-priority: high
```

**Date**: 2026-12-07 (revised 2026-12-12)
**Author**: orchestrator (lp-planner protocol)
**Status**: active
**Spec ref**: `docs/specs/lp-20261207-wordledger-mvp-spec.md`

---

## 1. Context

WordLedger has a validated walking skeleton and a complete requirements document (v0.18) but almost none of the product. This plan sequences the MVP into seven evidence-bearing milestones matching v0.18 §12 steps 1–7, starting from the accepted Phase 0 skeleton rather than rebuilding it. Detail lives in the spec; this plan exists to order the work, name the gates and keep scope from drifting.

---

## 2. Key Decisions

| Decision | Rationale | Implication |
|----------|-----------|-------------|
| Traceability first (M1) | Phase 0 is accepted; the missing piece is a requirement-to-test and canon coverage matrix | M1 is short and needs no owner input |
| Money/FX primitives before any entity schema | FIN-06–11 shape every financial table; a later change is a rewrite | M2 delivers the money module, clock and property tests before M3 entities |
| Fixture harness in M2 | Every later correctness claim needs a machine-checkable oracle | M3–M7 tests cite manifest values, not ad hoc data |
| Capability registry in M3, full catalogue in M6 | CLI/MCP cannot be retrofitted safely after business operations exist | Backend operations are classified as they are created |
| Documents (M5) after finance (M4) | Issued documents render authoritative values; building them earlier would encode placeholders | TPL work starts only when FIN-01–14 are stable |
| Packaging and i18n completion in M6, not earlier | Both depend on the full surface | No release-candidate claims before M6 |
| Physical Windows 11 gate at M7 only | v0.18 §12 reserves native desktop acceptance for the final release candidate | Late platform-defect risk is accepted explicitly; known critical defects are not |
| One SP-spec/SP-plan pair per milestone | Keeps context bounded and gates auditable | Each milestone's SP brief carries only its FR subset |

---

## 3. Constraints

| Constraint | Source | Value |
|------------|--------|-------|
| Stack | spec §5.1 | Rust, egui/eframe/wgpu, SQLite (unencrypted MVP), Typst worker, `age`, `rmcp` |
| Deadline | owner | soft — no fixed date; relative targets and T-shirt sizing |
| Team | owner | solo owner directing agents |
| Data | owner | synthetic fixtures only; no private or real business data in the repo |
| Windows | spec §12.2–12.3 | native CI builds; Wine for development; physical Windows 11 only at final acceptance |
| Distribution | spec DIST-01 | Inno Setup per-user on Windows; Flatpak on Linux; no telemetry |
| Security scope | spec §8.1 | SQLCipher and Option B are post-MVP; no non-functional encryption controls |

---

## 4. Criticalities & Dependencies

### Critical path

- **CP-01** — Money/FX primitives (M2) block every financial table and every invoice workflow.
- **CP-02** — Migration runner + maintenance lock (M2) block all data safety and backup claims.
- **CP-03** — Capability registry (M3) blocks the CLI/MCP catalogue and Action Proposals (M6).
- **CP-04** — Physical Windows 11 availability (M7 acceptance) blocks release.

### External dependencies

| Dependency | Owner | Required by | Status |
|------------|-------|-------------|--------|
| Physical Windows 11 x86-64 machine | Owner | M7 | pending |
| Sanitized TO3000 5D dataset | Owner | M7 | pending |
| Native Italian reviewer | Owner | M6 exit, M7 | pending |
| Source-code licence decision | Owner | M6 packaging (blocks distribution) | decided: AGPL-3.0-or-later (metadata CC0-1.0); release marker still owner-held |
| UI canon ratification against v0.18 | Owner | M6 | pending |
| PDF/A validator packaging (veraPDF candidate) | Agent + owner approval | M5 | pending |

### Active risks

| Spec Risk ID | Mitigation in plan |
|--------------|--------------------|
| AR-01 | M1 records what the skeleton evidences; no later milestone may cite it as proof |
| AR-02 | Money/FX module and property tests are the first M2 deliverable, before entity schema |
| AR-03 | Migration runner, pre-migration backup and maintenance lock are M2 exit criteria |
| AR-04 | M2 fixes the query contract; M6 delivers the async executor and paged grid |
| AR-05 | Registry introduced in M3 with the first business operations, completed in M6 |
| AR-06 | Worker hardening and PDF/A validation are M5 exit criteria |
| AR-07 | Catalog scaffolding in M2; completeness CI from M3 |
| AR-09 | Fixture generator and `check` oracle are M2 exit criteria |
| AR-10 | Owner machine named in the M7 brief; no VM substitute |
| AR-13 | §3.11 minimum deliverables bound each OTHER item; M6 time-boxes them |
| AR-15 | M7 explicitly blocked on the dataset; earlier milestones use synthetic fixtures |

---

## 5. Roadmap

```mermaid
gantt
    title Execution Roadmap
    dateFormat  YYYY-MM-DD
    section M1
    Baseline traceability  :m1, 2026-12-14, 7d
    section M2
    Foundation and safety  :m2, after m1, 42d
    section M3
    Business workflows     :m3, after m2, 42d
    section M4
    Finance                :m4, after m3, 42d
    section M5
    Files and documents    :m5, after m4, 42d
    section M6
    UX, interfaces, package:m6, after m5, 49d
    section M7
    Acceptance and release :m7, after m6, 28d
```

---

## 6. Milestones

### Milestone 1 — Baseline traceability

**Target date**: +1 week from start
**Status**: [x] completed
**Effort**: S
**Spec phase**: Phase 1
**FRs in scope**: FR-BUILD-01, FR-BUILD-02, FR-BUILD-03, FR-TEST-03, FR-ARCH-03

**Description**: Phase 0 is already accepted; make every requirement traceable to a test and list the canon gaps before feature work starts.

**Phase transition criteria**:
- [x] MC-01 — A requirement-to-test matrix covers every FR and NFR in the LP spec and the v0.18 acceptance IDs.
- [x] MC-02 — A canon coverage matrix lists the v0.18 surfaces that are missing or outdated.
- [x] MC-03 — The matrix marks which build and architecture requirements the Phase 0 evidence covers, with commands and results.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 1
frs: [FR-BUILD-01, FR-BUILD-02, FR-BUILD-03, FR-TEST-03, FR-ARCH-03]
nfrs: [NFR-05, NFR-07, NFR-11]
risks: [AR-01, AR-08]
constraints: all from spec §5 + plan §3
input_from_previous: null
```

---

### Milestone 2 — Persistence, exact money, fixtures, backup and migration safety

**Target date**: +8 weeks from M1
**Status**: [ ] not started
**Effort**: XL
**Spec phase**: Phase 2
**FRs in scope**: FR-DOM-01…04, FR-DATA-01…08, FR-SEC-01, FR-BAK-01…09, FR-TEST-01, FR-TEST-02, FR-ARCH-04

**Description**: Replace the demo schema with real persistence, exact money and FX primitives, a fixture oracle, portable encrypted archives and verified restore.

**Phase transition criteria**:
- [ ] MC-01 — A portable `age`-encrypted archive restores into a second dataset with exact reconciliation of counts, totals and hashes, and is recovered with `age`/`rage` plus standard SQLite tools only.
- [ ] MC-02 — Kill-after-commit, disk-full, permission-denied and interrupted-backup suites pass; the maintenance lock refuses a concurrent operation with an actionable error.
- [ ] MC-03 — The fixture generator reproduces the manifest on two machines and `diagnostics check` asserts every oracle.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 2
frs: [FR-DOM-01, FR-DOM-02, FR-DOM-03, FR-DOM-04, FR-DATA-01, FR-DATA-02, FR-DATA-03, FR-DATA-04, FR-DATA-05, FR-DATA-06, FR-DATA-07, FR-DATA-08, FR-SEC-01, FR-BAK-01, FR-BAK-02, FR-BAK-03, FR-BAK-04, FR-BAK-05, FR-BAK-06, FR-BAK-07, FR-BAK-08, FR-BAK-09, FR-TEST-01, FR-TEST-02, FR-ARCH-04]
nfrs: [NFR-01, NFR-02, NFR-03, NFR-08, NFR-10]
risks: [AR-02, AR-03, AR-07, AR-09]
constraints: all from spec §5 + plan §3
input_from_previous: "Accepted skeleton baseline (M1)"
```

---

### Milestone 3 — CRM, pricing, workflow, quotations and jobs

**Target date**: +6 weeks from M2
**Status**: [ ] not started
**Effort**: XL
**Spec phase**: Phase 3
**FRs in scope**: FR-CRM-01, FR-CRM-02, FR-PRICE-01…03, FR-WF-01…05, FR-ARCH-01, FR-ARCH-02, FR-ACCESS-01, FR-ACCESS-02, FR-CLI-01, FR-CLI-02

**Description**: Implement the business core — clients, prices, the three workflow modes, projects, quotes and jobs — behind the capability registry.

**Phase transition criteria**:
- [ ] MC-01 — A job created through the GUI is reproduced and verified through the CLI on an isolated synthetic dataset, with prices, notes, timeline and mode rules intact.
- [ ] MC-02 — All nine CLI/MCP mode combinations and the AUTH-T01–T07 subset pass for the implemented operations.
- [ ] MC-03 — Price and unit changes never alter a posted job, proven by test.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 3
frs: [FR-CRM-01, FR-CRM-02, FR-PRICE-01, FR-PRICE-02, FR-PRICE-03, FR-WF-01, FR-WF-02, FR-WF-03, FR-WF-04, FR-WF-05, FR-ARCH-01, FR-ARCH-02, FR-ACCESS-01, FR-ACCESS-02, FR-CLI-01, FR-CLI-02]
nfrs: [NFR-01, NFR-05, NFR-06, NFR-07]
risks: [AR-04, AR-05, AR-13]
constraints: all from spec §5 + plan §3
input_from_previous: "Money, persistence, fixtures and policy guard from M2"
```

---

### Milestone 4 — Financial lifecycle, FX and corrections

**Target date**: +6 weeks from M3
**Status**: [ ] not started
**Effort**: XL
**Spec phase**: Phase 4
**FRs in scope**: FR-FIN-01…16, FR-DOM-04, FR-DATA-08

**Description**: Deliver invoicing, allocations, credits, refunds, realized/potential FX, fees and corrections, reconciled to the minor unit.

**Phase transition criteria**:
- [ ] MC-01 — The end-to-end run quote → invoice → partial payments across invoices → credit → refund → void/correct reconciles exactly, including FIN-T01–09 and FIN-FX-T01–05, T07–T20.
- [ ] MC-02 — Property suites for rounding, cumulative residuals, allocation, numbering and concurrency are green.
- [ ] MC-03 — A catalogue-rate change leaves every posted amount and realized difference unchanged, proven by test.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 4
frs: [FR-FIN-01, FR-FIN-02, FR-FIN-03, FR-FIN-04, FR-FIN-05, FR-FIN-06, FR-FIN-07, FR-FIN-08, FR-FIN-09, FR-FIN-10, FR-FIN-11, FR-FIN-12, FR-FIN-13, FR-FIN-14, FR-FIN-15, FR-FIN-16, FR-DOM-04, FR-DATA-08]
nfrs: [NFR-01, NFR-02, NFR-07]
risks: [AR-02, AR-14]
constraints: all from spec §5 + plan §3
input_from_previous: "Clients, prices, jobs and quote conversion from M3"
```

---

### Milestone 5 — Folders, documents and templates

**Target date**: +6 weeks from M4
**Status**: [ ] not started
**Effort**: XL
**Spec phase**: Phase 5
**FRs in scope**: FR-FILE-01…06, FR-TPL-01…18, FR-I18N-04

**Description**: Implement folder automation, managed/linked files and the full Typst pipeline through immutable, validated issuance.

**Phase transition criteria**:
- [ ] MC-01 — An issued invoice renders from its frozen snapshot in Italian and English with identical amounts, independently validated as PDF/A-2u, and reproduces from the stored bundle.
- [ ] MC-02 — Template sandbox escape, path traversal, network, plugin and timeout attempts are denied, with evidence.
- [ ] MC-03 — A regeneration produces a distinct rendition and never replaces the original PDF.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 5
frs: [FR-FILE-01, FR-FILE-02, FR-FILE-03, FR-FILE-04, FR-FILE-05, FR-FILE-06, FR-TPL-01, FR-TPL-02, FR-TPL-03, FR-TPL-04, FR-TPL-05, FR-TPL-06, FR-TPL-07, FR-TPL-08, FR-TPL-09, FR-TPL-10, FR-TPL-11, FR-TPL-12, FR-TPL-13, FR-TPL-14, FR-TPL-15, FR-TPL-16, FR-TPL-17, FR-TPL-18, FR-I18N-04]
nfrs: [NFR-01, NFR-03, NFR-08, NFR-11]
risks: [AR-06, AR-17]
constraints: all from spec §5 + plan §3
input_from_previous: "Authoritative financial values from M4"
```

---

### Milestone 6 — GUI completion, CLI/MCP catalogue, ancillary MVP and packaging

**Target date**: +7 weeks from M5
**Status**: [ ] not started
**Effort**: XL
**Spec phase**: Phase 6
**FRs in scope**: FR-UX-01…05, FR-I18N-01…05, FR-MCP-01, FR-MCP-02, FR-PROP-01, FR-PROP-02, FR-CAP-01, FR-OTHER-01…06, FR-ARCH-05, FR-ARCH-06, FR-MIG-01…03, FR-MIG-05

**Description**: Complete the user-facing product, the external-interface catalogue and both release packages.

**Phase transition criteria**:
- [ ] MC-01 — The complete MVP surface runs in Italian and English from a packaged Windows install and a Flatpak bundle, with ACCESS/AUTH, CAP/PROP and TPL gates executed.
- [ ] MC-02 — 100k-row grid performance and keyboard/accessibility gates pass on native Linux and native Windows CI, with Wine used only as a development indicator.
- [ ] MC-03 — Catalog completeness is green and every application-owned string is translated.
- [ ] MC-04 — The TO3000 import engine passes dry-run, staging and reconciliation on synthetic 5D-shaped fixtures, including FIN-FX-T06.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 6
frs: [FR-UX-01, FR-UX-02, FR-UX-03, FR-UX-04, FR-UX-05, FR-I18N-01, FR-I18N-02, FR-I18N-03, FR-I18N-04, FR-I18N-05, FR-MCP-01, FR-MCP-02, FR-PROP-01, FR-PROP-02, FR-CAP-01, FR-OTHER-01, FR-OTHER-02, FR-OTHER-03, FR-OTHER-04, FR-OTHER-05, FR-OTHER-06, FR-ARCH-05, FR-ARCH-06, FR-MIG-01, FR-MIG-02, FR-MIG-03, FR-MIG-05]
nfrs: [NFR-01, NFR-03, NFR-05, NFR-06, NFR-09]
risks: [AR-04, AR-05, AR-07, AR-08, AR-13, AR-16]
constraints: all from spec §5 + plan §3
input_from_previous: "Document pipeline from M5; capability registry from M3"
```

---

### Milestone 7 — Acceptance, migration rehearsal and release

**Target date**: +4 weeks from M6
**Status**: [ ] not started
**Effort**: L
**Spec phase**: Phase 7
**FRs in scope**: FR-MIG-04, FR-MIG-06, FR-TEST-04, FR-BUILD-02, FR-BUILD-03, FR-BAK-08, FR-I18N-05

**Description**: Reconcile real migrated data, execute the physical Windows 11 acceptance gate and release.

**Phase transition criteria**:
- [ ] MC-01 — Migration reconciliation against the owner's sanitized 5D dataset is signed off, with every discrepancy resolved or explicitly accepted.
- [ ] MC-02 — The physical Windows 11 acceptance gate passes on the native-CI release candidate, with environment, checksums and results recorded.
- [ ] MC-03 — Cross-OS restore, independent recovery and native Italian review are complete; the acceptance matrix shows every mandatory requirement passing or carrying a bounded owner-approved exception.

**SP generation brief**:
```yaml
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 7
frs: [FR-MIG-04, FR-MIG-06, FR-TEST-04, FR-BUILD-02, FR-BUILD-03, FR-BAK-08, FR-I18N-05]
nfrs: [NFR-02, NFR-06, NFR-09, NFR-10, NFR-11]
risks: [AR-10, AR-15, AR-16]
constraints: all from spec §5 + plan §3
input_from_previous: "Packaged MVP from M6; owner dataset and Windows 11 machine"
```

---

## 7. Definition of Done

- [ ] All seven milestone transition criteria are met, or carry a recorded owner-approved bounded exception.
- [ ] All owner-gated open questions in spec §8.1 are resolved or explicitly deferred with a named owner.
- [ ] The acceptance matrix maps every FR/NFR to an executed test.
- [ ] Release artefacts, licence inventory, SBOM, migration checklist and recovery instructions are published.
- [ ] `STATUS.yaml` reflects the released state and `pending-consolidation` is empty.

---

## 8. Plan Changes

<!-- Format: - YYYY-MM-DD — source (SP-xxx / manual) — what changed — impact on plan -->

- 2026-12-07 — manual — Plan created for v0.18 after the GTK4-era plan (v0.6) was superseded and archived in `wordledger_old/`. — Baseline is the existing egui skeleton, not a rebuild.
- 2026-12-12 — manual — Revised before spec approval: Phase 0 recorded as accepted and M1 reduced to traceability; added FR-FIN-15/16, FR-FILE-06, FR-TPL-18, FR-BAK-09; migration import engine moved from M7 to M6 so M7 only reconciles. — Critical path unchanged; M6 grows.
- 2026-12-12 — SP m1-baseline-traceability — M1 completed; matrices in `docs/traceability/`. It records FR-ARCH-03, FR-BUILD-02 and FR-TEST-03 as FAIL; FR-ARCH-03 has no fix milestone yet. — Owner decisions listed in `docs/traceability/README.md`.
- 2026-12-16 — SP m6-ux-interfaces-package — TASK-80/TASK-81 deviations: the GUI calendar tick has day granularity (backend finance_today) because apps/gui may not read the system clock directly; the apply-to-job-line dry-run quantity is a duplicated formula in the GUI worker layer (the Plan contract carries no quantity). — impact: native desktop reminders (OTHER) stay PARTIAL until the platform clock seam is wired to a reminder tick; M7 should consider moving the quantity into the contract.
- 2026-12-17 — SP m6-ux-interfaces-package — TASK-100 deviation: the profile registry CHECK (crates/persistence/migrations/profile/0001_profile.sql) has no 'imported' dataset origin, so an activated TO3000 import is registered with origin 'restored'; provenance stays in the dataset's mig_run row and audit trail. — impact: M7 reconciliation against the sanitized real 5D dataset needs a profile-registry migration widening that CHECK (owner decision) before the origin can read 'imported'.
- 2026-12-17 — SP m6-ux-interfaces-package — M6 build verified (all mandatory commands pass) with open owner items: release decision, native Italian review, canon ratification; proposal execution is not one transaction with its business write (two commits, the guard against a second run is the stale state). — impact: M7 and the release depend on those owner decisions and on the CI run of the packaging, native performance, accessibility and offline jobs.
