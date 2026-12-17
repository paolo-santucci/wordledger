> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] WordLegger M6: GUI completion, CLI/MCP catalogue, ancillary MVP and packaging

```yaml
# metadata
project: wordlegger
version: 1.0.0
context-priority: high
parent_spec: docs/specs/lp-20261207-wordlegger-mvp-spec.md
milestone: 6
```

**Date**: 2026-12-16
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: pending
**Status**: archived
**Archived-date**: 2026-12-17
**Plan ref**: `docs/plans/sp-20261216-wordlegger-m6-ux-interfaces-package-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. No other agent modifies this section.
     Why does this work exist? What user or system problem does it solve?
     Be specific: who is affected, how often, what breaks or is missing.
     If parent_spec is set, ground this section in the parent's §1 and the
     relevant milestone's FRs — do not reinvent context. -->

WordLegger's single user, a translation business owner, can now create clients, jobs, quotes, invoices, payments, folders and issued documents through typed backend operations, but the product is not yet usable as a whole and cannot be released. This milestone delivers parent Phase 6: GUI completion, the CLI/MCP catalogue with Action Proposals, the ancillary MVP (dashboard, search, time tracking, knowledgebase, import/export, calendar, help), the TO3000 import engine on synthetic fixtures, and the Windows and Flatpak packaging artefacts. Parent §1.2 states that the gap between a validated demo and a releasable translation-business application is the whole MVP; M6 closes the user-facing and interface part of that gap and leaves acceptance and the owner-gated parts to M7.

**Current state** (code assessment of 2026-12-16; counts are static reads, nothing was executed by the reviewers):

- **Interfaces.** apps/mcp advertises a hand-written two-tool demo list although the registry already carries about 70 operations with MCP exposure; no `ActionProposal` exists in any crate (domain, application, persistence, backend-api, mock); no access-mode accessor lets tools/list filter by mode. Four operations (document.preview, issuer.get, template.get, template.resolve) have no CLI command because an earlier decision pinned them Hidden in four test sites.
- **GUI.** The language selector only changes memory and no command calls the preference store; list queries carry only client and status filters (no sort, search, date range, saved view or column layout); one serialized worker thread runs business commands with no progress or cancellation; a reply can only be routed to a module by a static view string, so one editor per module is possible and at most one dirty route is reported; the grid has no sort, filter, reorder, grouping or multi-select.
- **Ancillary services.** FR-OTHER-01..06 have zero tests and no search layer, timer, knowledgebase, import/export engine or calendar; the CSV renderer does not neutralise cells starting with =, +, - or @; no XLSX or Markdown dependency exists.
- **Import engine.** crates/migration is two lines; no provenance, id-map or opaque-payload tables exist through migration 0006; no CP1252/UTF-16LE decoder and no FIN-FX-T06 oracle exist; the fixture generator output is pinned by three SHA-256 manifests.
- **Localization.** The CI step is msgfmt --check (syntax only); completeness lives in a GUI-only Rust test that ignores fuzzy and orphaned entries and does not check that contexts used in code exist.
- **Packaging.** The installer and Flatpak manifests lack metainfo, icon, Visual C++ runtime handling and Italian language; no Flatpak or installer-run CI job exists; "(development)" names carry no not-releasable marker.
- **Traceability.** The matrix holds 37 PASS, 145 PARTIAL, 67 PLANNED and 1 FAIL (NFR-01 500-job batch preview over 2 s, which predates M6 and bears on the grid thresholds). FR-CAP-01 and FR-MCP-01 are PARTIAL; FR-MCP-02, FR-PROP-01/02, FR-ARCH-05/06, FR-MIG-01/02/03/05, FR-OTHER-01..06 and FIN-FX-T06 are PLANNED. Two M5 carry-over claims (57 operations without conformance samples; test_package_sources.py failing on a concat! include) are stale or unconfirmed: the reviewers found plain-literal includes and a passing architecture check. They are re-verified by command before any work is sized.

**Success criteria** (parent plan M6): MC-01 the complete MVP surface runs in Italian and English from a packaged Windows install and a Flatpak bundle with ACCESS/AUTH, CAP/PROP and TPL gates executed; MC-02 the 100k-row grid and the keyboard/accessibility gates pass on native Linux and native Windows CI; MC-03 catalog completeness is green and every application-owned string is translated; MC-04 the TO3000 import engine passes dry run, staging and reconciliation on synthetic 5D-shaped fixtures including FIN-FX-T06. Because this container has no Flatpak builder, physical Windows or veraPDF, MC-01 and MC-02 are delivered as defined CI jobs and scripts and recorded PARTIAL until a CI run exists; nothing is recorded PASS without a recorded command, commit and environment.

**Owner decisions of 2026-12-16** (recorded as decided):

1. One SP-spec/SP-plan pair built in ordered waves: (W1) capability catalogue, MCP and Action Proposals; (W2) async executor and paged grid; (W3) UX and i18n; (W4) FR-OTHER-01..06; (W5) TO3000 import engine on synthetic 5D-shaped fixtures including FIN-FX-T06; (W6) packaging.
2. M5 carry-overs are in scope: CLI commands for document.preview, issuer.get, template.get and template.resolve (CLI exposure Hidden to Read; MCP stays Hidden); the missing conformance samples; the test_package_sources.py concat! fix; revision of the UI canon for the OQ-16 and OQ-28 gaps. Installing veraPDF in CI stays out of scope, so PDF/A-2u independent validation stays "not evidenced".
3. Work proceeds without the pending owner inputs: packaging artefacts are marked not-releasable (licence open), Italian strings are complete but native review is pending, the canon amendment is flagged awaiting ratification; all three are recorded as open blockers.
4. Evidence limits: no Flatpak build, physical Windows or veraPDF here; MC-01/MC-02 packaged-install and native performance/accessibility gates are built as CI jobs or scripts and recorded PARTIAL.
5. Auto mode: ambiguities are logged as [ASSUMED]; work stays on branch claude/m6-ux-interfaces-package with no commit or push unless the owner asks.

**In scope**: parent FR-UX-01..05, FR-I18N-01..05, FR-MCP-01/02, FR-PROP-01/02, FR-CAP-01, FR-OTHER-01..06, FR-ARCH-05/06, FR-MIG-01/02/03/05 with their GUI, CLI and MCP surfaces; the keystone dependencies they need (ActionProposal entity and migration, typed list query and saved-view contract, language persistence, job executor, open-record model, search index, import provenance tables); the owner-decision 2 carry-overs; the CSV formula-injection fix before any new export or import writer; the packaging artefacts and CI jobs; risks AR-04, AR-05, AR-07, AR-08, AR-13 and AR-16. NFR-01, NFR-03, NFR-05, NFR-06 and NFR-09 apply.

**Out of scope**: acceptance, release and everything owner-gated (M7): FR-MIG-04, FR-MIG-06, FR-TEST-04, final FR-BUILD-02/03 release proof, FR-BAK-08, the physical Windows 11 gate, reconciliation against the sanitized 5D dataset, native Italian sign-off, canon ratification and the licence decision; veraPDF installation or any PDF validator packaging; widening MCP exposure of the four M5 operations; SQLCipher, Option B service, CATCount/AnyCount, calendar sync, custom report authoring, FatturaPA and the other parent non-goals; parsing MDF/BAK files; any real or private data in the repository.

**Binding constraints** (parent §5.3): adapters hold no SQL or financial formula; capabilities are fail-closed and registry-driven; exact decimal arithmetic and transactional writes; no arbitrary SQL or filesystem exposure; derived data (search index, dashboard totals) is never the source of truth and recovery stays source-independent; synthetic fixtures only; Italian and English strings equivalent; the service boundary stays intact; new code goes in new modules beside oversized files (finance.rs, bulk_load.rs, worker.rs, the BackendService trait).

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Each requirement: one sentence, uniquely identified, testable (pass/fail).
     Priority column is the single authority — do not use RFC 2119 verbs
     (SHALL/SHOULD/MAY) in the requirement text. -->

| ID | Requirement | Priority | Traces |
|----|-------------|----------|--------|
| FR-01 | The MCP server generates its tool list and call routing from the operation registry and advertises exactly the registry-offered set for the caller's current access mode. | Must | FR-CAP-01, FR-MCP-01 |
| FR-02 | Each advertised MCP tool carries a typed input schema that surfaces the expected revision for writes and the idempotency key for keyed creates, and rejects unknown arguments. | Must | FR-MCP-01 |
| FR-03 | MCP list tools return bounded pages with an opaque cursor and refuse a page size above the documented maximum. | Must | FR-MCP-01 |
| FR-04 | Every MCP tool failure returns a structured, code-only error, and only the access-denied code ends the session. | Must | FR-MCP-01 |
| FR-05 | The backend denies every unknown operation, field, alias and indirect path for CLI and MCP callers, evidenced by a test over the whole registry. | Must | FR-CAP-01 |
| FR-06 | MCP neither advertises nor performs any Financial, Destructive, Maintenance, Admin or content-bearing Export operation in any access mode. | Must | FR-MCP-02 |
| FR-07 | No MCP result contains file bytes or a host filesystem path. | Must | FR-MCP-02 |
| FR-08 | An ActionProposal is a persisted typed record with the states prepared, approved, rejected, executed, stale and expired, stored in the business dataset and carried by backup, export and the recovery guides. | Must | FR-PROP-01 |
| FR-09 | CLI and MCP callers in Read & write mode can prepare a proposal that changes no balance, document number, ledger entry or business record. | Must | FR-PROP-01 |
| FR-10 | Only the GUI review surface can approve, reject or execute a proposal, and no CLI or MCP operation exists for those actions. | Must | FR-PROP-01 |
| FR-11 | Executing a proposal revalidates its payload, expected revisions, expiry, profile and the source caller's authorization. | Must | FR-PROP-02 |
| FR-12 | A proposal becomes stale when a referenced revision changes or the source caller's authorization is revoked, and a stale proposal cannot execute. | Must | FR-PROP-02 |
| FR-13 | Proposal execution runs through the same application service as the equivalent GUI action, and a repeated execution produces no second effect. | Must | FR-PROP-02 |
| FR-14 | The GUI lists proposals, shows a diff for review, approves or rejects them and reports the execution result. | Must | FR-PROP-01, FR-PROP-02 |
| FR-15 | The CLI provides commands for document.preview, issuer.get, template.get and template.resolve, and the registry CLI exposure of those four operations changes from Hidden to Read. | Must | M5 carry-over (owner decision 2); FR-CLI-01 |
| FR-16 | The CLI document preview returns rendered pages on standard output only, with no host-path option. | Must | M5 carry-over; AD-18 |
| FR-17 | The MCP exposure of document.preview, issuer.get, template.get and template.resolve stays Hidden. | Must | M5 carry-over; FR-MCP-02 |
| FR-18 | Every registry operation has a conformance success and refusal sample or a typed exemption with a stated reason, after a command first re-verifies the recorded count of 57 missing samples. | Must | M5 carry-over; FR-ARCH-06, FR-CAP-01 |
| FR-19 | One conformance suite runs against both the local backend and the mock backend for every operation family. | Must | FR-ARCH-06 |
| FR-20 | Every workflow delivered by this milestone completes with no network access, account or vendor service. | Must | FR-ARCH-05 |
| FR-21 | The package-source check resolves include paths built with concat! or fails on any it cannot resolve, after a command first re-verifies that it fails today. | Must | M5 carry-over (owner decision 2) |
| FR-22 | The traceability README and matrix preamble no longer describe fixed M5 items as open. | Should | M5 carry-over; FR-TEST-03 |
| FR-23 | Job and invoice list queries accept a typed sort key, text search, date range and filters that the backend evaluates. | Must | FR-UX-02 |
| FR-24 | A paging cursor is bound to its sort and filters and is refused when presented with different ones. | Must | FR-UX-02 |
| FR-25 | Saved views and column layouts are stored through the backend and included in backup and export. | Must | FR-UX-02 |
| FR-26 | The shared grid sorts by a column through the backend query and never by reordering only the loaded rows. | Must | FR-UX-02 |
| FR-27 | The shared grid filters rows through the backend query. | Must | FR-UX-02 |
| FR-28 | The shared grid resizes, reorders and hides columns, including by keyboard. | Must | FR-UX-02 |
| FR-29 | The shared grid groups rows by a chosen column. | Must | FR-UX-02 |
| FR-30 | The shared grid supports multi-selection and bulk actions on the selected rows. | Must | FR-UX-02 |
| FR-31 | A global date range filters every grid that declares a date column. | Must | FR-UX-02 |
| FR-32 | A global search box finds records across the grid modules and opens the chosen one. | Must | FR-UX-02 |
| FR-33 | The user can save, apply, rename and delete a grid view. | Must | FR-UX-02 |
| FR-34 | The grid footer never presents the loaded row count as the total. | Should | FR-UX-02 |
| FR-35 | Expensive operations run through a job executor off the UI event loop and report progress by stage. | Must | FR-UX-05 |
| FR-36 | The user can cancel a running job, and a cancelled write leaves no partial change. | Must | FR-UX-05 |
| FR-37 | Reads for an open list continue to be served while a long write job runs. | Must | FR-UX-05 |
| FR-38 | The UI repaints when a job completes without polling. | Must | FR-UX-05 |
| FR-39 | At least three records can be open at once, each with its own draft, base revision and conflict state. | Must | FR-UX-04 |
| FR-40 | A backend reply is delivered to the open record that issued the request. | Must | FR-UX-04 |
| FR-41 | Closing or leaving a record with unsaved changes shows the unsaved-changes guard naming that record. | Must | FR-UX-04 |
| FR-42 | A record saved against a stale base revision shows the conflict resolver for that record only. | Must | FR-UX-04 |
| FR-43 | Open records keep their drafts and fail in-flight saves when the active dataset changes. | Must | FR-UX-04 |
| FR-44 | The job editor exposes the fast path plus work notes, instructions, statuses and folder access. | Must | FR-UX-03 |
| FR-45 | A failed job save shows field-level validation messages and preserves the draft. | Must | FR-UX-03 |
| FR-46 | Every primary workflow (create and edit a job, create and issue an invoice, record a payment, change the language) is completable by keyboard alone with visible focus. | Must | FR-UX-01 |
| FR-47 | Every interactive control exposes an accessible name, role and value in the AccessKit tree, and state is never conveyed by colour alone. | Must | FR-UX-01 |
| FR-48 | The shell shows the WordLegger identity and no demo-era control or prototype notice. | Should | FR-UX-01 |
| FR-49 | Choosing the interface language stores it through the preference store, and the choice is applied after restart. | Must | FR-I18N-01 |
| FR-50 | A fresh installation starts in Italian regardless of the operating-system locale. | Must | FR-I18N-01 |
| FR-51 | Every application-owned user-facing string in the GUI is served from the gettext catalogs with a context, plural forms where needed and named placeholders. | Must | FR-I18N-02 |
| FR-52 | Domain and persistence crates contain no user-facing string literal. | Must | FR-I18N-02 |
| FR-53 | Every translation context referenced in code exists in both the English and Italian catalogs. | Must | FR-I18N-02, FR-I18N-05 |
| FR-54 | Interface language, regional number and date formats, per-client document locale, currency and timezone are set independently of one another. | Must | FR-I18N-03 |
| FR-55 | The same invoice and the same account statement shown or rendered in Italian and in English carry identical authoritative amounts, taxes, discounts and FX values. | Must | FR-I18N-04 |
| FR-56 | CI fails on a missing, fuzzy or orphaned catalog entry, an empty Italian translation or a placeholder mismatch between the languages. | Must | FR-I18N-05 |
| FR-57 | Every string added or changed by this milestone has an Italian translation, with the native-review status recorded as pending. | Must | FR-I18N-02; NFR-06 |
| FR-58 | The UI canon gains an amendment section that resolves the OQ-16 and OQ-28 gaps and is marked awaiting ratification, without editing the ratified body. | Should | AR-08; M5 carry-over |
| FR-59 | The dashboard shows operational widgets whose figures come from the same finance views as the summaries. | Must | FR-OTHER-01 |
| FR-60 | The user can save, apply, rename and delete a compound filter. | Must | FR-OTHER-01 |
| FR-61 | Global search finds clients, projects, jobs, invoices, notes and knowledgebase text and respects archived status and the caller's access mode. | Must | FR-OTHER-01 |
| FR-62 | The search index is derived data that can be rebuilt from stored data and is never the source of truth. | Must | FR-OTHER-01 |
| FR-63 | Free-text search input never reaches SQL or the index query unescaped. | Must | FR-OTHER-01; NFR-03 |
| FR-64 | Attachment contents are not indexed. | Must | FR-OTHER-01 |
| FR-65 | The user can start, pause, resume and stop a timer on a job. | Must | FR-OTHER-02 |
| FR-66 | A running or paused timer survives an application restart and a process kill with exact elapsed time. | Must | FR-OTHER-02 |
| FR-67 | A time entry can be corrected, and every correction is audited. | Must | FR-OTHER-02 |
| FR-68 | A timer duration is applied to a job line's billable quantity only after explicit confirmation against the expected revision. | Must | FR-OTHER-02 |
| FR-69 | The knowledgebase is a hierarchy of Markdown articles stored as a managed folder under the Business root. | Must | FR-OTHER-03 |
| FR-70 | An article can carry attachments registered in the file registry. | Must | FR-OTHER-03 |
| FR-71 | An external edit of an article is detected and reported as a conflict, and WordLegger never overwrites the externally edited file. | Must | FR-OTHER-03 |
| FR-72 | Structured CSV import scenarios provide a dry run with field mapping and an error report before any write. | Must | FR-OTHER-04 |
| FR-73 | Import parses decimals and dates according to the locale chosen in the scenario and rejects ambiguous values. | Must | FR-OTHER-04 |
| FR-74 | Retrying an import after interruption or completion creates no duplicate record. | Must | FR-OTHER-04 |
| FR-75 | XLSX files can be read for import and written for export within documented size and entry limits. | Must | FR-OTHER-04 |
| FR-76 | CSV, JSON and XLSX exports preserve value types and currency and locale semantics. | Must | FR-OTHER-04 |
| FR-77 | Export operations are refused to a caller whose access mode or policy does not allow the Export capability. | Must | FR-OTHER-04; FR-ACCESS-02 |
| FR-78 | CSV and XLSX export neutralises any cell that starts with =, +, - or @. | Must | FR-OTHER-04; NFR-03 |
| FR-79 | A printable client account statement is generated in Italian or English from the authoritative finance summaries. | Must | FR-OTHER-04 |
| FR-80 | The calendar offers day, week, month and timeline views over dated jobs, quotes, invoices and follow-ups. | Must | FR-OTHER-05 |
| FR-81 | Calendar entries can be filtered by status. | Must | FR-OTHER-05 |
| FR-82 | Selecting a calendar entry opens its record. | Must | FR-OTHER-05 |
| FR-83 | A local reminder becomes due according to the injected clock and appears in the application. | Must | FR-OTHER-05 |
| FR-84 | A due reminder raises a desktop notification through the platform port where one exists, and the application reports when none is available. | Must | FR-OTHER-05 |
| FR-85 | Context-sensitive help opens from each primary screen. | Should | FR-OTHER-06 |
| FR-86 | Guided creation flows exist for client, contact, service, quote, job and invoice. | Should | FR-OTHER-06 |
| FR-87 | The TO3000 CSV importer decodes CP1252 and UTF-16LE files and parses locale dates and decimals through an explicit field mapping. | Must | FR-MIG-01 |
| FR-88 | The importer keeps NULL, empty and unknown source values distinct and never coerces them to zero or today's date. | Must | FR-MIG-01; FR-DOM-03 |
| FR-89 | The importer preserves source identifiers and original payloads. | Must | FR-MIG-01 |
| FR-90 | A dry run produces an inventory and a mapping report without writing to the dataset or modifying the source files. | Must | FR-MIG-02 |
| FR-91 | A staging import loads a separate dataset and produces a reconciliation report. | Must | FR-MIG-02 |
| FR-92 | Activation of an imported dataset requires explicit owner signoff of the reconciliation report and retains the prior dataset. | Must | FR-MIG-02 |
| FR-93 | Retrying an interrupted or completed import creates no duplicate record and leaves the source unchanged. | Must | FR-MIG-02 |
| FR-94 | Deferred-functionality data is preserved as typed values or opaque source-identified payloads that round-trip byte-exact through backup and restore. | Must | FR-MIG-03 |
| FR-95 | The import stores the original-to-new identifier mapping, source checksums and a version manifest. | Must | FR-MIG-05 |
| FR-96 | The import excludes mail and FTP credentials and access policy, and reports every skipped item. | Must | FR-MIG-05 |
| FR-97 | The FIN-FX-T06 oracle is executed through the real backend including backup and restore. | Must | FR-MIG-02; MC-04 |
| FR-98 | Synthetic 5D-shaped fixtures are generated by a module separate from the pinned generator, leaving the existing fixture manifests unchanged. | Must | FR-MIG-01; NFR-08 |
| FR-99 | The import reports and recovery lines appear in Italian and English with equivalent content. | Must | FR-MIG-02; FR-I18N-02 |
| FR-100 | The Windows installer script builds a per-user installer that bundles the Visual C++ runtime, needs no administrator rights and offers Italian and English. | Must | MC-01; FR-BUILD-02 |
| FR-101 | Uninstalling the Windows package leaves the business data directory in place. | Must | MC-01; NFR-09 |
| FR-102 | The Flatpak manifest builds offline from vendored sources with metainfo, an icon, narrow permissions and portal integration. | Must | MC-01; FR-BUILD-03 |
| FR-103 | Packaging artefacts carry a not-releasable marker while the licence decision is open, and no shipped name says only "(development)". | Must | MC-01; owner decision 3 |
| FR-104 | CI defines jobs for the Flatpak build, the Windows install smoke run, catalog completeness, packaged-install gates, native performance and accessibility. | Must | MC-01; MC-02; MC-03 |
| FR-105 | The traceability matrix marks a packaged or native gate PASS only with a recorded command, commit and environment, and PARTIAL with the named CI job otherwise. | Must | FR-TEST-03; owner decision 4 |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

Wave order (owner decision 1): W1 FR-01..22; W2 FR-23..FR-48; W3 FR-49..FR-58; W4 FR-59..FR-86; W5 FR-87..FR-99; W6 FR-100..FR-105. Each wave's exit evidence is a recorded run; a later wave never starts on an unrun claim of an earlier one.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Omit rows that do not apply — do not fill placeholder rows. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-M6-01 | Performance (NFR-01) | Grid and UI responsiveness on 100k rows; thresholds are inherited from parent NFR-01 [ASSUMED, parent OQ-17] | First page <= 500 ms p95; sort <= 300 ms p95; filter <= 500 ms p95 incl. debounce; selection-to-detail <= 150 ms p95; scroll >= 50 FPS median; no UI-thread block > 150 ms; idle CPU <= 2 % on native; release build, dataset, hardware and git SHA recorded (native run PARTIAL until CI) |
| NFR-M6-02 | Performance (NFR-01) | Job executor keeps the UI and reads responsive | Cancel acknowledged <= 1 s; progress emitted at least once per stage; list page read during a long write <= 500 ms p95 [ASSUMED] |
| NFR-M6-03 | Performance | Import and search stay bounded | Dry run of a 100k-row synthetic CSV <= 60 s and bounded memory; import file limit 256 MiB; search query <= 300 ms p95 on 100k records; query text <= 256 chars [ASSUMED] |
| NFR-M6-04 | Security (NFR-03) | The MCP surface cannot reach forbidden operations | 0 Financial, Destructive, Maintenance, Admin or content-bearing Export operations advertised or callable in any mode; property test covers 100 % of OperationId::ALL; 0 results with file bytes or host paths |
| NFR-M6-05 | Security (NFR-03) | Proposals cannot be approved or executed outside the GUI and cannot outlive authorization | 0 CLI/MCP operations for approve/reject/execute; 0 executions after a restrictive policy change is acknowledged; proposal expiry default 24 h [ASSUMED] |
| NFR-M6-06 | Security (NFR-03) | Import, export and search handle hostile input | 100 % of the hostile fixture set (formula cells, oversize/zip-bomb XLSX, SQL and FTS operators, path escapes) neutralised or refused; 0 raw cell values or business payloads in logs |
| NFR-M6-07 | Accessibility (NFR-05) | Primary workflows are keyboard-complete and expose semantics | 100 % of primary workflows keyboard-complete in IT and EN; 100 % of interactive nodes named in the AccessKit tree; status never colour-only; contrast >= 4.5:1 text and 3:1 controls; no clipping at 200 % scaling (native screen-reader and scaling runs PARTIAL until CI) |
| NFR-M6-08 | Localization (NFR-06) | Catalogs are complete and consistent | 0 missing, 0 fuzzy, 0 orphaned, 0 empty Italian, 0 placeholder mismatches; 100 % of contexts used in code exist; native Italian review recorded pending, not passed |
| NFR-M6-09 | Portability (NFR-09) | New tables and settings move between systems and survive uninstall | 100 % of new tables (proposals, saved views, time entries, calendar/reminders, filters, import provenance, opaque payloads, search source data) in backup, export and recovery guides; v3, v4 and v5 compatibility tests pass; uninstall leaves business data (packaged runs PARTIAL until CI) |
| NFR-M6-10 | Reproducibility (NFR-08) | New fixtures are deterministic and the pinned ones do not move | Byte-identical output of the new generator on two machines; the 3 existing SHA-256 manifests and GENERATOR_VERSION unchanged |
| NFR-M6-11 | Correctness | Time and import arithmetic is exact | 0 floating-point types in timer, quantity or import money paths; elapsed time in integer units; property tests for decimal parsing |
| NFR-M6-12 | Reliability | Timer and import survive interruption | After a process kill, 0 completed timer intervals lost; an interrupted import retried gives the same dataset as one clean run |
| NFR-M6-13 | Evidence honesty (parent §5.3.15) | Status words in the traceability matrix are fail-closed | 0 matrix rows PASS without command, commit and environment; every packaged or native gate not run here is PARTIAL with its CI job named; the PDF/A-2u independent validation stays "not evidenced" |
| NFR-M6-14 | Maintainability (NFR-07) | Code stays reviewable and warnings are real | cargo fmt --check, clippy -D warnings and tests green; 0 module-wide dead_code allowances in apps/gui; no file over 1,500 lines grows; every new operation has a registry row, audit code and sample |
| NFR-M6-15 | Licensing (NFR-11) | New dependencies are inventoried | 100 % of new crates (XLSX, Markdown, encoding, FTS support) pinned, in ALLOWED_EXTERNAL and the licence inventory; 0 licences accepted on the owner's behalf |
| NFR-M6-16 | Privacy (NFR-04) | No network request in any M6 workflow | 0 outbound connections in the offline session (native run PARTIAL until CI) |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

The UI canon is present (`docs/canon/ui-design-bible.md`, UI-CANON-0.6 ratified); component and view names below are canon IDs. The spec canon is absent (`docs/canon/spec/` does not exist, OQ-29). Nothing in this section was executed; file sizes and counts come from static reads of 2026-12-16.

**Binding architecture decisions.** Numbering continues M5 (AD-01 to AD-20 are M5's; FR-16 cites M5 AD-18). Every implementation task follows these. Assumptions are logged in §8 OQ-24 to OQ-37.

| ID | Decision | Resolves |
|----|----------|----------|
| AD-21 | **Ordered waves, contract first inside each wave.** W1 to W6 follow owner decision 1. Each wave opens with one contract task (Wn-C) that alone edits the shared hot files of that wave (registry, errors, trait list, mock, CLI dispatch, GUI command enum, i18n registration) and leaves compilable stubs; feature tasks of the wave then own disjoint new files (§4.1 ownership). A wave starts only after the previous wave's exit commands ran and were recorded (§2 wave rule). The first task of W1 re-verifies by command the two stale carry-over claims (57 missing samples, the `concat!` include) before anything is sized. | Owner decision 1; OQ-20, OQ-21 |
| AD-22 | **One schema step, 6 → 7, written whole in W1.** `0007_m6.sql` creates every M6 table of §5.2 (proposals, saved views, time, knowledgebase, reminders, structured-import runs, TO3000 provenance) in W1, so the fan-out happens once: `SUPPORTED_SCHEMA = 7`, one archive fingerprint, `RecordCounts` fields with `#[serde(default)]`, `MUST_BE_EMPTY`, `export.rs`, dictionary, inspection, recovery guides (a fifth command set) and a v6 archive with `v6_compat.rs`. Later waves add repositories, never DDL; a DDL change after W1 is a §8 plan change that refreshes the fingerprint before M6 exits. A new guard test lists every table in `sqlite_master` and fails when one is absent from the counted catalogue, the export list or `MUST_BE_EMPTY`, so a forgotten fan-out cannot pass. Migration remains additive and forward-only; no counted row is seeded. | OQ-11; NFR-M6-09 |
| AD-23 | **MCP is generated from the registry.** `tools/list` = `OperationId::ALL` filtered by the MCP exposure offered for the *current* mode, read through a new `LocalBackend::offered(ExternalInterface)` accessor that re-reads policy on each list (Disabled gives an empty list). Tool name = operation code with `.` replaced by `_` (`job.list` → `job_list`); a test proves the mapping is injective. Routing is one exhaustive, wildcard-free `match` over `OperationId` in `apps/mcp/src/tools.rs`; input schemas are one exhaustive `match` in `schema.rs` built from shared fragments. Tests assert: advertised set = registry-offered set for each of the three modes; every schema's property set = `mcp_fields` ∪ the envelope implied by `RevisionRule`, `keyed` and paging; unknown tool or argument is refused. The hand-written demo list and the `demo` tools are removed. | FR-01, FR-02, FR-05; OQ-20 (I1, C3) |
| AD-24 | **MCP results are bounded, structured and path-free.** List tools take `limit` ≤ `MCP_MAX_PAGE_SIZE` = 100 (default 50) and an opaque cursor; 101 gets the existing page-size refusal (reason `PAGE_SIZE`). Every failure is `CallToolResult::structured_error({code, reason?})`; only `ACCESS_DENIED` ends the session (existing `ends_session`). A compile-time assertion in `registry.rs` fails the build if any operation whose class is Financial, Destructive, Maintenance, Admin or Export has MCP exposure other than Hidden; a property test over `OperationId::ALL` and all modes confirms it at runtime, including aliases and tool names not in the list. A result walker test fails on any key named `bytes`, `path`, `external_path` or `content_base64` and on any string value that parses as an absolute host path. | FR-03, FR-04, FR-06, FR-07; NFR-M6-04 |
| AD-25 | **ActionProposal is a typed, inert, business-dataset record.** `ProposedAction` is a closed enum whose 14 variants each wrap the existing typed request of one allowlisted target operation (§5.1.2); no free-form operation code, SQL, path or policy change can be expressed. Prepare runs the target's own dry run, stores the canonical payload, its SHA-256, the plan digest, the expected revisions of every affected record, the source interface, the source policy revision, the dataset instance and `expires_at = created_at + 24 h` (injected clock). Prepare writes only `act_proposal` and `act_proposal_target` plus one audit row `proposal.create`; it allocates no number, posts nothing and changes no balance or business row. `proposal.create` is class Write, CLI/MCP Write (Read & write only), keyed, audited. | FR-08, FR-09; OQ-12 |
| AD-26 | **Only the GUI reviews and executes; execution re-plans.** `proposal.approve`, `proposal.reject` and `proposal.execute` are registry rows with CLI and MCP exposure Hidden and live in the GUI-only trait `ProposalReview`, which `BusinessBackend` does not include; no CLI command or MCP tool exists for them. Execute recomputes, in order: state is `approved`; not expired; dataset instance equals the stored one (restored or imported proposals are inert); the source interface's current mode is Read & write and its policy revision equals the stored one (any policy change, including off and on again, makes it stale); every stored expected revision still holds; a fresh dry run of the payload has the stored plan digest. Any failure writes `stale` or `expired` with a reason code and executes nothing. On success it calls the same application use case as the GUI action with the fresh plan token and idempotency key `proposal:<id>`, and commits the business change, the audit row and the `executed` transition in one transaction (issuance keeps M5's staged journal under the same key). A business failure leaves the proposal `approved` with `last_failure` set, retryable only on the identical payload. Effective state is computed on every read, so a crash between a policy commit and any materialisation cannot let a stale proposal run. No lock is held during review. | FR-10 to FR-14; PROP-03, PROP-04; NFR-M6-05 |
| AD-27 | **Four M5 reads gain CLI commands; MCP unchanged.** `document.preview`, `issuer.get`, `template.get`, `template.resolve` go from CLI Hidden to Read (MCP stays Hidden); the four test sites that pinned Hidden are updated in the same task. `document preview` writes pages to stdout as a Netpbm PAM stream (`P7`, `TUPLTYPE RGB_ALPHA`, one image per page, concatenated), a documented standard format that needs no codec (M5 AD-19 keeps RGBA8); it is refused on a terminal (`STDOUT_IS_TERMINAL`, exit 2) and has no path option; `--format json` prints page metadata only. A new `issuer` noun is added. | FR-15 to FR-17; OQ-19 |
| AD-28 | **Conformance is total and runs on both backends.** Every operation has a success and a refusal sample in `samples.rs` or a typed `Exemption { reason: ExemptionReason }` (closed enum: desktop action, GUI-only chooser input, GUI-only maintenance); the hard-coded `matches!` in `mode_matrix.rs` is replaced by that enum. One generic suite `contract_suite<B: BusinessBackend>` checks contract behaviour (unknown field refused, page bounds, cursor binding, not-found code, revision-conflict code, Hidden-for-interface denial) and runs against `LocalBackend` and `MockBackend` for every operation family. The mock implements these through shared helpers in `wl_backend_api::contract` and keeps no business rule. | FR-05, FR-18, FR-19; OQ-20 (F-03, F-07) |
| AD-29 | **Package-source check resolves or fails closed.** After the re-verification command, `tests/test_package_sources.py` resolves `include*!(concat!(env!("CARGO_MANIFEST_DIR"), "<literal>"))` and concatenations of string literals; any other computed path fails with file and line instead of a placeholder. New assets use plain literals. | FR-21; OQ-21 |
| AD-30 | **Typed, backend-evaluated list queries.** `JobQuery` and `InvoiceQuery` gain, additively with `#[serde(default)]`: `sort: SortSpec<K>` (one typed key plus direction, optional group key first; stable id tie-break), `search: Option<SearchText>` (≤ 256 chars, NFC, LIKE with escaped wildcards), `date: Option<DateRange<F>>` on the route's declared date field (job deadline, invoice issue date, canon §4.3). Cursor v2 = base64url JSON `{v, op, qh, key, id}` where `qh` is the first 16 bytes of SHA-256 of the canonical query without paging; a cursor presented with another query is `CURSOR_MISMATCH`. `Page<T>` gains `total: Option<u64>`, filled for job and invoice lists with the same predicate. Other grids keep backend default order and mark columns non-sortable; there is no client-side sort of loaded rows. | FR-23, FR-24, FR-26, FR-27, FR-31, FR-34 |
| AD-31 | **Saved views are business data with a versioned definition.** `ui_saved_view` stores one row per named view with kind `view` (grid layout plus filter and sort), `filter` (compound filter only, FR-60) or `dashboard` (widget order, C91). `ViewDefinition v1` is typed JSON validated by the backend against a per-module `ColumnCatalog`; unknown columns are refused on save and dropped with a notice on load. Views are GUI-only (`view.*` CLI/MCP Hidden), in backup and export (FR-25). Grouping forces the group column as the primary backend sort, so groups are contiguous across pages. Multi-selection holds stable ids (≤ 500); "all matches" is offered only to export and carries the query hash (C41). | FR-25, FR-28 to FR-30, FR-33, FR-60 |
| AD-32 | **GUI job executor with lanes.** `apps/gui/src/executor/` replaces the single worker loop: a Read lane (2 threads), a Write lane (1 thread, serialised) and the existing preview thread. Every job has a `JobId`, a `CancelToken` and a `ProgressSink` that forwards `OperationStage`; completion sends an event and calls `request_repaint` (no polling). Writes are transactional, so cancel before the commit boundary rolls back. Reads use separate SQLite connections under WAL; if `store.rs` serialises connections, W2 adds a small read pool. Cross-module invalidation becomes one exhaustive `OperationId → &[Module]` table instead of hand lists in `app.rs`. | FR-35 to FR-38; NFR-M6-02; OQ-20 (I4) |
| AD-33 | **Open records keyed by draft id.** `OpenRecords` maps `DraftId` → `{ kind, record: Option<RecordId>, draft, base_revision, conflict, title }` outside egui memory (C66); `RequestTag` gains `target: Target::View(&'static str) or Target::Record(DraftId)` and replies route by it. Up to 12 records stay open; C66 appears when more than one is open; Ctrl+W and V43 name the record; C53/V73 conflict state is per record. A dataset activation epoch change fails in-flight saves with a local `DatasetChanged` outcome and keeps every draft, marked. | FR-39 to FR-43 |
| AD-34 | **Language and formats are independent settings.** The GUI sends `Command::SetLanguage` to `PreferenceAdmin::set_language` (profile registry, not the business archive, so restore never changes it); startup reads it at generation 0; the OS locale is never read (Italian default holds in `Language::default()`). Regional number and date format becomes its own profile setting `format_region` (`it`, `en_gb`, `en_us`; default `it`) through `profile/0002_format_region.sql`; per-client document locale stays `client.locale`; currency stays per record and base currency; the time zone is the OS zone, shown read-only. Changing one never writes another. | FR-49, FR-50, FR-54 |
| AD-35 | **A real catalog gate.** `tests/check_catalogs.py` (stdlib only) parses the shared catalog and every fragment in `it`, `en` and `.pot` and fails on: msgid missing in a language, fuzzy flag, obsolete or orphaned entry, empty Italian msgstr, placeholder-set mismatch between msgid and each msgstr (plural forms included), and any context used by `tr*` calls in `apps/gui/src` that is absent from the `.pot`. Seeded-defect tests prove each rule. Fragment registration becomes one `fragments!` macro list with plain-literal includes. A new architecture rule fails on sentence-like string literals (`^[A-Z][a-z]+ [a-z]`) in non-test code of `wl-domain` and `wl-persistence` unless allowlisted with a reason (SQL keywords are upper-case and do not match). | FR-51 to FR-53, FR-56, FR-57; NFR-M6-08; OQ-20 (I1) |
| AD-36 | **Search is a derived, rebuildable FTS5 file.** The index lives in `<dataset>/derived/search.sqlite`, outside backup and export. Its meta row holds the dataset instance and the highest `audit_event` id applied; any write path catches up from the audit trail, and a missing, damaged or foreign-instance index is rebuilt from stored data as an executor job. Indexed: code and name of clients, projects, jobs, quotes, invoices; client notes, history text, job work notes and instructions; knowledgebase article text (Markdown reduced to plain text). File and attachment content is never indexed. A query is tokenised in Rust, each term emitted as an FTS5 string literal with doubled quotes plus a prefix star, and bound as a parameter: user text never reaches SQL or FTS syntax. Hits are filtered by archived status and by whether the caller is offered the kind's list operation; results are a top-K list (default 50, max 100, `truncated` flag) with no cursor: "more" opens the module grid with the same text (keyset). | FR-32, FR-61 to FR-64; OQ-18; NFR-M6-03 |
| AD-37 | **Timer state is persisted, elapsed is computed.** One active (`running` or `paused`) session per dataset, enforced by a partial unique index. Each start or resume writes an interval with its UTC start; elapsed = closed intervals + max(0, now − open start) in integer seconds from the injected clock, so a kill loses nothing. On restart a running session opens the C64 recovery prompt (keep running, or stop at a time the user enters, never later than now); a clock that went backwards contributes zero and is flagged. Stop creates a `time_entry`. Corrections insert an immutable `time_entry_correction` row and an audit row. Applying time to a job is a GUI-only dry run then confirm through the existing job-line quantity path with expected revision; seconds convert exactly to hours or minutes, rounded half-up to the line's quantity scale; other unit kinds are `UNIT_NOT_TIME`. | FR-65 to FR-68; OQ-17; NFR-M6-11, NFR-M6-12 |
| AD-38 | **Knowledgebase articles are managed files with registry identity.** Articles are Markdown files under the managed folder `Knowledgebase/` of the Business root (M5 AD-04, AD-05); `kb_article` holds hierarchy, title and the `fs_entry`, and the content hash at last save. Save compares the disk hash with the stored one: different means an external edit, reported as `KB_EXTERNAL_EDIT` with both versions (V136), never overwritten. Markdown is parsed by `pulldown-cmark` (MIT, default features off) inside `wl-application` into typed `ArticleBlock`s; raw HTML is shown as text and links are never opened automatically. Attachments are `kb_attachment` rows on `fs_entry`. | FR-69 to FR-71 |
| AD-39 | **One tabular crate for every file format.** New pure crate `wl-tabular` owns bounded CSV, XLSX and JSON reading and writing, CP1252, UTF-16LE and UTF-8 decoding with BOM detection (in-house tables; no encoding crate) and cell neutralisation. XLSX is read and written with `zip` and `quick-xml`, both already in `Cargo.lock`, so no XLSX crate is added. CSV text cells starting with `=`, `+`, `-`, `@`, tab or CR get a leading apostrophe; numeric columns are emitted unprefixed only when they match the canonical decimal grammar. XLSX text is always an inline string with `quotePrefix`, never a formula. The existing `Rfc4180Renderer` delegates to it before any new writer ships. | FR-75, FR-76, FR-78; OQ-13, OQ-14; NFR-M6-06 |
| AD-40 | **Structured import is a keyed, chunked run.** Scenarios: clients, contacts, jobs (no financial records). Dry run parses with the scenario's explicit `NumberLocale` and `DateOrder` and returns a per-row report; nothing is written. Run is keyed by SHA-256 of bytes and mapping; rows commit in chunks of 500, each row recorded in `imp_row`, so a retry skips done rows and creates no duplicate. Creation goes through the existing use cases (same validation, audit and idempotency). | FR-72 to FR-74, FR-77 |
| AD-41 | **Ancillary reads reuse authoritative services.** `dashboard.get` composes the finance summary, account and list services already used by V89 (no second calculation). `calendar.range` reads dated jobs, quotes, invoices and follow-ups (`client_history.due_on`) for a bounded range (≤ 366 days). Reminders are `cal_reminder` rows; the GUI asks for due reminders with `request_repaint_after(60 s)` (no busy loop); `DesktopPort::notify` uses the XDG notification portal on Linux and returns `Unavailable(NotSupported)` on Windows in M6, where the in-app C49 toast and C50 banner carry the reminder. The client account statement uses the existing built-in `account_statement` template and `document.generate` path. | FR-59, FR-79 to FR-84 |
| AD-42 | **Help and guided flows are GUI composition only.** A route → help-topic table opens V93 on F1; topic text is catalog strings in both languages. Guided creation (C54) chains the existing create forms and operations for client, contact, service, quote, job and invoice; no backend operation is added. | FR-85, FR-86 |
| AD-43 | **TO3000 import engine in `wl-migration`.** Pipeline: inventory → map (owner-replaceable mapping sheet `to3000.v1.json`, column-level, excluded tables and columns named) → dry run (read-only; source hashes recorded before and after) → stage into a separate dataset (`DatasetOrigin::Imported`, existing staged machinery) → reconciliation report → owner signoff in the GUI bound to the report hash → activation through the existing exclusive activation, prior dataset retained. Values are `SourceValue::{Null, Empty, Text}` and map to `Unknown` or `Unavailable` with a reason, never to zero or today; unknown codes are kept verbatim and flagged needs-review (V99). Posted legacy totals are stored, never recomputed; reconciliation compares them per currency to the minor unit. Imported ids are derived deterministically from (source table, source key), so an interrupted retry yields the same dataset as one clean run. Unmapped columns are kept as opaque payload blobs (content store, so backup carries them byte-exact). Credential and access-policy tables are skipped by a denylist and reported as counts and reason codes only; logs carry codes, counts and row numbers, never cell values. | FR-87 to FR-96; OQ-10, OQ-14; MC-04 |
| AD-44 | **Fixtures stay pinned.** TO3000 fixtures come from `crates/fixtures/src/to3000/`, which `generate()` does not call; `GENERATOR_VERSION` and the three existing manifests do not change. Generated files are committed under `tests/fixtures/to3000/` with their own SHA-256 manifest; a test regenerates them in memory and compares bytes. FIN-FX-T06 is a hand-written entry in `fin_fx_t.json`, run through the real backend, backup and restore. | FR-97, FR-98; NFR-M6-10 |
| AD-45 | **Packaging is defined here, proven by CI.** Windows release builds link the C runtime statically (`+crt-static` for `x86_64-pc-windows-msvc`), so the installer needs no separate Visual C++ runtime and no redistributable licence is accepted for the owner; the Inno Setup script is per-user, without admin rights, with Italian and English, and never deletes the data directory. Flatpak gains metainfo, an SVG icon and finish-args limited to wayland, fallback-x11, dri and ipc (files and notifications through portals, no network). `packaging/RELEASE-STATUS` holds the not-releasable marker; `package.sh` injects it into installer name, metainfo and About; `tests/check_release_marker.py` fails if it is missing while no recorded licence decision exists. New CI jobs are listed in §5.5; until a job has run, its matrix rows are PARTIAL with the job name. | FR-100 to FR-105; OQ-08; NFR-M6-13 |
| AD-46 | **Dependency direction (enforced by `tests/check_architecture.py`).** Adapters (`wordlegger`, `wordlegger-cli`, `wordlegger-mcp`, `wordlegger-diagnostics`) keep exactly `wl-backend-api` and `wl-backend-local`. New edges: `wl-tabular` → nothing internal; `wl-migration` → `wl-domain`, `wl-backend-api`, `wl-application`, `wl-tabular`; `wl-persistence` → `wl-tabular`; `wl-backend-local` → `wl-migration`, `wl-tabular`. New allowed externals: `wl-tabular` {csv, zip, quick-xml}; `wl-migration` {serde, serde_json, sha2}; `wl-application` {pulldown-cmark}. A `NETWORK_CRATES` set (reqwest, hyper, h2, rustls, native-tls, openssl, ureq, socket2) is banned in every product closure, and `tokio` may appear only in the MCP closure (stdio transport). Any `Cargo.lock` addition other than `pulldown-cmark` is a plan change needing review. | FR-20; NFR-M6-15, NFR-M6-16; parent §5.3.1, §5.3.13 |

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| `crates/domain` | Existing | New `proposal.rs` (states, reason codes, expiry rule), `timer.rs` (interval arithmetic in integer seconds), `locale_parse.rs` (decimal and date parsing under an explicit `NumberLocale` and `DateOrder`, shared by structured import and TO3000), `search_text.rs` (`SearchText` newtype). `summary.rs`: 18 new `RecordCounts` fields. |
| `crates/backend-api` | Existing | New modules `proposals.rs`, `views.rs`, `search.rs`, `time.rs`, `knowledge.rs`, `calendar.rs`, `transfer.rs`, `dashboard.rs`, `migration.rs`, `contract.rs` (shared conformance helpers), each with its trait; `query.rs` `SortSpec`, `DateRange`, cursor v2, `Page.total`; `registry.rs` rows of §5.1.1 and the compile-time MCP class assertion; `error.rs` codes of §5.1.3; `admin.rs` `format_region`; `mock.rs`; `CONTRACT_VERSION = 4`. Large `finance.rs` is not extended. |
| `crates/application` | Existing | New `proposals/`, `views/`, `search/`, `time_tracking/`, `knowledge/` (with `markdown.rs`), `transfer/`, `dashboard/`, `calendar/`, each with `ports.rs`; `migration_ports.rs`; `dataset_ports.rs` gains `DatasetOrigin::Imported`. Proposal execution calls the existing `finance/`, `pricing.rs`, `crm.rs` and `work.rs` use cases. |
| `crates/tabular` (`wl-tabular`) | **New** | Bounded CSV/XLSX/JSON readers and writers, encodings, neutralisation, limits (AD-39). |
| `crates/migration` (`wl-migration`) | Existing (2 lines) | TO3000 engine: `decode.rs`, `mapping.rs`, `inventory.rs`, `dry_run.rs`, `stage.rs` (produces typed rows for a persistence port), `reconcile.rs`, `report.rs`, `mapping/to3000.v1.json` (AD-43). No SQL. |
| `crates/persistence` | Existing | `migrations/0007_m6.sql`, `migrations/profile/0002_format_region.sql`, `migrations.rs` (schema 7), `dictionary/m6.rs`, `records.rs`, `export.rs` (renderer via `wl-tabular`, new tables), `inspection.rs`, `repo/{proposals,views,list_query,time,knowledge,reminders,transfer,migration}.rs`, `search/` (index file, rebuild, catch-up), `import_load.rs` beside `bulk_load.rs` (only its `MUST_BE_EMPTY` list changes), `staged.rs` (imported origin), `profile.rs` (format region). |
| `crates/authorization` | Existing | Exposes the current policy revision per interface to the proposal revalidation port; no schema change. |
| `crates/platform` | Existing | `desktop.rs` gains `notify` (portal on Linux, `Unavailable` on Windows) (AD-41). |
| `crates/backend-local` | Existing | `lib.rs` `offered()` accessor and wiring; `business/{proposals,views,search,time,knowledge,calendar,dashboard,transfer}.rs`; `imports.rs` beside `restores.rs` (TO3000 staging and activation); `search_index.rs` (catch-up hook after writes); tests `m6_*.rs`, `v6_compat.rs`, `support/samples.rs`, `conformance.rs`, `mode_matrix.rs`. |
| `crates/fixtures` | Existing | `src/to3000/` generator not wired into `generate()` (AD-44). |
| `apps/mcp` | Existing | `main.rs` split into `server.rs`, `tools.rs`, `schema.rs`, `errors.rs` (AD-23, AD-24); demo tools removed. |
| `apps/cli` | Existing | Nouns `issuer`, `proposal`, `search`, `dashboard`, `calendar`, `reminder`, `timer`, `time`, `kb`, `export`, `import`, `migration`; `document preview`, `template get/resolve`; `output.rs` `Answer::Pages` (PAM) (§5.1.5). |
| `apps/gui` | Existing | `executor/` (AD-32), `shell/open_records.rs` (AD-33), `widgets/grid/` (C38–C42, C71, C73), features listed below, `help/`, language and format settings, `i18n` `fragments!`; demo controls and prototype notice removed from `app.rs` and `main_view.rs` (FR-48); module-wide `dead_code` allows removed. |
| `locales/` | Existing | One fragment per new feature (`proposals`, `grid`, `dashboard`, `search`, `calendar`, `time`, `knowledge`, `transfer`, `help`, `migration`) in `it`, `en` and `.pot`. |
| `packaging/`, `scripts/`, `.github/workflows/ci.yml`, `.cargo/config.toml` | Existing | AD-45 artefacts and the CI jobs of §5.5. |
| `tests/` (Python) | Existing | `check_architecture.py` (AD-46, AD-35 literal rule), `test_package_sources.py` (AD-29), new `check_catalogs.py` and `check_release_marker.py` with tests, `check_traceability.py` (PASS needs command, commit, environment; PARTIAL may name a CI job). |
| `docs/` | Existing | `canon/ui-design-bible.md` amendment section only (FR-58); `recovery/*` and `apps/gui/recovery/*` (§6.3); `traceability/*`; `ARCHITECTURE.md` (new crates and edges). |

**GUI scope (canon IDs).**

| Feature folder | Views | Canon components |
|---|---|---|
| `proposals` (W1) | V100, V101, V102, V135 | C75, C76, C90, C43, C47, C51 |
| `widgets/grid` + `jobs`, `invoices` (W2) | V01, V18, V40, V42, V54, V71, V72; job editor V03/V04 | C38, C39, C40, C41, C42, C23, C24, C25, C71, C73, C30, C31 |
| `shell` (W2) | V43, V73 | C66, C53, C48, C70 |
| `settings/preferences` (W3) | V31 | C55, C16, C18 |
| `dashboard`, `search` (W4) | V44, V131, V39 | C44, C91, C23, C47 |
| `calendar` (W4) | V45 | C46, C68, C25 |
| `time` (W4) | V83, V130 | C64, C21, C51 |
| `knowledge` (W4) | V82, V136 | C69, C35, C53 |
| `transfer` (W4) | V84, V133, V56, V134, V132 | C67, C54, C38, C36 |
| `help`, guided flows (W4) | V93; C54 over V57, V58, V34, V61, V03, V19 | C56, C54 |
| `migration` (W5) | V36, V67, V68, V69, V77, V99, V107 | C60, C67, C54, C40 (needs-review cell) |

**File ownership per wave.** A task owns its paths exclusively inside its wave; others read them. Waves run in order, so a path may change owner between waves. "Stubs" are modules the contract task creates so feature tasks never edit `mod.rs` or the shared lists.

| WS | Owns (exclusive within the wave) | Depends on |
|----|------------------|-----------|
| W1-V Re-verify | read-only commands for the 57-sample and `concat!` claims; result recorded in the plan | — |
| W1-C Contract | `crates/backend-api/src/{registry,error,lib,mock,proposals,contract}.rs`, `crates/backend-api/tests/**`, `crates/domain/src/{proposal,lib}.rs`, `crates/application/src/proposals/{mod,ports}.rs` + stubs, `crates/application/src/lib.rs`, `crates/backend-local/src/{lib,business/mod}.rs` | W1-V |
| W1-S Schema 7 | `crates/persistence/migrations/0007_m6.sql`, `crates/persistence/src/{migrations,migration_tests,records,inspection,export}.rs`, `crates/persistence/src/dictionary/{mod,m6}.rs`, `crates/persistence/src/bulk_load.rs` (list only), `crates/domain/src/summary.rs`, `crates/application/src/reconcile.rs`, `tests/fixtures/archives/v6-plain.zip`, `crates/backend-local/tests/v6_compat.rs`, `docs/recovery/*`, `apps/gui/recovery/*` | W1-C |
| W1-P Proposals | `crates/application/src/proposals/*.rs` (not mod/ports), `crates/persistence/src/repo/proposals.rs`, `crates/backend-local/src/business/proposals.rs`, `crates/backend-local/tests/m6_proposals.rs` | W1-C, W1-S |
| W1-K Conformance | `crates/backend-local/tests/{conformance,mode_matrix,m5_templates}.rs`, `crates/backend-local/tests/support/**`, `tests/{check_architecture,test_check_architecture,test_package_sources}.py`, `docs/traceability/README.md` | W1-C |
| W1-M MCP | `apps/mcp/**` | W1-C |
| W1-L CLI | `apps/cli/**` | W1-C |
| W1-G GUI proposals | `apps/gui/src/features/proposals/**`, `apps/gui/src/{worker,app}.rs`, `apps/gui/src/features/mod.rs`, `apps/gui/src/shell/routes.rs`, `apps/gui/src/i18n/mod.rs`, `locales/**/proposals.*` | W1-C, W1-P |
| W2-C Contract | `crates/backend-api/src/{query,views,registry,error,lib,mock}.rs`, `crates/backend-api/tests/**`, `crates/application/src/views/{mod,ports}.rs`, `crates/backend-local/src/{lib,business/mod}.rs` | W1 exit |
| W2-Q Queries & views | `crates/persistence/src/repo/{list_query,views,work}.rs`, the invoice list module under `crates/persistence/src/repo/finance/`, `crates/persistence/src/store.rs` (read pool, if needed), `crates/application/src/{query.rs,views/*}`, `crates/backend-local/src/business/views.rs`, `crates/backend-local/tests/m6_list_query.rs` | W2-C |
| W2-E Executor & open records | `apps/gui/src/{worker,app,messages,main_view}.rs`, `apps/gui/src/executor/**`, `apps/gui/src/shell/**`, `apps/gui/src/forms/**`, `apps/gui/src/features/mod.rs`, `apps/gui/src/acceptance_m6.rs` | W2-C |
| W2-G Grid & editors | `apps/gui/src/widgets/**`, `apps/gui/src/features/{jobs,invoices}/**`, `locales/**/grid.*`, `locales/**/{jobs,invoices}.*` | W2-Q, W2-E |
| W3-L Language & formats | `crates/persistence/migrations/profile/0002_format_region.sql`, `crates/persistence/src/profile.rs`, `crates/backend-api/src/admin.rs`, `apps/gui/src/features/settings/**`, `locales/**/settings.*` | W2 exit |
| W3-I Catalog gate | `tests/{check_catalogs,test_check_catalogs}.py`, `apps/gui/src/i18n/**`, `locales/**` (except W3-L's fragment), `.github/workflows/ci.yml`, `tests/check_architecture.py` (literal rule) | W2 exit |
| W3-X Equivalence | `crates/backend-local/tests/m6_i18n_equivalence.rs` | W2 exit |
| W3-K Canon amendment | `docs/canon/ui-design-bible.md` (appended amendment only), `docs/traceability/canon-coverage-matrix.md`, the `CANON GAP` comments in `apps/gui/src/features/{settings,templates}/` files listed by OQ-16/OQ-28 | W3-L |
| W4-C Contract | `crates/backend-api/src/{search,time,knowledge,calendar,transfer,dashboard,registry,error,lib,mock}.rs`, `crates/backend-api/tests/**`, `crates/application/src/{search,time_tracking,knowledge,transfer,dashboard,calendar}/{mod,ports}.rs`, `crates/backend-local/src/{lib,business/mod}.rs`, `apps/gui/src/{features/mod,worker}.rs` + feature stubs, `apps/gui/src/i18n/mod.rs`, `apps/cli/src/{args,commands/mod}.rs` + command stubs, `apps/mcp/src/{tools,schema}.rs` | W3 exit |
| W4-T Tabular | `crates/tabular/**`, `Cargo.toml`, `Cargo.lock`, `crates/{persistence,backend-local}/Cargo.toml`, the renderer in `crates/persistence/src/export.rs` | W4-C |
| W4-S Search | `crates/domain/src/search_text.rs`, `crates/application/src/search/*`, `crates/persistence/src/search/**`, `crates/backend-local/src/{business/search,search_index}.rs`, `crates/backend-local/tests/m6_search.rs` | W4-C |
| W4-TT Time | `crates/domain/src/timer.rs`, `crates/application/src/time_tracking/*`, `crates/persistence/src/repo/time.rs`, `crates/backend-local/src/business/time.rs`, `crates/backend-local/tests/m6_time.rs` | W4-C |
| W4-K Knowledge | `crates/application/src/knowledge/*`, `crates/application/Cargo.toml`, `crates/persistence/src/repo/knowledge.rs`, `crates/backend-local/src/business/knowledge.rs`, `crates/backend-local/tests/m6_knowledge.rs` | W4-C, W4-T (lock) |
| W4-X Transfer | `crates/domain/src/locale_parse.rs`, `crates/application/src/transfer/*`, `crates/persistence/src/repo/transfer.rs`, `crates/backend-local/src/business/transfer.rs`, `crates/backend-local/tests/m6_transfer.rs` | W4-T |
| W4-D Dashboard & calendar | `crates/application/src/{dashboard,calendar}/*`, `crates/persistence/src/repo/reminders.rs`, `crates/platform/src/{desktop.rs,desktop/**}`, `crates/backend-local/src/business/{dashboard,calendar}.rs`, `crates/backend-local/tests/m6_calendar.rs` | W4-C |
| W4-G1..G6 GUI | one task per folder `apps/gui/src/features/{dashboard,search,calendar,time,knowledge,transfer}/**` plus `apps/gui/src/help/**` in G6, each with its `locales/**` fragment | W4-C and the matching backend task |
| W4-L CLI / W4-M MCP | `apps/cli/src/commands/{search,dashboard,calendar,reminder,timer,time,kb,export,import}.rs` + `apps/cli/tests/m6_ancillary.rs` / `apps/mcp/tests/m6_ancillary.rs` | W4-C |
| W5-C Contract | `crates/backend-api/src/{migration,registry,error,lib,mock}.rs`, `crates/backend-api/tests/**`, `crates/application/src/{migration_ports,dataset_ports,lib}.rs`, `crates/backend-local/src/{lib,business/mod}.rs`, `apps/cli/src/{args,commands/mod}.rs`, `apps/gui/src/{features/mod,worker}.rs` | W4 exit |
| W5-E Engine | `crates/migration/**` | W5-C |
| W5-F Fixtures | `crates/fixtures/src/to3000/**`, `crates/fixtures/src/lib.rs` (module line only), `tests/fixtures/to3000/**`, `tests/fixtures/financial/fin_fx_t.json`, `tests/fixtures/README.md` | W5-C |
| W5-P Staging | `crates/persistence/src/{staged,import_load}.rs`, `crates/persistence/src/repo/migration.rs`, `crates/backend-local/src/imports.rs`, `crates/backend-local/Cargo.toml`, `crates/backend-local/tests/{m6_import,m6_fin_fx_t06}.rs` | W5-E, W5-F |
| W5-G / W5-L | `apps/gui/src/features/migration/**` + `locales/**/migration.*` / `apps/cli/src/commands/migration.rs` + `apps/cli/tests/m6_migration.rs` | W5-P |
| W6-P Packaging | `packaging/**`, `scripts/package.sh`, `.cargo/config.toml`, `tests/{check_release_marker,test_check_release_marker}.py` | W5 exit |
| W6-CI Jobs | `.github/workflows/ci.yml`, `scripts/ci/**` | W6-P |
| W6-T Evidence | `docs/traceability/**`, `tests/{check_traceability,traceability_contract,test_check_traceability}.py`, `docs/ARCHITECTURE.md` | W6-CI |

### 4.2 Component interactions

Crate dependencies after M6 (new crates and edges dashed; enforced by AD-46):

```mermaid
flowchart LR
    GUI[apps/gui] --> API[wl-backend-api]
    CLI[apps/cli] --> API
    MCP[apps/mcp] --> API
    GUI --> LOCAL[wl-backend-local]
    CLI --> LOCAL
    MCP --> LOCAL
    LOCAL --> APP[wl-application]
    LOCAL --> PERS[wl-persistence]
    LOCAL --> AUTH[wl-authorization]
    LOCAL --> PLAT[wl-platform]
    LOCAL --> FIX[wl-fixtures]
    LOCAL -.-> MIG[wl-migration]
    LOCAL -.-> TAB[wl-tabular]
    MIG -.-> APP
    MIG -.-> API
    MIG -.-> DOM[wl-domain]
    MIG -.-> TAB
    PERS -.-> TAB
    PERS --> APP
    APP --> API
    API --> DOM
    FIX --> DOM
```

Proposal prepared by MCP, reviewed and executed in the GUI (AD-25, AD-26):

```mermaid
sequenceDiagram
    participant M as MCP client
    participant S as apps/mcp
    participant B as backend-local (gate + runner)
    participant P as application::proposals
    participant F as application finance use case
    participant D as business.sqlite
    participant G as GUI (V100/V101)
    M->>S: tools/call proposal_create {kind, payload, idempotency_key}
    S->>B: create_proposal (caller Mcp)
    B->>B: gate: mode ReadWrite, op offered, fields allowed
    B->>P: prepare(payload)
    P->>F: dry_run(payload)
    F-->>P: plan (amounts, affected revisions)
    P->>D: INSERT act_proposal (prepared, plan digest, policy rev, expires_at) + audit
    P-->>S: ProposalView {id, state: prepared}
    G->>B: proposal.get(id) (GUI)
    B->>P: effective state + fresh dry run vs stored digest
    P-->>G: ProposalReview (before/after, validation)
    G->>B: proposal.approve(id, expected_revision)
    G->>B: proposal.execute(id, expected_revision)
    B->>P: revalidate (state, expiry, instance, source policy, revisions, digest)
    alt any check fails
        P->>D: UPDATE state = stale or expired (reason)
        P-->>G: ProposalOutcome::Stale(reason)
    else all hold
        P->>F: confirm(payload, fresh token, key proposal:id)
        F->>D: business rows + audit + proposal executed (one transaction)
        P-->>G: ProposalOutcome::Executed(result)
    end
```

Grid query through the executor (AD-30, AD-32):

```mermaid
sequenceDiagram
    participant V as Grid view (C38)
    participant E as executor (Read lane)
    participant B as backend-local
    participant R as persistence list_query
    V->>E: submit(Target::View("jobs"), JobQuery{sort, search, date, page})
    E->>B: job.list(query, cancel, progress)
    B->>R: keyset SELECT bound to query hash
    R-->>B: rows + next cursor{qh} + total
    B-->>E: Page<JobRow>
    E-->>V: Event(tag) then request_repaint
    V->>E: next page with cursor and a changed filter
    E->>B: job.list
    B-->>E: CURSOR_MISMATCH
    E-->>V: restart from first page (no mixed rows)
```

### 4.3 Data flow

- **Proposals.** CLI/MCP request → gate (mode, exposure, field allowlist) → dry run of the target → `act_proposal` row (inert) → GUI review recomputes everything → one transaction for business change, audit and state. Policy lives in `access.sqlite`; the proposal stores only its revision, never the policy.
- **Lists and grids.** Grid state (sort, filters, columns, group) → typed query → backend SQL with bound parameters → page with query-bound cursor. Saved views persist that state in `ui_saved_view` through `view.save`; the GUI never sorts loaded rows.
- **Search.** Committed write → audit row → index catch-up (derived file) → `search.records` escapes text and filters by archived status and offered list operations → hits → open record by stable id.
- **Timer.** Start/pause/resume/stop write intervals; elapsed is computed on read; stop → `time_entry`; apply → dry run, confirm, job-line quantity with expected revision.
- **Knowledgebase.** Save → hash check against disk → managed-file publication (M5 AD-05) → blob version → index catch-up.
- **Export.** Query → application rows → `wl-tabular` writer (neutralised) → `ExportedFile` bytes → CLI stdout or GUI chooser. **Import.** Bytes → decode → map → dry-run report → keyed chunked run through the normal create use cases.
- **TO3000.** Source bytes (read-only, hashed before and after) → inventory → mapping report → staged dataset with provenance tables and opaque payload blobs → reconciliation report → GUI signoff bound to the report hash → exclusive activation; the prior dataset is retained.

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

### 5.1 New or changed API endpoints

There is no HTTP. Endpoints are methods of the typed contract in `crates/backend-api`; `CONTRACT_VERSION` ~ 4 (was 3), additive only: no field is removed or renamed. M3–M5 rules hold: requests `#[serde(deny_unknown_fields)]` implementing `Fields`; `expected_revision` on every update; decimals as canonical text; keyset pages (default 100, max 500; MCP max 100); every long call takes `&CancelToken` and `&dyn ProgressSink`; `UserChosenPath` appears only in GUI-only traits. Every error case below is a `BackendError` code from §5.1.3 or an existing code.

#### 5.1.1 Registry (`registry.rs`)

Notation as in M4/M5: CLI/MCP exposure, "R" Read, "W" Write, "C" Confirm, "—" Hidden. All rows are audited unless the class is Read or Export (existing derivation).

| Operation codes | Class | CLI/MCP | Revision | Keyed | Wave |
|---|---|---|---|---|---|
| `document.preview`, `issuer.get`, `template.get`, `template.resolve` (~ CLI only) | Read | R/— (was —/—) | None | no | W1 |
| `proposal.simulate`, `proposal.list`, `proposal.get` | Read | R/R | None | no | W1 |
| `proposal.create` | Write | W/W | None | yes | W1 |
| `proposal.approve`, `proposal.reject` | Write | —/— | Expected | no | W1 |
| `proposal.execute` | Financial | —/— | Expected | yes (`proposal:<id>`) | W1 |
| `demo.read`, `demo.increment` (~) | Read / Write | R/— , W/— (MCP removed) | as before | no | W1 |
| `job.list`, `invoice.list` (~ query fields only) | Read | R/R | None | no | W2 |
| `view.list` | Read | —/— | None | no | W2 |
| `view.save`, `view.rename`, `view.delete` | Write | —/— | Expected (None on create) | no | W2 |
| `search.records`, `dashboard.get`, `calendar.range`, `reminder.list`, `timer.get`, `time_entry.list`, `kb.list`, `kb.get` | Read | R/R | None | no | W4 |
| `reminder.save`, `reminder.dismiss`, `timer.start`, `timer.pause`, `timer.resume`, `timer.stop`, `kb.save` | Write | W/W | Expected (None on create, start) | no | W4 |
| `time_entry.correct` | Write | C/— | Expected | no | W4 |
| `kb.delete` | Destructive | C/— | Expected | no | W4 |
| `timer.recover`, `time_entry.apply` (dry run + confirm), `kb.resolve_conflict`, `kb.attach` | Write | —/— | Expected | no | W4 |
| `export.records` | Export | R/— | None | no | W4 |
| `import.dry_run`, `import.get` | Read | R/— | None | no | W4 |
| `import.run` | Maintenance | C/— | None | yes | W4 |
| `search.rebuild` | Maintenance | —/— | None | no | W4 |
| `migration.inventory`, `migration.dry_run`, `migration.report` | Read | R/— | None | no | W5 |
| `migration.stage` | Maintenance | C/— | None | yes | W5 |
| `migration.signoff` (signoff + activation), `migration.abandon` | Maintenance | —/— | Expected | no | W5 |

[ASSUMED, OQ-25] `demo.*` stays for the CLI smoke path but leaves MCP, so the MCP list holds only business tools. New `FieldId`s: `proposal.kind`, `proposal.payload`, `proposal.note` (`PROPOSAL_NEW`); `reminder.subject`, `reminder.due_at`, `reminder.note` (`REMINDER`); `timer.job` (`TIMER`); `time.seconds`, `time.reason` (`TIME_CORRECTION`); `kb.parent`, `kb.title`, `kb.body` (`KB_ARTICLE`); `import.scenario`, `import.mapping`, `import.locale` (`IMPORT_RUN`). The nested `proposal.payload` is checked against the *target* operation's full typed request (`deny_unknown_fields`), never against the caller's write allowlist, because only the GUI executes it. Compile-time invariant (AD-24): class ∈ {Financial, Destructive, Maintenance, Admin, Export} ⇒ MCP Hidden. `RecordKind` += `Proposal`, `SavedView`, `TimeSession`, `TimeEntry`, `Article`, `Reminder`, `ImportRun`, `MigrationRun`. `ConsequenceCode` += `ProposalPrepared`, `ProposalExecuted`, `TimeApplied`, `RecordsImported`, `DatasetStaged`.

#### 5.1.2 Action Proposals (`proposals.rs`)

```rust
// Variant payload types stand for the existing request DTO of each target operation; W1-C uses the real names.
pub enum ProposedAction {            // closed; one variant per allowlisted target
    InvoiceIssue(IssueInvoice), CreditNoteIssue(IssueCreditNote),
    PaymentRecord(RecordPayment), RefundRecord(RecordRefund),
    PaymentAllocate(AllocatePayment), RefundAllocate(AllocateRefund), AdjustmentRecord(RecordAdjustment),
    PriceUpdate(UpdatePrice), PriceCopyToClient(CopyPrices),
    BatchInvoiceCommit(BatchInvoiceSelection), BatchPaymentCommit(BatchPaymentItems),
    ClientArchive(ArchiveClient), ProjectCancel(CancelProject), JobCancel(CancelJob),
}
impl ProposedAction { pub fn target(&self) -> OperationId; }  // test: target has CLI Confirm, MCP Hidden
pub struct CreateProposal { pub action: ProposedAction, pub note: Option<String> /* ≤ 2 000 chars */,
                            pub idempotency_key: IdempotencyKey }
pub enum ProposalState { Prepared, Approved, Rejected, Executed, Stale, Expired }
pub enum StaleReason { RevisionChanged, PlanChanged, SourceRevoked, PolicyChanged, DatasetReplaced }
pub struct ProposalView {
    pub id: ProposalId, pub revision: i64, pub kind: OperationId, pub state: ProposalState /* effective */,
    pub reason: Option<StaleReason>, pub source: ExternalInterface, pub created_at: UtcTimestamp,
    pub expires_at: UtcTimestamp, pub reviewed_at: Option<UtcTimestamp>, pub executed_at: Option<UtcTimestamp>,
    pub targets: Vec<RecordRevision>, pub preview: Plan /* stored dry-run plan */, pub last_failure: Option<ErrorCode>,
    pub result: Option<ProposalResult>,
}
pub struct ProposalReview { pub proposal: ProposalView, pub current: Result<Plan, ErrorCode>, pub executable: bool }
pub struct ProposalResult { pub operation: OperationId, pub records: Vec<RecordRef>,
                            pub consequences: Vec<ConsequenceCode>, pub audit_event: AuditEventId }
pub enum ProposalOutcome { Executed(ProposalResult), Stale(StaleReason), Expired, Failed(ErrorCode) }
pub struct ProposalQuery { pub state: Option<ProposalState>, pub source: Option<ExternalInterface>, pub page: PageRequest }

pub trait ProposalBackend {                       // part of BusinessBackend: CLI, MCP, GUI
    fn simulate_proposal(&self, req: &CreateProposal) -> Result<Plan>;          // persists nothing
    fn create_proposal(&self, req: &CreateProposal) -> Result<ProposalView>;
    fn list_proposals(&self, q: &ProposalQuery) -> Result<Page<ProposalView>>;
    fn get_proposal(&self, id: ProposalId) -> Result<ProposalView>;
}
pub trait ProposalReview {                        // GUI-only; not in BusinessBackend
    fn review_proposal(&self, id: ProposalId) -> Result<ProposalReview>;
    fn approve_proposal(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalView>;
    fn reject_proposal(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalView>;
    fn execute_proposal(&self, id: ProposalId, expected_revision: i64, cancel: &CancelToken,
                        progress: &dyn ProgressSink) -> Result<ProposalOutcome>;
}
```

Errors: create in Read-only or Disabled `ACCESS_DENIED`; payload fails the target's dry run → that dry run's code (e.g. `VALIDATION_FAILED`, `NOT_FOUND`), nothing stored; same key, different payload `IDEMPOTENCY_KEY_REUSED`; approve/reject/execute on a non-matching state `INVALID_TRANSITION`; stale revision of the proposal row `REVISION_CONFLICT`; policy store unreadable at execute `ACCESS_DENIED` (fail closed, proposal unchanged). Stale and expired are outcomes, not errors.

#### 5.1.3 Errors (`error.rs`, additive)

Existing codes are reused where they fit: `INVALID_TRANSITION` (proposal or session state), `IDEMPOTENCY_KEY_REUSED`, `REVISION_CONFLICT`, `PLAN_STALE`, `OPERATION_CANCELLED`, `STDOUT_IS_TERMINAL`, `IMPORT_TOO_LARGE`, `ACCESS_DENIED`.

| Code | Raised when |
|---|---|
| `CURSOR_MISMATCH` | cursor's query hash or operation differs from the request (FR-24) |
| `VIEW_NAME_TAKEN` | another view of the same module and kind has the same folded name |
| `VIEW_DEFINITION_INVALID` (field list) | unknown column, sort key or filter for the module, or unsupported version |
| `SEARCH_QUERY_INVALID` | empty after normalisation, over 256 chars or over 16 terms |
| `SEARCH_INDEX_REBUILDING` | index behind by more than 5 000 audit rows or missing; a rebuild job was started |
| `TIMER_ACTIVE` / `TIMER_NOT_ACTIVE` | start with a session already active / pause, resume or stop without one |
| `TIMER_RECOVERY_REQUIRED` | an action on a session that is waiting for the C64 recovery choice |
| `UNIT_NOT_TIME` | applying time to a job line whose unit kind is not hours or minutes |
| `KB_EXTERNAL_EDIT` | disk hash differs from the stored hash at save |
| `KB_TITLE_TAKEN` | sibling article with the same folded title |
| `IMPORT_ENCODING_UNSUPPORTED` | not UTF-8, UTF-16LE (BOM) or the declared CP1252 |
| `IMPORT_AMBIGUOUS_VALUE` | row-report code only: a value that does not match the chosen `NumberLocale` or `DateOrder` exactly |
| `IMPORT_MAPPING_INVALID` (field list) | mapping names an unknown column or target, or maps one target twice |
| `IMPORT_TOO_LARGE` (existing, ~ reused) | file > 256 MiB, XLSX limits of §5.4 exceeded |
| `MIGRATION_SOURCE_CHANGED` | a source file's hash differs from the inventory's |
| `MIGRATION_REPORT_STALE` | signoff presents a report hash that is not the latest reconciliation |
| `MIGRATION_SIGNOFF_REQUIRED` | activation without an accepted signoff |

#### 5.1.4 Lists, views, ancillary and migration contracts

```rust
// query.rs (additive; #[serde(default)] on every new field)
pub struct SortSpec<K> { pub group: Option<K>, pub key: K, pub direction: Direction }   // stable id tie-break
pub struct DateRange<F> { pub field: F, pub from: Option<CivilDate>, pub to: Option<CivilDate> } // inclusive
pub enum JobSortKey { Code, Name, Client, Status, AssignedAt, DeadlineAt, Amount }       pub enum JobDateField { DeadlineAt, AssignedAt, CompletedAt }
pub enum InvoiceSortKey { Number, IssueOn, DueOn, Client, Total, Status }               pub enum InvoiceDateField { IssueOn, DueOn }
// JobQuery += sort: SortSpec<JobSortKey> (default DeadlineAt asc), search: Option<SearchText>, date: Option<DateRange<JobDateField>>
// InvoiceQuery += sort: SortSpec<InvoiceSortKey> (default IssueOn desc), search, date: Option<DateRange<InvoiceDateField>>
// Page<T> += total: Option<u64>
// Cursor v2 payload: {"v":2,"op":"job.list","qh":"<32 hex>","key":<last sort value>,"id":"<record id>"}; ≤ 512 ASCII bytes

// views.rs (GUI-only trait ViewAdmin)
pub enum ViewKind { View, Filter, Dashboard }
pub struct ViewDefinition { pub v: u16 /* 1 */, pub filter: serde_json::Value /* typed per module, validated */,
    pub sort: Option<serde_json::Value>, pub columns: Vec<ColumnState>, pub group_by: Option<ColumnId>,
    pub widgets: Vec<WidgetId> /* Dashboard only */ }
pub struct ColumnState { pub id: ColumnId, pub width: u16 /* ≥ catalogue min */, pub visible: bool, pub order: u16 }
pub struct SavedView { pub id: ViewId, pub revision: i64, pub module: ModuleId, pub kind: ViewKind,
                       pub name: String /* 1..=80 */, pub definition: ViewDefinition, pub dropped_columns: Vec<String> }
pub trait ViewAdmin {
    fn list_views(&self, module: ModuleId, kind: ViewKind) -> Result<Vec<SavedView>>;
    fn save_view(&self, req: &SaveView /* id + expected_revision optional */) -> Result<SavedView>;
    fn rename_view(&self, id: ViewId, name: String, expected_revision: i64) -> Result<SavedView>;
    fn delete_view(&self, id: ViewId, expected_revision: i64) -> Result<()>;
}

// search.rs
pub struct SearchQuery { pub text: SearchText, pub kinds: Vec<SearchKind> /* empty = all offered */,
                         pub include_archived: bool, pub limit: Option<u16> /* default 50, max 100 */ }
pub enum SearchKind { Client, Project, Job, Quote, Invoice, Note, Article }
pub struct SearchHit { pub kind: SearchKind, pub record: RecordRef, pub title: String, pub snippet: String /* ≤ 200 chars, plain */,
                       pub archived: bool }
pub struct SearchResults { pub hits: Vec<SearchHit>, pub truncated: bool }
pub trait SearchBackend { fn search(&self, q: &SearchQuery) -> Result<SearchResults>; }
// GUI-only: SearchAdmin::rebuild_search_index(cancel, progress) -> Result<RebuildReport>

// time.rs
pub enum SessionState { Running, Paused, RecoveryRequired }
pub struct TimerView { pub session: TimeSessionId, pub revision: i64, pub job: JobId, pub state: SessionState,
                       pub elapsed_seconds: u64, pub running_since: Option<UtcTimestamp>, pub clock_went_back: bool }
pub struct TimeEntryView { pub id: TimeEntryId, pub revision: i64, pub job: JobId, pub seconds: u64,
                           pub started_on: CivilDate, pub source: EntrySource, pub corrections: u32, pub applied: bool }
pub trait TimeBackend {
    fn active_timer(&self) -> Result<Option<TimerView>>;
    fn start_timer(&self, job: JobId) -> Result<TimerView>;
    fn pause_timer(&self, id: TimeSessionId, expected_revision: i64) -> Result<TimerView>;
    fn resume_timer(&self, id: TimeSessionId, expected_revision: i64) -> Result<TimerView>;
    fn stop_timer(&self, id: TimeSessionId, expected_revision: i64) -> Result<TimeEntryView>;
    fn list_time_entries(&self, q: &TimeEntryQuery) -> Result<Page<TimeEntryView>>;
    fn correct_time_entry(&self, req: &CorrectTimeEntry /* seconds, reason 1..=500, expected_revision, execution */) -> Result<TimeEntryView>;
}
// GUI-only TimeAdmin: recover_timer(id, Recovery::{KeepRunning, StopAt(UtcTimestamp)}, rev);
//   apply_time(ApplyTime{entry, job_line, expected_job_revision, execution: Execution /* DryRun or Confirm(token) */}) -> Result<ApplyTimePlan or JobView>

// knowledge.rs
pub enum ArticleBlock { Heading { level: u8, text: String }, Paragraph(Vec<Inline>), List { ordered: bool, items: Vec<Vec<Inline>> },
                        Code { text: String }, Quote(Vec<Inline>), Rule }
pub enum Inline { Text(String), Strong(String), Emphasis(String), Code(String), Link { text: String, target: String /* never opened automatically */ } }
pub struct ArticleView { pub id: ArticleId, pub revision: i64, pub parent: Option<ArticleId>, pub title: String,
    pub source: String /* Markdown */, pub blocks: Vec<ArticleBlock>, pub attachments: Vec<FileEntryId> /* metadata only */,
    pub external_edit: bool }
pub trait KnowledgeBackend {
    fn list_articles(&self, parent: Option<ArticleId>, page: PageRequest) -> Result<Page<ArticleSummary>>;
    fn get_article(&self, id: ArticleId) -> Result<ArticleView>;
    fn save_article(&self, req: &SaveArticle /* parent, title 1..=200, body ≤ 1 MiB, expected_revision */) -> Result<ArticleView>;
    fn delete_article(&self, id: ArticleId, expected_revision: i64, execution: Execution) -> Result<DeleteOutcome>;
}
// GUI-only KnowledgeAdmin: resolve_conflict(id, Keep::{Disk, App}, rev); attach(id, UserChosenPath, rev)

// calendar.rs / dashboard.rs
pub struct CalendarQuery { pub from: CivilDate, pub to: CivilDate /* ≤ 366 days */, pub kinds: Vec<CalendarKind>,
                           pub statuses: Vec<CalendarStatus> }
pub struct CalendarEntry { pub kind: CalendarKind /* JobDeadline, JobAssigned, QuoteRequested, InvoiceDue, FollowUp, Reminder */,
                           pub record: RecordRef, pub on: CivilDate, pub at: Option<UtcTimestamp>, pub title: String, pub status: CalendarStatus }
pub trait CalendarBackend {
    fn calendar(&self, q: &CalendarQuery) -> Result<Vec<CalendarEntry>>;               // ≤ 5 000 entries, else INVALID_REQUEST
    fn list_reminders(&self, q: &ReminderQuery /* due_before, state, page */) -> Result<Page<ReminderView>>;
    fn save_reminder(&self, req: &SaveReminder) -> Result<ReminderView>;
    fn dismiss_reminder(&self, id: ReminderId, expected_revision: i64) -> Result<ReminderView>;
}
pub struct DashboardView { pub widgets: Vec<Widget> /* OpenJobs, DueThisWeek, OverdueInvoices, Outstanding per currency,
    RevenueThisYear per currency, UpcomingReminders; amounts from finance.summary */, pub as_of: CivilDate }
pub trait DashboardBackend { fn dashboard(&self) -> Result<DashboardView>; }

// transfer.rs
pub enum TabularFormat { Csv, Json, Xlsx }
pub struct ExportRecords { pub module: ModuleId, pub format: TabularFormat, pub query: serde_json::Value /* the module's typed query */,
                           pub columns: Vec<ColumnId> }
pub enum ImportScenario { Clients, Contacts, Jobs }
pub struct NumberLocale { pub decimal: char /* '.' or ',' */, pub group: Option<char> /* None, '.', ',', ' ', '\u{a0}' */ }
pub enum DateOrder { Dmy, Mdy, Ymd }
pub struct ImportRequest { pub scenario: ImportScenario, pub format: TabularFormat, pub source: ImportSource /* Inline(Vec<u8>) ≤ 256 MiB, or Chosen(UserChosenPath) from the GUI */,
    pub sheet: Option<String>, pub mapping: Vec<FieldMapping>, pub numbers: NumberLocale, pub dates: DateOrder,
    pub idempotency_key: Option<IdempotencyKey> /* required for run */ }
pub struct ImportReport { pub run: Option<ImportRunId>, pub rows: u64, pub valid: u64, pub rejected: Vec<RowProblem>,
                          pub created: u64, pub skipped_done: u64 }
pub struct RowProblem { pub row: u64, pub column: String, pub code: ErrorCode /* never the cell value */ }
pub trait TransferBackend {
    fn export_records(&self, req: &ExportRecords, cancel: &CancelToken) -> Result<ExportedFile>;
    fn import_dry_run(&self, req: &ImportRequest, cancel: &CancelToken) -> Result<ImportReport>;
    fn import_run(&self, req: &ImportRequest, cancel: &CancelToken, progress: &dyn ProgressSink) -> Result<ImportReport>;
    fn import_get(&self, id: ImportRunId) -> Result<ImportReport>;
}

// migration.rs
pub struct SourceFile { pub name: String /* ASCII, safe, ≤ 128 */, pub bytes: Vec<u8> }
pub enum MigrationSource { Inline(Vec<SourceFile>) /* CLI; total ≤ 256 MiB */, Chosen(Vec<UserChosenPath>) /* GUI only; opened read-only */ }
// UserChosenPath has no Deserialize impl, so no CLI or MCP input can carry it
pub struct Inventory { pub files: Vec<SourceFileInfo /* name, sha256, len, encoding, rows */>, pub unknown_files: Vec<String> }
pub struct MappingReport { pub tables: Vec<TableMapping /* mapped, preserved-opaque, excluded(reason) */>,
                           pub problems: Vec<RowProblem>, pub needs_review: u64 }
pub struct ReconciliationReport { pub run: MigrationRunId, pub report_sha256: String,
    pub counts: Vec<CountLine /* table, source, staged */>, pub totals: Vec<TotalLine /* currency, source_minor, staged_minor */>,
    pub discrepancies: Vec<Discrepancy>, pub skipped: Vec<SkipLine /* table, reason code, count */> }
pub trait MigrationBackend {
    fn migration_inventory(&self, src: &MigrationSource) -> Result<Inventory>;
    fn migration_dry_run(&self, src: &MigrationSource, cancel: &CancelToken) -> Result<MappingReport>;
    fn migration_stage(&self, src: &MigrationSource, key: IdempotencyKey, execution: Execution,
                       cancel: &CancelToken, progress: &dyn ProgressSink) -> Result<ReconciliationReport>;
    fn migration_report(&self, run: MigrationRunId) -> Result<ReconciliationReport>;
}
pub trait MigrationAdmin {   // GUI-only
    fn migration_signoff(&self, run: MigrationRunId, report_sha256: String, decision: Signoff /* Accept or Reject */,
                         confirmed: UserConfirmed, cancel: &CancelToken, progress: &dyn ProgressSink) -> Result<ActivationReport>;
    fn migration_abandon(&self, run: MigrationRunId) -> Result<()>;
}
```

`BusinessBackend` gains `ProposalBackend + SearchBackend + TimeBackend + KnowledgeBackend + CalendarBackend + DashboardBackend + TransferBackend + MigrationBackend`; the GUI-only traits are `ProposalReview`, `ViewAdmin`, `SearchAdmin`, `TimeAdmin`, `KnowledgeAdmin` and `MigrationAdmin`. `PreferenceAdmin` gains `format_region()` and `set_format_region(FormatRegion)`. Each new trait is implemented by `MockBackend` through the shared contract helpers; the trait-completeness test in `tests/mock.rs` is updated first.

#### 5.1.5 CLI (`apps/cli`)

| Command | Operation | Output / notes |
|---|---|---|
| `document preview <id> [--page N] [--language it/en]` | `document.preview` | PAM stream on stdout (AD-27); `--format json` = page count, sizes and SHA-256 only; terminal → exit 2 |
| `issuer get`, `template get <id>`, `template resolve --type T [--client C]` | four M5 reads | JSON / table |
| `proposal simulate/create --input F [--idempotency-key K]`, `proposal list/get` | `proposal.*` | no approve, reject or execute subcommand exists |
| `search <text> [--kind K]`, `dashboard`, `calendar --from --to`, `reminder list/save/dismiss` | W4 reads and writes | JSON / table |
| `timer get/start/pause/resume/stop`, `time list/correct --dry-run/--confirm`, `kb list/get/save/delete --dry-run/--confirm` | W4 | |
| `export <module> --format csv/json/xlsx [--input query.json]` | `export.records` | bytes to stdout only; terminal → exit 2 |
| `import dry-run/run/get --scenario S --input F --mapping M [--confirm]` | `import.*` | the CLI reads the user-named file and sends bytes; no path reaches the backend |
| `migration inventory/dry-run/stage/report --input F...` | `migration.*` | stage needs `--confirm` and a key; no signoff or activation command |

Exit codes stay those of CLI-04 (`CURSOR_MISMATCH` and `INVALID_TRANSITION` → 5, `MIGRATION_SOURCE_CHANGED` → 6, `TIMER_*` → 5). The registry "declared equals offered" test covers every new command.

#### 5.1.6 MCP (`apps/mcp`)

`tools/list` returns, for the current mode, one tool per operation whose MCP exposure is offered: name = code with `_` for `.`; `description` = stable English text from `schema.rs`; `inputSchema` = JSON Schema object with `additionalProperties: false`, properties = the operation's `mcp_fields` plus envelope (`id` for get/update, `expected_revision` integer 0..2^53 for Expected writes, `idempotency_key` string 1..=128 for keyed writes, `limit` 1..=100 and `cursor` string ≤ 512 for lists, the typed query fields for lists). `tools/call` → structured content `{result}` or `structured_error {code, reason?}`. Unknown tool or argument: the existing `UNKNOWN_TOOL` / `UNKNOWN_ARGUMENT` refusal (session continues). In Read-only, `proposal_create`, `timer_*`, `reminder_save/dismiss` and `kb_save` are absent from the list and refused if called by name.

### 5.2 Data model changes

Migration `0007_m6.sql`, schema 6 → 7 (AD-22). All tables `STRICT`; ids `TEXT CHECK(length(id) = 32)`; timestamps UTC text as in M4; every table is counted (new `RecordCounts` fields, `#[serde(default)]`). No `*_minor` column is added, so the money-sum check (`TOTALS`) is unchanged. Imported records use the existing tables (with `fin_document_number.origin = 'legacy'`).

```
+ act_proposal(id, kind TEXT /* target operation code, CHECK in the 14 allowlisted codes */, payload TEXT /* canonical JSON */,
      payload_sha256, plan_sha256, plan TEXT /* stored dry-run plan JSON */, source TEXT CHECK(source IN ('cli','mcp')),
      source_policy_revision INTEGER, origin_instance TEXT, note NULL, idempotency_key UNIQUE,
      state CHECK(prepared|approved|rejected|executed|stale|expired), state_reason NULL, last_failure NULL,
      created_at, expires_at, reviewed_at NULL, executed_at NULL, result TEXT NULL, audit_event_id NULL REFERENCES audit_event(id), revision)
      triggers: kind, payload, payload_sha256, plan*, source*, origin_instance, created_at, expires_at immutable;
                rejected|executed|stale|expired rows immutable; transitions only prepared→approved|rejected|stale|expired,
                approved→executed|stale|expired
+ act_proposal_target(proposal_id REFERENCES act_proposal(id), seq, record_kind, record_id, expected_revision NULL, PRIMARY KEY(proposal_id, seq))
      insert-only
+ ui_saved_view(id, module, kind CHECK(view|filter|dashboard), name, name_fold, definition TEXT, definition_version INTEGER,
      created_at, revision)   UNIQUE(module, kind, name_fold)
+ time_session(id, job_id REFERENCES job(id), state CHECK(running|paused|recovery|stopped), created_at, revision)
      UNIQUE INDEX one_active ON time_session((1)) WHERE state IN ('running','paused','recovery')
+ time_interval(session_id REFERENCES time_session(id), seq, started_at, ended_at NULL,
      end_kind NULL CHECK(pause|stop|recovered), PRIMARY KEY(session_id, seq))   CHECK(ended_at IS NULL OR ended_at >= started_at)
+ time_entry(id, job_id REFERENCES job(id), session_id NULL REFERENCES time_session(id), seconds INTEGER CHECK(seconds >= 0),
      started_on, source CHECK(timer|manual), note NULL, applied_at NULL, applied_job_revision NULL, created_at, revision)
+ time_entry_correction(id, entry_id REFERENCES time_entry(id), old_seconds, new_seconds, reason, corrected_at)   insert-only
+ kb_article(id, parent_id NULL REFERENCES kb_article(id), title, title_fold, sort_order INTEGER, fs_entry_id REFERENCES fs_entry(id),
      content_sha256 REFERENCES blob(sha256), created_at, revision)   UNIQUE(parent_id, title_fold); cycles refused by the service
+ kb_attachment(article_id REFERENCES kb_article(id), fs_entry_id REFERENCES fs_entry(id), PRIMARY KEY(article_id, fs_entry_id))
+ cal_reminder(id, subject_kind, subject_id, due_at, note NULL, state CHECK(pending|dismissed), notified_at NULL, created_at, revision)
      INDEX(state, due_at)
+ imp_run(id, scenario CHECK(clients|contacts|jobs), format CHECK(csv|xlsx|json), source_sha256, mapping TEXT, mapping_sha256,
      idempotency_key UNIQUE, state CHECK(running|done|failed|cancelled), rows_total, rows_done, created_at, updated_at)
+ imp_row(run_id REFERENCES imp_run(id), row_no, outcome CHECK(created|rejected), record_kind NULL, record_id NULL,
      reason_code NULL, PRIMARY KEY(run_id, row_no))   /* no cell values */
+ mig_run(id, source_set_sha256 UNIQUE, mapping_version, mapping_sha256, tool_version,
      state CHECK(staged|reconciled|signed_off|activated|rejected|abandoned), report_sha256 NULL, created_at, updated_at)
+ mig_source_file(run_id REFERENCES mig_run(id), name, sha256, byte_len, encoding CHECK(cp1252|utf16le|utf8), row_count,
      PRIMARY KEY(run_id, name))
+ mig_id_map(run_id REFERENCES mig_run(id), source_table, source_key, target_kind, target_id, PRIMARY KEY(source_table, source_key))
+ mig_payload(run_id REFERENCES mig_run(id), source_table, source_key, column_name, blob_sha256 REFERENCES blob(sha256),
      PRIMARY KEY(source_table, source_key, column_name))
+ mig_skipped(run_id REFERENCES mig_run(id), source_table, reason_code, item_count INTEGER, PRIMARY KEY(run_id, source_table, reason_code))
+ mig_signoff(run_id PRIMARY KEY REFERENCES mig_run(id), report_sha256, decision CHECK(accepted|rejected), signed_at)   insert-only

Migration: forward-only, additive (no ALTER of existing tables); old binaries refuse schema 7 as today
Backfill:  none; no counted row is seeded, so v3–v6 archives restore with their summary plus one schema.migrate audit row
Downtime:  none beyond the existing exclusive upgrade with pre-upgrade backup (BAK-12)

profile/0002_format_region.sql (profile registry, not the business archive):
~ profile_setting: + format_region TEXT NOT NULL DEFAULT 'it' CHECK(format_region IN ('it','en_gb','en_us'))
Migration: forward-only, additive; Backfill: default 'it'; Downtime: none

Derived, not part of the schema or of any archive: <dataset>/derived/search.sqlite
  search_meta(key PRIMARY KEY, value)  /* format version, dataset instance, audit watermark */
  search_doc USING fts5(kind UNINDEXED, record_id UNINDEXED, archived UNINDEXED, title, body,
                        tokenize = 'unicode61 remove_diacritics 2')
```

Fan-out of schema 7 (one task, W1-S): `migrations.rs` chain and fingerprint; `dictionary/m6.rs`; `records.rs` counts; `MUST_BE_EMPTY` entries; `export.rs` CSV per table (`definition`, `payload`, `plan` and `mapping` exported as JSON text); `inspection.rs`; `DatasetSummary` pinned JSON; v6 archive fixture and `v6_compat.rs`; the table-catalogue guard test; recovery guides (§6.3). `StaleReason`, `ProposalState` and every `CHECK` list above are mirrored by Rust enums with a test that compares them.

### 5.3 Events / Messages

```
Event: JobProgress (GUI executor, in-process)
Payload: { job: JobId, stage: OperationStage, done: Option<u64>, total: Option<u64> }   // no invented percent (C48)
Producer: executor lane thread via ProgressSink      Consumers: the view that owns the JobId (C48, C70 announcement)
Ordering: per job, FIFO on one channel; a stage never precedes an earlier one of the same job
Idempotency: not required; the latest stage per JobId wins; events of a finished or cancelled job are dropped

Event: JobFinished
Payload: { job: JobId, tag: RequestTag /* target: View or Record(DraftId) */, outcome: Result<Reply, Failure> }
Producer: executor      Consumers: the target view or open record; then the invalidation table (AD-32) marks dependent modules stale
Ordering: per target, newer generation wins; an older generation's reply is discarded (existing latest-wins rule)
Idempotency: required; a reply is applied once, keyed by (target, seq)

Event: ReminderDue
Payload: { reminder: ReminderId, subject: RecordRef, due_at: UtcTimestamp }
Producer: GUI reminder tick (every 60 s, request_repaint_after)      Consumers: C49 toast, C50 banner, DesktopPort::notify
Ordering: by due_at
Idempotency: required; notified_at is written once (GUI-only internal write), so a reminder is notified at most once per dataset

Event: IndexCatchUp (backend-internal)
Payload: { from_audit_id, to_audit_id }
Producer: backend-local after a committed write, or before a search      Consumers: persistence::search
Ordering: monotonic audit ids; the watermark only moves forward inside the index transaction
Idempotency: required; re-applying an audit range upserts the same documents
```

### 5.4 Formats and limits

| Item | Contract |
|---|---|
| Saved view `definition` | `ViewDefinition` JSON v1 (§5.1.4); ≤ 64 KiB; ≤ 64 columns; unknown version → `VIEW_DEFINITION_INVALID` on save, ignored with a notice on load |
| Proposal `payload` | canonical JSON (sorted keys, decimals as strings) of `ProposedAction`; ≤ 256 KiB; `payload_sha256` over those bytes |
| Search text | NFC, trimmed, 1..=256 chars, ≤ 16 terms; each term → `"term"*` with internal `"` doubled; terms joined by AND |
| CSV write | RFC 4180, UTF-8 with BOM, CRLF; text cells neutralised (AD-39); decimals canonical with `.`; dates ISO 8601; currency in its own column |
| XLSX read limits | ≤ 256 MiB file; ≤ 1 000 ZIP entries; ≤ 512 MiB total expanded; per-entry ratio ≤ 100; shared strings ≤ 64 MiB; ≤ 1 048 576 rows, ≤ 256 columns; no external links, macros or DTDs processed |
| XLSX write | one sheet per export; text as inline strings with `quotePrefix`; numbers with ≤ 15 significant digits as numeric cells, longer ones as text and listed in the export report |
| JSON export | array of typed objects; money `{amount: "<canonical>", currency}`; never JSON numbers for money |
| Structured import | ≤ 256 MiB, ≤ 100 000 rows per run; chunk 500 rows; dates under `DateOrder` with 4-digit years only; a value that does not match the chosen `NumberLocale` exactly is `IMPORT_AMBIGUOUS_VALUE` in the row report |
| TO3000 sources | CSV files ≤ 256 MiB in total; encodings UTF-16LE (BOM), UTF-8 (BOM) or the declared CP1252 (undefined bytes 0x81, 0x8D, 0x8F, 0x90, 0x9D become C1 controls and are flagged needs-review); NULL marker per mapping sheet; CRLF and LF accepted |
| Mapping sheet | `crates/migration/mapping/to3000.v1.json`: `{version, tables: [{source, target or "opaque" or {excluded: reason}, key: [columns], columns: [{source, target, type, unit?, null_marker?}]}]}`; credential and policy tables excluded by name |
| PAM page | `P7`, `WIDTH`, `HEIGHT`, `DEPTH 4`, `MAXVAL 255`, `TUPLTYPE RGB_ALPHA`, `ENDHDR`, then RGBA8 rows |

### 5.5 CI jobs (FR-104; definitions in W6, catalogs in W3)

| Job | Runner | Produces (artefact) | Evidence status until run |
|---|---|---|---|
| `catalogs` | ubuntu (container image) | `catalog-report.txt` from `check_catalogs.py` + `msgfmt --check` | runnable here: PASS only with a recorded run |
| `flatpak` | ubuntu-24.04 + flatpak-builder, offline, vendored crates | `wordlegger.flatpak`, build log, `appstreamcli validate` output | PARTIAL (`flatpak`) |
| `windows-installer` | windows-2022 | installer `.exe`; install per-user silently, run `wordlegger-cli session check` in it and en, uninstall, assert data directory remains | PARTIAL (`windows-installer`) |
| `packaged-gates` | windows-2022 and the Flatpak job's output | ACCESS/AUTH, CAP/PROP and TPL suites against installed binaries, both languages | PARTIAL (`packaged-gates`) |
| `native-perf` | ubuntu-24.04 and windows-2022 | JSON of the 100k-row grid benchmark (first page, sort, filter, selection, frame times, idle CPU) with SHA, build profile, hardware | PARTIAL (`native-perf`) |
| `native-a11y` | ubuntu-24.04 and windows-2022 | AccessKit tree dumps of the primary workflows in it and en, keyboard-walk logs; screen-reader runs stay manual | PARTIAL (`native-a11y`) |
| `offline` | ubuntu-24.04 | `strace -f -e trace=network` of a scripted session: 0 `connect` to non-local sockets | PARTIAL (`offline`) |

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

UI states use canon component names: C47 Empty state (no data, no matches, no selection, unauthorized), C48 Loading/progress, C74 Connection/backend error, C53 Conflict resolver, C50 Persistent banner, V43 Unsaved changes.

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | **Empty:** no proposals | V100 shows C47 "no data" with no action (proposals are created by CLI/MCP); `proposal.list` returns an empty page. |
| EC-02 | **Empty:** fresh dataset; no saved views, timer, articles, reminders, import or migration runs | Each surface shows C47 with its single relevant action; reads write nothing; the dashboard shows zero counts and "no amounts" per currency, never a blank card. |
| EC-03 | **Empty:** grid filter or search matches nothing | C47 "no matches" (V42) keeps the search text and active predicates (C25); the footer (C42) shows 0 of total; it is never shown for a failed query (C74 instead). |
| EC-04 | **Empty:** search index missing on first use | `SEARCH_INDEX_REBUILDING`, a rebuild job starts with C48 stages; V39 shows "index being built", never "no results". |
| EC-05 | **Empty:** MCP mode Disabled, or Read-only | Disabled: `tools/list` is empty and every call is `ACCESS_DENIED` (session ends). Read-only: write tools absent and refused by name, the session continues. |
| EC-06 | Proposal payload names an operation outside the allowlist, a Hidden field, unknown fields or another profile's record | Refused at create (closed enum, `deny_unknown_fields`, target dry run); nothing stored. |
| EC-07 | Proposal created in Read-only, or by the GUI | Read-only: `ACCESS_DENIED`; simulation still allowed. GUI: no create path (proposals come from CLI/MCP only). |
| EC-08 | Same idempotency key, same payload / different payload | Same: the stored proposal is returned. Different: `IDEMPOTENCY_KEY_REUSED`. |
| EC-09 | Proposal expires while V101 is open | Approve or execute returns outcome `Expired`; V102 replaces the review; no business change. |
| EC-10 | **Concurrency:** referenced invoice edited after prepare | Review shows the plan differs; execute marks `stale` (`RevisionChanged` or `PlanChanged`), V102; a new proposal is needed. |
| EC-11 | MCP set to Read-only then back to Read & write before execution | Policy revision differs: `stale` (`PolicyChanged` or `SourceRevoked`); re-enabling never revives it. |
| EC-12 | **Concurrency:** crash between the policy commit in `access.sqlite` and any business write | Effective state is computed at read and execute, so the proposal is stale without any materialised row. |
| EC-13 | **Concurrency:** two GUI windows execute the same approved proposal, or a retry after a crash | Optimistic revision on the proposal plus key `proposal:<id>`: one business effect; the second gets the stored result or `REVISION_CONFLICT`; an issuance resumes its journal. |
| EC-14 | Proposal executes but the business rule fails (e.g. over-allocation) | Nothing committed; proposal stays `approved` with `last_failure`; V135 shows the code; reject or retry on the same payload only. |
| EC-15 | Backup restored, or TO3000 dataset activated, with pending or approved proposals | Instance differs: they read as `stale` (`DatasetReplaced`) and never execute; history is kept. |
| EC-16 | MCP caller calls `proposal_execute`, `invoice_issue` or a made-up alias by name | `UNKNOWN_TOOL` (not advertised, not routed); the backend would also refuse Hidden operations for MCP. |
| EC-17 | MCP list with `limit` 0 or 101, or a cursor from another tool or other filters | Page-size refusal; `CURSOR_MISMATCH`; no partial page. |
| EC-18 | MCP result would include a file path or bytes (document, file, template tools) | Those operations are MCP Hidden; the result walker test fails the build if any MCP-offered result type contains them. |
| EC-19 | `document preview` to a terminal, a 0-page draft, or a page out of range | Exit 2 `STDOUT_IS_TERMINAL`; empty PAM stream with JSON metadata `pages: 0`; `OUT_OF_RANGE` exit 5. |
| EC-20 | **Concurrency:** grid scrolls while a filter changes | Old-generation pages discarded; the next page request with the old cursor gets `CURSOR_MISMATCH` and the grid restarts at page 1 (no mixed rows). |
| EC-21 | Sort on a column with many equal values across a page boundary | Stable id tie-break; no row repeated or skipped across pages. |
| EC-22 | Saved view refers to a removed column or an older definition version | Loads with that column dropped and a notice (`dropped_columns`); saving such a definition is `VIEW_DEFINITION_INVALID`. |
| EC-23 | Two views with names differing only in case or accents | `VIEW_NAME_TAKEN` (folded name). |
| EC-24 | **Concurrency:** a long write (batch, import) runs while the user scrolls a list | Read lane serves pages (WAL readers); the write lane shows C48 with stage and cancel; page read ≤ 500 ms p95 (NFR-M6-02). |
| EC-25 | Cancel during a write job, before / after the commit boundary | Before: rollback, `OPERATION_CANCELLED`, nothing changed. After: completes; C48 says it could not be cancelled. |
| EC-26 | Three open job editors, saves return out of order | Replies route by `DraftId`; each draft updates only itself; C66 shows a dirty dot per record. |
| EC-27 | **Concurrency:** record saved elsewhere while open | That record alone shows C53/V73 with its base revision; other open records are unaffected. |
| EC-28 | Restore or activation while records are dirty | Activation requires resolving dirty records (canon §3.3); if an activation still happens, in-flight saves fail with `DatasetChanged` and drafts remain, marked. |
| EC-29 | 13th record opened | The oldest clean record is closed; if all 12 are dirty, opening is refused with a C50 notice asking to save or close one. |
| EC-30 | Ctrl+W or Back with unsaved changes | V43 names the record; Keep editing is the safe default; Discard needs explicit choice. |
| EC-31 | Language set to English, application killed, restarted | English applied at generation 0; OS locale never consulted; a restored archive does not change it. |
| EC-32 | Changing the interface language | `format_region`, client locales, currencies and time zone stay as they were; amounts on the same invoice are identical in both languages (FR-55). |
| EC-33 | Fuzzy, orphaned or placeholder-mismatched catalog entry, or a `tr()` context missing from the `.pot` | `check_catalogs.py` fails naming file, context and rule. |
| EC-34 | Search text with FTS operators (`NEAR`, `*`, `"`, `-`, `:`), SQL fragments, 257 chars or only spaces | Operators are matched as literal terms; `SEARCH_QUERY_INVALID` for length or empty; no SQL or FTS error escapes. |
| EC-35 | Archived client matches a search; MCP caller in a mode without `invoice.list` | Archived hits only with `include_archived`; kinds the caller is not offered are filtered out, and the count does not reveal them. |
| EC-36 | Attachment named "invoice.pdf" containing searchable words | Its content is never indexed; only article text and record fields are. |
| EC-37 | **Concurrency:** index file deleted, damaged or from another dataset | Rebuilt from stored data as a job; searches during the rebuild get `SEARCH_INDEX_REBUILDING`. |
| EC-38 | Timer started twice, or started while another job's timer runs | `TIMER_ACTIVE` (partial unique index; also under a race). |
| EC-39 | Process killed while a timer runs; restarted 3 h later | Session `recovery`; C64 offers keep (counts 3 h) or stop at a chosen time ≤ now; no work is fabricated silently. |
| EC-40 | System clock moved back during a running interval | Interval contributes 0 s; `clock_went_back` shown; nothing negative stored. |
| EC-41 | Apply time to a job line in words or pages, or to a job edited meanwhile | `UNIT_NOT_TIME`; stale job revision `REVISION_CONFLICT` / `PLAN_STALE`; nothing applied twice (`applied_at`). |
| EC-42 | Article edited externally, then saved in the app | `KB_EXTERNAL_EDIT`, V136 shows both versions; the disk file is never overwritten until the user chooses. |
| EC-43 | Article Markdown with raw HTML, a `javascript:` link or a 5 MiB body | HTML rendered as text; links never opened automatically; body > 1 MiB refused `TOO_LONG`. |
| EC-44 | Business root not set when the knowledgebase is opened | C47 with the "choose Business root" action (V35); `BUSINESS_ROOT_NOT_SET` on save. |
| EC-45 | CSV cell `=HYPERLINK(...)`, `+1`, `@SUM`, a leading tab, or a negative amount column | Text cells get a leading apostrophe; numeric columns keep `-12.50` because they match the decimal grammar; XLSX never writes a formula. |
| EC-46 | XLSX import with 2 000 entries, a 1:500 ratio member, an external link or a DTD | `IMPORT_TOO_LARGE` or `IMPORT_UNSAFE_ENTRY` before parsing rows. |
| EC-47 | Import with `1.234,5` under `.` decimal, `03/04/25`, a blank cell for a required field | Row report `IMPORT_AMBIGUOUS_VALUE` or `REQUIRED` with row and column, never the value; dry run writes nothing. |
| EC-48 | **Concurrency:** import interrupted at row 40 000, then retried with the same key | Done rows skipped via `imp_row`; no duplicate; report shows `skipped_done`. |
| EC-49 | Export requested by MCP, or by CLI in Disabled mode | MCP: no tool (Hidden). CLI Disabled: `ACCESS_DENIED` exit 3. |
| EC-50 | Reminder due while the app is closed; desktop notifications unavailable (Windows, no portal) | Shown at next start in C50; `notify` returns `Unavailable` and the in-app C49 toast is used; `notified_at` set once. |
| EC-51 | Calendar range of 3 years or 10 000 entries | `INVALID_REQUEST`; the GUI never asks beyond one year per view. |
| EC-52 | TO3000 file in UTF-16LE without BOM, an unknown encoding, or a CP1252 file with undefined bytes | No BOM and not declared: `IMPORT_ENCODING_UNSUPPORTED`; undefined CP1252 bytes become C1 controls flagged needs-review; raw bytes kept as opaque payload. |
| EC-53 | Source column NULL vs empty string vs unknown code | Kept distinct (`SourceValue`); unknown code stored verbatim and needs-review (V99, C40 amendment); never zero or today. |
| EC-54 | Source file changes between inventory and stage | `MIGRATION_SOURCE_CHANGED`; nothing staged. |
| EC-55 | Signoff of an outdated report, or activation without signoff | `MIGRATION_REPORT_STALE` / `MIGRATION_SIGNOFF_REQUIRED`; prior dataset stays active. |
| EC-56 | Reconciliation discrepancy (count or total per currency differs by 1 minor unit) | Listed in C60; Accept is blocked (MC-04); the owner can only reject, or correct the mapping and stage again. |
| EC-57 | Source contains mail/FTP credentials and access policy tables | Skipped by the denylist; `mig_skipped` holds table, reason and count only; nothing of them in logs, payloads or reports. |
| EC-58 | **Concurrency:** staging killed midway, then retried | Deterministic ids: the staged dataset equals a clean run (NFR-M6-12); the active dataset is untouched. |
| EC-59 | Old archive (schema 3–6) restored | Migrates to 7; new tables empty; counts equal the manifest plus one audit row (v6 compat test). |
| EC-60 | Packaging built while the licence decision is open | Not-releasable marker in installer name, metainfo and About; `check_release_marker.py` fails if missing. |
| EC-61 | Windows uninstall | Program files removed; `%APPDATA%` data directory kept; reinstall opens it (FR-101; PARTIAL until `windows-installer` runs). |

### 6.2 Spec Impact (conditional)

The trigger fires: M6 changes user-visible behaviour (proposals, grid, ancillary features, import), public contracts (MCP tool catalogue, four CLI commands, `CONTRACT_VERSION` 4) and declared limits (§5.4). No spec canon exists (`docs/canon/spec/` is absent; no spec canon (OQ-29)), so no `old:` text can be transcribed and no delta is written; the canon gap stays recorded in §8.

```yaml
spec-deltas: []
```

### 6.3 Help Impact (conditional)

`AGENTS.md` declares no `help-root` and `docs/help/` does not exist, so the M3–M5 convention applies: the user-facing recovery guides in `docs/recovery/` and their identical GUI copies in `apps/gui/recovery/`. Schema 7 adds 18 counted tables the "Check the database" step does not count, and imported source payloads become blobs in `files/`. Paths are relative to the repository root.

```yaml
help-impact:
  - page: docs/recovery/recovery.en.md
    section: 4-check-the-database
    change-type: update
    summary: "Both '4. Check the database' sections (Windows and Linux) gain a fifth command set, for schema-7 archives only, that counts the 18 new act_*, ui_*, time_*, kb_*, cal_*, imp_* and mig_* tables (no new money columns); the schema list adds 7. Same edit in apps/gui/recovery/recovery.en.md."
    related-deltas: []
  - page: docs/recovery/recovery.en.md
    section: recovering-wordlegger-data-without-wordlegger
    change-type: update
    summary: "The files/ row of the archive-content table says that preserved TO3000 source values are also blobs, found through export/csv/mig_payload.csv (blob_sha256), and that the search index is not in the archive because it is rebuilt. Same edit in apps/gui/recovery/recovery.en.md."
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: 4-controllare-il-database
    change-type: update
    summary: "Come per la guida inglese: un quinto gruppo di comandi, solo per gli archivi di schema 7, conta le 18 nuove tabelle act_*, ui_*, time_*, kb_*, cal_*, imp_* e mig_*; l'elenco degli schemi include il 7. Stessa modifica in apps/gui/recovery/recovery.it.md."
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: recuperare-i-dati-di-wordlegger-senza-wordlegger
    change-type: update
    summary: "La riga files/ della tabella dei contenuti spiega che anche i valori di origine TO3000 conservati sono blob, rintracciabili da export/csv/mig_payload.csv (blob_sha256), e che l'indice di ricerca non è nell'archivio perché viene ricostruito. Stessa modifica in apps/gui/recovery/recovery.it.md."
    related-deltas: []
```

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. -->

**Conventions (apply to 7.1, 7.2 and 7.3).** Nothing below was executed; every item is a test to write. Fixtures are synthetic only; expected values are hand-written oracles, never computed by the code under test. A Rust test function name starts with the lower-case parent row ID it proves (`fr_mcp_01_`, `fr_cap_01_`, `fr_prop_02_`, `fr_ux_02_`, `fr_i18n_05_`, `fr_other_04_`, `fr_mig_02_`, `fin_fx_t06_`, `mc_01_`) as in `tests/traceability_contract.py`, never the M6 spec numbers FR-01..FR-105 (OQ-38). Python tests are named `test_<row id>_...`. Spec FR numbers in brackets below are for reading only. A matrix row becomes PASS only with a recorded command, commit and environment from a run in this container; packaged and native gates (MC-01 install runs, MC-02 performance and accessibility, offline, desktop notifications, Windows, Flatpak, second-machine fixture hash) stay PARTIAL naming the CI job until CI runs (OQ-04, OQ-41). Parent-row stems: FR-01..04 `fr_mcp_01`; FR-05 `fr_cap_01`; FR-06,07 `fr_mcp_02`; FR-08,09,10,14 `fr_prop_01`; FR-11..13 `fr_prop_02`; FR-15..17 `fr_cli_01`; FR-18,19 `fr_arch_06`; FR-20 `fr_arch_05`; FR-21,22,105 `fr_test_03`; FR-23..34 `fr_ux_02`; FR-35..38 `fr_ux_05`; FR-39..43 `fr_ux_04`; FR-44,45 `fr_ux_03`; FR-46..48 `fr_ux_01`; FR-49,50 `fr_i18n_01`; FR-51..53 `fr_i18n_02`; FR-54 `fr_i18n_03`; FR-55 `fr_i18n_04`; FR-56,57 `fr_i18n_05`; FR-59..64 `fr_other_01`; FR-65..68 `fr_other_02`; FR-69..71 `fr_other_03`; FR-72..79 `fr_other_04`; FR-80..84 `fr_other_05`; FR-85,86 `fr_other_06`; FR-87..89 `fr_mig_01`; FR-90..93,97 `fr_mig_02`; FR-94 `fr_mig_03`; FR-95,96 `fr_mig_05`; FR-100,101 `fr_build_02`; FR-102 `fr_build_03`; FR-103,104 `mc_01`.

Every bullet names its FR (and EC) coverage; all 105 FRs and all 61 edge cases of §6.1 appear in 7.1 or 7.2. Each unit has at least one failure-path case.


**W1: proposals, registry, MCP, CLI, conformance, package-source and traceability checks**

- [ ] `ProposedAction::target (domain/proposal.rs)` — for each of the 14 variants the returned OperationId has CLI exposure Confirm and MCP Hidden; failure path: a test registry in which a variant targets an MCP-offered operation fails the check naming the variant (FR-08, FR-09, FR-10; EC-06).
- [ ] `ProposalState transition function` — table-driven over all 6x6 pairs: only prepared→approved|rejected|stale|expired and approved→executed|stale|expired succeed; every other pair, and any move out of rejected|executed|stale|expired, returns INVALID_TRANSITION (FR-08, FR-12, FR-13).
- [ ] `effective_state(stored, now, instance, source_mode, source_policy_rev, current_revs)` — table-driven: now == expires_at is expired (boundary, FixedClock); policy revision differs after off then on gives stale PolicyChanged; mode below Read & write gives stale SourceRevoked; instance differs gives stale DatasetReplaced; a changed record revision gives stale RevisionChanged; executed and rejected rows are returned unchanged; priority when several apply is the order of AD-26 (FR-11, FR-12; EC-09, EC-11, EC-12, EC-15).
- [ ] `canonical proposal payload codec + SHA-256` — sorted keys and decimals as strings give byte-identical output on two runs; a payload of 256 KiB + 1 byte, an unknown field, an operation code outside the 14, and a note of 2,001 chars are each refused with the typed code; the digest changes when any amount changes (FR-08; EC-06; §5.4).
- [ ] `proposals::prepare use case (fake ports)` — success path records exactly one write to act_proposal, N writes to act_proposal_target and one audit row proposal.create, and zero calls to the number allocator, ledger and balance ports (FR-09); same key + same payload returns the stored proposal, same key + different payload returns IDEMPOTENCY_KEY_REUSED; a target dry run that fails returns that code and writes nothing (EC-06, EC-08).
- [ ] `proposals::execute use case (fake ports)` — revalidation runs in the AD-26 order (state, expiry, instance, source mode and policy revision, expected revisions, plan digest); each failing step returns the matching Stale or Expired outcome with a reason and calls the finance use case zero times; success calls it once with key proposal:<id>; a business failure returns Failed(code), leaves the state approved and sets last_failure; an unreadable policy store returns ACCESS_DENIED and changes nothing (FR-11, FR-12, FR-13; EC-14).
- [ ] `registry::TABLE shape (backend-api)` — every OperationId has exactly one row; codes are unique; the map code→tool name (dot to underscore) is injective; document.preview, issuer.get, template.get and template.resolve are CLI Read and MCP Hidden; proposal.approve, proposal.reject, proposal.execute are Hidden for both; demo.* is MCP Hidden; proposal.create is Write, keyed, audited; failure path: a mutated copy of the table with a Financial row at MCP Read fails the invariant checker (FR-01, FR-06, FR-10, FR-15, FR-17; NFR-M6-04).
- [ ] `Exposure::permits over class x mode` — for every class (Read, Write, Financial, Destructive, Maintenance, Admin, Export) and every mode (Disabled, Read-only, Read & write), the offered set equals the table of §5.1.1; Hidden is never permitted; Export with CLI Read is permitted in Read-only and refused in Disabled (FR-05, FR-77; EC-05, EC-49).
- [ ] `apps/mcp schema::tool_schema(OperationId)` — exhaustive over OperationId; every schema has additionalProperties false; its property set equals mcp_fields plus the envelope (id for get/update, expected_revision integer 0..2^53 for Expected writes, idempotency_key string 1..=128 for keyed writes, limit 1..=100 and cursor string <= 512 for lists); a schema that omits expected_revision for an Expected write fails (FR-02, FR-03).
- [ ] `apps/mcp error mapper` — table-driven over every BackendError code including the new ones: output is {code, reason?} only; no message text, path, SQL fragment or payload; ends_session is true for ACCESS_DENIED and false for all other codes (FR-04).
- [ ] `apps/mcp page-limit parser` — limit absent gives 50; 1 and 100 accepted; 0, 101, -1, 1.5 and a string are refused with PAGE_SIZE and no partial page; cursor > 512 bytes refused (FR-03; EC-17).
- [ ] `MCP result walker (test helper) ` — fails on keys bytes, path, external_path, content_base64, on a POSIX absolute path, a Windows drive path and a UNC path appearing as any string value, and passes a relative display name; negative control: the walker is run on a seeded forbidden result and must fail (FR-07; EC-18; NFR-M6-04).
- [ ] `CLI args (clap tree)` — nouns issuer and proposal exist; proposal has only simulate, create, list, get; no approve, reject or execute subcommand parses; document preview rejects --output, --out, --path and --file as unknown flags; the declared-equals-offered test covers every M6 command; exit-code map: CURSOR_MISMATCH and INVALID_TRANSITION 5, MIGRATION_SOURCE_CHANGED 6, TIMER_* 5, STDOUT_IS_TERMINAL 2, ACCESS_DENIED 3 (FR-10, FR-15, FR-16; EC-19, EC-49).
- [ ] `PAM page encoder (apps/cli output.rs)` — a 2x1 RGBA page encodes to the exact header P7 WIDTH 2 HEIGHT 1 DEPTH 4 MAXVAL 255 TUPLTYPE RGB_ALPHA ENDHDR plus 8 data bytes; N pages concatenate with N headers; 0 pages give an empty stream; byte length = header + w*h*4 per page; the terminal guard returns STDOUT_IS_TERMINAL before writing a byte (FR-16; EC-19).
- [ ] `conformance completeness check (samples.rs, ExemptionReason)` — every OperationId has a success and a refusal sample or a typed Exemption with a closed-enum reason; a registry row added with neither fails naming the operation; the hard-coded matches! exemption list no longer exists (FR-18; AD-28).
- [ ] `wl_backend_api::contract helpers + contract_suite<B>` — unknown field, page bounds, cursor binding, not-found, revision-conflict and Hidden-for-interface cases all pass on a reference backend; a deliberately divergent mock (returns a result the local backend refuses) fails the suite naming the case (FR-19).
- [ ] `tests/test_package_sources.py::resolve_include` — python unit tests: resolves include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/x")), a concat! of two literals and a plain literal; fails with file and line on a computed path it cannot resolve (variable or non-literal env); the first test records the pre-change result so a stale claim is detected (FR-21; OQ-21).
- [ ] `tests/check_traceability.py + traceability_contract.py` — python unit tests with seeded rows: PASS without command, commit and environment fails; a packaged or native gate row marked PASS without a CI run id fails; a PARTIAL gate row that does not name its CI job fails; FR-TPL-11 independent PDF/A-2u row stays not evidenced; new M6 row IDs are accepted (FR-105, FR-22; NFR-M6-13).

**W2: list queries, grid, executor, open records**

- [ ] `CursorV2 codec` — encode/decode round trip; qh is the first 16 bytes of SHA-256 of the canonical query without paging fields, so page size changes keep it and any change of sort, filter, search or date changes it; malformed base64, JSON of another version, op different from the request, > 512 ASCII bytes and a cursor with an extra key are refused (CURSOR_MISMATCH or the existing cursor error) with no rows (FR-24; EC-17, EC-20).
- [ ] `SortSpec keyset builder (persistence list_query)` — for every JobSortKey and InvoiceSortKey in both directions, with and without a group key, the generated ORDER BY and keyset predicate use a stable id tie-break and bound parameters only; property test: paging through a random dataset with random page sizes returns every row exactly once and in the same order as one unpaged sorted read (FR-23, FR-26, FR-29; EC-21).
- [ ] `SearchText newtype (domain/search_text.rs)` — NFC normalisation and trim; 1..=256 chars; 256 accepted, 257 and whitespace-only refused with SEARCH_QUERY_INVALID; LIKE wildcards % _ and the escape character are escaped; more than 16 terms refused (FR-23, FR-63; EC-34).
- [ ] `DateRange<F>` — from > to is refused; bounds are inclusive; open-ended ranges accepted; the field must be the route declared one (job DeadlineAt, invoice IssueOn); a grid without a date column ignores the global range and reports it (FR-31).
- [ ] `ViewDefinition v1 validator` — unknown column, unknown sort key, unknown filter and unsupported version give VIEW_DEFINITION_INVALID with the field list; 65 columns, a 64 KiB + 1 definition, a width below the catalogue minimum and all columns hidden are refused; on load, columns missing from the catalogue are dropped and listed in dropped_columns (FR-25, FR-28, FR-33, FR-60; EC-22).
- [ ] `fold_name (views, articles)` — names differing only by case or accents ("Fattura", "fattura", "FATTURA", accented variants) fold equal and give VIEW_NAME_TAKEN or KB_TITLE_TAKEN; 0 chars and 81 chars for a view name are refused; 80 accepted (FR-33; EC-23).
- [ ] `GUI GridState (widgets/grid.rs model)` — sorting issues a typed query command and leaves the loaded rows untouched until the new page arrives (assert the row vector is not reordered); a filter or sort change bumps the generation and drops older pages; CURSOR_MISMATCH restarts at page 1; selection holds stable ids, the 501st is refused with a notice; a filter change reports selected ids no longer visible; "all matches" is offered only to export (FR-26, FR-27, FR-30; EC-20; OQ-35).
- [ ] `GridState column layout` — resize clamps at the catalogue minimum; keyboard reorder and resize work with Alt+arrow and arrow keys (C71) with no pointer event; hiding the last visible column is refused and one column remains; layout round-trips through ViewDefinition (FR-28).
- [ ] `GridState grouping` — enabling a group column makes it the primary backend sort; group headers use backend counts, never counts of the loaded rows; removing the group keeps the selection; expand and collapse work by keyboard (FR-29).
- [ ] `GridFooter text (C42)` — shows "loaded N" without a total when Page.total is None; shows "N of total" only when the backend supplied total; never labels the loaded count as the total; 0 of total on an empty filter result, and no footer on a failed query (FR-34; EC-03).
- [ ] `global search model (GUI, V39)` — typing issues one debounced typed search command; results group by kind; Enter or click on a hit emits an open-record intent carrying the RecordRef and opens it in the open-record strip; no hits shows the C47 no-matches state with the query kept; a SEARCH_QUERY_INVALID reply shows a C30 message and no results (FR-32; EC-03, EC-34).
- [ ] `job form validation mapping (features/jobs)` — a backend VALIDATION_FAILED reply with a field list maps to one C30 message per field, focus moves to the first invalid field, the draft and its base revision are preserved; an empty required field and an invalid rate are both reported; a transport or store failure keeps the draft and shows the C74 error with retry; the fast path plus work notes, instructions, status and folder-access controls exist in Project, Independent and Mixed modes (FR-44, FR-45).
- [ ] `executor::Lanes` — Read lane runs two jobs concurrently; the Write lane runs writes strictly in submission order; a read submitted while a write blocks on a latch completes; every job gets a unique JobId and CancelToken; a submitted job whose receiver was dropped is discarded without a panic (FR-35, FR-37).
- [ ] `executor cancel semantics (fake backend with commit-boundary latch)` — cancel before the boundary returns OPERATION_CANCELLED and the fake store shows no change; cancel after the boundary returns the committed result and the UI state "too late to cancel"; cancel acknowledged within 1 s with a 10 ms poll; cancel of an unknown JobId is a no-op (FR-36; EC-25; NFR-M6-02).
- [ ] `ProgressSink forwarding` — per-job FIFO; a stage never precedes an earlier stage of the same job; events of a finished or cancelled job are dropped; with total None no percentage is produced (no invented percent); the latest stage wins in the view (FR-35; §5.3; C48, C70).
- [ ] `executor completion repaint` — a fake egui context counts request_repaint: exactly one per completion, zero while idle (no polling loop, no repaint_after shorter than the 60 s reminder tick) (FR-38).
- [ ] `invalidation table (OperationId → &[Module])` — exhaustive and wildcard-free; every write operation of the registry maps to at least its own module; a registry row added without a mapping fails the build or the test (FR-38; AD-32).
- [ ] `OpenRecords` — three records open with independent drafts, base revisions and conflict state; a reply tagged Target::Record(DraftId) updates only that record; a reply for a closed record is discarded; the 13th open closes the oldest clean record; with 12 dirty records opening is refused with a C50 notice and nothing is lost (FR-39, FR-40; EC-26, EC-29).
- [ ] `OpenRecords::on_dataset_changed` — in-flight saves resolve with DatasetChanged, every draft is kept and marked, a later save of a draft whose record does not exist in the new dataset is refused with an explanation, and no draft is ever written to the new dataset (FR-43; EC-28).
- [ ] `guard (V43) model` — closing one dirty record names that record only and defaults the focus to Keep editing; application close lists every dirty record; Discard needs an explicit choice; Ctrl+W on a clean record closes without a dialog (FR-41; EC-30).
- [ ] `conflict state per record` — a revision conflict on record A sets conflict only for A; B and C keep their state; cancelling the resolver keeps the draft and writes nothing (FR-42; EC-27).

**W3: language, catalogs, canon**

- [ ] `Command::SetLanguage handler` — calls PreferenceAdmin::set_language with the chosen language and updates the UI only on success; a failing store leaves the UI language unchanged and raises a failure notice (nothing half-applied); startup reads the stored language at generation 0 and never reads the operating-system locale (set LANG and LC_ALL to English and start a fresh profile: Italian) (FR-49, FR-50; EC-31).
- [ ] `profile format_region setting` — default it on a fresh profile; en_gb and en_us accepted; any other value refused by the CHECK and by the typed enum; set_language writes no format_region, client.locale or currency (FR-54; EC-32).
- [ ] `i18n tr contexts` — every context has the form module.view.element, named placeholders and plural forms where a count is shown; a tr() with a context absent from the .pot fails naming context, file and line; a run-time built context is rejected; en and it fragments have equal key sets (FR-51, FR-53; EC-33).
- [ ] `tests/check_catalogs.py (python unit tests with seeded defects)` — one seeded defect per rule: msgid missing in a language, fuzzy flag, obsolete (#~) entry, orphan entry unused in code, empty Italian msgstr, placeholder-set mismatch (including inside a plural form), tr() context absent from the .pot, and an Italian msgstr identical to the English msgid (flagged for review); each fails naming file, context and rule; a clean fixture passes; a fragment missing from the fragments! list fails (FR-53, FR-56, FR-57; EC-33; AD-35).
- [ ] `architecture rule for user-facing literals (check_architecture.py)` — a sentence-like literal ("Invoice not found") in non-test code of wl-domain or wl-persistence fails unless allowlisted with a reason; SQL keywords, codes and test modules do not match; an allowlist entry without a reason fails (FR-52; AD-35).
- [ ] `AccessKit tree walker (GUI test helper)` — every interactive node has name, role and value; a seeded status rendered by colour only fails; C43 status labels carry text or icon; progress nodes (C48) expose a name and a value (FR-35, FR-47; NFR-M6-07).
- [ ] `contrast check on canon ColorRole pairs` — text/surface pairs used by M6 views meet 4.5:1 and control borders 3:1 in light and dark themes, computed from the canon §2.2 hex values; focus stroke is 2 pt over hover, selected and error states (FR-47; NFR-M6-07).
- [ ] `canon amendment check (script)` — the ratified body of docs/canon/ui-design-bible.md is byte-identical to the pre-change body; the appended amendment names OQ-16 and OQ-28 and is marked awaiting ratification; the four CANON GAP comments cite it; a seeded edit inside the ratified body fails (FR-58; OQ-03).

**W4: ancillary services**

- [ ] `dashboard composition (application/dashboard)` — widget amounts equal the finance summary service output for two currencies (no second calculation: the fake finance port is called and nothing else); an amount that cannot be valued returns Unavailable with a reason, never 0; an empty dataset returns zero counts and "no amounts" per currency, not blank widgets (FR-59; EC-02).
- [ ] `domain/timer.rs elapsed computation` — elapsed = closed intervals + max(0, now - open start) in integer seconds (u64, no f64); pause and resume sequences with FixedClock; a clock earlier than the open start contributes 0 and sets clock_went_back; property test: random start/pause/resume/stop sequences equal an independent summation oracle (FR-65, FR-66; EC-40; NFR-M6-11).
- [ ] `timer state machine` — start while running or paused gives TIMER_ACTIVE; pause, resume, stop without an active session give TIMER_NOT_ACTIVE; any action on a recovery session gives TIMER_RECOVERY_REQUIRED; stopped is terminal (FR-65; EC-38, EC-39).
- [ ] `time-to-quantity conversion` — 5,400 s to hours at scale 2 gives 1.50; 18 s to hours at scale 2 gives 0.01 (half-up); 1,799 s to minutes gives 29.98 at scale 2; a line whose unit kind is words or pages gives UNIT_NOT_TIME; no float type appears in the module (scan) (FR-68; EC-41; NFR-M6-11).
- [ ] `time correction rules` — a negative or non-integer duration is refused; a reason of 0 or 501 chars is refused; a correction creates an immutable correction row and an audit row holding old value, new value and reason (FR-67).
- [ ] `FTS term builder (search)` — each term becomes "term"* with internal quotes doubled, terms joined by AND; NEAR, *, -, :, (, ), and a lone quote are literal; property test over random strings <= 256 chars: the output is accepted by an in-memory SQLite FTS5 MATCH without error and never alters the number of statements executed (FR-63; EC-34).
- [ ] `search hit filter` — archived hits are dropped unless include_archived; kinds whose list operation the caller is not offered are dropped and truncated/count do not reveal them; limit default 50, 100 accepted, 101 refused (FR-61; EC-35).
- [ ] `Markdown reader (pulldown-cmark wrapper)` — headings, ordered and unordered lists, code, quote and links map to typed ArticleBlock values; raw HTML becomes text; a javascript: link is kept as text target and is never marked openable; body of 1 MiB accepted and 1 MiB + 1 refused TOO_LONG; the default features of the crate are off (FR-69; EC-43; AD-38).
- [ ] `managed article path rules` — titles containing .., a separator, a reserved Windows device name (CON, NUL), a trailing dot or space, or an over-length name are refused by the managed-path rules; a sibling with the same folded title gives KB_TITLE_TAKEN; a parent cycle is refused by the service (FR-69).
- [ ] `article external-edit detector` — disk hash different from kb_article.content_sha256 gives KB_EXTERNAL_EDIT; equal hash saves; a missing file gives the missing state with relink offered, not delete (FR-71; EC-42).
- [ ] `wl-tabular CSV writer: neutralisation table` — text cells "=HYPERLINK(1)", "+1", "-5", "@SUM(A1)", "<TAB>=1" and "<CR>=1" get a leading apostrophe; a numeric column value -12.50 matching the canonical decimal grammar is emitted unprefixed; "-12.5e3" and "1,5" in a numeric column are treated as text and prefixed; property test: no text cell begins with = + - @ tab or CR; UTF-8 BOM, CRLF, quote doubling, decimal point and ISO dates as in §5.4 (FR-76, FR-78; EC-45).
- [ ] `wl-tabular XLSX writer` — text is always an inline string with quotePrefix and the sheet XML contains no formula element; numbers with <= 15 significant digits are numeric cells, a 16-digit value is text and listed in the export report; one sheet per export (FR-75, FR-76, FR-78).
- [ ] `wl-tabular XLSX reader limits` — synthetic archives built in the test (never stored): 1,001 entries, expanded size > 512 MiB, a member with ratio > 100, shared strings > 64 MiB, 1,048,577 rows, 257 columns, an external link, a macro part and a DTD each fail before any row is parsed with IMPORT_TOO_LARGE or the unsafe-entry code; a file inside every limit is read; memory stays bounded (FR-75; EC-46; NFR-M6-06; OQ-39).
- [ ] `wl-tabular decoders` — CP1252 table: all 256 bytes map as specified, 0x80 is the euro sign, undefined bytes 0x81 0x8D 0x8F 0x90 0x9D become C1 controls flagged needs-review; UTF-16LE with BOM decodes; UTF-16 without BOM and not declared gives IMPORT_ENCODING_UNSUPPORTED; an odd byte count in UTF-16 fails with the offset; UTF-8 BOM is stripped; CRLF and LF accepted (FR-87; EC-52).
- [ ] `locale_parse decimals` — 1.234,56 under decimal "," group "." is 1234.56 exactly; the same text under decimal "." is IMPORT_AMBIGUOUS_VALUE; 12.34.56, a misplaced group, a doubled sign and a trailing separator are rejected; an empty cell stays distinct from 0; property tests: format(parse(x)) = x for random valid decimals, random invalid strings never parse, no f64 in the module (FR-73, FR-88; EC-47; NFR-M6-11).
- [ ] `locale_parse dates` — dmy, mdy and ymd; 03/04/2026 is 3 April under dmy and 4 March under mdy; 03/04/25 (2-digit year) and 31/02/2026 are rejected; a missing DateOrder blocks the import instead of defaulting (FR-73; EC-47).
- [ ] `import row report` — RowProblem holds row, column and code only; a test serialises a report built from rows containing sentinel strings and asserts no sentinel appears; required-missing gives REQUIRED, formula-leading text in a text field is reported as rejected (FR-72; EC-47; NFR-M6-06).
- [ ] `import chunk runner (fake store)` — 500-row chunks; every row recorded in imp_row; a retry after a failure injected at chunk k skips recorded rows and creates none twice; skipped_done equals the recorded count; > 100,000 rows or a 256 MiB + 1 file refused with IMPORT_TOO_LARGE (FR-74; EC-48).
- [ ] `calendar range rules` — a range of 367 days and a result of 5,001 entries each give INVALID_REQUEST; a range of 366 days is accepted; kinds and status filters narrow the result; entries carry the owning RecordRef (FR-80, FR-81; EC-51).
- [ ] `reminder due logic` — FixedClock at 09:59 is not due, at 10:00 is due (boundary inclusive); a reminder due while closed is returned once as overdue; notified_at is written once, so a second tick raises nothing; DesktopPort::notify on the Windows port returns Unavailable(NotSupported) (FR-83, FR-84; EC-50).
- [ ] `help route table and guided flows` — every primary Route has a help topic and the topic keys exist in both catalogs; each of the six guided flows (client, contact, service, quote, job, invoice) rejects invalid input with the same error as the full form (FR-85, FR-86).

**W5: TO3000 import engine and fixtures**

- [ ] `SourceValue mapping (wl-migration)` — Null, Empty and Text stay distinct through the mapping; Null and unknown map to Unknown or Unavailable with a reason, never to zero or today; an unknown enum code is stored verbatim and flagged needs-review; property: no output equals 0 or the clock date for a Null input (FR-88; EC-53).
- [ ] `mapping sheet loader (to3000.v1.json)` — a column or target unknown to the schema, or one target mapped twice, gives IMPORT_MAPPING_INVALID with the field list; tables named for mail accounts, FTP accounts and access policy are excluded by name; the sheet version is recorded in the run (FR-87, FR-96; EC-57).
- [ ] `credential denylist` — synthetic tables carrying sentinel secrets (mail password, FTP password, policy row) are skipped; mig_skipped receives table, reason code and count only; the sentinel strings appear in no output of the unit (FR-96; EC-57).
- [ ] `migration run state machine` — staged→reconciled→signed_off→activated, plus rejected and abandoned; every other transition gives INVALID_TRANSITION; activation without signed_off gives MIGRATION_SIGNOFF_REQUIRED (FR-92; EC-55).
- [ ] `reconciliation engine` — a count mismatch and a total difference of 1 minor unit in one currency are each reported as a Discrepancy; Accept is blocked while any discrepancy exists; report_sha256 is deterministic for equal inputs and changes with any line; a signoff carrying another hash gives MIGRATION_REPORT_STALE (FR-91, FR-92, FR-95; EC-55, EC-56).
- [ ] `wl-fixtures::to3000 generator` — two runs are byte-identical; no wall clock, random source or float is used; output contains NULL, empty, unknown-code and CP1252-only characters and a synthetic marker; the three existing SHA-256 manifests and GENERATOR_VERSION are unchanged (read by the test); a scan finds no real name, email or id pattern (FR-98; NFR-M6-10).
- [ ] `report and recovery text (IT/EN)` — import and reconciliation report formatters give the same number of lines, the same figures and the same placeholders in Italian and English; recovery guide it/en have the same headings and command blocks (FR-99; AD-35).

**W1 to W6 cross-cutting: schema, packaging, evidence**

- [ ] `RecordCounts / DatasetSummary serde` — a summary written before schema 7 deserialises with the new fields at 0 (#[serde(default)]); the pinned JSON test lists every new field; the table-catalogue guard fails when a table in sqlite_master is missing from the counted catalogue, the export list or MUST_BE_EMPTY (seeded table) (FR-08, FR-25; NFR-M6-09; AD-22).
- [ ] `tests/check_release_marker.py (python unit tests)` — marker present in installer name, Flatpak manifest, metainfo and About text passes; a shipped name that says only "(development)" fails; a missing marker in any one artefact fails naming it; removal is accepted only with the recorded licence decision file (FR-103; EC-60).
- [ ] `CI workflow parser (python unit test, location set by W6-CI)` — .github/workflows/ci.yml parses as YAML and defines the jobs catalogs, flatpak, windows-installer, packaged-gates, native-perf, native-a11y and offline, each with a named artefact; a job removed in a seeded copy fails (FR-104; §5.5).
- [ ] `packaging static checks` — packaging/windows/wordlegger.iss declares per-user install (PrivilegesRequired lowest), Italian and English languages, the bundled VC runtime or static CRT per AD-45, and an uninstall that leaves the data directory; the Flatpak manifest finish-args contain no --filesystem=host, --filesystem=home or --share=network, include metainfo and icon and install the four executables; a file removed from the staged-tree allowlist fails (FR-100, FR-101, FR-102; EC-61).
- [ ] `dependency inventory check` — pulldown-cmark is pinned with = in Cargo.toml, present in ALLOWED_EXTERNAL and licence-inventory.md; zip and quick-xml are not re-added; no other new crate appears in the Cargo.lock diff; a crate with a licence outside the policy fails (NFR-M6-15; OQ-33).

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

Integration tests use a real `LocalBackend` on a temporary synthetic dataset, the injected `FixedClock`, the existing failure-injection store (`failing_store`) and kill harness (`restore_kill_tests`), and the stdio protocol for MCP. Contract conformance: success and error results are compared with the §5.1 shapes and the §5.1.3 codes. NFR verification is carried by the tests tagged NFR-M6-nn (01 performance and 02 executor: list performance harness, executor and read-during-write tests; 03: search performance, 100k dry run; 04: forbidden-class property; 05: proposal policy tests; 06: hostile import, export and search; 07: AccessKit walk and contrast check; 08: catalog gate; 09: schema 7 and backup tests; 10: fixture reproducibility; 11: arithmetic units; 12: timer kill and import and staging retry; 13: traceability checks; 14: code health gates; 15: dependency inventory check; 16: offline guard). Security-sensitive surfaces covered: MCP boundary, proposal approval path, search and import input, export formula injection, XLSX limits, credential exclusion, error text safety.


**MCP server (apps/mcp/tests/, stdio protocol against a real LocalBackend on a temporary synthetic dataset)**

- [ ] `MCP tools/list x 3 modes` — Read & write: the advertised names equal the set computed by an independent walk of OperationId::ALL (MCP exposure offered for the mode, name with "_" for "."), no demo tool, no hand-listed tool; Read-only: write tools (proposal_create, timer_start, reminder_save, kb_save) absent; Disabled: empty list; the mode is changed between two lists in one session and the second list reflects it (policy re-read on each list) (FR-01; EC-05).
- [ ] `MCP tools/call refusals by name` — in Read-only call proposal_create, timer_start and kb_save by name: refused (unknown or ACCESS_DENIED per §5.1.6) with no write and no audit success row, session continues; in Disabled any call gives ACCESS_DENIED and the session ends; proposal_execute, proposal_approve, invoice_issue and a made-up alias give UNKNOWN_TOOL and the session continues (FR-01, FR-04, FR-10; EC-05, EC-16).
- [ ] `MCP forbidden-class property over OperationId::ALL x 3 modes x name variants` — for every operation of class Financial, Destructive, Maintenance, Admin or Export, and for name variants (dotted code, upper case, trailing space, prefix of an offered tool, camel case): never advertised, never callable, the call writes nothing and records no success audit row; the compile-time assertion and this runtime property agree (FR-05, FR-06; EC-16, EC-49; NFR-M6-04).
- [ ] `MCP input schema enforcement` — for each advertised write tool: an extra argument gives UNKNOWN_ARGUMENT and the session continues; an Expected write without expected_revision, or with 2^53, is refused before any write; a keyed create called twice with the same key and payload leaves one record and returns the stored one, and with another payload returns IDEMPOTENCY_KEY_REUSED (code only) (FR-02; EC-08).
- [ ] `MCP paging` — a dataset with 3 x 100 + 1 clients: client_list default returns 50 and a cursor, limit 100 returns 100, limit 101 and 0 are refused (PAGE_SIZE) with no rows, following cursors returns every client once; a cursor taken from client_list replayed on job_list, a malformed cursor and a cursor after the filter changed give CURSOR_MISMATCH / the cursor error and no rows (FR-03; EC-17).
- [ ] `MCP structured errors` — drive validation failure, revision conflict, busy dataset and damaged dataset through advertised tools: each result is a structured error {code, reason?} with no message text, path or payload and the session stays open; revoke the MCP policy between two calls: the next call returns ACCESS_DENIED and the session ends; no other code ends it (FR-04).
- [ ] `MCP result walker over every offered read tool` — on a dataset holding a document, a managed file whose name contains a drive-letter fragment, and a template: call every offered read tool and run the walker: no bytes, path, external_path or content_base64 key and no absolute path value; the job view returns only the relative display name; document, file and template tools are not offered at all (FR-06, FR-07, FR-17; EC-18).
- [ ] `MCP proposal_create end to end` — in Read & write: PaymentRecord payload with key stores one prepared proposal; a full database comparison before and after (all tables except act_proposal, act_proposal_target and audit_event; balances; fin_document_number; code_allocation; invoice revisions) shows no difference and audit_event gains exactly proposal.create; the request names an out-of-allowlist operation (VOID), a Hidden field, an unknown nested field and another profile record id: each is refused and act_proposal stays empty (FR-09; EC-06, EC-07, EC-08).
- [ ] `MCP Read-only proposals` — proposal_create gives ACCESS_DENIED and stores nothing; proposal_simulate, proposal_list and proposal_get are offered and persist nothing; an empty proposal_list returns an empty page (FR-09; EC-01, EC-07).

**CLI (apps/cli/tests/)**

- [ ] `CLI issuer get, template get, template resolve, document preview` — against a dataset with an issuer, template and multi-page document: JSON and table outputs equal the backend result; Read-only mode succeeds; Disabled mode exits 3 with empty stdout; the registry TABLE, tests/registry.rs, m5_contract.rs, m5_templates.rs and samples.rs now expect CLI Read and MCP Hidden for the four operations (FR-15, FR-17; EC-49).
- [ ] `CLI document preview output` — piped stdout parses as a PAM stream whose page count equals --format json pages and whose per-page SHA-256 equals the metadata; through a terminal-simulating seam the command exits 2 STDOUT_IS_TERMINAL before any byte; a 0-page draft gives an empty stream and pages 0; page N+1 exits 5 OUT_OF_RANGE; no file appears in the working directory; --output and similar flags exit 2 as unknown (FR-16; EC-19).
- [ ] `CLI proposal commands` — simulate persists nothing; create --input F --idempotency-key K stores one proposal; list and get show state and expiry; approve, reject and execute exit 2 as unknown subcommands and do not appear in --help; the declared-equals-offered test covers proposal, search, dashboard, calendar, reminder, timer, time, kb, export, import and migration (FR-09, FR-10, FR-15; EC-07).
- [ ] `CLI export and import exit codes` — export in Disabled mode exits 3 with no bytes; export to a terminal exits 2; import run without --confirm or without a key exits 9 or 2 per CLI-04 and writes nothing; migration stage without --confirm exits 9; no migration signoff or activate subcommand exists (FR-77, FR-92; EC-49; OQ-28b).
- [ ] `architecture check` — python3 tests/check_architecture.py exits 0 and its pending lists (operations without CLI command, operations without conformance sample) are empty; the Python unit tests for it pass (FR-15, FR-18).

**Backend: registry, conformance and offline (crates/backend-local/tests/, crates/backend-api/tests/)**

- [ ] `mode matrix over all operations x 9 CLI/MCP mode pairs` — every non-exempt OperationId has a success sample and a refusal sample; Disabled and Read-only are refused or offered exactly per the registry; exemptions are typed and each carries a reason; a deleted sample fails the test (FR-05, FR-18).
- [ ] `alias and indirect-path denial` — requests naming an unknown operation, an unknown field, a path-like alias and a second operation nested inside a payload field are sent through the CLI and MCP adapters in every mode: each is denied, nothing is written, no success audit row exists (FR-05; EC-06).
- [ ] `contract_suite<B> on LocalBackend and MockBackend` — for each operation family (clients, quotes, pricing, finance, documents, templates, files, proposals, views, search, time, knowledge, calendar, transfer, migration) the same cases pass on both; the trait-completeness test in tests/mock.rs lists no unsupported operation unexpectedly; a seeded divergent mock fails (FR-19).
- [ ] `offline guard` — the dependency closure of apps and backend crates contains no networking crate beyond the allowed local sockets (check_architecture rule); a scripted session of the M6 workflows through the local backend runs with network namespaces unavailable (unshare -n when permitted, otherwise recorded as not run); native strace recording is the offline CI job, PARTIAL until it runs (FR-20; NFR-M6-16).

**Proposals (m6_proposals.rs)**

- [ ] `proposal lifecycle by the GUI caller` — create by an MCP caller, review_proposal returns stored plan and fresh plan equal, approve, execute: the invoice is issued with one allocated number; on a twin dataset the same action done directly gives identical record state and identical audit action codes (normalised); proposal state executed and result recorded in the same transaction (FR-11, FR-13, FR-14).
- [ ] `proposal execute idempotency and crash` — execute twice returns the stored result and creates one effect; kill between commit and reply (failing_store or kill harness) then reopen and execute again: one effect, an issuance journal resumes under key proposal:<id>; two threads executing the same approved proposal: one effect, the other gets the stored result or REVISION_CONFLICT, one document number only (FR-13; EC-13).
- [ ] `proposal stale and expiry` — edit the referenced invoice after prepare: review shows the differing plan, execute gives Stale(RevisionChanged or PlanChanged), state stale, business data unchanged, execute again refused; advance the FixedClock to 24 h exactly: Expired and no change, also when the review was already open; one second before expiry: executable (FR-11, FR-12; EC-09, EC-10).
- [ ] `proposal and policy changes` — MCP Read & write to Read-only and back before execute: stale PolicyChanged, never revived; MCP to Disabled: stale SourceRevoked; the policy commit followed by a simulated crash before any proposal row update: get and execute still compute stale; an unreadable policy store: execute gives ACCESS_DENIED and the proposal row is unchanged (FR-12; EC-11, EC-12; NFR-M6-05).
- [ ] `proposal payload integrity` — a copy of the dataset with the immutability triggers dropped and payload edited: execute refuses on payload_sha256 or plan digest mismatch and changes no business data; on the real dataset a raw UPDATE of kind, payload, plan, source, origin_instance, created_at or expires_at, and any update of a rejected, executed, stale or expired row, is rejected by the triggers; an attempted executed→approved is rejected (FR-11; AD-25; §5.2).
- [ ] `proposal business failure and invalid transitions` — an approved proposal whose allocation exceeds the open amount: execute returns Failed(code), the proposal stays approved with last_failure, nothing partial is committed, retry only on the identical payload, reject allowed; approve of a rejected proposal gives INVALID_TRANSITION; approve with a stale proposal revision gives REVISION_CONFLICT; the GUI has no create path (FR-11; EC-07, EC-14).
- [ ] `proposals through backup, restore and activation` — a dataset with prepared, approved, rejected, executed, stale and expired proposals is backed up and restored into a staged profile: every row and state is present and exported (act_proposal and act_proposal_target CSV); after restore and after a TO3000 activation the pending and approved ones read stale DatasetReplaced, cannot execute, and history is kept (FR-08, FR-12; EC-15).

**Lists, grid queries and saved views (m6_list_query.rs)**

- [ ] `job.list and invoice.list queries` — 1,000 jobs and 1,000 invoices: every sort key in both directions combined with a search text and a date range returns the page predicted by an oracle computed in the test from the seeded vector (not by the code under test); an unknown query field, an unsupported sort key and an inverted date range are refused with no rows; search "Aster" with % and _ matches literally (FR-23, FR-31; EC-34).
- [ ] `cursor binding and stability` — a cursor from sort A presented with sort B or another filter gives CURSOR_MISMATCH; the same cursor after unrelated inserts continues without skipping or repeating a row; 300 jobs with the identical deadline paged by 100: union equals the set, each row once (stable id tie-break); invoices likewise (FR-24; EC-17, EC-20, EC-21).
- [ ] `page total and grouping` — Page.total equals the count of the same predicate for jobs and invoices, 0 for an empty result; grouping by client makes groups contiguous across pages and group counts equal the backend counts (FR-29, FR-34; EC-03).
- [ ] `saved views and filters` — save, rename, apply, delete through ViewAdmin; a stale expected revision gives REVISION_CONFLICT; names differing in case or accents give VIEW_NAME_TAKEN; a definition with an unknown column is refused on save; a stored definition naming a column later removed loads with dropped_columns and the row is untouched; a filter naming a deleted client loads with a notice; view.* is Hidden for CLI and MCP (FR-25, FR-33, FR-60; EC-22, EC-23).
- [ ] `list performance harness (release build)` — 100k jobs and invoices generated synthetically: first page, sort and filter p95 against NFR-M6-01 thresholds, recorded with SHA, profile and hardware; the known FAIL (500-job batch preview over 2 s) is asserted by its own test and stays a visible FAIL unless fixed in W2; native runs are the native-perf job, PARTIAL until it runs (NFR-M6-01; OQ-15).

**GUI integration (apps/gui, acceptance_m6.rs with the real worker over a mock and a local backend)**

- [ ] `executor with a 500-item batch` — the batch runs on the Write lane; the UI loop never blocks for more than 150 ms (frame-gap probe); every stage is announced at least once in order (C48 and C70 state); two long jobs at once keep separate JobIds and progress (FR-35; NFR-M6-02).
- [ ] `cancel through the GUI worker` — cancel before the commit boundary: OPERATION_CANCELLED within 1 s and a dataset hash equal to the one before; cancel after: committed, "too late" shown, records stay; the cancel control is reachable by keyboard (FR-36; EC-25).
- [ ] `reads during a long write (real SQLite, WAL)` — a write held open by a test hook while 20 list page reads run: p95 <= 500 ms and no read fails; if the store serialises connections the test fails and a read pool is required; the failed read of a deleted record leaves the write unaffected (FR-37; EC-24; NFR-M6-02).
- [ ] `open-record flows` — three job editors with replies delivered in reverse order update only their own drafts; a conflict on one shows C53 for it alone; closing one dirty record shows V43 naming it; opening a 13th closes the oldest clean one; restore activation while two are dirty keeps drafts, fails in-flight saves with DatasetChanged and writes nothing to the new dataset (FR-39 to FR-43; EC-26 to EC-30).
- [ ] `keyboard-only workflows (acceptance_tests.rs extended)` — create and edit a job, create and issue an invoice, record a payment and change the language, in Italian and in English, with focus visible asserted at every step; a modal dialog traps Tab and closes with Escape; V01 and V03 follow canon §4.4 order and C31 is reachable (FR-46).
- [ ] `job editor and shell identity (acceptance_m6.rs)` — the job editor opened in Project, Independent and Mixed modes and for a completed job exposes the fast path, work notes, instructions, status and folder-access controls and matches V04 variants; saving with an invalid rate and an empty required field shows field messages and keeps the draft; the shell shows the WordLegger identity (C03) and a scan of the catalogs and of the AccessKit tree finds neither app.prototype_notice nor the demo selector (FR-44, FR-45, FR-48).
- [ ] `AccessKit walk of all M6 screens in IT and EN` — every interactive node has name, role and value; no state is colour-only; zero nodes with an empty name; native screen reader and 200 % scaling runs are the native-a11y job, PARTIAL until it runs (FR-47; NFR-M6-07).
- [ ] `language persistence across restart` — choose English, drop the App and start a new one on the same profile: English at generation 0; restore an archive afterwards: language unchanged; a fresh profile with an English OS locale: Italian; a preference store that refuses the write: UI stays in the previous language with a failure notice (FR-49, FR-50; EC-31).
- [ ] `settings independence and amount equivalence (m6_i18n_equivalence.rs)` — changing the interface language leaves format_region, client.locale, currency and time zone unchanged; the same invoice shown, rendered and exported, and the same multi-currency account statement, in Italian and English carry byte-equal amounts, taxes, discounts and FX values; a client without a document locale gets the documented default (FR-54, FR-55; EC-32).
- [ ] `catalog gate on the repository` — python3 tests/check_catalogs.py exits 0 on the real catalogs and reports 0 missing, fuzzy, orphan, empty and mismatched entries; msgfmt --check passes; the Rust parity test passes; Italian strings identical to English are listed for the review record; the CI workflow runs the gate beyond msgfmt (FR-53, FR-56, FR-57; EC-33; NFR-M6-08; MC-03).
- [ ] `canon amendment diff and traceability` — the ratified canon body is unchanged (hash of the body region); check_traceability.py exits 0 with the OQ-16 and OQ-28 rows citing the amendment; CANON GAP comments cite it (FR-58).

**Search, time, knowledgebase (m6_search.rs, m6_time.rs, m6_knowledge.rs)**

- [ ] `search over structured records, notes and articles` — clients (one archived), projects, jobs, quotes, invoices, a note and an article are found by code, name and text; archived hits only with include_archived; a caller in Read-only and an MCP caller get the same results; a caller not offered invoice.list gets no invoice hit and no revealing count; limit 100 sets truncated when more exist (FR-61; EC-35).
- [ ] `search never indexes attachment content` — a PDF and a text file attached to a job and an attachment named invoice.pdf whose content holds a unique word: searching that word returns nothing, the file names may match; after replacing the file content and rebuilding, still nothing (FR-64; EC-36).
- [ ] `search hostile input` — NEAR, *, ", -, :, unbalanced quotes, a SQL fragment with a statement terminator, 256 chars (ok), 257 and 10,000 chars (SEARCH_QUERY_INVALID), whitespace only: literal matches or the typed refusal, no SQL or FTS error text, the client table row count unchanged (FR-63; EC-34; NFR-M6-06).
- [ ] `search index lifecycle` — delete derived/search.sqlite: search returns SEARCH_INDEX_REBUILDING, a rebuild job runs with stages, results afterwards equal the results before; a damaged file and an index copied from another dataset are rebuilt; a restore rebuilds automatically; archive and export contain no search file; a write after the index exists is found at the next search; 5,000+ audit rows behind triggers a rebuild; V39 shows "index being built" and never "no results" (FR-62; EC-04, EC-37).
- [ ] `search performance` — 100k synthetic records: query p95 <= 300 ms recorded with hardware; a 100k-row dry-run import is in the transfer group (NFR-M6-03).
- [ ] `timer lifecycle and race` — start, pause, resume, stop with FixedClock: the entry equals the sum of running intervals; a second start (same or other job) gives TIMER_ACTIVE; two threads starting at once: exactly one succeeds (partial unique index); stop creates one time_entry (FR-65; EC-38).
- [ ] `timer survives kill` — drop the backend without stopping and reopen with the clock 3 h later: the session is in recovery; before the choice every action gives TIMER_RECOVERY_REQUIRED; KeepRunning counts the 3 h; StopAt(t <= now) stores the trimmed time; StopAt(t > now) is refused; no completed interval is lost (compare intervals before and after); the same test is run through the kill harness used by restore_kill_tests (FR-66; EC-39; NFR-M6-12).
- [ ] `timer clock going back` — reopen with a clock earlier than the open start: the interval contributes 0, clock_went_back is true, stored intervals are untouched and nothing negative is stored (FR-66; EC-40).
- [ ] `time entry correction and audit` — correct an entry with a reason: the entry changes, one immutable correction row and one audit row hold old value, new value and reason; a raw UPDATE of a correction row is rejected; negative seconds and an empty reason are refused; time_entry.correct is CLI Confirm and MCP Hidden (FR-67).
- [ ] `apply time to a job line` — dry run changes nothing; confirm with the expected job revision sets the quantity exactly (5,400 s gives 1.50 on an hours line) and sets applied_at; a second confirm applies nothing more; a job edited meanwhile gives REVISION_CONFLICT or PLAN_STALE with the quantity unchanged; a words line gives UNIT_NOT_TIME (FR-68; EC-41).
- [ ] `knowledgebase managed files` — with a Business root set: nested articles create files under Knowledgebase/ with fs_entry rows and a content hash, tree equals folder; unsafe titles are refused; a symlink attachment escaping the root is refused (Unix-only test, named for the Windows traceability run); an attachment registers as managed with its hash; with no root: BUSINESS_ROOT_NOT_SET on save and C47 data (FR-69, FR-70; EC-44).
- [ ] `knowledgebase external edit` — another program rewrites the article file: the next save gives KB_EXTERNAL_EDIT with both versions, the disk bytes are unchanged, an incident is recorded; resolve Keep::Disk and Keep::App each give the documented result; a deleted file shows missing with relink, not deleted; a 1 MiB + 1 body gives TOO_LONG; HTML and a javascript: link are inert text (FR-71; EC-42, EC-43).

**Transfer: export, import, statement (m6_transfer.rs)**

- [ ] `export CSV, JSON and XLSX of jobs and invoices` — records with money in two currencies, scale-preserving decimals, dates, accents: an independent reader in the test (csv crate, serde_json, a minimal zip+XML reader) recovers typed values equal to the source; JSON money is {amount: string, currency}; no JSON number for money; XLSX has numeric cells for <= 15 digits and text above, no formula element; CSV has BOM and CRLF (FR-76; EC-45).
- [ ] `export formula injection set` — notes and names "=HYPERLINK(1)", "+1", "-5" (text), "@SUM", tab and CR prefixed, with a numeric -12.50 column, exported by CLI and GUI paths to CSV and XLSX: no text cell starts with a trigger, the numeric value is intact (FR-78; EC-45; NFR-M6-06).
- [ ] `export authorization` — CLI Disabled: ACCESS_DENIED exit 3; CLI Read-only: allowed per registry Read exposure; MCP: no export tool in any mode; GUI: succeeds; a request for a module or column the caller may not list is refused; stdout to a terminal exits 2 (FR-77; EC-49; OQ-40).
- [ ] `import dry run` — a 100-row synthetic client CSV with bad rows (1.234,5 under "." decimal, 03/04/25, a formula cell, a missing required field, a duplicate): the report lists row, column and code for each and no cell value; the dataset hash is unchanged; the file is not modified; a 100k-row synthetic file dry-runs within 60 s and bounded memory (record peak RSS) (FR-72, FR-73; EC-47; NFR-M6-03).
- [ ] `import run, retry and interruption` — run with a key: records created through the normal use cases (validation, audit); the same file and key again: zero created and skipped_done = rows; failing store at chunk k then retry: final dataset equals one clean run (export compare); same file with another mapping is a new run; a file of 256 MiB + 1 gives IMPORT_TOO_LARGE; 100,001 rows refused (FR-74; EC-48; NFR-M6-12).
- [ ] `import locale handling` — an Italian-format file (1.234,56 and 31/12/2026) parses exactly under the Italian scenario; the same file under an English scenario is rejected row by row as IMPORT_AMBIGUOUS_VALUE; an ambiguous date with no DateOrder blocks the run (FR-73; EC-47).
- [ ] `XLSX hostile import` — generated in the test: 2,000 entries, a 1:500 ratio member, an external link, a DTD and a macro part each refused before rows are parsed; a valid XLSX within limits round-trips types; logs captured during all import tests contain no cell value (FR-75; EC-46; NFR-M6-06).
- [ ] `account statement in IT and EN` — a client with invoices, payments and a credit note: statements rendered through document.generate in both languages; extracted totals equal finance.summary and each other; a client with no activity produces no document and the empty state data (FR-79, FR-55).

**Dashboard, calendar, reminders (m6_calendar.rs)**

- [ ] `calendar.range and entries` — dated jobs, quotes, invoices and follow-ups across day, week, month and timeline ranges; status filters narrow results; each entry carries the RecordRef that get returns; an archived or deleted target is handled with a typed not-found; 367 days and 5,001 entries give INVALID_REQUEST (FR-80 to FR-82; EC-51).
- [ ] `reminders and notification port` — FixedClock at 09:59 and 10:00; a reminder due while the app was closed appears once as overdue at the next start; notified_at is set once across two ticks; the Linux port fake receives one notification; the Windows port returns Unavailable and the in-app C49 and C50 path is used; real portal and Windows toast behaviour are CI-only, PARTIAL (FR-83, FR-84; EC-50).
- [ ] `dashboard.get` — widgets for jobs, invoices and payments in two currencies equal the finance summary and list services (same calls, no second formula); unvaluable amounts are Unavailable with a reason; a fresh dataset gives zero counts and no amounts (FR-59; EC-02).

**TO3000 import engine (m6_import.rs, m6_fin_fx_t06.rs, apps/cli/tests/m6_migration.rs)**

- [ ] `decode and map synthetic 5D-shaped fixtures` — CP1252 and UTF-16LE files with accents, locale dates and decimals are decoded; staged values equal the hand-written expected JSON oracle; a UTF-16 file without BOM, an unknown encoding and a CP1252 file with undefined bytes behave as EC-52; NULL, empty and unknown codes stay distinct and no value becomes zero or today (FR-87, FR-88; EC-52, EC-53).
- [ ] `migration dry run is read-only` — SHA-256 of every source file before and after is equal; the files are opened read-only (the directory made read-only in the test); the dataset has zero new rows; a source locked by another process gives an actionable error and the file is unchanged; a source file changed between inventory and stage gives MIGRATION_SOURCE_CHANGED (exit 6) and nothing is staged (FR-90; EC-54).
- [ ] `staging and reconciliation` — a separate dataset with DatasetOrigin::Imported; the reconciliation report covers counts, totals per currency and numbers; the active dataset is untouched; a mapping error mid-import discards the staging and exits 8 (FR-91).
- [ ] `signoff and activation gate` — activation without signoff gives MIGRATION_SIGNOFF_REQUIRED (exit 9 for missing confirmation); a signoff presenting an old report hash gives MIGRATION_REPORT_STALE; an injected 1-minor-unit total difference blocks Accept and lists the discrepancy (MC-04); a clean report accepted with a typed confirmation activates through the exclusive path, retains the prior dataset and leaves a pre-operation backup (BAK-12) (FR-92; EC-55, EC-56).
- [ ] `interruption and retry at every stage` — failure injection (failing_store, kill harness) at inventory, decode, stage row k, reconcile, signoff and activation, then retry: the dataset equals a clean run (export CSV compare), ids are deterministic, no document number or id is reused (code_allocation), the active dataset is never altered by a staging kill, the source hashes are unchanged; importing the same source again after activation is refused or yields zero changes (FR-93; EC-58; NFR-M6-12).
- [ ] `opaque payloads and provenance round trip` — synthetic CAT scheme, saved filter, .PX15 and custom-field payloads plus an unrecognised kind: stored in mig_payload as blobs, listed read-only with source identification, and after backup then restore the blob SHA-256 values are identical; mig_id_map has a row for every created record; mig_source_file, checksums and the version manifest survive backup and restore; a duplicate source id is reported, not merged; a record with no mapping row is reported by reconciliation (FR-89, FR-94, FR-95).
- [ ] `credential and policy exclusion` — synthetic mail, FTP credential and access-policy tables with sentinel strings: no sentinel in any table, blob, CSV export, backup archive, report or captured log; mig_skipped holds table, reason code and count; the skipped list appears in the report in both languages (FR-96; EC-57).
- [ ] `FIN-FX-T06 through the real backend` — the hand-written oracle tests/fixtures/financial/fin_fx_t.json (T06 entry) is run through LocalBackend, then backup and restore: results equal the oracle to the minor unit before and after restore; a guard test fails if the oracle file is regenerated by code (pinned hash and "hand-written" marker) (FR-97; MC-04).
- [ ] `fixture reproducibility` — the new generator run twice in one process and in two processes gives equal hashes; the three existing manifests and GENERATOR_VERSION are unchanged; the same hash is compared on the Linux and Windows CI jobs (second machine PARTIAL until CI) (FR-98; NFR-M6-10).
- [ ] `CLI migration commands` — inventory, dry-run, stage and report with --input files; stage needs --confirm and a key; exit codes 5, 6, 8, 9 as in §5.1.5; no signoff or activate command; output contains no raw cell value (FR-91, FR-96; OQ-28b).
- [ ] `reports and recovery in IT and EN (m6_i18n_equivalence.rs)` — import and reconciliation reports generated in both languages have equal line counts and figures; docs/recovery/recovery.it.md and recovery.en.md and their apps/gui/recovery copies are identical pairs per language and have the same steps (FR-99).

**Schema 7, archives and recovery**

- [ ] `schema 6 → 7 and old archives` — archives of schema 3, 4, 5 and 6 (tests/fixtures/archives, new v6-plain.zip) restore and migrate to 7; new tables are empty; counts equal the manifest plus one schema.migrate audit row; old binaries refuse schema 7; the table-catalogue guard fails on a seeded extra table (EC-59; NFR-M6-09; AD-22).
- [ ] `backup, restore and export of every new table` — rows inserted in all 18 new tables and the profile setting: backup then restore into a staged profile gives equal counts and rows; the export has one CSV per table with definition, payload, plan and mapping as JSON text; the dictionary and inspection list them; the recovery-guide fifth command set (run with the sqlite3 shell in the container) counts the 18 tables of a schema-7 archive; no search index file in the archive (FR-08, FR-25, FR-94; NFR-M6-09).

**Packaging, CI and evidence**

- [ ] `catalogs CI job (runnable here)` — scripts/ci catalog step output catalog-report.txt equals the local run of check_catalogs.py and msgfmt --check; recorded with command, commit and environment (FR-56, FR-104; MC-03).
- [ ] `flatpak, windows-installer, packaged-gates, native-perf, native-a11y, offline (CI-only)` — each job is defined and its script is syntax-checked here (bash -n, shellcheck, YAML parse); the expected artefact and assertions are those of §5.5; Flatpak offline build and appstreamcli validate, Windows silent per-user install then wordlegger-cli session check in it and en then uninstall with data directory kept, ACCESS/AUTH, CAP/PROP and TPL suites on installed binaries, the 100k-row benchmark, AccessKit dumps and keyboard walks, and strace of a scripted session are recorded PARTIAL naming the job until a CI run exists; never PASS here (FR-100 to FR-102, FR-104; EC-61; MC-01, MC-02; NFR-M6-01, NFR-M6-07, NFR-M6-16).
- [ ] `traceability matrix at wave end` — python3 tests/check_traceability.py exits 0 with the M6 rows; every row PASS has command, commit and environment recorded from a run in this container; every packaged or native gate not run is PARTIAL with its job named; PDF/A-2u independent validation remains not evidenced; the README lines about the 57 samples and the concat! failure match the re-verification result; unix-only and windows-only tests are listed in the contract exemption (FR-22, FR-105; NFR-M6-13; OQ-41).
- [ ] `code health gates` — cargo fmt --check, cargo clippy --workspace --all-targets --locked -D warnings, cargo test --workspace --locked and scripts/test.sh are run and their output recorded; a script test finds 0 module-wide dead_code allowances in apps/gui and no file over 1,500 lines that grew; every new operation has a registry row, audit code and sample (NFR-M6-14).

### 7.3 Acceptance tests

<!-- OWNER: sp-pm (initial draft), sp-qa (enrichment).
     Map each FR to at least one acceptance test.
     "Existing tests affected" lists tests that must break or be updated
     because the FR changes existing behaviour. Leave blank for net-new behaviour.

     UI-visible FRs: every FR that produces, modifies, or controls a user-visible
     surface (component, screen, state, motion, layout, copy that appears on
     screen) MUST have at least one acceptance test row whose Then clause asserts
     compliance with ${docs-root}/canon/ui-design-bible.md — e.g. "Then the empty
     state renders the EmptyState component in its `idle` variant per canon
     §components.EmptyState". Use canon vocabulary (component names, state IDs,
     token IDs) rather than generic prose. sp-qa enforces this in its
     UI-compliance coverage step. If the canon file is absent, sp-qa surfaces
     the canon-absent notice instead and tests fall back to feature-intrinsic
     assertions. -->

Canon present: `docs/canon/ui-design-bible.md` (component IDs C01-C92, views V01-V138). Rows citing C/V IDs assert canon compliance for UI-visible FRs. No tokens are named here because the canon token IDs are the architect's and QA's to cite.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | A backend in Read & write mode for the MCP caller | tools/list is requested | The tools equal the set the registry offers to MCP in that mode, none is hand-listed in apps/mcp, and the old demo tools are advertised only if the registry offers them | apps/mcp stdio_protocol.rs tests that assume two demo tools |
| FR-01 | The same backend switched to Read only, and then to Disabled | tools/list is requested again each time | Read only lists read operations and proposal-free reads only; Disabled refuses with ACCESS_DENIED and lists nothing |  |
| FR-02 | A write tool such as a client update | Its schema is read from tools/list | It requires expected_revision and rejects an extra argument with the unknown-argument error |  |
| FR-02 | A keyed create tool | It is called twice with the same idempotency key and payload | One record exists; a call without the key is refused before any write |  |
| FR-03 | A list tool over 3 x MAX_PAGE_SIZE rows | It is called with the default size, then with MAX_PAGE_SIZE+1 | The default page is bounded with a cursor; the oversize request is refused with a structured error |  |
| FR-03 | A cursor from one tool call | It is replayed after the data changed or with a malformed value | The call fails with the cursor error and returns no rows |  |
| FR-04 | Any advertised tool and a failing backend (validation, conflict, busy dataset) | The tool is called | The result carries a code only, with no business payload or path, and the session stays open |  |
| FR-04 | A caller whose policy is revoked mid-session | The next tool call is made | ACCESS_DENIED is returned and the session ends; no other code ends it |  |
| FR-05 | Every OperationId in OperationId::ALL and the alias/indirect-path set | Each is called for CLI and MCP in every access mode pair | Operations the mode does not offer are refused with ACCESS_DENIED; no unknown operation or field is accepted | FR-CAP-01 matrix row (PARTIAL, "not proven") |
| FR-05 | A request naming an unknown operation, an unknown field and a path-like alias | It is sent through the CLI and MCP adapters | Each is denied and nothing is written or audited as a success |  |
| FR-06 | The full registry | The MCP set is computed for Read only and Read & write | No Financial, Destructive, Maintenance, Admin or Export-with-content operation appears, found by a property over OperationId::ALL |  |
| FR-06 | A client calling a hidden financial tool by name | The call is made in Read & write mode | It is refused as unknown or denied and no financial record changes |  |
| FR-07 | A document and a managed file attached to a job | An MCP tool that references them is called | The result holds identifiers and metadata only: no bytes, no base64, no host path |  |
| FR-07 | A job whose file name contains a host path fragment | Its MCP view is returned | Only the relative display name is present, never an absolute path |  |
| FR-08 | A fresh migrated dataset | The proposal table is inspected and a proposal is prepared | The proposal exists in the business dataset with state prepared and the migration passes the v3, v4 and v5 compatibility tests | compat tests v3/v4/v5, DatasetSummary pinned JSON, MUST_BE_EMPTY list |
| FR-08 | A dataset with proposals in several states | A portable archive is made and restored into a staged profile | Every proposal and state is present after restore and listed in the export and recovery guides |  |
| FR-09 | An MCP caller in Read & write mode | A proposal to void an invoice is prepared | The proposal is stored as prepared and no balance, document number, ledger or invoice revision changed |  |
| FR-09 | A caller in Read only mode | The same prepare operation is called | It is refused by the registry mode rule and nothing is stored |  |
| FR-10 | The registry and the CLI and MCP command trees | Operations are searched for approve, reject or execute | None is exposed to CLI or MCP; the GUI caller alone can invoke them |  |
| FR-10 | An MCP client that guesses a proposal-approve tool name | It calls the name | The call is denied and the proposal stays prepared |  |
| FR-11 | A prepared proposal whose payload was altered in storage or whose expiry has passed | The GUI executes it | Execution is refused with the reason and the business data is unchanged |  |
| FR-11 | A proposal from a profile that is no longer active | It is executed after a restore | It is refused as belonging to another profile |  |
| FR-12 | A proposal on invoice I at revision r | I is edited to revision r+1 | The proposal shows stale and its execution is refused |  |
| FR-12 | A proposal prepared by an MCP caller | The MCP policy is changed to Disabled | The proposal becomes stale and cannot execute even though the GUI approved it earlier |  |
| FR-13 | An approved proposal | Execute is sent twice, including after a process kill between commit and reply | One effect exists; the second call returns the first result |  |
| FR-13 | A proposal and the equivalent direct GUI action | Both are run on identical datasets | Resulting records and audit action codes are identical |  |
| FR-14 | Three proposals in states prepared, stale and executed | The proposal inbox is opened | Canon C75 (Action proposal row) lists each with its state; C76 (Proposal diff and review) and C90 (Proposal lifecycle and audit) match V100, V101, V102 and V135, and stale shows the V102 no-longer-applicable variant |  |
| FR-14 | A prepared proposal | The user rejects it from the review | The state becomes rejected, the rejection is audited and the C51 confirmation dialog was shown before any irreversible step |  |
| FR-15 | A dataset with an issuer, a template and a document | The four new CLI commands are run | Each returns the typed result; registry CLI exposure is Read for the four operations and the four old test sites (registry.rs TABLE, tests/registry.rs, m5_contract.rs, m5_templates.rs, samples.rs) are updated | registry TABLE and the four pinned test sites |
| FR-15 | A CLI caller in Disabled mode | Any of the four commands is run | The command fails with exit code for access denied and returns nothing |  |
| FR-16 | A multi-page document | document preview is run with a pages output form | Pages arrive on stdout only in the documented binary or page form, with no option that names a host path |  |
| FR-16 | The CLI argument parser | An output-path flag is supplied | It is rejected as unknown and no file is created |  |
| FR-17 | The four operations | tools/list is requested in Read & write mode | None of the four is advertised and calling them is refused |  |
| FR-18 | The repository state at branch start | The conformance-sample check is run first and the count of operations without samples is recorded | The recorded count replaces the stale figure of 57; every remaining operation gets a sample or a typed exemption with a reason, and mode_matrix.rs covers all non-exempt operations |  |
| FR-18 | A registry row added with no sample and no exemption | The conformance test is run | It fails naming the operation |  |
| FR-19 | The conformance suite | It runs against the local backend and the mock backend | Both pass the same cases for clients, quotes, pricing, finance, documents, templates and files, and the trait-completeness test lists no unsupported operation unexpectedly |  |
| FR-19 | A mock that returns a result the local backend refuses | The suite is run | It fails on the divergence |  |
| FR-20 | A session with all network access blocked | The M6 workflows (grid, proposals, import, export, statement, reminders) are run | Every one completes and zero outbound connections are recorded (native recording is PARTIAL until CI runs) |  |
| FR-20 | A feature that attempts a network call in a test | The offline guard test runs | The build fails |  |
| FR-21 | tests/test_package_sources.py at branch start | It is run first to record its current result | The recorded result decides the work: if it already passes, only a regression test for a concat! include path is added |  |
| FR-21 | A source file using include_str!(concat!(...)) with an unresolvable path | The check runs | It fails with the file named instead of printing a placeholder path |  |
| FR-22 | docs/traceability/README.md | It is read after the wave | The lines about the 57 samples and the concat! failure match the recorded re-verification result |  |
| FR-23 | A dataset with 1,000 jobs | A query with sort by due date descending, text search and a date range is sent | The backend returns the filtered, sorted page and the unknown query field is refused (deny_unknown_fields) |  |
| FR-23 | A query with an unsupported sort key | It is sent | It is refused with a validation error and no rows |  |
| FR-24 | A cursor issued for sort A and filter F | It is presented with sort B or filter G | It is refused as stale and no page is returned |  |
| FR-24 | The same cursor with unchanged sort and filter after an insert | The next page is requested | The page continues without skipping or repeating a row |  |
| FR-25 | A saved view and column layout | A portable archive is restored | The view and layout are present and apply |  |
| FR-25 | A saved view that names a column removed by a later version | It is applied | It loads with the unknown column ignored and a visible notice, and nothing is deleted |  |
| FR-26 | A grid of 100k jobs | The user sorts a column twice | The first page for each sort comes from the backend; the order is the backend order across pages |  |
| FR-26 | A sort request that fails | It is made | The previous order stays and a C74 backend error is shown |  |
| FR-26 | 100k-row grid | Sort is activated by header click | Canon C39 (Grid header) shows the sorted state with an indicator that is not colour-only, and C38 shows its loading state C48 until the page arrives |  |
| FR-27 | A filter on client and status | It is applied | Only matching rows appear and the footer states the count basis |  |
| FR-27 | A filter that matches nothing | It is applied | The C47 Empty state as in V42 appears with a clear-filter action |  |
| FR-28 | A grid with six columns | A column is resized, moved and hidden using pointer and keyboard | Layout changes persist and C71 (Keyboard reorder / resize) works without a pointer; V54 choose-columns reflects hidden columns |  |
| FR-28 | All columns hidden | The user hides the last visible column | The action is refused and at least one column remains |  |
| FR-29 | Jobs with several clients | Grouping by client is enabled | Group headers show counts supplied by the backend and the row order inside groups follows the active sort |  |
| FR-29 | A grouped grid | Grouping is removed | Rows return to the flat list with the same selection |  |
| FR-30 | A grid page | Rows are selected by click, shift-click and keyboard | C41 (Bulk selection) shows the selection count, and the bulk action receives exactly the selected identifiers |  |
| FR-30 | A selection then a filter change | The filter is applied | Selected rows that are no longer visible are reported and not acted on silently |  |
| FR-31 | Jobs and invoices grids | The global date range C73 is set | Both grids filter on their declared date column; a grid without one ignores it and says so |  |
| FR-31 | An inverted date range | It is entered | It is refused with a C30 validation message |  |
| FR-32 | Records matching "Aster" in clients and jobs | The global search runs | Results from both appear grouped and Enter opens the chosen record; V39 find-records layout is used |  |
| FR-32 | A search with no match | It runs | The C47 Empty state is shown |  |
| FR-33 | A configured grid | The user saves it as a view, renames it, applies it and deletes it | Each step persists and the delete asks C51 confirmation |  |
| FR-33 | Two views with the same name | The second is saved | It is refused as a duplicate name |  |
| FR-34 | A paged grid showing 500 of 100k rows | The footer is read | It reads "loaded" for the shown count and never labels it as the total |  |
| FR-35 | A batch of 500 invoice items | The batch is started | It runs on the job executor, the UI thread never blocks for more than 150 ms, and C48 / C70 announce each stage |  |
| FR-35 | Two long jobs started at once | Both run | Each has its own JobId and progress; neither overwrites the other's state |  |
| FR-35 | A running job | Progress is shown | The progress control C48 exposes an accessible name and value to AccessKit |  |
| FR-36 | A running batch write | The user cancels | Cancellation is acknowledged within 1 s and the dataset equals its state before the job |  |
| FR-36 | A job already committed | Cancel is requested | It is reported as too late and the result stays |  |
| FR-36 | A cancellable job | The cancel button is shown | C48 offers a cancel action reachable by keyboard |  |
| FR-37 | A long write job in progress | The jobs list is paged and a record opened | The reads return within the NFR-M6-02 bound |  |
| FR-37 | A read that fails while a write runs | It fails | The write is unaffected |  |
| FR-38 | A job that completes while the window is idle | Completion arrives | The window repaints once on the event without a timer-driven loop |  |
| FR-38 | The idle application | Idle CPU is sampled over 60 s | The sample is within the NFR-M6-01 bound (native measurement PARTIAL until CI runs) |  |
| FR-39 | Three jobs opened in the open-record strip | Each is edited differently | C66 (Open-record strip) shows three entries each with its own dirty state, and drafts and base revisions stay independent |  |
| FR-39 | A fourth record is opened | The strip is full or long | Opening succeeds without losing any draft and the strip stays reachable by keyboard |  |
| FR-40 | Two records saving at the same time | Replies arrive in reverse order | Each reply updates only its own record |  |
| FR-40 | A reply for a record that has been closed | It arrives | It is discarded without a crash or a stray dialog |  |
| FR-41 | Two dirty records | The user closes one | V43 (Unsaved changes) names that record only and offers save, discard and stay |  |
| FR-41 | The application is closed with two dirty records | Close is requested | The guard lists both before exiting |  |
| FR-42 | Record A open, its row changed elsewhere | A is saved | C53 (Conflict resolver) appears for A with field differences and the other open records are unaffected, as V73 |  |
| FR-42 | A conflict left unresolved | The user cancels | The draft is kept and nothing is written |  |
| FR-43 | Three open drafts | A restore activates a new dataset | Drafts are kept, in-flight saves fail with a message, and no draft is written to the new dataset |  |
| FR-43 | A draft whose record does not exist in the new dataset | The user tries to save | The save is refused with an explanation |  |
| FR-44 | A job in Project, Independent and Mixed modes | The editor is opened | Canon C26 (Form container) with C28 (Multiline) work notes and instructions, status control and a folder-access action match V04 for each mode; keyboard order follows the canon |  |
| FR-44 | A completed job | It is opened | Structural states stay independent of invoicing and payment as in V04 completed |  |
| FR-45 | A job form with an invalid rate and an empty required field | Save is pressed | C30 messages appear at each field, focus moves to the first, and the draft is intact |  |
| FR-45 | A backend failure on save | It occurs | The draft is preserved and the C74 error shows with a retry |  |
| FR-46 | Each primary workflow | It is run using the keyboard only, in Italian and English | It completes with focus visible at every step (keyboard flows in acceptance_tests.rs extended to payment and language change) | acceptance_tests.rs keyboard flows |
| FR-46 | A modal dialog | Tab is pressed repeatedly | Focus stays inside it and Escape closes it per the canon keyboard map §4.4 |  |
| FR-47 | The AccessKit tree of each M6 screen | The tree-walk test runs | Every interactive node has a name, role and value, and statuses show text or icon in addition to colour per C43 |  |
| FR-47 | A status shown only by colour in a screen | The accessibility test runs | It fails |  |
| FR-48 | The shell | It is opened | It shows the WordLegger identity per canon §1.3 and C03; app.prototype_notice and the demo selector are absent |  |
| FR-49 | A running application in Italian | English is chosen and the application is restarted | English is the language on restart; the choice was stored through PreferenceAdmin::set_language |  |
| FR-49 | The preference store refuses the write | English is chosen | The UI stays in the previous language and shows a failure; nothing is half-applied |  |
| FR-49 | The language control | It is shown | It sits in the settings or shell chrome as V31 preferences, with the two options as C16 radio options reachable by keyboard |  |
| FR-50 | A fresh profile on a machine whose locale is English | The application starts | Italian is shown and the OS locale was never read |  |
| FR-50 | A profile with English stored on a machine whose locale is Italian | It starts | English is shown |  |
| FR-51 | All M6 GUI strings | The catalog tests run | Every string has a context of the form module.view.element, named placeholders and plural forms where counts are shown |  |
| FR-51 | A literal string added to a view | The scan test runs | It fails naming the file and line |  |
| FR-52 | The domain and persistence crates | A source scan for user-facing literals runs | None is found; codes only |  |
| FR-52 | A label added to a domain enum | The scan runs | It fails |  |
| FR-53 | Code that calls tr("a.b.c") with no catalog entry | The context-existence test runs | It fails naming the context |  |
| FR-53 | A run-time built context | The check runs | It is rejected |  |
| FR-54 | A profile with Italian UI, an English client document locale and a currency of USD | Dates and amounts are shown and a document is rendered | The UI uses Italian formats, the document uses the client locale and currency, and changing one setting leaves the others unchanged |  |
| FR-54 | A client with no document locale | A document is created | The documented default applies and is shown |  |
| FR-55 | One invoice | It is displayed, rendered and exported in Italian and then English | Every authoritative amount, tax, discount and FX value is identical in both |  |
| FR-55 | The account statement of a client with multi-currency invoices | It is generated in both languages | Totals equal the finance summaries and each other |  |
| FR-56 | A catalog with seeded defects: missing, fuzzy, orphan, empty Italian, placeholder mismatch | The catalog gate runs | Each defect fails the gate with the entry named; a clean catalog passes |  |
| FR-56 | CI configuration | The workflow is read | The gate runs beyond msgfmt --check and covers the CLI and MCP catalogue boundary as documented |  |
| FR-57 | The catalogs at the end of the milestone | The completeness gate runs | Zero empty Italian entries and a recorded native-review status of pending, shown in the traceability matrix |  |
| FR-57 | An Italian string that is a copy of English | The gate runs | It is flagged for review |  |
| FR-58 | The canon file | It is diffed against the ratified body | Only an amendment section changed, it names OQ-16 and OQ-28, is marked awaiting ratification, and the CANON GAP comments in grid.rs, routes.rs, settings/issuer.rs and templates/transfer.rs now cite it |  |
| FR-59 | Jobs, invoices and payments in two currencies | The dashboard is opened | C44 (KPI metric) widgets match the finance summary views exactly and V44 / V131 layout and widget order apply (C91) |  |
| FR-59 | No data | The dashboard is opened | C47 Empty state with next-step actions appears |  |
| FR-59 | A figure that cannot be valued | It is displayed | It shows unavailable with the reason, never zero |  |
| FR-60 | A compound filter on status and client and a date range | It is saved, applied, renamed and deleted | Each step persists, and C24 / C25 show the active filter; delete needs C51 |  |
| FR-60 | A saved filter referencing a deleted client | It is applied | It loads with a notice and no crash |  |
| FR-61 | Records including an archived client and a note | A search runs in Read only mode and by an MCP caller | Matches appear; archived records are marked or excluded as documented; a caller without access gets none |  |
| FR-61 | A term present only in an attachment | It is searched | No result |  |
| FR-62 | A dataset with an index | The index is dropped and rebuilt | Results are identical and the archive contains the source data only |  |
| FR-62 | A restore of an archive | It completes | The index is rebuilt automatically from the restored data |  |
| FR-63 | Hostile input such as quotes, NEAR, *, - and SQL fragments | It is searched | No error, no injection and results are literal matches only |  |
| FR-63 | A query of 10,000 characters | It is searched | It is refused with a bounded-length validation error |  |
| FR-64 | A PDF and a text file attached to a job | Their words are searched | Neither is found; their file names may be |  |
| FR-65 | A job | The timer is started, paused, resumed and stopped | C64 (Timer control) shows each state and V83 matches; elapsed time equals the sum of running intervals |  |
| FR-65 | A running timer on a job | Start is pressed on another job | The user is told one timer runs and chooses, as documented; no silent double timing |  |
| FR-66 | A running timer | The process is killed and the app reopened | The timer is still running with elapsed time counted from the stored start and no loss of completed intervals |  |
| FR-66 | A clock moved backwards | The app reopens | The inconsistency is reported and the stored intervals are kept |  |
| FR-67 | A stopped time entry | Its duration is corrected with a reason | The entry changes and an audit record with old and new values and reason exists, as V130 |  |
| FR-67 | A correction to a negative duration | It is saved | It is refused |  |
| FR-68 | A stopped entry and a job line | The user transfers the duration | Without confirmation nothing changes; after confirmation the quantity changes against the expected revision with exact decimal arithmetic |  |
| FR-68 | The job line was edited meanwhile | The transfer is confirmed | It fails with a conflict and the quantity is unchanged |  |
| FR-69 | A knowledgebase with nested articles | It is opened | The tree matches the managed folder; C69 (Markdown article editor) edits an article as V82 |  |
| FR-69 | A title containing a reserved or unsafe path name | The article is created | The managed-path rules refuse it |  |
| FR-70 | An article | A file is attached | It appears in the file registry as managed with its hash |  |
| FR-70 | An attachment that escapes the root by symlink | It is added | It is refused |  |
| FR-71 | An article edited by another program | WordLegger reconciles | An incident is recorded, V136 shows both versions, and the external file is not overwritten |  |
| FR-71 | A deleted article file | Reconciliation runs | The article shows missing with relink, not deleted |  |
| FR-72 | A synthetic CSV of clients | A dry run is made with a mapping | C67 (Import mapping row) shows mapped fields, V133 / V84 report errors, and no record is written |  |
| FR-72 | A file with cells starting with =, +, - or @ in text fields | The dry run runs | Those cells are reported as rejected formulas and not imported |  |
| FR-73 | Decimals 1.234,56 and dates 31/12/2026 with the Italian locale chosen | The import runs | Values parse exactly; with the English locale the same file is rejected or flagged ambiguous |  |
| FR-73 | An ambiguous date 03/04/2026 with no locale set | The dry run runs | It is flagged and the import is blocked until the locale is chosen |  |
| FR-74 | A completed import | The same file is imported again | Zero new records are created and the report says so |  |
| FR-74 | An import killed halfway | It is retried | The final state equals one clean import |  |
| FR-75 | A synthetic XLSX within limits | It is imported and an export is written | Types round-trip; an XLSX over the size or entry limit or with a zip bomb pattern is refused |  |
| FR-75 | The dependency inventory | The XLSX crate is checked | It is pinned, in ALLOWED_EXTERNAL and the licence inventory; if its licence needs an owner decision the work stops and the blocker is recorded |  |
| FR-76 | Jobs with money, decimals, dates and a currency | They are exported to CSV, JSON and XLSX | Amounts keep scale and currency as canonical decimal text or typed cells, dates stay dates and nothing becomes a float; V134 shows the options with C54 flow |  |
| FR-76 | A record with Italian accented text | It is exported | The text is intact in UTF-8 with the documented BOM rule |  |
| FR-77 | A CLI caller in Read only mode | An export with content is requested | The registry refuses it per class and nothing is written |  |
| FR-77 | A GUI caller | The same export runs | It succeeds |  |
| FR-78 | A client note "=HYPERLINK(...)" | It is exported to CSV and XLSX | The cell is neutralised as text and a spreadsheet does not evaluate it | Rfc4180Renderer tests |
| FR-78 | A value "-5" that is a genuine negative number | It is exported | Numeric cells are not corrupted; only text cells are neutralised |  |
| FR-79 | A client with invoices, payments and a credit note | The statement is generated in Italian and English | The printable document equals the authoritative totals, V132 layout applies and amounts are identical across languages |  |
| FR-79 | A client with no activity | The statement is requested | C47 Empty state and no document |  |
| FR-80 | Dated jobs, quotes, invoices and follow-ups | Day, week, month and timeline are opened | C46 (Calendar / timeline) shows each, matching V45, and navigation is keyboard-operable |  |
| FR-80 | A month with no entries | It is opened | The C47 Empty state appears |  |
| FR-81 | Entries in several statuses | A status filter is set | Only those entries appear and the filter is announced |  |
| FR-81 | A filter with no match | It is set | An empty state with clear-filter appears |  |
| FR-82 | A calendar entry | It is selected | Its record opens in the open-record strip |  |
| FR-82 | An entry whose record was deleted or archived | It is selected | A message explains and no crash occurs |  |
| FR-83 | A reminder due at 10:00 and a FixedClock | The clock moves to 09:59 and 10:00 | It is not due at 09:59 and due at 10:00, shown via C68 (Reminder / date shortcut) |  |
| FR-83 | A reminder due while the app was closed | The app starts | It appears as overdue exactly once |  |
| FR-84 | A platform with a notification port | A reminder falls due | A notification is raised; on Windows and Flatpak this is verified only by CI job and recorded PARTIAL until it runs |  |
| FR-84 | A platform without a port | A reminder falls due | The app shows an in-app notice that desktop notification is unavailable |  |
| FR-85 | Each primary screen | Help is opened | The matching C56 (Help / about) topic opens as V93 in both languages |  |
| FR-86 | Six record types | The guided flow is started for each | It completes with the same validation as the full form (C54 Wizard) and ends with a saved record |  |
| FR-87 | Synthetic TO3000 CSV in CP1252 and in UTF-16LE with accented names and locale decimals | They are decoded with a mapping | Text, dates and decimals are exact and equal the hand-written oracle |  |
| FR-87 | A file with invalid bytes | It is decoded | It fails with the offset and no partial import |  |
| FR-88 | Rows with NULL, empty and unknown enum values | They are imported | Each stays distinct, unknown values are kept raw with a needs-review flag (FR-DOM-03) and no value becomes zero or today |  |
| FR-88 | A numeric column with property tests of random valid and invalid decimals | They are parsed | Valid values round-trip exactly and invalid ones are rejected, with no f64 |  |
| FR-89 | Rows with source IDs and extra columns | They are staged | Source IDs and original payloads are stored and queryable |  |
| FR-89 | A duplicate source ID | It is staged | It is reported and not silently merged |  |
| FR-90 | A source file and an empty dataset | A dry run is made | Inventory and mapping report are produced, the dataset has zero new rows and the source hash is unchanged |  |
| FR-90 | A source opened read-only that is locked by another process | The dry run starts | It fails with an actionable message and does not alter the file |  |
| FR-91 | A synthetic 5D-shaped dataset | A staging import runs | A separate dataset results and the reconciliation report covers counts, balances and numbers |  |
| FR-91 | A mapping error mid-import | It occurs | The staging is discarded and the active dataset is unaffected (exit code 8) |  |
| FR-92 | A staged dataset | Activation is attempted without signoff | It is blocked; V77 / V107 show the reconciliation with C60 (Reconciliation grid) and signoff is a typed confirmation (exit code 9) |  |
| FR-92 | A signed-off staged dataset | It is activated | The prior dataset is retained and a pre-operation backup exists (BAK-12) |  |
| FR-93 | An import interrupted at each stage in turn | It is retried | The result equals one clean run and no number or ID is reused |  |
| FR-93 | The same source imported again after activation | It is run | It is refused or yields zero changes with the report |  |
| FR-94 | Deferred data: CAT schemes, saved filters, a .PX15 file and custom fields | They are imported, backed up and restored | Payload bytes are identical by SHA-256 and shown read-only with source identification |  |
| FR-94 | An unrecognised payload kind | It is imported | It is kept opaque and listed, never dropped |  |
| FR-95 | An imported dataset | Provenance is inspected | Each new record maps to its source ID, checksums and the version manifest exist and survive backup and restore |  |
| FR-95 | A missing mapping row | A reconciliation runs | It reports the unmapped record |  |
| FR-96 | A source containing mail and FTP credentials and an access policy table | The import runs | None of them is imported or logged, and each is reported as skipped with its reason |  |
| FR-96 | The log output | It is inspected | No raw cell value appears |  |
| FR-97 | FIN-FX-T06 hand-written oracle in tests/fixtures/financial/fin_fx_t.json | It runs through the backend, then backup and restore | Results match the oracle to the minor unit before and after restore | FIN-FX-T06 matrix row (PLANNED) |
| FR-97 | An oracle value computed by the code under test | A review check runs | It fails; oracles are hand-written |  |
| FR-98 | The fixture generator | Both generators are run on two machines | The new fixtures are byte-identical and the three existing SHA-256 manifests and GENERATOR_VERSION are unchanged |  |
| FR-98 | The repository | It is scanned for real data | Only synthetic data is present |  |
| FR-99 | Import and reconciliation reports | They are generated in Italian and English | Both carry equivalent lines and figures; the catalog gate passes; V69 import result and V99 review use C60 and C67 |  |
| FR-99 | A recovery guide for the new tables | It is read in both languages | Both exist and describe the same steps |  |
| FR-100 | packaging/windows/wordlegger.iss | The CI install smoke job is run on windows-2022 | The installer is per-user, bundles the VC runtime, needs no administrator and offers Italian and English; until the job runs the result is recorded PARTIAL |  |
| FR-100 | A machine without the VC runtime | The installer is run | The runtime is installed or bundled; verification is PARTIAL until a native run |  |
| FR-101 | A profile with data | The package is uninstalled | The business data directory remains |  |
| FR-101 | A reinstall | It runs after uninstall | Existing data is found and opened |  |
| FR-102 | The Flatpak manifest | The Flatpak CI job builds it offline | The build uses vendored crates, includes metainfo and icon, permissions are narrow and the four executables are installed; PARTIAL until the job runs |  |
| FR-102 | A source file missing from the staged-tree allowlist | The staging check runs | It fails |  |
| FR-103 | Installer, manifest, metainfo and About | They are inspected | A not-releasable marker appears while OQ-04 licence is open, and no shipped name reads only "(development)" |  |
| FR-103 | The licence decision recorded | The marker check runs | The marker is removable only through that recorded decision |  |
| FR-104 | .github/workflows/ci.yml | It is parsed as YAML | Jobs exist for Flatpak, install smoke, catalog completeness, packaged-install gates, native performance and accessibility, each producing a named artefact |  |
| FR-104 | A job that has never run | The matrix is read | The related row shows PARTIAL with the job name |  |
| FR-105 | The matrix and check_traceability.py | The checker runs | A PASS row without a command, commit and environment fails the check |  |
| FR-105 | The M6 rows at wave end | They are read | Only rows with a recorded run in this container show PASS |  |
| MC-01 | The packaging jobs of pk-win and pk-flat and the ACCESS/AUTH, CAP/PROP and TPL gate suites | The suites run here and the packaged jobs are defined | Suites run here show PASS with commit; the packaged-install run in Italian and English is PARTIAL with the named CI job until CI executes it |  |
| MC-01 | A packaged install on CI | The complete MVP surface smoke runs in both languages | PASS only when the CI run is recorded |  |
| MC-02 | The 100k-row grid benchmark and the keyboard/accessibility scripts | They are run on native Linux and native Windows CI | Thresholds of NFR-M6-01 and NFR-M6-07 hold; Wine is an indicator only; here the result is PARTIAL with the job named and the known FAIL for the 500-job batch preview over 2 s is resolved or carried as a visible FAIL |  |
| MC-02 | A native Windows run that is not available | The matrix is updated | No PASS is written |  |
| MC-03 | The final catalogs | The catalog gate (i18n-gate) runs | It is green and no application-owned string is untranslated |  |
| MC-03 | A fuzzy or orphan entry | It is introduced | The gate fails |  |
| MC-04 | Synthetic 5D-shaped fixtures and FIN-FX-T06 | Dry run, staging and reconciliation run | Each passes with the oracle and FIN-FX-T06 matches to the minor unit |  |
| MC-04 | A mapping or reconciliation discrepancy | It is injected | The report lists it and signoff is blocked |  |
| FR-17 | The four operations in the registry | The MCP-vs-registry equality test runs | The four remain Hidden for MCP in the registry and no MCP tool names them |  |
| FR-29 | A grouped grid | It is rendered | C40 (Grid row/cell) group rows and C42 (Grid footer) match C38, and group expansion works by keyboard |  |
| FR-34 | A grid with a footer | It is rendered | C42 (Grid footer) wording distinguishes loaded rows from the backend total, which is shown only when the backend supplies it |  |
| FR-46 | The V01 jobs grid and V03 new job form | They are walked by keyboard | Focus order follows canon §4.4 keyboard map, focus is visible and C31 (Commit bar) is reachable |  |
| FR-64 | A file whose content is later replaced | The index is rebuilt | Still no content terms are indexed |  |
| FR-81 | A calendar with a status filter | It is rendered | C25 (Filter summary) shows the active status filter and C46 shows only matching entries |  |
| FR-01 | A backend in Read only mode for the MCP caller | tools/list is requested | proposal_simulate, proposal_list and proposal_get are listed (registry MCP Read) with the other read tools; proposal_create and every other write tool are absent; this is the executable reading of the PM row "proposal-free reads" (OQ-40) | PM row FR-01 Read only wording |
| FR-09 | An MCP caller in Read & write mode and an issued invoice with an open balance | proposal_create is called with a PaymentRecord action (VOID is not in the 14-operation allowlist, §5.1.2) and a key | One proposal is stored as prepared; payment, allocation, balance, document number, ledger and invoice revision are unchanged; a VOID action is refused as outside the allowlist and nothing is stored (EC-06) | PM row FR-09 names a void proposal (OQ-40) |
| FR-09 | An MCP caller in Read & write mode | proposal_create is called twice with the same key and then with the same key and another payload | The first call stores one proposal, the second returns it, the third returns IDEMPOTENCY_KEY_REUSED (code only) and the table holds one row (EC-08) |  |
| FR-77 | A CLI caller in Read only mode and another in Disabled mode | export.records is requested in each mode | Read only: allowed because the registry exposure is Read (§5.1.1, EC-49); Disabled: ACCESS_DENIED, exit 3, no bytes on stdout; an MCP caller has no export tool in any mode | PM row FR-77 (first row) expects a Read only refusal (OQ-40) |
| FR-77 | Any caller and a module or column the caller is not offered | An export is requested | The request is refused with the typed code and no file bytes are produced |  |
| FR-84 | A Windows platform without a notification port and a Linux platform with the XDG portal fake | A reminder falls due on each | Linux: one notification is raised; Windows: DesktopPort::notify returns Unavailable and the C49 toast and C50 banner show the reminder once; the real portal and Windows behaviour are CI-only and PARTIAL (OQ-30) | PM row FR-84 expects a Windows notification (OQ-40) |
| FR-65 | A running timer on job A | Start is pressed on job B | TIMER_ACTIVE is returned and the C64 control offers to open the running timer; no second session exists, also when two starts race (partial unique index) | PM row FR-65 second row ("chooses") (OQ-40) |
| FR-22 | docs/traceability/README.md after the wave | A doc-consistency script compares it with the re-verification records | A line that still describes a fixed item (57 samples, concat! failure) as open fails the script naming the line |  |
| FR-48 | A scan of catalogs, source and the AccessKit tree | The shell is built in Italian and English | Neither app.prototype_notice, the demo selector nor a shipped name ending only in "(development)" is present; the C03 header shows the WordLegger identity per canon §1.3 |  |
| FR-58 | The canon file with a seeded edit inside the ratified body | The amendment check runs | The check fails and names the edited region; a clean amendment-only change passes and the amendment is marked awaiting ratification |  |
| FR-85 | A primary screen with no help topic registered and a topic key missing from the Italian catalog | The help route-table test runs | It fails naming the screen or the key; F1 opens the V93 topic in the current language on every other primary screen |  |
| FR-86 | A guided flow for each of the six record types with invalid input at step 2 | The user continues | The same validation message as the full form (C30) appears on the step, the wizard (C54) stays on it, and no record is saved until the last step is confirmed |  |
| FR-10 | A prepared proposal from MCP and the GUI proposal review | The user opens V101 | C76 shows the diff and the approve and reject actions only here; the command tree of CLI and MCP has no such action; the reviewer is the GUI caller and the audit row names it (canon C76, C90) |  |
| FR-12 | An approved proposal whose invoice revision changed after prepare | The user opens it or presses execute | V102 (proposal no longer applicable) replaces V101 with the reason as text and an icon on the `warning` role over `warning_bg`, never colour alone (canon §2.2, C43, C50); no execute control is enabled |  |
| FR-13 | An executed proposal | The user opens V135 | The execution result lists the records and audit event per C90; a second execute control is absent; repeating the action from the keyboard returns the stored result |  |
| FR-24 | A grid with a cursor and a filter changed in another window | The next page is requested | The grid restarts at page 1 under C48, shows the C74 notice with retry only if the restart fails, and never shows mixed rows (EC-20, canon §4.3) |  |
| FR-25 | A saved view with a column removed by a later version | The user applies it from V54 | The view loads without the column and the C50 banner names the dropped column in text; the stored view row is unchanged |  |
| FR-37 | A long write job with C48 visible | The user scrolls and sorts a list | C38 pages keep rendering with their own C48 loading states; the write C48 keeps showing the stage and the cancel action; a failed list read shows C74 for that list only |  |
| FR-40 | Two open job editors whose saves return out of order | Both replies arrive | C66 shows each record with its own dirty dot and state; the reply of a closed record produces no dialog and no toast |  |
| FR-43 | Two dirty records and a restore that activates another dataset | The activation completes | C66 marks the kept drafts, a C50 banner states in text that saves of the previous dataset failed (DatasetChanged), V43 names the records on close, and no draft saves into the new dataset (canon §3.3, §4.5) |  |
| FR-50 | A fresh profile on a system whose locale is English | The first window opens | Every visible string is Italian, the V31 preference shows the Italian C16 option selected, and a screen scan finds no English application string |  |
| FR-54 | A profile with Italian UI, format_region en_gb, a client with an English document locale and USD | V31 is opened and a document is rendered | The settings page (C55 groups) shows language, regional format, document locale and currency as separate controls with the OS time zone read-only; changing one leaves the other values and the saved document amounts unchanged |  |
| FR-55 | The same invoice shown in the invoice view and rendered | The language is switched between Italian and English | Amount, tax, discount and FX text differ only in formatting per the selected region; the underlying canonical values are equal; C43 labels change language but not state |  |
| FR-61 | A global search with the index being rebuilt | V39 is open | C48 shows "index being built" with the stage, not C47 "no results"; after completion results appear grouped by kind and Enter opens the record (EC-04) |  |
| FR-66 | A timer left running when the application was killed 3 h ago | The application starts | C64 shows the recovery state with the elapsed time and two keyboard-reachable choices (keep running, stop at a time not later than now) per V83; a time later than now is rejected with a C30 message |  |
| FR-68 | A stopped entry of 5,400 s and a job line in hours | The user chooses to apply the time | A C51 confirmation shows 1.50 h and the expected job revision before any change; Cancel is the default; a words line shows the UNIT_NOT_TIME message and no confirmation |  |
| FR-74 | A structured import interrupted and retried | V133 shows the result | The report shows created and skipped_done counts in text, no duplicate, and a C50 banner with the retry outcome; row problems list row, column and code only (EC-48) |  |
| FR-77 | An export requested in a mode that is not allowed | V134 is used | The export action is unavailable with a C47 "unauthorized" state naming the mode in text, not a silent disable |  |
| FR-82 | A calendar entry whose record was archived | It is selected in C46 | The record opens read-only in the C66 strip with an archived marker in text; a deleted record shows a C50 notice and no crash |  |
| FR-84 | A reminder due while no desktop notification is available | The application is open | C49 shows the toast and C50 the banner with the reminder text; the unavailability message appears once per session and is announced to AccessKit (C70) |  |
| FR-91 | A staging import with a discrepancy | V77 and V107 are opened | C60 lists counts and totals per currency, discrepancies use `danger` with text and icon, and Accept is not available (canon §7.4, C60) |  |
| FR-93 | A staging killed and retried | The user returns to the migration flow | The flow resumes at the C54 step reached, shows no duplicate staged dataset, and the active dataset indicator (C65) is unchanged |  |
| FR-94 | Opaque payloads (a .PX15 file, saved filters) in an imported dataset | The user opens the review view V99 | The payloads are listed read-only with source identification and a needs-review label per the canon 0.6 amendment (C40, `warning` role with icon and words); no edit control exists |  |
| FR-96 | A source with mail and FTP credential tables | The reconciliation report is shown in Italian and English | C60 lists the skipped tables with reason and count and no secret value; the same lines appear in both languages |  |
| FR-103 | The About dialog and the installer caption | They are read | Both show the not-releasable marker in the current language next to the WordLegger name (C56); no shipped name says only "(development)" |  |
| FR-18 | The registry after a CLI exposure flip of one of the four M5 reads back to Hidden | The conformance and registry tests run | The four pinned test sites fail until updated together; the architecture check lists the operation as waiting for a CLI command |  |
| FR-35 | A job started while the application window is minimised | It completes | The completion event is delivered once, the repaint is requested, and the AccessKit tree announces completion through C70 on restore |  |
| FR-63 | A search query of 256 characters made only of quotes and FTS operators | It is searched | The query is accepted as literal terms (or refused SEARCH_QUERY_INVALID when it has more than 16 terms) and the response contains no database error text |  |
| FR-72 | A CSV import file whose header row does not match the mapping | The dry run runs | IMPORT_MAPPING_INVALID lists the unknown columns, C67 shows the unmapped rows, and nothing is written |  |
| FR-75 | An XLSX with 1,001 ZIP entries | It is imported | The file is refused before any row is parsed and the report names the limit, not the content |  |
| FR-87 | A UTF-16 file without BOM and without a declared encoding | The importer decodes it | IMPORT_ENCODING_UNSUPPORTED is returned, nothing is staged and the source bytes are unchanged |  |
| FR-92 | A reconciliation report accepted, then the mapping changed and a new report produced | The old signoff is presented | MIGRATION_REPORT_STALE is returned and the prior dataset stays active |  |
| FR-105 | A matrix row for a packaged gate that has no CI run | check_traceability.py runs with the row set to PASS | The check fails; with PARTIAL and the job name it passes |  |
| MC-01 | The M6 rows of the matrix at wave end | They are read | Each suite run in this container shows PASS with command, commit and environment; flatpak, windows-installer and packaged-gates rows show PARTIAL naming the job; none shows PASS without a CI run |  |
| MC-02 | The native-perf and native-a11y jobs have not run | The matrix is read | Rows show PARTIAL with the job name; the 500-job preview figure shows FAIL until measured below 2 s; no row says PASS from a Wine or container figure |  |
| MC-03 | A catalog fragment that exists on disk but is not registered in the fragments! list | The catalog gate runs | The gate fails and names the unregistered fragment; once registered with equal en and it content it passes |  |
| FR-20 | An M6 workflow run with the network namespace denied | Grid, proposals, import, export, statement, reminders and search are exercised | All complete with no network error; a seeded outbound call makes the offline guard fail |  |

**sp-qa enrichment (7.3).** The last 47 rows of the table above were added by sp-qa; no PM row was changed or removed. They add (a) executable readings where a PM row conflicts with §5 or §6 (FR-01, FR-09, FR-65, FR-77 and FR-84, see OQ-40), (b) negative rows for the Should FRs and for FRs that had only a happy path, and (c) canon-compliance rows that use canon vocabulary for UI-visible FRs (component and view IDs, `ColorRole` names of canon §2.2, canon §1.3, §3.3, §4.3, §4.5, §7.4). Every Must FR now has at least two rows (happy and negative) and every UI-visible FR has at least one canon row. The canon is present, so no canon-absent notice or `[CANON-DEFERRED]` entry is needed; every canon ID cited was checked to exist in `docs/canon/ui-design-bible.md`, so no `CANON GAP` is raised by QA.

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [ ] **OQ-01** — **Blocking (owner) — licence decision (parent OQ-04).** Open. Packaging artefacts are built but marked not-releasable (FR-103); SBOM and distribution claims stay blocked. Decided 2026-12-16: proceed, record as blocker.
- [ ] **OQ-02** — **Blocking for release (owner) — native Italian review (parent OQ-03, AR-16).** Italian strings are complete but review is pending; NFR-M6-08 records "pending", never "passed". Decided 2026-12-16.
- [ ] **OQ-03** — **Blocking for release (owner) — canon ratification (parent OQ-05, AR-08).** The OQ-16/OQ-28 revision (FR-58) is an amendment section flagged awaiting ratification; the ratified body is not edited. Decided 2026-12-16.
- [ ] **OQ-04** — **[DECIDED] Evidence limits (owner decision 4).** MC-01 packaged-install and MC-02 native performance/accessibility gates, desktop reminders on Windows/Flatpak, offline recording and 200 % scaling are built as CI jobs or scripts and recorded PARTIAL until a CI run exists. The PDF/A-2u independent validation (veraPDF) stays out of scope and "not evidenced".
- [ ] **OQ-05** — **[DECIDED] Single SP pair in waves (owner decision 1)** and **M5 carry-overs (decision 2)** and **auto mode (decision 5)** are recorded in §1 and not re-opened. Not committing or pushing without owner request.
- [ ] **OQ-06** — Vision gap: `docs/canon/product-vision.md` does not exist. Alignment was checked against parent LP §2 (goals 4, 5, 6, 7; non-goals 3, 4, 5) and v0.18 §1.1; no conflict found. Recorded as a vision gap, not a blocker.
- [ ] **OQ-07** — [ASSUMED] FR-I18N-05 appears in both M6 and M7 of the parent plan. M6 builds and runs the completeness gate (FR-56); M7 records the release-candidate run and the native Italian review.
- [ ] **OQ-08** — [ASSUMED] The parent places FR-BUILD-02 and FR-BUILD-03 in M7, but M6 phase 6 and MC-01 require packaged installs. M6 builds and defines the artefacts and CI jobs (FR-100..FR-104); the release proof stays M7. [OUT-OF-SCOPE-FOR-THIS-MILESTONE: final FR-BUILD-02/03 proof.]
- [ ] **OQ-09** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] FR-MIG-04 (owner-assisted MDF/BAK procedure), FR-MIG-06 (full reconciliation against the sanitized dataset), FR-TEST-04 (physical Windows 11 gate), FR-BAK-08 and reconciliation of the real 5D dataset (parent OQ-02, OQ-18) belong to M7 or the owner.
- [ ] **OQ-10** — [ASSUMED] The 5D column mappings are not in the repository. The importer's mapping is derived from the parent spec text and the synthetic fixtures, expressed as a column-level mapping sheet the owner can replace; validation against the real dataset is M7 (parent OQ-18).
- [ ] **OQ-11** — [ASSUMED] Migrations 0007 and later are numbered sequentially in the plan across proposals, ancillary tables and import provenance; every new table fans out to MUST_BE_EMPTY (bulk_load.rs), export.rs, DatasetSummary pinned JSON, recovery guides and the v3, v4 and v5 compatibility tests (architect to confirm numbering and fan-out).
- [ ] **OQ-12** — [ASSUMED] A proposal prepare operation is a write class with no business effect, offered to CLI and MCP in Read & write mode only; its audit rule (audited or not) is for the architect to decide explicitly (assessment: registry F-*). Default proposal expiry 24 h.
- [ ] **OQ-13** — [ASSUMED] The XLSX reader/writer and Markdown parser are new dependencies. A permissive licence already in the inventory policy may be added; otherwise FR-75 is blocked and recorded, and no licence is accepted for the owner (AGENTS.md).
- [ ] **OQ-14** — [ASSUMED] FR-87 covers CP1252 and UTF-16LE only; an encoding crate is added within the same licence rule. Other encodings are refused with a clear message.
- [ ] **OQ-15** — [ASSUMED] The NFR-01 thresholds are the parent's assumed values (parent OQ-17). The known FAIL (500-job batch preview over 2 s) is either fixed in W2 or stays a visible FAIL; it is never relabelled.
- [ ] **OQ-16** — [ASSUMED] Calendar entries come from dated jobs, quotes, invoices and follow-ups; reminders attach to those records. A task entity is not added.
- [ ] **OQ-17** — [ASSUMED] Timer: one running timer at a time per profile; time is stored in integer seconds; transfer to quantity uses the existing job-line quantity path with expected revision and a conversion to the line unit that the architect defines.
- [ ] **OQ-18** — [ASSUMED] Search covers the structured records, notes and knowledgebase text; the cursor does not carry rank in this milestone (rank ordering is deferred) — architect to confirm the pagination approach for search results (assessment: no FTS layer, cursor carries no rank).
- [ ] **OQ-19** — [ASSUMED] The four M5 CLI commands use a page-oriented output (documented binary or base64-free page stream on stdout); the exact form is decided by the architect under AD-18. A new `issuer` noun is added to the CLI.
- [ ] **OQ-20** — Assessment items for architect review (docs/specs/sp-20261216-wordlegger-m6-ux-interfaces-package-assessment/): ActionProposal keystone and migration numbering; access-mode accessor for tools/list; F-04 internal escalation path and F-07 hand list in mode_matrix.rs; lock duration under long operations (F-08); splitting BackendService, finance.rs, bulk_load.rs, worker.rs; replacing hand-listed invalidation with a typed change event; macro-generating the i18n fragment arrays; removing module-wide dead_code allows; MCP module split (tools, schema, errors, server).
- [ ] **OQ-21** — [ASSUMED] Stale carry-over claims (57 samples, concat!) are re-verified by command as the first task of FR-18 and FR-21; if a claim is already fixed, only a regression test is added and the stale documentation (traceability README lines about 51 and 53) is corrected.
- [ ] **OQ-22** — [ASSUMED] Fresh-install language default (Italian) already holds in code (`Language::default()`); FR-50 adds the regression evidence only.
- [ ] **OQ-23** — Nothing in this specification was executed by the PM; the baseline counts in §1 come from the assessment and are static reads.
- [ ] **OQ-24** — [ASSUMED, architect] One schema step 6 → 7 (`0007_m6.sql`) holds every M6 table and is written whole in W1 (AD-22), instead of one migration per wave; this answers OQ-11 and avoids four unreleased intermediate schemas. A DDL change after W1 is a plan change.
- [ ] **OQ-25** — [ASSUMED, architect] MCP tool names are the operation codes with `_` for `.` (AD-23), not the illustrative names of v0.18 §10.12; `demo.*` leaves MCP. MCP page maximum is 100 (default 50).
- [ ] **OQ-26** — [ASSUMED, architect] Proposal allowlist = 14 target operations (§5.1.2): issuance, payment/refund record and allocation, adjustment, price update and copy, both batch commits, client archive, project and job cancel. VOID, reversals, FX-rate catalogue and numbering are not proposable in M6; expenses do not exist yet. Proposal audit: `proposal.create` is audited (OQ-12 resolved).
- [ ] **OQ-27** — [ASSUMED, architect] PROP-03's Pending is FR-08's `prepared`; Invalidated is `stale` with a reason; a business failure at execution leaves the proposal `approved` with `last_failure` (no separate failed state). Terminal proposals are kept, not purged, in M6.
- [ ] **OQ-28b** — [ASSUMED, architect] Activation of a TO3000 staged dataset is GUI-only (signoff in V77/V107); the CLI can inventory, dry-run, stage and read reports. v0.18 lists "execute TO3000 migration" as CLI C; owner may widen it later.
- [ ] **OQ-29b** — [ASSUMED, architect] Windows builds link the C runtime statically (AD-45) to meet FR-100 without redistributing the Visual C++ runtime package, which would need a licence acceptance reserved to the owner.
- [ ] **OQ-30** — [ASSUMED, architect] Desktop reminder notifications: Linux through the XDG notification portal; Windows reports `Unavailable` in M6 and the reminder shows in-app (FR-84 "reports when none is available").
- [ ] **OQ-31** — [ASSUMED, architect] Regional format is a new profile setting `format_region` (it, en_gb, en_us; default it) separate from the interface language; the time zone is the OS zone, displayed read-only (FR-54).
- [ ] **OQ-32** — [ASSUMED, architect] Structured import scenarios are clients, contacts and jobs only; price lists and financial records are not importable through FR-72 (they come only from the TO3000 engine).
- [ ] **OQ-33** — [ASSUMED, architect] No XLSX or encoding crate is added: XLSX uses `zip` and `quick-xml` already in `Cargo.lock` and CP1252/UTF-16LE tables are in-house (AD-39). The only new crate is `pulldown-cmark` (MIT, already within the inventory policy), resolving OQ-13 and OQ-14 without a licence blocker.
- [ ] **OQ-34** — [ASSUMED, architect] Search results are a ranked top-K list without a cursor (AD-36), resolving OQ-18; "more results" opens the module grid with the text filter.
- [ ] **OQ-35** — [ASSUMED, architect] Up to 12 records may be open at once; the oldest clean one closes first (EC-29). Grid multi-selection holds at most 500 ids; "all matches" serves export only.
- [ ] **OQ-36** — [ASSUMED, architect] After a kill, a running timer enters `recovery` and the user keeps or trims the elapsed time (C64); no heartbeat is written.
- [ ] **OQ-37** — Spec canon gap: §6.2 Spec Impact fires but `docs/canon/spec/` does not exist (OQ-29 of M5), so `spec-deltas` is empty. Bootstrapping the spec canon is an owner decision.
- [ ] **OQ-38** — [ASSUMED, QA] Test naming: Rust tests carry the lower-case parent row ID (`fr_mcp_01_`, `fr_prop_02_`, `fin_fx_t06_`), not the M6 spec number FR-01..FR-105, because `traceability_contract.py` and the matrix use parent IDs and M4 already hit the mix-up of two numbering schemes (traceability README, "tests named fr_fin_NN"). The stem table is at the top of §7.1; the plan confirms it.
- [ ] **OQ-39** — [ASSUMED, QA] EC-46 names `IMPORT_UNSAFE_ENTRY` but §5.1.3 does not list it. Tests accept `IMPORT_TOO_LARGE` for size and ratio limits and expect an unsafe-entry code for external links, macros and DTDs; the architect adds the code to §5.1.3 or maps those cases to an existing code before W4.
- [ ] **OQ-40** — **Testability-blocking for five PM rows only (architect/PM).** Rows written by sp-pm conflict with the architecture and are left untouched: FR-09 row 1 proposes a VOID (not in the 14-operation allowlist, OQ-26); FR-77 row 1 expects a CLI Read only refusal of export while §5.1.1 gives `export.records` CLI exposure Read (EC-49 refuses only Disabled); FR-01 row 2 says Read only lists "proposal-free reads" while `proposal.simulate/list/get` are MCP Read; FR-84 row 1 expects a Windows notification while OQ-30 makes Windows `Unavailable`; FR-65 row 2 says the user "chooses" while AD-37 and EC-38 return `TIMER_ACTIVE`. The sp-qa rows added to §7.3 follow §5 and §6. If the PM rows are the intent, the architecture changes instead.
- [ ] **OQ-41** — [ASSUMED, QA] Evidence limits that stay PARTIAL here and need CI: Windows installer and uninstall, Flatpak build, native performance and accessibility, strace offline run, desktop notifications on Windows and Flatpak, the cross-machine fixture hash, 200 % scaling and screen readers. Tests that exist on Unix or Windows only (symlink escape, read-only directory, installer) must be listed in the traceability contract exemption as M5 did; W6-T owns that list.
- [ ] **OQ-42** — [ASSUMED, QA] Test seams the plan must provide in the contract tasks: an injectable "stdout is a terminal" flag for the CLI, failure injection for the access policy store (EC-12: crash between the policy commit and the proposal update), fakes for `DesktopPort`, a hook that holds a write transaction open for the read-during-write test (EC-24), and a rule for `unshare -n` when the container does not permit it (record "not run", never pass).

---

## 9. Glossary

**Conditional** — omit this section if `parent_spec` is set and its §9 covers every domain term used in this spec.

<!-- If a parent_spec exists, inherit its glossary (spec §9).
     Only add terms here that are new to THIS spec or that refine
     a parent definition for this specific context.
     Do not redefine terms from the parent — reference them. -->


| Term | Definition |
|------|------------|
| | |
