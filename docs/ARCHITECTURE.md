# Architecture

The programs in `apps/` share one Rust workspace and one lockfile. The GUI, CLI, MCP and diagnostics adapters implement presentation and transport: they open an embedded backend and submit typed requests. The rendering worker has a separate stdin/stdout protocol.

| Executable | Responsibility |
|---|---|
| `wordledger` | egui desktop UI: clients and prospects, service catalogue and prices, projects, quotes, jobs, workflow mode and special statuses; invoices, credit notes, payments, refunds, batches, client accounts and financial reports, exchange rates, numbering and base currency; dataset creation and upgrade confirmation, damaged-dataset states, backup setup and status, restore review, external access preferences. M6 adds shared grids with saved views, several open records, proposal review and execution, global search, time tracking, the knowledgebase, calendar and reminders, the dashboard, import and export, the TO3000 migration, language and regional format settings, and help. |
| `wordledger-cli` | clap `entity action` commands, JSON, CSV or table result on stdout, structured error line on stderr and nonzero exit on failure. |
| `wordledger-mcp` | stdio MCP server. Its tools are generated from the operation registry: the tools listed are the operations the registry exposes to MCP in the interface's current mode (none when disabled). The policy is checked again on every invocation. |
| `wordledger-render-worker` | Compiles a fixed Typst smoke template and writes PDF bytes on stdout. Errors go to stderr. |
| `wordledger-diagnostics` | Development only, never packaged: `seed`, `check`, `info`, `benchmark`, `backup` and `restore` over synthetic datasets in development profiles. |

## Crate boundaries

- `wl-domain`: item pricing, exact money, decimals, rounding and FX, financial arithmetic (`wl_domain::finance`), time, identifiers, unknown stored values, capabilities and access modes, the proposal states and effective-state rule (`wl_domain::proposal`) and locale-aware decimal and date parsing (`wl_domain::locale_parse`).
- `wl-backend-api`: the adapter-facing traits, data types, the operation registry and the closed error set. No transport, database, JSON, hashing or base64 code: its only third-party dependencies are `serde` and `thiserror`.
- `wl-application`: use cases and the ports they need, including proposals, search, saved views, time tracking, the knowledgebase (Markdown parsed with `pulldown-cmark`), calendar, dashboard, transfer and canonical JSON for proposals and list cursors (`serde_json`). No database or connection type crosses a port.
- `wl-persistence`: business and profile-registry SQL, migrations, inspection, snapshots, export, staged verification and copy-aside, list-query SQL and the derived search index file. `wl-authorization` owns policy SQL and the external operation guard. No other crate may depend on SQLite.
- `wl-tabular`: pure tabular readers and writers (bounded CSV, JSON and XLSX, text encodings, formula neutralisation). It has no internal dependency and no SQLite or JSON-value access: values arrive as typed cells and leave as bytes. `wl-persistence` renders exports with it and `wl-backend-local` uses it for import and export files.
- `wl-migration`: the TO3000 import engine (decoding, mapping sheet, inventory, dry run, staging rows, conversion to business records, reconciliation, report). It contains no SQL and does not depend on `wl-persistence`; `wl-backend-local` connects it to the store.
- `wl-backup`: the archive format (deterministic ZIP, manifest, age), hostile-input extraction and no-clobber publication.
- `wl-platform`: the profile layout, file locks, owner-only permissions, the path policy, the clock and the ids.
- `wl-fixtures`: the deterministic synthetic dataset generator.
- `wl-backend-local`: the composition root. It binds each adapter to a caller identity and chooses the port implementations, including the saved-view codec (`view_codec.rs`) that the GUI cannot hold itself.
- `wl-documents`: the rendering protocol and process boundary. The worker links no application, authorization, persistence or backend crate.
- `wl-design-system`: the canon design tokens (colour roles, type scale, spacing, radii) with no dependencies. Only the GUI depends on it; `apps/gui/src/widgets/palette.rs` applies them to the egui style.

### Internal edges

The adapters (`wordledger`, `wordledger-cli`, `wordledger-mcp`, `wordledger-diagnostics`) depend on exactly `wl-backend-api` and `wl-backend-local`; the GUI (`wordledger`) also depends on `wl-design-system`, which holds no business logic. M6 added `wl-tabular` and `wl-migration` to the workspace and the edges `wl-persistence` → `wl-tabular`, `wl-migration` → `wl-domain`, `wl-backend-api`, `wl-application`, `wl-tabular`, and `wl-backend-local` → `wl-migration`, `wl-tabular`.

| Package | Internal dependencies |
|---|---|
| `wordledger` | `wl-backend-api`, `wl-backend-local`, `wl-design-system` |
| `wordledger-cli` | `wl-backend-api`, `wl-backend-local` |
| `wordledger-mcp` | `wl-backend-api`, `wl-backend-local` |
| `wordledger-diagnostics` | `wl-backend-api`, `wl-backend-local` |
| `wordledger-render-worker` | `wl-documents` |
| `wl-application` | `wl-backend-api`, `wl-domain` |
| `wl-authorization` | `wl-backend-api`, `wl-domain` |
| `wl-backend-api` | `wl-domain` |
| `wl-backend-local` | `wl-application`, `wl-authorization`, `wl-backend-api`, `wl-backup`, `wl-documents`, `wl-domain`, `wl-fixtures`, `wl-migration`, `wl-persistence`, `wl-platform`, `wl-tabular` |
| `wl-backup` | `wl-application`, `wl-backend-api`, `wl-domain` |
| `wl-design-system` | none |
| `wl-documents` | none |
| `wl-domain` | none |
| `wl-fixtures` | `wl-domain` |
| `wl-migration` | `wl-application`, `wl-backend-api`, `wl-domain`, `wl-tabular` |
| `wl-persistence` | `wl-application`, `wl-backend-api`, `wl-domain`, `wl-tabular` |
| `wl-platform` | `wl-application`, `wl-backend-api`, `wl-domain` |
| `wl-tabular` | none |

### Third-party dependencies

| Package | Third-party dependencies |
|---|---|
| `wordledger` | `eframe`, `wgpu` |
| `wordledger-cli` | `clap`, `serde_json` |
| `wordledger-mcp` | `anyhow`, `rmcp`, `serde_json`, `tokio` |
| `wordledger-diagnostics` | `clap`, `serde_json` |
| `wordledger-render-worker` | `libc`, `serde_json`, `typst`, `typst-assets`, `typst-pdf`, `typst-render`, `windows-sys` |
| `wl-application` | `pulldown-cmark`, `serde_json` |
| `wl-authorization` | `rusqlite` |
| `wl-backend-api` | `serde`, `thiserror` |
| `wl-backend-local` | `serde_json` |
| `wl-backup` | `age`, `serde`, `serde_json`, `sha2`, `zip` |
| `wl-design-system` | none |
| `wl-documents` | `serde`, `serde_json`, `sha2`, `typst-syntax`, `zip` |
| `wl-domain` | `rust_decimal`, `serde`, `unicode-normalization` |
| `wl-fixtures` | `serde`, `serde_json`, `sha2` |
| `wl-migration` | `serde`, `serde_json`, `sha2` |
| `wl-persistence` | `csv`, `rusqlite`, `serde`, `serde_json`, `sha2` |
| `wl-platform` | `directories`, `getrandom`, `libc`, `sha2`, `windows-sys`, `zbus` |
| `wl-tabular` | `csv`, `quick-xml`, `zip` |

New workspace members and any change to either table fail `python3 tests/check_architecture.py` until the check is reviewed. A third-party crate added to a member must be on this list, and a member outside `wl-authorization` and `wl-persistence` may not depend on SQLite (`rusqlite`, `libsqlite3-sys`, `sqlx`, `sqlite`).

### Closure rules

The check also walks the normal-dependency closure of every member (target platforms: `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`):

- `wl-domain`, `wl-backend-api`, `wl-application` and `wl-fixtures` link no `age`, `clap`, `directories`, `eframe`, `egui`, `libsqlite3-sys`, `rmcp`, `rusqlite`, `tokio`, `typst`, `wgpu`, `winit` or `zip`.
- `wordledger`, `wordledger-cli` and `wordledger-mcp` link no Typst compiler or WebAssembly engine; only the render worker does. The parser crates `typst-syntax`, `typst-timing` and `typst-utils` are not a compiler.
- No network crate in any product closure: `h2`, `hyper`, `native-tls`, `openssl`, `reqwest`, `rustls`, `socket2` and `ureq` are banned everywhere. The render worker has a stricter list of its own (the same crates plus `libsqlite3-sys`, `mio`, `rusqlite` and `tokio`).
- `tokio` may appear only in the `wordledger-mcp` closure, for the stdio transport. The check does not walk `tokio`'s own dependencies from that closure (`tokio` lists `socket2` for its unused network support); the offline session test in `tests/test_check_architecture.py` (run under `unshare -n` or `unshare -rn`, and reported as not run where neither is available) is the behavioural guard for that edge. This is the offline rule (FR-20): every M6 workflow completes with no network access, account or vendor service.
- The third-party crates reached by `wl-application`, `wl-tabular` and `wl-migration` that the render worker does not link are listed with their licences in `docs/traceability/licence-inventory.md`, which the check compares with Cargo metadata.

### Source rules

Also checked on non-test code: no `SystemTime::now` outside `crates/platform/` (so the GUI takes the time from `wl-backend-local`); no `f32` or `f64` in `domain`, `application`, `backend-api`, `fixtures`, `persistence` or `backup`; no `CURRENT_TIMESTAMP` read from SQL outside the default clause of `crates/authorization/`; CLI and MCP sources name none of `GuiBackend`, `PolicyAdmin`, `BusinessSettingsAdmin`, `FinanceSettingsAdmin`, `set_policy`, `save_export` and `UserConfirmed`; no sentence-like string literal in `crates/domain/src/` or `crates/persistence/src/` except under an allowlist entry that carries its reason (the bilingual data dictionary, the default folder names); every registry operation has a conformance sample or a typed exemption with its reason; `wordledger-diagnostics` is in no package list.

`python3 tests/check_architecture.py` does not replace code review of composition and capability checks.

## Ports

Defined in `wl-application`, implemented outside it, wired in `wl-backend-local`.

| Port | Implemented by | Covers |
|---|---|---|
| `BusinessStore`, `BusinessTx` | `wl-persistence` | one closure per transaction; records, codes, summary, audit |
| `InvoiceTx`, `CreditTx`, `CashTx`, `LedgerTx`, `NumberingTx`, `RateTx`, `FinanceReportTx`, `BatchTx`, `LegacyFinanceTx` | `wl-persistence` | one port per financial aggregate, no default bodies, on the same transaction |
| `LocalCalendar` | `wl-persistence` | the calendar date of an instant in the machine's time zone |
| `CsvRenderer`, `ReportCodec`, `BatchCodec` | `wl-persistence` | report CSV and JSON, stored batch item requests |
| `DatasetFiles` | `wl-persistence` | inspect, create, migrate, snapshot, export, verify, copy aside |
| `ProfileCatalog` | `wl-persistence` | dataset registry, epoch, settings, destinations, runs, staged restores |
| `ArchiveCodec`, `Publisher` | `wl-backup` | build, verify, encrypt, extract, publish, prune |
| `ProfileLock`, `DatasetLayout`, `PathPolicy` | `wl-platform` | locks, directories, user-chosen paths |
| `ProposalStore` | `wl-persistence` (`SqliteBusinessStore`), wrapped by `wl-backend-local` for execution | proposal rows, state transitions and their audit rows |
| `PolicySource`, `DryRunner`, `FinanceActions`, `OtherActions` | `wl-backend-local` | the source interface's policy, the target's dry run, execution of the 14 proposal targets (see [Action proposals](#action-proposals)) |
| `SearchIndex`, `SearchSource` | `wl-persistence` (`SqliteSearchIndex`, `SqliteSearchSource`) | the derived index file and the stored records it is built from |
| `AccessGate`, `FixtureArtifacts`, `BackupWorkspace`, `RestoreWorkspace` | `wl-backend-local` | external policy, fixture files, staging |

## Contract

`wl-backend-api` is the only surface the adapters use. Its version is `CONTRACT_VERSION` (4).

- The traits of the external contract are implemented by `LocalBackend`, which the CLI and MCP compose: `BusinessBackend` (`Backend` for the demo, `CrmBackend`, `PricingBackend`, `WorkBackend`, `QuoteBackend`, `FinanceBackend`) and the ancillary families (proposals, search, calendar, dashboard, time, knowledgebase, transfer, documents, templates, migration). Administration traits (`PolicyAdmin`, `BusinessSettingsAdmin`, `FinanceSettingsAdmin`, `ProposalAdmin`, `ViewAdmin`, dataset, backup, restore, preference and fixture administration) are implemented on `GuiBackend` (fixture administration on `DiagnosticsBackend`), never on `LocalBackend`. The CLI and MCP cannot name `GuiBackend` (source rule of the architecture check), so they cannot reach an administration trait.
- Lists are keyset pages: 100 rows by default, 500 at most, with an opaque cursor of at most 512 bytes. MCP lists take at most 100 rows, 50 by default (`MCP_MAX_PAGE_SIZE`, `MCP_DEFAULT_PAGE_SIZE`). The job and invoice lists sort, search and filter by date in the store and use cursor version 2 (see [List queries and cursor v2](#list-queries-and-cursor-v2)).
- A revision is opaque to clients: the dataset activation epoch above the stored record counter, below 2^53.
- Creates and quote conversion can take an idempotency key. A repeated key returns the first result without a second write or audit row; the same key with another payload is refused.
- A confirmed operation runs as dry run (returns a plan, writes nothing) then confirm (the plan token binds it to the records and revisions shown). For the confirmed operations of earlier milestones and the price changes, the owner confirms in the GUI instead; the financial operations always take the token (see [Financial lifecycle](#financial-lifecycle)).
- `wl_backend_api::mock` (feature `mock`, one file for each family under `mock/`) keeps no business rule: it implements the demo, clients and jobs, returns scripted results for families a test scripts, and answers `Unsupported` for the rest. One generic contract suite runs against `LocalBackend` and the mock; a mock-only row must answer `Unsupported`.

## Operation registry

`crates/backend-api/src/registry.rs` is the closed list of operations (`OperationId`). Each entry has one capability class (read, export, write, draft, financial, destructive, maintenance, admin), an exposure for CLI and for MCP (hidden, read, write, confirm), the writable fields of each, a revision rule, whether it takes an idempotency key and whether it is audited (every non-read). Call sites name an operation and never choose a capability. MCP gets narrower client field lists without the financial fields. Workflow mode and special status changes are hidden from both external interfaces. The registry states what an external caller may do; which tools a server publishes is separate.

The use-case runner in `wl-application` applies it: lock, access gate, transaction and audit around one operation. A write and its audit rows, which hold identifiers only, commit together or not at all. An operation writes one row for its primary record and one with detail `affected` for each further record it changes; taking a legal number writes its own `number.allocate` row. Reasons, amounts and names stay in the business tables. A disabled external caller is refused before the profile is touched.

An exposure of hidden removes the operation from that interface. `LocalBackend::offered(interface)` returns the operations the registry offers in the interface's current mode; it reads the policy on every call, caches nothing, offers nothing when disabled and fails closed with `ACCESS_DENIED` on an unreadable policy. The CLI and MCP check it before they parse arguments. The MCP tool list is that set: a tool name is the operation code with `.` replaced by `_`, and `apps/mcp/src/tools.rs` routes with one exhaustive `match` over `OperationId` without a wildcard arm, so a new registry row does not compile until it is routed or declared not offered. A constant assertion in `registry.rs` fails the build if an operation of class financial, destructive, maintenance, admin or export has any MCP exposure but hidden. MCP failures are structured `{code, reason?}` results; only `ACCESS_DENIED` ends the session.

## Data schema

Schema 7 (migration `0007_m6.sql`, `SUPPORTED_SCHEMA` in `crates/persistence/src/migrations.rs`) is the current schema. Migrations are forward-only. Schema 4 (`0004_business_core.sql`) and schema 5 are additive: no table is rebuilt and no existing value changes. Migration 0005 creates the `fin_*` tables, indexes (one of them on the legacy `invoice_line`) and triggers, and three code series; it alters no table and backfills nothing. Schema 6 (`0006_documents.sql`, M5) adds the issuer, template, document and managed-file tables (`blob`, `doc_*`, `tpl_*`, `fs_*`). Schema 7 creates the 18 tables of the M6 table below; it alters no existing table and seeds no counted row.

| Area | Tables |
|---|---|
| Parties | `client` (extended, clients and prospects), `contact`, `party_channel`, `client_category`, `client_history` |
| Catalogue and prices | `service_group`, `service`, `unit`, `unit_ratio`, `price` |
| Work | `project`, `job` (extended), `job_membership_change`, `special_status`, `job_special_status`, `project_special_status` |
| Quotes | `quote`, `quote_item` |
| Settings and replay | `business_setting`, `idempotency_record` |
| Rates and numbering | `fin_exchange_rate`, `fin_rate_snapshot`, `fin_numbering_sequence`, `fin_numbering_counter`, `fin_document_number` |
| Invoices and credit notes | `fin_invoice`, `fin_invoice_line`, `fin_job_billing`, `fin_credit_note`, `fin_credit_note_line`, `fin_component` |
| Cash | `fin_payment`, `fin_refund`, `fin_bank_fee`, `fin_cash_reversal` |
| Ledgers | `fin_settlement`, `fin_settlement_leg`, `fin_reversal`, `fin_share_adjustment` |
| Batches | `fin_batch_run`, `fin_batch_item` |
| Legacy evidence, read-only | `invoice`, `invoice_line`, `payment`, `allocation` |
| M6: proposals | `act_proposal`, `act_proposal_target` |
| M6: saved views | `ui_saved_view` |
| M6: time | `time_session`, `time_interval`, `time_entry`, `time_entry_correction` |
| M6: knowledgebase | `kb_article`, `kb_attachment` |
| M6: reminders | `cal_reminder` |
| M6: structured import | `imp_run`, `imp_row` |
| M6: TO3000 migration | `mig_run`, `mig_source_file`, `mig_id_map`, `mig_payload`, `mig_skipped`, `mig_signoff` |

Money is stored as minor units (`*_minor`), rates and quantities as canonical decimal text. Job and quote item rows copy the agreed rate, unit, conversion and price source, so later catalogue changes do not alter them. A job without `pricing_mode` is a schema-3 row and keeps its legacy price. Unknown stored codes are kept and shown as needing review. An archive made at schema 3 or 4 is verified at its own schema and its staged copy is upgraded before activation; a schema 6 archive is covered by `crates/backend-local/tests/v6_compat.rs`.

**Later waves add no DDL.** All M6 tables were written whole in migration 7, so the archive fingerprint, the counted record fields (`RecordCounts`, with serde defaults for older archives), `MUST_BE_EMPTY` of the bulk load, the export list and the data dictionary changed once. Editing `0007_m6.sql` after registration changes its ledger checksum (`SCHEMA_CHECKSUM_MISMATCH`) and the fingerprint; a DDL change is a new migration with a refreshed fingerprint, never an edit. The rule is held by `crates/persistence/tests/m6_catalogue_guard.rs`, which lists every table in `sqlite_master` and fails when one is missing from the counted catalogue, the export list or `MUST_BE_EMPTY`. It is not part of `tests/check_architecture.py`.

Two stores sit outside this schema. The derived search index has its own file and format (see [Derived search index](#derived-search-index)). The regional number and date format is the column `format_region` (`it`, `en_gb`, `en_us`; default `it`) added to the single `backup_settings` row of the profile registry by `migrations/profile/0002_format_region.sql`; it is never archived, so a restore does not change it, and it is independent of the interface language.

## Financial lifecycle

The layers are the ones above: arithmetic only in `wl_domain::finance`, contract in `wl_backend_api::finance` (`FinanceBackend`, and `FinanceSettingsAdmin` for the GUI alone), use cases in `wl_application::finance`, SQL in `crates/persistence/src/repo/finance`, composition in `crates/backend-local/src/business/finance.rs` and `crates/backend-local/src/business/finance_settings.rs`. M4 adds no workspace crate and no external dependency. The CLI formats backend values, the GUI drives its screens from them, and MCP offers the finance reads the registry exposes to it (no operation of class financial is exposed to MCP: see [Operation registry](#operation-registry)).

The decisions AD-01 to AD-17 of the M4 specification, as built:

| Decision | As built |
|---|---|
| AD-01 legacy | M4 writes only `fin_*` records. The schema-3 finance tables are never written by an M4 operation; they are shown with flags and unavailable values where the stored row cannot tell, and the list of invoices includes them. The list of payments does not include legacy payments. |
| AD-02 documents | `fin_invoice` and `fin_credit_note` store `draft`, `issued` or `void`. A draft has an internal code and no legal number, totals or rate; issue freezes client facts, lines, components, totals, base value and rate in one transaction. Settled, partly settled and overdue are derived. Triggers refuse changes to posted rows. |
| AD-03 billing | A row of `fin_job_billing`, keyed by job, is the active billing; it is removed with the line, the discarded draft or the voided invoice. A job on a non-void legacy invoice counts as billed by derivation. Changing the price of a billed job, reopening it, cancelling it or reassigning it is refused with `JOB_BILLED`. |
| AD-04 numbering | Legal numbers are separate from internal codes. The client's sequence is used, else the global one, else a built-in yearly default stored by the first issue that needs it. The number is taken inside the issuing transaction, so a dry run or a rollback consumes nothing. An archived global sequence is not replaced, and a number that collides with an existing number or code is refused. |
| AD-05 calculation | One pure calculation serves drafts, previews and issue, with a credit-note variant built on it. Issued documents store every computed amount and are not recalculated. A read-only variant lets a draft that a changed minimum fee made invalid be opened; save and issue still refuse it. |
| AD-06 ledger | Every settlement is one `fin_settlement` with one or two legs in `fin_settlement_leg`. Each invoice, credit note, payment or refund is a ledger that shares its base total cumulatively in leg order. The difference between two legs is realized FX for payment and refund allocations and a rounding residual for a credit-note reduction. A reversal appends a `fin_reversal` row and the conguaglio, `fin_share_adjustment` rows for the reversed legs and every later leg whose share changes. No posted row is updated. |
| AD-07 credit notes | A credit note's base value is its share of the invoice base; it splits into a balance reduction and a refundable remainder. Only the latest issued credit note of an invoice can be voided, and not once it has been refunded. |
| AD-08 rates | A posted record keeps an insert-only `fin_rate_snapshot` (base units per unit). The catalogue only suggests and values; superseding a catalogue rate changes no snapshot. |
| AD-09 plans | A financial plan carries typed figures bound into its token, and provisional numbers that are not. Owner execution is refused for financial operations and for the invoice batch commit; the five `price.*` operations of M3 are the exception. |
| AD-10 simulations | `invoice.calculate`, `settlement.simulate`, the batch previews and `finance.valuation` are read operations that use the posting code and write nothing. |
| AD-11 batches | A confirmed batch stores the run and its items (at most 500) with the idempotency record, then applies each item in its own transaction. A refused item is marked failed with a reason code and the batch goes on; any other failure stops it and leaves the rest pending for a retry with the same key. Invoice batches only create drafts. A payment item settles one invoice and has no fee, method or reference; invoice batches take no components. |
| AD-12 audit | As under [Operation registry](#operation-registry). |
| AD-13 dates | Business dates are explicit in requests. Today, used for overdue and defaults, comes from `LocalCalendar`. |
| AD-14 boundaries | As at the start of this section. `python3 tests/check_architecture.py` keeps `FinanceSettingsAdmin` and `save_export` out of the CLI and MCP. |
| AD-15 synthetic data | Fixture generator version 3 produces M4 financial rows. Legacy behaviour is exercised by `tests/fixtures/schema/v4-rows.sql`. |
| AD-16 base currency | It is the business setting `default_currency`. It is locked once an invoice or credit note has been issued, or any payment, refund, legacy invoice or legacy payment exists. Only the GUI reads the lock and changes the value. |
| AD-17 reports | Totals are computed in Rust with checked arithmetic, not by SQL sums. An unknown value is unavailable, never zero, and aggregates say whether they are complete. The CLI prints exports to stdout; only the GUI saves a file, replacing the chosen destination through a temporary file. |

The billable-jobs query repeats three eligibility conditions in SQL (delivered, not cancelled, not billed) to keep the first page fast. A change to the billing rules must change both.

## List queries and cursor v2

The job and invoice lists take a typed sort (one key and a direction, with an optional group key first), a search text and a date range, and the store evaluates them (`crates/persistence/src/repo/list_query.rs`). The SQL text is built from fixed expressions of the list's tables and `?` placeholders; every value of a request is bound. Rows are ordered by the group key, the sort key, then creation order, so a page boundary never repeats or skips a row and rows that tie keep the order they were created in. `Page.total` is serialized only for counted lists (jobs and invoices), so the CLI and MCP print it only there.

A version 2 cursor is base64url JSON of `{v, op, qh, key, id}`, at most 512 bytes. `op` is the operation code, `key` and `id` are the sort value and record id of the last row, and `qh` is the first 16 bytes of the SHA-256 of the query's canonical text (`ListQuery::canonical`, which holds every field that changes the rows or their order and nothing about paging). A cursor presented with another query or operation is refused with `CURSOR_MISMATCH` (CLI exit 5). The cursor types are in `wl-backend-api`, which holds no JSON, hash or base64 code; the encoding and hashing are in `wl-application` (`query.rs`, with the `Fingerprinter` port) and the positions in `wl-persistence`. The other lists keep the version 1 cursor (`checksum~operation~id~key`, which detects damage and does not authenticate).

## GUI executor and open records

`apps/gui/src/executor/` runs backend work off the drawing thread. It has two lanes: a read lane of 2 threads and a write lane of 1 thread, so writes run one at a time in submission order. Each lane has a bounded queue of 64 jobs; a full lane answers `QueueFull` at once and nothing waits. The preview thread (`preview_thread.rs`) is separate: it waits 300 ms for a quiet moment, renders the latest request only, cancels a superseded render, and keeps at most 32 pages or 256 MiB.

- Every job has a `JobId`, a `CancelToken` and a `ProgressSink` that forwards the backend's `OperationStage`. A job reports through events; each event calls the repaint hook, so the window sleeps until there is something to show and never polls.
- Cancelling a queued job removes it and sends `Cancelled`; a running job stops at its next look at the token and its own completion says how it ended. A panic is caught and answered as a failure, and the lane carries on.
- Only reads may be latest-wins (a newer read of the same `Target` drops the older result). A write is never superseded and never dropped silently. Business commands do not use latest-wins yet, because a view sends several different reads and needs each reply.
- Every `Command` of a feature is one job: a read goes to the read lane, anything else to the write lane. Replies are routed by `RequestTag`, which names the view and, for an open record, its draft.
- After a write, one exhaustive `match` from `OperationId` to the modules it makes stale (`executor/invalidation.rs`, no wildcard arm) says what to reload; a new registry row does not compile until it is placed. A read, a preview and an operation that only reports invalidate nothing.
- Store reads use their own SQLite connections: `SqliteBusinessStore` opens one connection for each read and each write, so under WAL a list read is answered while a write transaction is open (characterization test of TASK-32).
- The GUI reads no system clock (source rule of the architecture check); the day comes from the backend and the instant from `wl_backend_local::utc_now`.

Open records live in `apps/gui/src/forms/records.rs`, outside egui memory. Each open record has a `DraftId` no other record of the window shares, its own draft, base revision and conflict state. A reply is delivered by the id its request carried, and the reply for a record closed meanwhile is dropped. At most 12 records stay open (`MAX_OPEN`): opening one more closes a record that has no unsaved text and no save in flight, and is refused (`OpenRefusal::Full`) when every one has either. A change of dataset fails the saves in flight with a local `DatasetChanged` outcome, keeps every draft and marks it; nothing is written into the new dataset. `shell/records.rs` lists the open records of all modules for the strip and the leave guard.

## Action proposals

A proposal is an inert record of an action that the CLI or MCP asked for and only the graphical interface may carry out. It lives in the business dataset (`act_proposal`, `act_proposal_target`), so backup and restore carry it.

- **Contract.** `ProposalBackend` (`proposal.simulate`, `.create`, `.list`, `.get`) is part of the external contract; `proposal.create` is a keyed, audited write for the CLI and MCP in read and write mode. Review, approve, reject and execute are `ProposalAdmin`, implemented on `GuiBackend` only; `proposal.approve`, `proposal.reject` and `proposal.execute` are registry rows with CLI and MCP exposure hidden. From the owner's own backend `proposal.create` answers `ACCESS_DENIED`, because a proposal is prepared for an external interface whose policy it is compared with later.
- **Payload.** `ProposedAction` is a closed enum of 14 variants (nine financial operations, `price.update`, `price.copy_to_client`, `client.archive`, `project.cancel`, `job.cancel`), each wrapping the typed request of one operation. No operation code, SQL, path or policy change can be expressed. The payload is canonical JSON: keys sorted, decimals as strings, integer numbers only, bounded in size.
- **Prepare.** It runs the target's own dry run and stores the payload and the plan with their SHA-256, the expected revision of every affected record, the source interface, its policy revision, the dataset instance and an expiry of 24 hours. It writes the proposal rows and one `proposal.create` audit row; it allocates no number and changes no business row.
- **Effective state** is computed on every read and written nowhere. An open proposal (`prepared` or `approved`) reads as `expired` after its expiry, otherwise as stale with a reason when the dataset instance differs, the source interface is no longer in read and write mode, its policy revision differs, or an expected revision no longer holds. Execution also compares a fresh dry run with the stored plan. An unreadable policy is `ACCESS_DENIED`, never allowed. A state move that is not allowed is `RULE_VIOLATION` (`InvalidTransition`). So a crash between a policy change and any later update cannot let a stale proposal run.
- **Execution seam.** `execute_finance` and `execute_other` route each variant with an exhaustive `match` to an object-safe port, `FinanceActions` or `OtherActions`, defined in `wl-application`. `wl-backend-local` implements both in `OwnerActions` (`business/proposals/execution.rs`); it runs the existing graphical use case once with the owner's authority, the fresh plan token and the idempotency key `proposal-<id>` (`:` is not a key character), and then one transaction appends the `proposal.execute` audit row and marks the proposal `executed`.
- **Not atomic.** The business write and the `executed` transition are two commits. The use cases are generic over `BusinessStore`, `SqliteBusinessStore` opens its own connection for each write and the transaction handed to the ports cannot be turned back into the type the use cases need; issuing a document also renders and archives in the staged journal of M5, outside any one transaction. If the second commit fails, the business change stands once and the proposal stays `approved` but reads as stale (`RevisionChanged`), so it cannot run again (test `a_failed_mark_does_not_run_twice`). One transaction would need a persistence method that exposes the concrete transaction to a bound runner; this is recorded as a blocker in the plan (section 6, TASK-27).
- The preview of a stored proposal is read back from the stored plan JSON and carries no financial figures (the plan types derive only `Serialize`); the review screen shows a fresh dry run.

## Derived search index

Global search reads `<dataset>/derived/search.sqlite` (`wl-persistence`, module `search`), an SQLite FTS5 file. It is derived data: a backup archive does not carry it (`crates/backend-local/tests/m6_search.rs` checks that an archive has no `derived/` entry; snapshot and export read only the business database), it can be deleted at any time, and no business row depends on it. Its meta row holds the format version, the dataset instance and an audit watermark.

- A search first catches the index up from the audit trail: the audit entries after the watermark are read in pages of 500 and the records they name are re-read and replaced or removed in one batch with the new watermark.
- A missing or unfinished file, another format version, another dataset instance, a watermark ahead of the audit trail or more than 20,000 entries behind it is answered with `SEARCH_INDEX_REBUILDING` (CLI exit 7, retry later) until `search.rebuild` has run. That operation (class maintenance, hidden from the CLI and MCP) takes a cancel token and a progress sink, so the graphical interface runs it as a job; it scans the stored records in pages of 500, and a cancelled rebuild leaves an unfinished index that is not searched.
- Indexed are the code and name of clients, projects, jobs, quotes and invoices, the text of notes (client notes, history, work notes, instructions) and the title of knowledgebase articles. The source has an `ArticleText` port for article text, but the composition in `wl-backend-local` passes none, so article body text is not indexed yet (see [Known limitations](#known-limitations)). File and attachment contents are never read.
- User text reaches the index only as a bound parameter, as FTS5 string literals; it never forms SQL or FTS syntax. Hits are filtered by archived status and by the kinds whose list operation the caller is offered; a kind that is not offered leaves no trace in the result or in `truncated`. The result is a bounded top list with no cursor.

## Profile layout

The root is the per-user local data directory, or a named development profile inside it. Directories are 0700 and files 0600 on Unix, restricted again on open; Windows relies on the ACL of `%LOCALAPPDATA%`.

```
<profile>/
  access.sqlite        interface policy; never archived or restored
  profile.sqlite       dataset registry and epoch, backup settings, destinations, runs, staged restores, language
  maintenance.lock
  dataset.lock
  datasets/<instance-id>/business.sqlite (+ -wal, -shm), files/<sha256[0..2]>/<sha256>
  datasets/<instance-id>/derived/search.sqlite   derived search index; never archived, rebuilt on demand
  imports/<run-id>/business.sqlite   dataset staged by the TO3000 migration, built under a .partial name and renamed; never under datasets/ or staging/
  protection/<timestamp>-<id>/    snapshot taken before an upgrade
  quarantine/<timestamp>-<id>/    byte copy of damaged files and copy.json
  quarantine/orphan-<instance-id>/ dataset directory that no registry row names
  staging/<id>/        transient plaintext; removed at the end and at the next start
  business.sqlite      only in profiles created before M2; read by the upgrade, then left alone
```

## Locks

Order, everywhere: `maintenance.lock`, then `dataset.lock`, then the `access.sqlite` guard (external callers only), then the business transaction, then the `profile.sqlite` transaction. Never in reverse, never across user input. A lock that stays held for 2 s yields `MAINTENANCE_BUSY`. The operating system releases file locks when a process dies.

| Operation | `maintenance.lock` | `dataset.lock` |
|---|---|---|
| Ordinary read or write, status | none | shared |
| Create, upgrade, adopt, activate a restore | exclusive | exclusive |
| Backup: snapshot, then export and publication | exclusive | shared, then none |
| Stage a restore, change profile settings | exclusive | none |
| Restore review by the owner | none | none (only `staging/<id>/review.lock`) |
| Startup cleanup | one attempt, skipped if busy | none |

## Datasets, backup and restore

No interface creates or upgrades a dataset implicitly: the owner confirms creation and upgrade in the GUI. Every operation inspects the store first and refuses a missing, foreign, newer, older or damaged one with its own code. An upgrade takes a verified pre-operation backup, or a protection snapshot, and applies all steps and their ledger rows in one transaction.

A backup snapshots the database with the SQLite Backup API, exports and verifies from that snapshot, builds the archive, encrypts it to the configured age recipient (or leaves it plain after an acknowledged choice) and publishes to each destination independently without overwriting. A restore decrypts and verifies into staging, waits for the owner, then re-checks the staged copy, protects the active dataset, and activates a new dataset directory in one registry transaction. The previous dataset is retained and the revision epoch advances, so a revision read before the restore conflicts.

## Backend and authorization

The local constructor chooses the GUI, CLI, MCP or diagnostics caller. Typed calls take no caller identity, arbitrary SQL or database path. CLI and MCP each have disabled, read-only and read-write modes, disabled initially. Invalid or unavailable authorization data denies external access. Each external operation holds an authorization read transaction while the business operation runs; the business change commits before the guard drops. A malformed policy store fails closed and is never repaired, recreated or journal-converted.

The policy store uses rollback journaling in DELETE mode, so a restrictive update in an exclusive transaction waits for guarded operations and is acknowledged only after commit. It is initialized when a backend opens; concurrent first-run initializers re-read its version under an exclusive transaction. The business database is a WAL database and is never initialized on open. SQLite lock waits are limited to three seconds; this is not an overall operation deadline. Policy edits and revision-checked writes compare the last observed revision.

MCP rejects startup on disabled or unreadable policy and closes a session after it observes disablement. A downgrade to read-only denies writes at once.

CLI exit codes: 0 success, 1 permission, disk full, cancelled, dataset not initialized or output failure, 2 usage, invalid request or `STDOUT_IS_TERMINAL` (binary output refused on a terminal), 3 access denied, 4 record not found, 5 invalid value, validation or business rule, or a source bundle written without every file (`BUNDLE_INCOMPLETE`, after its bytes), 6 revision conflict or stale plan, 7 busy, 8 storage, schema, dataset, backup or archive failure, 9 confirmation required, 10 unsupported.

M6 added these codes (all in `apps/cli/src/exit.rs`, held by its `every_error_has_its_contract_exit_code` test, and in the GUI, MCP and diagnostics matches that the compiler requires): exit 5 for `CURSOR_MISMATCH`, `VIEW_NAME_TAKEN`, `VIEW_DEFINITION_INVALID`, `SEARCH_QUERY_INVALID`, `TIMER_ACTIVE`, `TIMER_NOT_ACTIVE`, `TIMER_RECOVERY_REQUIRED`, `UNIT_NOT_TIME`, `KB_TITLE_TAKEN`, `IMPORT_ENCODING_UNSUPPORTED` and `IMPORT_MAPPING_INVALID`; exit 6 for `KB_EXTERNAL_EDIT`, `MIGRATION_SOURCE_CHANGED` and `MIGRATION_REPORT_STALE`; exit 7 for `SEARCH_INDEX_REBUILDING`; exit 9 for `MIGRATION_SIGNOFF_REQUIRED`. A new error variant or registry row makes these matches fail to compile until each is updated, so the exit table cannot fall behind.

## Same-user limitation

The database is ordinary, unencrypted SQLite, owner-only and intended for a local, non-synchronized directory. The access policy is application-level authorization: another process running as the same OS user can read and change the files, and the policy does not stop it. Encryption applies to backup archives only. A future protected service would need its own OS identity and file permissions, authenticate its peer and dispatch the same typed calls.

## Known limitations

- A batch keeps the external guard until its last item, and a policy change waits about 3 s for that store: revoking access during a long batch can return busy instead of waiting. This follows from the code and has not been observed.
- `sqlite3 .recover` needs the `sqlite_dbpage` table. The `sqlite3` of Ubuntu 24.04 lacks it; the recovery guides point to the official tools.
- The running application inspects the live store read-only, and read-only `quick_check` did not report `CHECK` constraint violations. A staged restore is checked through a read-write connection, which does.
- Creating a new dataset after damage restarts the revision epoch at 0, so an old revision could be accepted again. Open for the owner.
- The diagnostics `--archive` and `--identity` arguments do not pass the path policy. Open for the owner.
- There is no free space pre-check before backup or restore. A full disk fails the operation and leaves the active data in place.
- Partial files at a destination that is unplugged at the next start are not cleaned up.
- There is no passphrase mode: encrypted archives use an age key pair.
- Network shares are not detected.
- Executing a proposal is not one transaction with its business write (see [Action proposals](#action-proposals)); the guard against a second run is the stale state, not atomicity.
- The search index does not yet hold the body text of knowledgebase articles, only their titles.
## Rendering

The smoke request is versioned JSON with a synthetic label. The worker reads a bounded message and maps only the compiled template and supplied JSON into Typst's virtual file environment. Template and fonts are bundled; Typst resolves no filesystem path and downloads no package. A normal PDF is returned as binary stdout. Process separation is not an OS sandbox.

PDF/A-2u, advanced editing, rendering of financial documents and durable document archival need dedicated implementation and acceptance tests.
