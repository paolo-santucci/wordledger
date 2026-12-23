# Ancillary application services review (FR-OTHER-01..06), M6 pre-implementation

Reviewer: code-reviewer (static, read-only). Branch claude/m6-ux-interfaces-package. Date 2026-12-16.
Scope: crates/application (non-finance), crates/persistence, crates/domain, plus the registry/adapters they must connect to.
Verification: nothing was compiled or run; every statement below is from reading the tree (rg, wc, sed). Test counts in the matrix are the M5 figures, not re-run.

## Summary

None of the six OTHER requirements has a backend implementation. All six rows in docs/traceability/requirement-test-matrix.md (lines 178-183) are PLANNED. Four building blocks exist and are reusable: the closed operation registry, keyset paging, the managed-file layer (rescan/reconcile, "Knowledgebase" default subfolder) and the finance export plus account-statement document. SQLite is bundled with FTS5 enabled, so search needs no new dependency. XLSX needs a new dependency; CSV import needs a new module around the existing csv crate.

## Exists vs missing

| FR | Exists | Missing |
|---|---|---|
| OTHER-01 dashboard, saved filters, global search | Finance summaries (FinancialSummaryView, crates/application/src/finance/views.rs, accounts.rs); keyset cursors (crates/application/src/query.rs, crates/backend-api/src/query.rs, MAX_PAGE_SIZE 500); per-list substring "search" on ClientQuery and ServiceQuery only | Dashboard widget model, saved_filter/saved_view tables, any cross-record search, FTS index, notes/knowledgebase text indexing, attachment exclusion rule |
| OTHER-02 time tracking | UnitKind::Hours (crates/domain/src/unknown.rs:148), job quantity path (crates/application/src/work.rs:700), FixedClock and UtcTimestamp (crates/domain/src/time.rs), audit/revision machinery | Timer aggregate, tables, start/pause/resume/stop operations, crash recovery of a running timer, audited correction, explicit-confirm transfer to billable quantity |
| OTHER-03 knowledgebase | Default "Knowledgebase" subfolder of the Business root (crates/domain/src/files/defaults.rs:49); fs_entry, fs_entry_version, fs_operation, fs_incident tables (migration 0006); rescan/reconcile (crates/application/src/files/rescan.rs:234,333) | Note/page aggregate, hierarchy, Markdown parsing/sanitising, attachments link, search index, external-edit reconciliation specific to Markdown text (the rescan handles file identity, not content merge) |
| OTHER-04 import/export/statement | JSON and RFC 4180 CSV report export (crates/application/src/finance/export.rs, crates/persistence/src/export.rs Rfc4180Renderer, JsonFinanceCodec); AccountStatement document type, snapshot, builtin Typst template (crates/application/src/documents/renditions/sheet.rs:612-690, templates/builtin/account_statement, crates/backend-local/src/document_ports.rs:416) | XLSX read and write (no dependency in Cargo.toml; zip 9.9 and csv 1.4 only), CSV import scenarios, non-finance exports (clients, jobs), GUI statement (apps/gui/src/features/accounts/view.rs:13 says V132 is not built), CLI/MCP operations for any of it |
| OTHER-05 calendar, reminders | SqliteLocalCalendar (crates/persistence/src/calendar.rs): local date only; Schedule/Interval for backup cadence (crates/application/src/schedule.rs) | Event/reminder model, day/week/month/timeline queries, status filters, due-reminder scheduler, desktop notification port (crates/platform/src/desktop*.rs offers open/portal only; not verified for notifications), record navigation |
| OTHER-06 help, guided creation | i18n catalogue (locales/, 2256 msgids), GUI features for client, job, quote, invoice, service forms | Help content, context mapping, guided flows. No backend part is needed beyond field metadata; keep it in the GUI layer |

## Existing architecture and patterns

- Closed registry: crates/backend-api/src/registry.rs defines OperationId through one macro table (code, capability class, CLI/MCP exposure, writable fields, revision rule, keyed, audited). Every new operation is a row plus FieldId entries. Audit is derived from the capability class (Read and Export are unaudited).
- Use-case runner: crates/application/src/runner.rs UseCase::{read, write, write_keyed, sensitive, staged, batched} wraps transaction, access gate, idempotency and audit. New services must use these entry points and never open transactions themselves.
- Ports per aggregate (crm_ports.rs, work_ports.rs, files/ports.rs) with SQLite repositories in crates/persistence/src/repo/* and the SQL dictionary in persistence/src/dictionary/*. Adapters (GUI, CLI, MCP) contain no SQL; backend-local/src/business/*.rs is the composition layer.
- Migrations are numbered SQL (0001..0006, profile/0001). The next dataset migration is 0007; the schema version, dictionary, backup/restore compatibility (v3/v4 compat tests) and the export report all key on it.
- Trait BackendService is a single large interface in backend-api (finance.rs alone 1569 lines, 57 operations). M6 will add roughly 40 operations; it will worsen the ISP problem unless split by area (see Findings).

## Findings

### High

H1. No schema, dictionary or operation exists for any OTHER aggregate. Files: crates/persistence/migrations (ends at 0006_documents.sql), crates/backend-api/src/registry.rs. Why it matters: every OTHER item needs migration 0007+, which touches backup/restore, export, dictionary and compatibility tests together. Fix: one migration per wave (timer and calendar, then knowledgebase and search, then saved filter/view), each with its dictionary entry and a v-compat test, rather than one large migration.

H2. Search design is unconstrained by the privacy rule. FR-OTHER-01 forbids indexing attachment contents and needs authorisation parity. Fix: build the FTS5 index as a derived, rebuildable table (external-content, never a source of truth), fed only from structured fields, notes and Markdown text; apply the same access-gate and archived filtering as list operations; add a test that an attachment file with a unique token is never found. Rebuild from source on restore, so that "source-independent data recovery" (AGENTS.md) holds.

H3. Running timer must survive crash. Fix: persist start instant and accumulated millis as one row updated in a single transaction on each state change; compute elapsed from UtcTimestamp at read time instead of storing a ticking counter; on startup the timer is simply "running since X". Use ctx.now from the injected clock (never SystemTime in the service), so FixedClock tests are deterministic. Transfer to billable quantity must be a separate Confirm-exposure operation with expected revision and audit, using exact decimal hours (no f64).

H4. Markdown knowledgebase is a path-security surface. Files: crates/application/src/files/*, crates/platform/src/managed_fs.rs, path_policy.rs. Fix: reuse RelPath (crates/domain/src/files/path.rs) and the ManagedFs port for every read or write; reject traversal and links; render Markdown through a sanitising parser with raw HTML and external URL loading disabled; no new filesystem entry point. Reconciliation must record a conflict incident (fs_incident) and never overwrite an externally edited file.

### Medium

M1. Search and filter parameters are free text in existing queries (ClientQuery.search is "at most 100 characters" by comment only, crates/backend-api/src/query.rs). New FTS and saved-filter inputs need validated newtypes with a length bound and query-syntax escaping (FTS5 MATCH accepts operators; a user string must be quoted). Saved filters must be typed structures (enum of fields and operators), never SQL or MATCH fragments, to satisfy "no arbitrary SQL".

M2. Cursor design assumes one sort key plus id (crates/application/src/query.rs Keyset). Search relevance ordering and multi-column grid sorts (FR-UX-02) do not fit. Fix: define a ranked keyset (rank bucket, then id) or order search by a stable key and show rank as a column. Decide before writing the search operation, since cursors embed the operation code.

M3. Import is the highest-risk new code. Import must be a staged use case (UseCase::staged/batched exist in runner.rs) with dry-run, per-row typed errors, idempotency key and no partial commit. Parse decimals and dates with locale rules into domain types (Decimal, Money, CivilDate); never f64. XLSX cells: reject formulas and external links; cap row count and unzipped size (zip bomb), reuse the limits approach in crates/documents/src/package.rs. Neutralise CSV injection in exports (cells starting with = + - @ must be quoted or prefixed); Rfc4180Renderer currently does not (crates/persistence/src/export.rs:291-303). Check against FR-OTHER-04 "preserve types".

M4. Exports are finance-only and pass through finance::export with OperationId::FinanceExport. Generalising must keep the ReportCodec pattern (the application crate owns no serializer) and add an XLSX renderer trait next to CsvRenderer. Authorisation: each export needs its own capability row (Export class) so MCP read-only mode cannot reach unrelated data.

M5. Account statement: backend side exists, GUI side does not (canon gap comment, apps/gui/src/features/accounts/view.rs:13-14). FR-OTHER-04 needs Italian and English output "generated from authoritative summaries". Verify the statement totals equal accounts::statement entries (crates/application/src/finance/accounts.rs:135) with a test; there is none that names FR-OTHER-04.

M6. Large file warning for adapters: crates/backend-api/src/finance.rs 1569 lines and crates/application/src/finance/*.rs files above 1000 lines (credits.rs 1482, settlement.rs 1393, invoices.rs 1250). Do not extend these files with ancillary code. New areas get their own module and port file, following crm.rs and crm_ports.rs.

### Low

L1. Time-zone handling: SqliteLocalCalendar opens a new in-memory SQLite connection per call (crates/persistence/src/calendar.rs:19). Fine for one date; for calendar month views converting hundreds of instants, batch the conversion or compute it once per range.
L2. Reminder delivery depends on an unbuilt desktop notification port; define the port in application, with a fake in tests, and record the real Windows and Flatpak delivery as PARTIAL (not executed here).
L3. FieldId list in the registry is flat (one macro, ~hundreds of entries); adding timer, note and filter fields continues the pattern; acceptable, keep alphabetical grouping by entity.
L4. tests/test_package_sources.py: the INCLUDE regex yields "<computed include path>" for any include!(concat!(...)) and reports it as missing. No such include exists in the current tree (rg found none in apps/ or crates/), so the carry-over fix is preventive; confirm with the owner's failing case before changing the regex (resolve concat! of env!("CARGO_MANIFEST_DIR") or relative literals instead of failing).

## What exists that is done well

- The registry makes exposure, field whitelist, revision rule and audit a single reviewed table; new operations get fail-closed behaviour by default (Hidden).
- Cursor encoding is bounded, checksummed and operation-bound, with a stated limitation on authentication. Reuse it.
- Date, time and calendar code is injected (Clock, LocalCalendar, FixedClock) with a child-process test for time zones, a good model for timer and reminder tests.

## Test coverage baseline

- Matrix: FR-OTHER-01..06, FR-UX-01..05 and FR-MIG-01/02/03/05 are PLANNED with no evidence; 153 rows are marked PARTIAL or not evidenced in total.
- Existing tests relevant by pattern (to copy, not to rely on): application/tests/dataset_service.rs, backend-local/tests/m4_atomicity.rs (rollback), m4_properties.rs (proptest), access_m3/m4.rs (mode matrix), v3/v4_compat.rs, finance_reports.rs and persistence/tests/export.rs (export).
- Missing: any test for search, saved filters, timers, Markdown reconciliation, CSV/XLSX import, XLSX export, calendar or reminders, guided flows.
- No evidence in this container for Windows, Flatpak, real notification delivery or screen reader. Record those as PARTIAL.

## Spec Inputs

### Components and files that will be affected
- crates/domain/src: new modules for timer (elapsed arithmetic), search query newtypes, filter definition, calendar event kind, import row types. Existing: time.rs, decimal.rs, money.rs, unknown.rs (UnitKind).
- crates/application/src: new modules plus *_ports.rs per area (time_tracking, knowledge, search, filters, calendar, import_export, dashboard); extend files/ for Markdown reconciliation; extend finance/export.rs only through a shared renderer trait; documents/renditions/sheet.rs statement already exists.
- crates/persistence: migrations 0007+, dictionary/*, repo/* per area, an FTS5 index module, XLSX/CSV reader and writer, export.rs renderer additions, backup/restore and dictionary compatibility.
- crates/backend-api: registry.rs (OperationId and FieldId rows), new request/view types and query types, error codes, BackendService split, mock.rs, values.rs.
- crates/backend-local/src/business: new composition modules; lib.rs wiring; tests/support/samples.rs fixtures.
- apps/cli/src/commands, apps/mcp/src/main.rs (implemented_tools), apps/gui/src/features (dashboard, calendar, knowledge, time, import/export, help), locales/ (it and en equal), docs/traceability matrix.
- Cargo.toml: an XLSX dependency (pinned with = like the others; licence check needed, AGENTS.md says never accept licences for the owner) and a Markdown parser.

### Patterns to follow (and anti-patterns to avoid)
- Follow: one registry row per operation; UseCase::read/write/write_keyed/staged; ports per aggregate; codec traits so the application crate has no serializer; injected clock and ids; RelPath and ManagedFs for every filesystem touch; keyset cursors; exact decimals; Italian and English strings added together; synthetic fixtures only.
- Avoid: SQL or formulas in adapters; free-text query strings reaching MATCH or SQL; f64 for hours or money; SystemTime in services; extending the oversized finance files and the single BackendService trait; derived data (FTS index, dashboard totals) stored as source of truth; CSV cells that start with formula characters; marking any evidence PASS without a run.

### Integration constraints
- OperationId code is the audit action and is embedded in cursors; names must be final before release of a cursor format.
- Dashboard figures must come from the same finance views as the summaries (authoritative), not from a second calculation.
- Timer to quantity transfer goes through the existing job-line quantity path (work.rs:700, work_ports.rs:33) with expected revision, so it conflicts correctly with concurrent edits.
- Knowledgebase lives under the Business root as a managed subfolder; the file registry (fs_entry) is the identity source, and notes need a separate content-derived search index.
- Backup, restore and "source-independent recovery" must include new tables and be able to rebuild derived ones (FTS) from stored data.
- CLI and MCP exposure follows the capability class: exports are Export class, imports are Write or Confirm (staged with a plan); MCP default Hidden until reviewed (FR-MCP/PROP waves).
- Reminder delivery needs a desktop port; Windows and Flatpak behaviour differs (portal), not testable here.

### Tech debt that blocks or complicates the feature
- No FTS or generic search layer; cursor format does not carry rank (M2).
- BackendService is one large trait and finance.rs is 1569 lines; adding ~40 operations without splitting will hurt (M6).
- CSV injection gap in Rfc4180Renderer (M3); no XLSX dependency or limits.
- Accounts GUI lacks the statement; canon gaps recorded (view.rs:13-16) need the OQ-16/OQ-28 revision before dashboard/calendar widgets reuse them.
- test_package_sources.py concat! handling (L4) must be fixed before new include!-based assets are added.
- The new migrations must pass the existing v3/v4 compat tests, which will need extension.

### Test coverage baseline
- FR-OTHER-01..06: zero tests, all PLANNED. Reusable harnesses exist (backend-local tests/support/samples.rs, FixedClock, mode_matrix.rs, m4_atomicity.rs failing_store, proptest).
- Required new tests: attachment not indexed; search respects archived and access mode; timer survives restart (kill and reopen) and correction is audited; transfer needs confirmation; Markdown external edit yields incident and no overwrite; import dry-run, idempotent retry, locale decimals and dates, rejected formulas; export types and authorisation; statement equals authoritative totals in both languages; calendar filters and reminder due logic with FixedClock; guided flows open for six record types.
- Evidence limits: reminders on Windows/Flatpak and packaged install are CI-only, record as PARTIAL.
