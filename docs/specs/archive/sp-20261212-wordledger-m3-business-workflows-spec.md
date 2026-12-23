> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] WordLedger M3 — CRM, pricing, workflow, quotations and jobs

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 3
```

**Date**: 2026-12-12
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: <name, YYYY-MM-DD> · <name, YYYY-MM-DD>
**Status**: archived
**Archived-date**: 2026-12-12
**Plan ref**: `docs/plans/sp-20261212-wordledger-m3-business-workflows-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. -->

**Problem.** M2 delivered exact money, versioned persistence, audit, backup and restore, but WordLedger still holds no business work. The translator who owns the business (every job, daily) and the scripts or agents they run through CLI/MCP cannot record a client, agree a price, quote or track a job. In the current code: client and job tables are placeholders; there are no project, quote, contact, price, unit or note records; CLI and MCP expose two demo operations; there is no operation registry, business error code, dry-run/confirmation, idempotency or paging contract; the GUI has no shell, forms or grid. The first schema bump would also break pre-migration backup, export and restore of existing (schema 3) datasets and archives.

**Goal (parent milestone 3).** The business core behind the capability registry: clients and prospects, prices, the three workflow modes, projects, multi-item quotes and jobs. Exit criteria:

- **MC-01**: a job created through the GUI is reproduced and verified through the CLI on an isolated synthetic dataset, with prices, notes, timeline and mode rules intact.
- **MC-02**: all nine CLI/MCP mode combinations and the AUTH-T01–T07 subset pass for the implemented operations.
- **MC-03**: price and unit changes never alter a posted job. In M3, "posted" means the agreed snapshot on jobs and quote items.

**In scope.** The FRs of §2 (parent FR-CRM-01/02, FR-PRICE-01–03, FR-WF-01–05, FR-ARCH-01/02, FR-ACCESS-01/02, FR-CLI-01/02), a functional keyboard-complete Italian/English GUI for them, and data-safety compatibility of the schema upgrade (parent FR-DATA-01/02/05/06, delivered in M2 and not to be weakened).

**Out of scope.** Invoicing, numbering of financial documents, payments, credits, FX, taxes and discounts (M4); folders, files, documents and templates (M5); MCP business tools, Action Proposals, the virtualized grid with saved views/sort/grouping, asynchronous GUI executor, visual polish, dashboard, calendar, time tracking, import/export scenarios, knowledgebase (M6); TO3000 migration (M6/M7); deferred features of parent §2 Non-Goals.

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. -->

Parent FR in parentheses.

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-01 | Users can create, view and update clients and prospects with company, address, country, salutation, website/application information, tax identifiers, categories and notes, plus per-client locale, currency, minimum fee, invoice threshold/period and payment terms (FR-CRM-01). | Must |
| FR-02 | A client or prospect holds multiple contacts, emails and phones, with exactly one primary per non-empty email or phone list and an assignable PM contact (FR-CRM-01). | Must |
| FR-03 | Converting a prospect to a client keeps its identifier, contacts, quotes and history without creating a second record (FR-CRM-01). | Must |
| FR-04 | Users can record dated marketing-history entries and follow-ups with due date and done state on a client or prospect (FR-CRM-01). | Must |
| FR-05 | Business records are archived, never deleted: an archived client, contact, service, unit or price stays readable where referenced, is refused for new work and can be unarchived (FR-CRM-02). | Must |
| FR-06 | Users can manage hierarchical service groups and services with source/target language pairs and arbitrary service types (FR-PRICE-01). | Must |
| FR-07 | Users can manage units (words, hours, pages, flat, custom) and explicit conversion ratios between them (FR-PRICE-01). | Must |
| FR-08 | Users can maintain general and client-specific prices keyed by service, unit and currency, with exact decimal unit prices of at least six fractional digits, at most one active price per key, and copying of general prices to a client as overrides (FR-PRICE-01). | Must |
| FR-09 | Price resolution returns the client price for the exact service, unit and currency, else the general price, else an explicit "no price" result, and always reports the source (FR-PRICE-02). | Must |
| FR-10 | A job or quote item can be priced per unit, flat or free, with an explicit manual rate override recorded as the price source (FR-PRICE-02). | Must |
| FR-11 | The backend computes each item total from exact quantity and unit price and rounds once, on the total, to the currency scale, half-up with ties away from zero (FR-PRICE-02). | Must |
| FR-12 | A minimum fee is applied only at its defined scope: job scope raises the item total visibly, and invoice scope is stored but not applied to jobs or quote items (FR-PRICE-02). | Must |
| FR-13 | Every job and quote item stores a snapshot of rate, quantity, currency, unit, conversion ratio, pricing mode, price source and total that changes only by an explicit edit of that item (FR-PRICE-03). | Must |
| FR-14 | The backend enforces Project, Independent and Mixed modes for new records per v0.18 §4, with Mixed as default for new and upgraded datasets, changeable only in the GUI and never altering existing records (FR-WF-01). | Must |
| FR-15 | A job is refused when its project or contact does not belong to the job client (FR-WF-02). | Must |
| FR-16 | Existing projects and jobs stay consultable and editable in every mode (billing follows in M4) (FR-WF-02). | Must |
| FR-17 | Users can explicitly reassign or detach a job within mode and same-client rules, with an audit record and no folder relocation (FR-WF-03). | Must |
| FR-18 | Users can create and edit quotes for a client or prospect with multiple draft items, request/answer dates, status unknown, received, corrected, accepted or rejected, one currency and a total equal to the sum of item totals; accepted or converted quotes have read-only items (FR-WF-04). | Must |
| FR-19 | Users can clone a quote into a new unconverted quote with a new identifier and code (FR-WF-04). | Should |
| FR-20 | An accepted client quote converts atomically into a project plus jobs or into independent jobs, as the mode allows, preserving agreed values and recording the origin of each created record (FR-WF-04). | Must |
| FR-21 | A quote can never be converted twice, including under retries or concurrent requests (FR-WF-04). | Must |
| FR-22 | Users can create and edit client projects with code, name, description, start, deadline, completion and special statuses (FR-WF-05). | Must |
| FR-23 | Users can create and edit jobs with code, name, client, optional project and contact, client reference and PO, service group and service, pricing, assigned/deadline/completed timestamps, work notes and instructions, preserving entered text verbatim (FR-WF-05). | Must |
| FR-24 | Completing and reopening a job or project is independent of invoicing and payment, while cancelling is a distinct confirmed action that keeps the record (FR-WF-05). | Must |
| FR-25 | Users can define special statuses and flags with a name and colour and assign them to projects and jobs without changing structural state (FR-WF-05). | Must |
| FR-26 | Every M3 operation is exposed only through the versioned typed Backend contract, adapters contain no SQL, formulas, filesystem mutation or policy logic, CLI/MCP cannot reach GUI-only types, and a mock backend passes conformance tests (FR-ARCH-01). | Must |
| FR-27 | One operation registry declares for every operation its capability, per-interface exposure (v0.18 §10.10), field allowlist, confirmation and audit action, and unclassified operations or fields are denied (FR-ARCH-02). | Must |
| FR-28 | CLI and MCP each have independent Disabled, Read-only and Read & write modes over all M3 operations, default Disabled, changeable only in the GUI, fail closed, and a Disabled caller causes no profile side effect (FR-ACCESS-01). | Must |
| FR-29 | The backend re-evaluates authorization on every call and commits no mutation after a restrictive mode change that denies it has been acknowledged (FR-ACCESS-02). | Must |
| FR-30 | The CLI provides hierarchical entity action commands for every CRM, pricing, quote, project and job operation the registry exposes to it, with typed --input files and no profile or database-path option (FR-CLI-01). | Must |
| FR-31 | CLI results are available as stable JSON, CSV or table on stdout with language-neutral keys, and diagnostics go to stderr only (FR-CLI-01). | Must |
| FR-32 | CLI failures return the v0.18 CLI-04 exit codes 0–10 with a matching stable error code and the offending field or rule where applicable (FR-CLI-01). | Must |
| FR-33 | Every list operation returns bounded pages with a stable order, a default page size of 100 and a maximum of 500, and supports filtering by client and status where applicable (FR-CLI-01). | Must |
| FR-34 | Sensitive operations (client archive; price, unit and conversion-ratio changes; project or job cancel) require a --dry-run plan and --confirm bound to that plan, its revisions, the dataset and the policy revision (FR-CLI-02). | Must |
| FR-35 | CLI create and conversion commands accept an idempotency key that returns the original result on retry and rejects reuse with a different payload (FR-CLI-02). | Must |
| FR-36 | Every update of an existing record requires its expected revision and is rejected without effect when stale (FR-CLI-02). | Must |
| FR-37 | Each business mutation writes, in the same transaction, an audit record containing identifiers only and classified as business, so restore warnings for unbacked writes include it (FR-ARCH-02; compat FR-DATA-08). | Must |
| FR-38 | A schema 3 dataset with a configured backup destination upgrades only after a verified pre-migration backup, retaining all existing rows (compat FR-DATA-01, FR-DATA-02). | Must |
| FR-39 | A schema 3 archive restores by verification at its own version followed by migration of the staged copy, leaving the archive unchanged (compat FR-DATA-06). | Must |
| FR-40 | Portable exports, data dictionary, record counts and restore verification cover every new M3 table (compat FR-DATA-05). | Must |
| FR-41 | The GUI provides keyboard-complete create, view, edit and lifecycle actions in Italian and English for every M3 record and the workflow mode, with list and empty/loading/error states (FR-CRM-01, FR-PRICE-01, FR-WF-05). | Must |
| FR-42 | GUI forms show errors beside the field, keep the draft on a failed or conflicting save and guard navigation away from unsaved changes (FR-WF-05). | Must |
| FR-43 | GUI decimal and date/time input and display follow the selected regional format while stored and CLI values stay canonical (FR-PRICE-02; NFR-06). | Must |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Performance | Business queries stay bounded on large datasets (grid and UI-thread targets of parent NFR-01 close in M6) | Release build, 100k-job synthetic fixture: first list page ≤500 ms p95, record detail ≤150 ms p95; no page above 500 rows; dataset, hardware and git SHA recorded |
| NFR-05 | Accessibility | M3 GUI workflows are keyboard-complete with visible ordered focus, named controls and no colour-only status | 100 % of FR-41 actions reachable by keyboard; contrast ≥4.5:1 text / ≥3:1 non-text; no clipping at 900x640 and 200 % scaling in it and en; AccessKit name/role/value on every control (screen-reader sessions recorded or listed as not run) |
| NFR-06 | Localization | Italian default, complete English, identical amounts | 0 missing or placeholder-inconsistent catalog entries in it/en (CI); 0 amount differences between the two languages |
| NFR-07 | Maintainability | Parent gates stay green with tests for new behaviour | cargo fmt --check, clippy -D warnings, cargo test and tests/check_architecture.py: 0 failures; 0 unwrap on user input; property tests for item rounding and code allocation |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

**Binding architecture decisions.** Every implementation task follows these. The assumptions behind them are in §8 OQ-22 to OQ-32.

| ID | Decision | Resolves |
|----|----------|----------|
| AD-01 | **Persistence knows which schema version it is reading.** Each dictionary table and column records `since` (3 for 0001–0003, 4 for 0004). Export, summary, inspection and staged verification take the schema version as a parameter. They accept `OLDEST_ARCHIVE_SCHEMA = 3 ..= SUPPORTED_SCHEMA = 4` and check each version against its own pinned fingerprint and ledger prefix. A pre-migration archive is taken **at the version found**, so it is a genuine schema-3 archive. A schema-3 archive is verified at 3; its staged copy is then migrated and verified again at 4 before activation. The archive file is never written. FR-DATA-02 is unchanged: when a destination is configured, no upgrade runs without a verified full archive, and there is no fallback to a protection snapshot. | C1/C2 (persistence, core); FR-38–40 |
| AD-02 | **One additive migration, `0004_business_core.sql`.** It adds new tables and uses `ALTER TABLE … ADD COLUMN` on `client` and `job`. No table is rebuilt, `foreign_keys` stays ON and the runner does not change. Invariants that a column constraint cannot express (same client, mode, one primary channel, quote state) are enforced in the application, inside the write transaction. Uniqueness rules use partial unique indexes. Migrations 0001–0003 are never edited. | I1, I2 (persistence) |
| AD-03 | **Exact unit prices.** A new domain type `UnitPrice` holds a currency and a non-negative decimal of scale ≤ 6. `price_item` rounds once, on the total, half-up with ties away from zero. The agreed price is stored as canonical text in `rate`. `job.unit_price_minor` becomes a frozen legacy column: rows written from schema 4 onwards store 0. Rows where `pricing_mode IS NULL` come from schema 3; they are shown read-only with `price_source = legacy` and a rate derived exactly from `unit_price_minor`. | C2 (core) |
| AD-04 | **Operation registry** in `wl_backend_api::registry`. `OperationId` is a closed enum, and `spec()` matches it exhaustively with no wildcard arm. Each spec gives the exposure and field allowlist for each interface, plus confirmation, idempotency and audit. The gate receives `(OperationId, &[FieldId])`; call sites never pick a capability. The demo operations are registered too. | C3 (core), C1 (access) |
| AD-05 | **Error set.** New variants: `NotFound`, `InvalidRequest`, `Validation(FieldError)`, `Rule(RuleViolation)`, `PlanStale`, `IdempotencyMismatch` and `Unsupported`. The CLI-04 mapping is fixed in §5.1.2. | I1 (core) |
| AD-06 | **Keyset paging**, shared by the GUI and the CLI: `PageRequest` and `Page<T>`, default page 100, maximum 500, and an opaque cursor bound to its list operation. Sort, grouping, totals and the virtualized grid stay in M6. | C1 (gui), I7 (core) |
| AD-07 | **Sensitive operations** take an `Execution` (`Unconfirmed | DryRun | Confirm(PlanToken) | Owner(UserConfirmed)`) and return an `Outcome<T>`. Plans are recomputed, never stored. The token is a SHA-256 over the operation, the canonical payload, the dataset lineage and epoch, the caller's policy revision and the affected (kind, id, revision) triples. `Owner` is refused for external callers. Idempotency keys are stored in `idempotency_record`, inside the mutation transaction. | I2 (core), I7 (access) |
| AD-08 | **One contract per aggregate.** Backend traits `CrmBackend`, `PricingBackend`, `WorkBackend` and `QuoteBackend` sit beside the existing demo `Backend`. Store ports `ReferenceTx`, `CrmTx`, `PricingTx`, `WorkTx`, `QuoteTx`, `SettingsTx` and `IdempotencyTx` have **no default bodies**. One `UseCase` runner enforces lock, then gate, then transaction, then audit. `backend-local` has one composition module per aggregate. | I3/I5 (core, access, persistence) |
| AD-09 | **The workflow mode is a business setting** stored in the dataset (`business_setting`, default `mixed`), so it travels with backup and restore. Only the GUI-only `BusinessSettingsAdmin` trait changes it or defines special statuses. Both operations are `Hidden` for CLI and MCP. | OQ-07, OQ-08 |
| AD-10 | **Time.** Timeline values the user enters (start, assigned, deadline, completed) are naive wall-clock `CivilDateTime` values (`YYYY-MM-DDTHH:MM`, a new domain type), stored and shown as entered without zone conversion. System stamps (`created_at`, audit) stay UTC. `complete_*` takes an explicit `completed_at`. No time-zone crate is added. | I7 (gui), OQ-24 |
| AD-11 | **Statuses.** The API exposes one `WorkStatus { Open, Completed, Cancelled }` for jobs and projects. Stored job codes stay `open | delivered | cancelled`, with `delivered` meaning Completed; project codes are `open | completed | cancelled`. Completion and cancellation have their own timestamps. Special statuses live in their own tables and never change the structural status. | I5 (core) |
| AD-12 | **No side effect before authorization.** An external `LocalBackend` call first runs a read-only policy pre-check, which creates no layout, lock or directory, and only then takes locks; the guarded check under the SHARED policy lock still decides. The lock order stays M2's (dataset lock, policy guard, transaction), with the AUTH-04 deviation already recorded. `SQLITE_BUSY` in the guard maps to `Busy`, which still denies. | I2, I9 (access) |
| AD-13 | **No new external crates and no new workspace crates.** SHA-256 and canonical JSON stay in `wl-persistence`, behind the application port `Fingerprinter`. `wl-backend-api` re-exports `serde::Serialize` so the application can bound payloads without a direct dependency. Widgets live in `apps/gui/src/widgets`, so `wl-design-system` keeps no dependencies. The mock backend is the `wl-backend-api` feature `mock`, enabled only from dev-dependencies. In `tests/check_architecture.py` only the source rules change (§4.1). | Constraint |

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| `crates/domain` | Existing | `UnitPrice` and `price_item` (AD-03); `CivilDateTime`; module `input` for locale-aware parsing and formatting of decimals and dates (`RegionalFormat`, FR-43), re-exported by `backend-api` because the GUI may not depend on the domain; code sets `PartyKind`, `QuoteStatus`, `PricingMode`, `PriceSource`, `UnitKind`, `WorkflowMode`, `MinimumFeeScope`, `InvoicePeriod`, `HistoryKind`, `ChannelKind` and project/job status codes; new `RecordCounts` counters marked `#[serde(default)]`. `Capability` is removed once the gate is switched. |
| `crates/backend-api` | Existing | Contract: `registry.rs`, `error.rs`, `query.rs`, `plan.rs`, `values.rs`, `crm.rs`, `pricing.rs`, `work.rs`, `quotes.rs`; `mock.rs` behind feature `mock`; `CONTRACT_VERSION` (FR-26). |
| `crates/application` | Existing | `runner.rs` (`UseCase`); ports `reference_ports.rs`, `crm_ports.rs`, `pricing_ports.rs`, `work_ports.rs`, `quote_ports.rs`, `settings_ports.rs`, `idempotency_ports.rs`; services `crm.rs`, `pricing.rs` (including `snapshot()`, which Work and Quotes use), `work.rs`, `work_rules.rs` (pure mode and same-client rules), `quotes.rs`, `settings.rs`; `audit.rs` adds `AuditAction::Business(OperationId)`; `ports.rs` adds `CodeSeries::{Project, Quote}`, the new `AccessGate` and the `BusinessStore::Tx` bound; `dataset.rs`, `backup_run.rs`, `restore.rs` and `reconcile.rs` implement AD-01. |
| `crates/authorization` | Existing | `guarded(path, interface, Exposure, FnOnce(PolicyRecord))`; `precheck(path, interface, Exposure)` with no write and no lock (AD-12); busy mapped to `Busy`. Policy schema unchanged. |
| `crates/persistence` | Existing | `migrations/0004_business_core.sql`; `migrations.rs` (`SUPPORTED_SCHEMA = 4`, `SCHEMA_FINGERPRINTS: [(u32, &str); 2]`); `dictionary/` split by domain (`core.rs`, `crm.rs`, `pricing.rs`, `work.rs`, `quotes.rs`) feeding one name-ordered `TABLES` with `since`; `records.rs`, `export.rs`, `staged.rs`, `inspection.rs` and `bulk_load.rs` made version-aware; repositories `repo/{reference,crm,pricing,work,quotes,settings,idempotency}.rs`, each implementing one port on `SqliteBusinessTx`; `fingerprint.rs` (canonical JSON plus SHA-256). |
| `crates/backup` | Existing | Manifest compatibility tests only: a v3 manifest without the new counters decodes. |
| `crates/fixtures` | Existing | `GENERATOR_VERSION = 2` and schema 4; rows for every new table; new hashes in `tests/fixtures/expected-manifests.json`. **Committed first:** `tests/fixtures/schema/v3-rows.sql`, a synthetic schema-3 store with unknown codes and currencies, built over `CHAIN[..3]`, and `tests/fixtures/archives/v3-plain.zip`, a plaintext archive produced by the M2 build at `e66066a` with its SHA-256 in `tests/fixtures/README.md`. |
| `crates/backend-local` | Existing | `CallerGate` driven by the registry; external pre-check; `business/{crm,pricing,work,quotes,settings}.rs` implement the traits for `LocalBackend` and delegate for `GuiBackend`, which alone implements `BusinessSettingsAdmin`; tests `tests/mode_matrix.rs`, `tests/conformance.rs`, `tests/m3_mc01.rs` and `tests/support/samples.rs` (one sample request per `OperationId`, matched exhaustively). |
| `apps/cli` | Existing | Split into `main.rs`, `args.rs`, `exit.rs`, `output.rs` (json, csv, table) and `commands/{clients,contacts,history,catalog,prices,work,quotes,demo}.rs`. `run<B: BusinessBackend>` takes the backend as a parameter, so unit tests can use `MockBackend`. |
| `apps/mcp` | Existing | No business tools (OQ-02). The demo tools and the session monitor use registry ids (`demo.read`, `demo.increment`, `session.check`). |
| `apps/gui` | Existing | `shell/` (C01 window, C04 module navigation, route stack, V43 guard); `widgets/` (C19 entity picker, C20, C21, C26–C32 form parts, C38–C43 paged grid, C47/C48/C74 `StatePanel`, C51, C53, C81); `forms/` (`Draft<T>`, dirty tracking, field errors, regional input); `features/{clients,catalog,prices,projects,jobs,quotes,settings}/{model,view,worker}.rs`; the worker is nested per feature (`Command::Crm(crm::Request)` and so on) with a `RequestTag { view, seq }` so stale replies can be dropped. |
| `crates/design-system` | Existing | Token constants only (canon §2.2–2.4), still with no dependencies. |
| `locales/` | Existing | One fragment per feature: `locales/<lang>/LC_MESSAGES/fragments/<feature>.po`, merged by the loader in `apps/gui/src/i18n` under one text domain; a duplicate msgctxt and msgid pair across fragments fails the parity test; CI `msgfmt --check` runs over every fragment. |
| `tests/check_architecture.py` | Existing | New source rule: no `GuiBackend`, `PolicyAdmin`, `BusinessSettingsAdmin`, `set_policy` or `UserConfirmed` in non-test code under `apps/cli` or `apps/mcp` (FR-26). Add `backend-api` to `FLOAT_FREE_CRATES`. `EXPECTED_INTERNAL` and `ALLOWED_EXTERNAL` are unchanged. |
| `docs/recovery/`, `apps/gui/recovery/` | Existing | The count and sum commands cover the new tables and columns (§6.3). |

**GUI scope.** The canon is `docs/canon/ui-design-bible.md`, UI-CANON-0.6, and its text is authoritative over the images. Views:
- Jobs: V01–V04
- Clients: V05–V07, V52, V57, V78
- Contacts: V08, V09, V58
- Marketing history and follow-ups: V92, V94, basic form only
- Prices: V10, V11, V59, V41
- Projects: V12–V14, V60
- Quotes: V15–V17, V61, V62, V74
- Catalogue: V33, V34
- Workflow: V35, V75
- Membership: V109
- Special statuses: V137
- Unsaved changes, conflict, load error and loading: V43, V73, V71, V72
- Existing: V38, V87

Deferred to M6: C24/C25 filter builder, C54 wizard, saved views, sort and grouping, and C46.

### 4.2 Component interactions

Main path (MC-01): an external write, with the same shape for the GUI caller, except that the GUI caller skips the pre-check and passes every exposure check.

```mermaid
sequenceDiagram
    participant A as CLI adapter
    participant L as LocalBackend (external)
    participant Z as wl-authorization
    participant U as UseCase runner
    participant S as WorkService
    participant T as SqliteBusinessTx
    A->>L: create_job(NewJob, key)
    L->>Z: precheck(cli, Exposure of job.create)
    Z-->>L: denied gives ACCESS_DENIED, nothing touched
    L->>U: write_keyed(job.create, fields, key)
    U->>U: acquire DatasetShared lock
    U->>Z: guarded(job.create, fields)
    Z->>Z: SHARED policy lock, mode and field allowlist
    U->>T: BEGIN IMMEDIATE inside the guard
    U->>T: idempotency lookup (cli, job.create, key)
    T-->>U: hit with same digest returns stored ids (replay)
    U->>S: work(tx, ctx)
    S->>T: ReferenceTx party, contact, project, mode
    S->>S: work_rules mode and same client
    S->>T: PricingTx active price, then domain price_item
    S->>T: allocate_code(Job), insert_job, links
    U->>T: insert idempotency record, append audit job.create
    T-->>Z: COMMIT, then release policy lock
    L-->>A: JobView
```

Sensitive operation (FR-34), as two separate CLI invocations. No guard is held between them.

```mermaid
sequenceDiagram
    participant A as CLI adapter
    participant U as UseCase runner
    participant T as Business tx
    A->>U: cancel_job(id, rev, DryRun)
    U->>T: read tx under guard (needs Read and write mode)
    U->>U: plan body, then token = fingerprint(op, payload, lineage, epoch, policy rev, affected)
    U-->>A: Outcome Planned(Plan with token)
    A->>U: cancel_job(id, rev, Confirm(token))
    U->>T: write tx under guard, recompute plan
    alt token differs
        U-->>A: PLAN_STALE (exit 6), nothing written
    else token equal
        U->>T: apply, audit job.cancel
        U-->>A: Outcome Applied(JobView)
    end
```

Schema compatibility (AD-01): upgrading a schema-3 store when a destination is configured, and restoring a schema-3 archive.

```mermaid
sequenceDiagram
    participant G as GUI
    participant D as DatasetService
    participant B as BackupService
    participant P as wl-persistence
    G->>D: upgrade_dataset(confirmed)
    D->>D: maintenance and exclusive dataset locks
    D->>B: archive(PreOperation)
    B->>P: inspect gives UpgradeRequired found 3, v3 fingerprint and ledger ok
    B->>P: snapshot, export and summary at schema 3
    B->>B: manifest schema_version 3, verify, encrypt, publish, verify copy
    B-->>D: run id, or PreOperationBackupFailed and the store is untouched
    D->>P: migrate_chain 3 to 4 in one transaction
    D-->>G: UpgradeReport(Archive(run))
    G->>D: stage_restore(v3 archive)
    D->>P: verify staged copy at 3 (fingerprint, ledger prefix, summary)
    D->>P: migrate staged copy, verify at 4 (old counts and totals equal, audit plus 1)
    D->>P: digest recomputed, activate, archive bytes unchanged
```

### 4.3 Data flow

1. **Write.** An adapter parses typed input. GUI decimals and dates go through `wl_backend_api::input` first. The adapter makes one backend call. Inside the transaction, the service reads references and checks the mode, same-client, archived and state rules. It builds the pricing snapshot: `pricing::snapshot` resolves the price (client, then general, then none) and calls the domain `price_item`. It allocates a code, writes the row and its links, and appends one `business` audit row. The response DTO is the same for every caller. The GUI shows totals from `preview_item` (C32) and never computes them.
2. **Read.** Lists are pages of at most 500 rows under one policy guard. Projections come from stored snapshots only: a job or quote item never joins to the current price, unit or ratio (MC-03). Revisions are exposed through `revision::expose(epoch, stored)`. Unknown stored codes are returned as `Coded { value: None, code, needs_review: true }` and are never rewritten when a patch leaves the field as `Keep`.
3. **Conversion.** In one transaction, conversion allocates the project and job codes, creates the project (if requested) and one job per item, each with a byte-for-byte copy of the item snapshot and `origin_quote_item_id`, then sets `quote.converted_at`. Two layers stop a duplicate: the quote revision with `converted_at IS NULL`, and the unique index `job_origin_item`.
4. **Backup and restore.** These are AD-01's version-aware export, summary and verification. New tables flow automatically into the export, data dictionary and manifest counts, because each is registered once in `dictionary/` and a completeness test lists `sqlite_schema`.

**How the work splits for parallel agents.** The planner sizes the tasks; these file boundaries and edges are binding.

| Slice | Owns | Needs |
|-------|------|-------|
| S0a v3 fixtures | `tests/fixtures/schema/v3-rows.sql`, `tests/fixtures/archives/v3-plain.zip`, upgrade and restore tests written against the M2 build | none; first |
| S0b compatibility | `persistence::{dictionary since, records, export, staged, inspection}` made version-aware; `application::{dataset, backup_run, restore}` | S0a |
| S0c contract | every new type and signature of §5.1 in `backend-api`; `application::{runner, ports, *_ports, audit}`; migration 0004, `SCHEMA_FINGERPRINTS`, `dictionary/*`, `records` lists, `bulk_load`, domain counters and code sets; `repo/reference.rs` and `repo/idempotency.rs`; stubs returning `Unsupported` in `repo/{crm,pricing,work,quotes,settings}.rs` and `backend-local/business/*`; registry-driven gate and pre-check; mock backend; source rules in `check_architecture.py` | S0b |
| S1 CRM | `application/crm.rs`, `persistence/repo/crm.rs`, `backend-local/business/crm.rs` | S0c |
| S1 Pricing | `domain` `UnitPrice` and `price_item` (property tests), `application/pricing.rs`, `repo/pricing.rs`, `business/pricing.rs` | S0c |
| S1 GUI foundation | `apps/gui/src/{shell,widgets,forms,worker,i18n}`, `crates/design-system` | S0c (mock) |
| S1 CLI core | `apps/cli/src/{main,args,exit,output}.rs`, a command module stub per aggregate, the registry-coverage test | S0c |
| S2 Work | `application/{work,work_rules,settings}.rs`, `repo/{work,settings}.rs`, `business/{work,settings}.rs` | Pricing `snapshot` |
| S3 Quotes | `application/quotes.rs`, `repo/quotes.rs`, `business/quotes.rs` | Work, Pricing |
| S2–S4 adapters | `apps/cli/src/commands/<x>.rs` and `apps/gui/src/features/<x>/` plus `fragments/<x>.po`, one task per aggregate once its service exists | service slice |
| S5 integration | `backend-local/tests/{mode_matrix,conformance,m3_mc01}.rs`, recovery guides, traceability, `docs/ARCHITECTURE.md` | all |

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

### 5.1 New or changed API endpoints

There is no HTTP. "Endpoints" are the methods of the typed Rust contract in `crates/backend-api` (FR-26), with `CONTRACT_VERSION: u32 = 1`. These rules apply to every request and response:
- Request DTOs are `#[serde(deny_unknown_fields)]` and implement `Fields`.
- Responses derive `Serialize`.
- Identifiers are typed newtypes over `RecordId` (32 lowercase hex): `ClientId`, `ContactId`, `HistoryEntryId`, `ServiceGroupId`, `ServiceId`, `UnitId`, `UnitRatioId`, `PriceId`, `SpecialStatusId`, `ProjectId`, `JobId`, `QuoteId`, `QuoteItemId`.
- Request decimals are plain text `-?digits(.digits)?`, normalized by the backend. Response decimals are canonical.
- Amounts are `Amount { currency, amount }`, the same JSON shape as `Money`.
- Text limits: single-line ≤ 512 chars and multiline ≤ 65 536 chars, both stored verbatim (no trim, no newline rewriting). A breach gives `Validation(field, TooLong)`.
- Every update of an existing record takes `expected_revision`; a stale one gives `REVISION_CONFLICT` (FR-36).

#### 5.1.1 Registry (`registry.rs`)

```rust
pub enum CapabilityClass { Read, Export, Write, Draft, Financial, Destructive, Maintenance, Admin }
pub enum Exposure { Hidden, Read, Write, Confirm }
impl Exposure { pub fn permits(self, mode: AccessMode) -> bool } // Hidden: never. Read: ReadOnly|ReadWrite. Write|Confirm: ReadWrite
pub enum RevisionRule { None, Expected }
pub struct OperationSpec {
    pub code: &'static str,              // "<entity>.<action>"; also the audit action code
    pub capability: CapabilityClass,
    pub cli: Exposure, pub mcp: Exposure,
    pub cli_fields: &'static [FieldId], pub mcp_fields: &'static [FieldId],
    pub revision: RevisionRule,
    pub keyed: bool,                     // accepts an idempotency key
    pub audited: bool,                   // true for every mutation
}
pub enum OperationId { /* one variant per row below, closed */ }
impl OperationId {
    pub const ALL: &'static [OperationId];
    pub fn spec(self) -> &'static OperationSpec;  // exhaustive match, no wildcard
    pub fn code(self) -> &'static str;
}
pub enum FieldId { /* one variant per writable field below */ }
impl FieldId { pub fn code(self) -> &'static str }  // "<entity>.<field>"
pub trait Fields { fn fields(&self) -> Vec<FieldId>; } // fields present: Some, Set/Clear, or always for required create fields
```

Gate rule for external callers:
- An operation the interface does not expose is denied.
- A mode the exposure does not permit is denied.
- A field outside that interface's allowlist is denied.

All three give `ACCESS_DENIED` before any business read. The GUI and diagnostics callers are allowed every operation, and pass the gate only for audit and grant context.

**Operation catalogue.** Read rows: `R` for CLI and MCP, class `Read`, no audit. Every other row is audited and checks `expected_revision` unless it is a create. "K" = keyed. The `*_fields` lists hold every writable field of the request, except where noted.

| Operation codes | Class | CLI | MCP | Notes |
|---|---|---|---|---|
| `session.check`, `demo.read` | Read | R | R | session pre-flight; existing demo |
| `demo.increment` | Write | W | W | existing |
| `client.list`, `client.get`, `contact.list`, `contact.get`, `history.list` | Read | R | R | |
| `client.create` K, `client.update` | Write | W | W | MCP fields exclude **FIN** = `client.currency`, `client.minimum_fee`, `client.invoice_threshold`, `client.invoice_period`, `client.payment_terms` (CAP-03) |
| `client.convert_prospect` | Write | W | W | |
| `client.archive` | Destructive | C | — | |
| `client.unarchive` | Write | W | — | |
| `contact.create` K, `contact.update`, `history.create` K, `history.update` | Write | W | W | |
| `contact.archive`, `contact.unarchive` | Write | W | — | |
| `service_group.list`, `service.list`, `service.get`, `unit.list`, `ratio.list`, `price.list`, `price.get`, `price.resolve`, `price.preview_item` | Read | R | R | resolve and preview are pure |
| `service_group.create` K, `service_group.update`, `service_group.archive`, `service_group.unarchive`, `service.create` K, `service.update`, `service.archive`, `service.unarchive` | Write | W | — | |
| `unit.create` K, `unit.update`, `unit.archive`, `unit.unarchive`, `ratio.create` K, `ratio.update`, `ratio.archive` | Write | C | — | |
| `price.create` K, `price.update`, `price.archive`, `price.unarchive`, `price.copy_to_client` K | Financial | C | — | |
| `workflow.get`, `special_status.list`, `project.list`, `project.get`, `job.list`, `job.get`, `quote.list`, `quote.get` | Read | R | R | |
| `workflow.set` | Admin | — | — | GUI only (AD-09) |
| `special_status.define`, `special_status.update`, `special_status.archive` | Admin | — | — | GUI only (OQ-08) |
| `project.create` K, `project.update`, `project.complete`, `project.reopen` | Write | W | W | |
| `project.cancel` | Destructive | C | — | |
| `job.create` K, `job.update`, `job.complete`, `job.reopen`, `job.reassign` | Write | W | W | |
| `job.cancel` | Destructive | C | — | |
| `quote.create` K, `quote.update`, `quote.clone` K | Draft | W | W | |
| `quote.decide` | Write | W | — | accept or reject |
| `quote.convert` K | Write | W | W | idempotent; never twice |

**FieldId codes.** The code is the request field name, prefixed with the entity:
- `client.*`: kind, name, company, salutation, address, country, website, application_info, vat_id, tax_code, categories, notes, locale, emails, phones, pm_contact, plus the FIN fields
- `contact.*`: client, salutation, name, role, notes, emails, phones
- `history.*`: client, kind, occurred_on, text, due_on, done
- `service_group.*`: parent, name
- `service.*`: group, name, service_type, source_language, target_language
- `unit.*`: kind, name
- `ratio.*`: from, to, ratio
- `price.*`: client, service, unit, currency, unit_price, sources
- `project.*`: client, name, description, start_at, deadline_at, completed_at, special_statuses
- `job.*`: client, project, contact, name, client_reference, po_number, service_group, service, currency, pricing, assigned_at, deadline_at, completed_at, work_notes, instructions, special_statuses, membership
- `quote.*`: client, contact, title, currency, status, requested_on, answered_on, notes, items, decision, target
- `special_status.*`: name, colour, applies_to
- `workflow.mode`

Nested payloads report their own fields: `job.pricing` and `quote.items` count as one field each. MCP is allowed both, as typed draft or unbilled-job pricing.

#### 5.1.2 Errors (`error.rs`; additive except for the exit-code change marked ~)

```rust
pub enum BackendError { /* existing variants unchanged */
    NotFound,                        // "NOT_FOUND"
    InvalidRequest(RequestProblem),  // "INVALID_REQUEST"
    Validation(FieldError),          // "VALIDATION_FAILED"
    Rule(RuleViolation),             // "RULE_VIOLATION"
    PlanStale,                       // "PLAN_STALE"
    IdempotencyMismatch,             // "IDEMPOTENCY_KEY_REUSED"
    Unsupported,                     // "UNSUPPORTED_FEATURE"
}
pub struct FieldError { pub field: FieldId, pub reason: FieldReason }
pub enum FieldReason { Required, TooLong, Malformed, OutOfRange, ExcessScale, DateOrder, Duplicate, UnknownCode }
pub enum RequestProblem { PageSize, Cursor, IdempotencyKey, PlanToken, Confirmation }
pub enum RuleViolation {
    ArchivedReference, ProspectNotAllowed, NotAProspect, ClientMismatch,
    ModeForbidsProject, ModeForbidsProjectJob, ModeRequiresProject, ModeForbidsDetach,
    QuoteNotEditable, QuoteNotAccepted, QuoteAlreadyConverted, QuoteEmpty,
    NoPrice, UnitMismatch, DuplicateActivePrice, DuplicateActiveRatio, DuplicateName,
    PrimaryChannelRequired, HierarchyCycle, InvalidTransition, RecordCancelled, FinancialRestatementRequired,
}
impl BackendError {
    pub fn reason_code(&self) -> Option<&'static str>; // SCREAMING_SNAKE of the nested reason
    pub fn field_code(&self) -> Option<&'static str>;  // FieldId::code for Validation
}
```

| Exit (CLI-04) | Errors |
|---|---|
| 0 | success |
| 1 | `PermissionDenied`, `DiskFull`, `Cancelled`, unexpected; **~ `DatasetNotInitialized` moves from 4 to 1** (OQ-25) |
| 2 | `InvalidRequest(_)`, clap usage errors, an unreadable or ill-typed `--input` file (including unknown fields), `--profile` or a database path |
| 3 | `AccessDenied` |
| 4 | `NotFound` |
| 5 | `Validation(_)`, `Rule(_)`, `IdempotencyMismatch`, `InvalidValue`, `NeedsReview`, `ArithmeticOverflow`, `UnknownCurrency`, `CurrencyMismatch`, `SyntheticRequired`, `DatasetNotEmpty`, `DestinationRejected`, `IdentityLocationRejected`, `RecipientInvalid` |
| 6 | `Conflict`, `PlanStale` |
| 7 | `Busy` |
| 8 | `Storage`, the schema and dataset errors, `PreOperationBackupFailed`, `ArchiveRejected(_)` |
| 9 | `ConfirmationRequired` |
| 10 | `Unsupported` |

On failure, stdout stays empty. Stderr gets exactly one JSON line: `{"error":{"code":"RULE_VIOLATION","reason":"CLIENT_MISMATCH","field":null},"exit":5}`. The order of checks is fixed:
1. Access (3)
2. Request shape (2)
3. Existence (4)
4. Revision (6)
5. Confirmation (9)
6. Field validation and rules (5)

#### 5.1.3 Paging (`query.rs`)

```rust
pub const DEFAULT_PAGE_SIZE: u16 = 100;
pub const MAX_PAGE_SIZE: u16 = 500;
pub struct PageRequest { pub limit: Option<u16>, pub cursor: Option<Cursor> } // limit 0 or > 500: InvalidRequest(PageSize)
pub struct Cursor(pub String);   // opaque, ASCII, at most 512 bytes; carries operation code, order key and id
pub struct Page<T> { pub rows: Vec<T>, pub next: Option<Cursor> } // next None means the last page
pub enum ArchivedFilter { #[default] Active, Archived, All }
```

Order is keyset `(order key, id)` ascending, with no gaps or duplicates under concurrent inserts.
- Clients, projects, jobs, quotes: `created_at`.
- Contacts, services, service groups, units, special statuses: `name`.
- History: `occurred_on`.
- Ratios, prices: `id`.

A cursor issued by another operation, or tampered with, gives `InvalidRequest(Cursor)`.

Queries:
- `ClientQuery { kind: Option<PartyKind>, archived, search: Option<String> }`: case-insensitive substring of code, name or company, at most 100 chars.
- `ContactQuery { client, archived }`
- `HistoryQuery { client, open_follow_ups_only: bool }`
- `CatalogQuery { archived }`
- `ServiceQuery { group: Option, archived, search }`
- `PriceQuery { scope: PriceScope { All, General, Client(ClientId) }, service: Option, archived }`
- `ProjectQuery { client: Option, status: Option<WorkStatus> }`
- `JobQuery { client: Option, membership: Option<MembershipFilter { Project(ProjectId), Independent }>, status: Option<WorkStatus> }`
- `QuoteQuery { client: Option, status: Option<QuoteStatus> }`

#### 5.1.4 Confirmation and idempotency (`plan.rs`)

```rust
pub struct IdempotencyKey(pub String); // 1..=64 of [A-Za-z0-9_-], else InvalidRequest(IdempotencyKey)
pub struct PlanToken(pub String);      // 64 lowercase hex, else InvalidRequest(PlanToken)
pub enum Execution { Unconfirmed, DryRun, Confirm(PlanToken), Owner(UserConfirmed) }
pub enum Outcome<T> { Planned(Plan), Applied(T) }
pub struct Plan { pub operation: OperationId, pub affected: Vec<PlannedRecord>,
                  pub consequences: Vec<Consequence>, pub token: PlanToken }
pub struct PlannedRecord { pub kind: RecordKind, pub id: RecordId, pub code: Option<String>, pub revision: i64 }
pub struct Consequence { pub code: ConsequenceCode, pub count: u32 }
pub enum ConsequenceCode { RecordArchived, RecordUnarchived, RecordCancelled, RecordCreated, ValueChanged,
                           ActivePriceReplaced, OpenItemsReferencing /* their snapshots stay unchanged */ }
pub enum RecordKind { Client, Contact, HistoryEntry, ServiceGroup, Service, Unit, UnitRatio, Price,
                      SpecialStatus, Project, Job, Quote, QuoteItem }
```

Every operation with an `Exposure::Confirm` column takes `execution: Execution` and returns `Outcome<T>`:
- `Unconfirmed` gives `ConfirmationRequired` after the access, existence and revision checks.
- `DryRun` runs in a read transaction and needs a mode that permits the operation's write (OQ-10).
- `Confirm(token)` recomputes the plan in the write transaction under the guard. If the token differs it gives `PlanStale`; otherwise the change is applied.
- `Owner(_)` from an external caller gives `AccessDenied`.

The token is `Fingerprinter::of` over `{op, payload, lineage_id, epoch, policy_revision | null, affected[(kind, id, revision)], consequences}`.

Keyed operations (`key: Option<&IdempotencyKey>`) look up `(actor, op code, key)` in the write transaction:
- Absent: execute, then store the payload SHA-256 and the result ids.
- Same digest: replay. No write and no audit; the result is re-read from the stored ids.
- Different digest: `IdempotencyMismatch`.

The GUI passes `None` and prevents double submission by keeping one save in flight per draft (FR-42).

#### 5.1.5 Values (`values.rs`)

```rust
pub use serde::Serialize;   // payload bound for the application (AD-13)
pub use wl_domain::{RecordId, CivilDate, CivilDateTime, UtcTimestamp};
pub mod input { pub use wl_domain::input::{RegionalFormat, parse_decimal, parse_date, parse_date_time,
                                           format_decimal, format_date, format_date_time}; }
pub struct Amount { pub currency: String, pub amount: String }
pub struct Coded<T> { pub value: Option<T>, pub code: String, pub needs_review: bool } // value None means an unknown stored code
pub enum Patch<T> { #[default] Keep, Clear, Set(T) } // JSON: field absent = Keep, null = Clear, value = Set
pub struct ChannelInput { pub value: String, pub label: Option<String>, pub primary: bool }
```

`RegionalFormat::for_language(Language)` (OQ-28):
- `it`: `1.234,56` and `DD/MM/YYYY`.
- `en`: `1,234.56` and `DD/MM/YYYY`.

Grouping separators are accepted only in groups of three, so in `it` the input `1.5` gives `Malformed`. Years must have four digits. `CivilDateTime` adds `HH:MM` in 24-hour form. Channel validation: an email has one `@` and at most 254 chars; a phone has at most 32 chars from `0-9 +-()./` and space; a non-empty list has exactly one `primary` (`PrimaryChannelRequired`).

#### 5.1.6 Traits

Each method maps to exactly one `OperationId`, named in its doc comment. Abbreviations: `rev: i64` = expected revision, `key: Option<&IdempotencyKey>`, `ex: Execution`.

```rust
pub trait CrmBackend {
  fn list_clients(&self, q: &ClientQuery, p: &PageRequest) -> Result<Page<ClientRow>>;
  fn client(&self, id: ClientId) -> Result<ClientView>;
  fn create_client(&self, r: &NewClient, key) -> Result<ClientView>;
  fn update_client(&self, id: ClientId, rev, p: &ClientPatch) -> Result<ClientView>;
  fn convert_prospect(&self, id: ClientId, rev) -> Result<ClientView>;
  fn archive_client(&self, id: ClientId, rev, ex) -> Result<Outcome<ClientView>>;
  fn unarchive_client(&self, id: ClientId, rev) -> Result<ClientView>;
  fn list_contacts(&self, q: &ContactQuery, p: &PageRequest) -> Result<Page<ContactView>>;
  fn contact(&self, id: ContactId) -> Result<ContactView>;
  fn create_contact(&self, r: &NewContact, key) -> Result<ContactView>;
  fn update_contact(&self, id: ContactId, rev, p: &ContactPatch) -> Result<ContactView>;
  fn archive_contact(&self, id: ContactId, rev) -> Result<ContactView>;
  fn unarchive_contact(&self, id: ContactId, rev) -> Result<ContactView>;
  fn list_history(&self, q: &HistoryQuery, p: &PageRequest) -> Result<Page<HistoryEntryView>>;
  fn create_history_entry(&self, r: &NewHistoryEntry, key) -> Result<HistoryEntryView>;
  fn update_history_entry(&self, id: HistoryEntryId, rev, p: &HistoryPatch) -> Result<HistoryEntryView>;
}
pub trait PricingBackend {
  fn list_service_groups(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<ServiceGroupView>>;
  fn create_service_group(&self, r: &NewServiceGroup, key) -> Result<ServiceGroupView>;
  fn update_service_group(&self, id: ServiceGroupId, rev, p: &ServiceGroupPatch) -> Result<ServiceGroupView>;
  fn archive_service_group(&self, id: ServiceGroupId, rev) -> Result<ServiceGroupView>;
  fn unarchive_service_group(&self, id: ServiceGroupId, rev) -> Result<ServiceGroupView>;
  fn list_services(&self, q: &ServiceQuery, p: &PageRequest) -> Result<Page<ServiceView>>;
  fn service(&self, id: ServiceId) -> Result<ServiceView>;
  fn create_service(&self, r: &NewService, key) -> Result<ServiceView>;
  fn update_service(&self, id: ServiceId, rev, p: &ServicePatch) -> Result<ServiceView>;
  fn archive_service(&self, id: ServiceId, rev) -> Result<ServiceView>;
  fn unarchive_service(&self, id: ServiceId, rev) -> Result<ServiceView>;
  fn list_units(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<UnitView>>;
  fn create_unit(&self, r: &NewUnit, key, ex) -> Result<Outcome<UnitView>>;
  fn update_unit(&self, id: UnitId, rev, p: &UnitPatch, ex) -> Result<Outcome<UnitView>>;
  fn archive_unit(&self, id: UnitId, rev, ex) -> Result<Outcome<UnitView>>;
  fn unarchive_unit(&self, id: UnitId, rev, ex) -> Result<Outcome<UnitView>>;
  fn list_ratios(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<UnitRatioView>>;
  fn create_ratio(&self, r: &NewUnitRatio, key, ex) -> Result<Outcome<UnitRatioView>>;
  fn update_ratio(&self, id: UnitRatioId, rev, p: &UnitRatioPatch, ex) -> Result<Outcome<UnitRatioView>>;
  fn archive_ratio(&self, id: UnitRatioId, rev, ex) -> Result<Outcome<UnitRatioView>>;
  fn list_prices(&self, q: &PriceQuery, p: &PageRequest) -> Result<Page<PriceView>>;
  fn price(&self, id: PriceId) -> Result<PriceView>;
  fn create_price(&self, r: &NewPrice, key, ex) -> Result<Outcome<PriceView>>;
  fn update_price(&self, id: PriceId, rev, p: &PricePatch, ex) -> Result<Outcome<PriceView>>;
  fn archive_price(&self, id: PriceId, rev, ex) -> Result<Outcome<PriceView>>;
  fn unarchive_price(&self, id: PriceId, rev, ex) -> Result<Outcome<PriceView>>;
  fn copy_prices_to_client(&self, r: &CopyPrices, key, ex) -> Result<Outcome<Vec<PriceView>>>;
  fn resolve_price(&self, r: &PriceKey) -> Result<PriceResolution>;
  fn preview_item(&self, r: &ItemPreview) -> Result<PricingView>;
}
pub trait WorkBackend {
  fn workflow(&self) -> Result<WorkflowView>;
  fn list_special_statuses(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<SpecialStatusView>>;
  fn list_projects(&self, q: &ProjectQuery, p: &PageRequest) -> Result<Page<ProjectRow>>;
  fn project(&self, id: ProjectId) -> Result<ProjectView>;
  fn create_project(&self, r: &NewProject, key) -> Result<ProjectView>;
  fn update_project(&self, id: ProjectId, rev, p: &ProjectPatch) -> Result<ProjectView>;
  fn complete_project(&self, id: ProjectId, rev, completed_at: CivilDateTime) -> Result<ProjectView>;
  fn reopen_project(&self, id: ProjectId, rev) -> Result<ProjectView>;
  fn cancel_project(&self, id: ProjectId, rev, ex) -> Result<Outcome<ProjectView>>;
  fn list_jobs(&self, q: &JobQuery, p: &PageRequest) -> Result<Page<JobRow>>;
  fn job(&self, id: JobId) -> Result<JobView>;
  fn create_job(&self, r: &NewJob, key) -> Result<JobView>;
  fn update_job(&self, id: JobId, rev, p: &JobPatch) -> Result<JobView>;
  fn complete_job(&self, id: JobId, rev, completed_at: CivilDateTime) -> Result<JobView>;
  fn reopen_job(&self, id: JobId, rev) -> Result<JobView>;
  fn reassign_job(&self, id: JobId, rev, to: Membership) -> Result<JobView>; // Membership { Project(ProjectId), Independent }
  fn cancel_job(&self, id: JobId, rev, ex) -> Result<Outcome<JobView>>;
}
pub trait QuoteBackend {
  fn list_quotes(&self, q: &QuoteQuery, p: &PageRequest) -> Result<Page<QuoteRow>>;
  fn quote(&self, id: QuoteId) -> Result<QuoteView>;
  fn create_quote(&self, r: &NewQuote, key) -> Result<QuoteView>;
  fn update_quote(&self, id: QuoteId, rev, p: &QuotePatch) -> Result<QuoteView>;
  fn decide_quote(&self, id: QuoteId, rev, d: QuoteDecision) -> Result<QuoteView>; // Accept | Reject
  fn clone_quote(&self, id: QuoteId, key) -> Result<QuoteView>;
  fn convert_quote(&self, id: QuoteId, rev, to: ConversionTarget, key) -> Result<ConversionView>;
}
pub trait BusinessBackend: Backend + CrmBackend + PricingBackend + WorkBackend + QuoteBackend {}
impl<T: Backend + CrmBackend + PricingBackend + WorkBackend + QuoteBackend> BusinessBackend for T {}

/// GUI composition only; the source rule bans it in apps/cli and apps/mcp.
pub trait BusinessSettingsAdmin {
  fn set_workflow_mode(&self, mode: WorkflowMode, rev) -> Result<WorkflowView>;
  fn define_special_status(&self, r: &NewSpecialStatus) -> Result<SpecialStatusView>;
  fn update_special_status(&self, id: SpecialStatusId, rev, p: &SpecialStatusPatch) -> Result<SpecialStatusView>;
  fn archive_special_status(&self, id: SpecialStatusId, rev) -> Result<SpecialStatusView>;
}
```

#### 5.1.7 DTOs

In create requests, `?` marks an optional field. In patches, a clearable field is `Patch<T>` and any other field is `Option<T>`, where None keeps the value. Views carry `revision: i64` (epoch-exposed). Every coded value in a view is a `Coded<_>`.

- **CRM**
  - `NewClient { kind, name, company?, salutation?, address?, country? (ISO 3166-1 alpha-2), website?, application_info?, vat_id?, tax_code?, categories: Vec<String>, notes?, locale? ("it"|"en"), emails, phones, currency? [FIN], minimum_fee?: MinimumFee { amount, scope: Job|Invoice } [FIN], invoice_threshold? [FIN], invoice_period?: Monthly|Quarterly|Yearly [FIN], payment_terms_days?: u16 0..=365 [FIN] }`. A missing currency defaults to `business_setting.default_currency`.
  - `ClientPatch` has the same fields plus `pm_contact: Patch<ContactId>`, without `kind`. A currency change must restate `minimum_fee` and `invoice_threshold` in the same patch, or clear them (`FinancialRestatementRequired`).
  - `ClientView` has all fields plus `id, code, pm_contact, converted_at, archived_at, created_at`. Money fields are `Amount`.
  - `ClientRow { id, code, kind, name, company, country, archived, revision }`.
  - `NewContact { client, salutation?, name, role?, notes?, emails, phones }`, `ContactPatch` and `ContactView` (+ `archived_at`).
  - `NewHistoryEntry { client, kind: Note|FollowUp, occurred_on: CivilDate, text, due_on? (FollowUp only) }`.
  - `HistoryPatch { occurred_on, text, due_on: Patch, done: Option<bool> }`.
  - `HistoryEntryView` (+ `done_at`).
- **Pricing**
  - `NewServiceGroup { parent?, name }`.
  - `NewService { group, name, service_type (free text ≤ 64), source_language?, target_language? (BCP 47 ≤ 35) }`.
  - `NewUnit { kind: Words|Hours|Pages|Flat|Custom, name }`.
  - `NewUnitRatio { from, to, ratio (> 0, scale ≤ 10) }`. It means `to_quantity = from_quantity × ratio` and is applied only in that direction.
  - `NewPrice { client?, service, unit, currency, unit_price (≥ 0, scale ≤ 6) }`.
  - `PricePatch { unit_price }`. The key is immutable: to change it, archive and create.
  - `CopyPrices { client, sources: Vec<PriceId> }` (general, active, at most 500).
  - `PriceKey { client?, service, unit, currency }`.
  - `PriceResolution { source: Client|General|None, price: Option<PriceView> }`.
  - **`ItemPricing { mode: PerUnit|Flat|Free, unit?, quantity?, conversion?: { ratio: UnitRatioId, source_quantity }, rate: Resolve | Manual(String) }`**:
    - PerUnit needs `unit` and exactly one of `quantity` or `conversion` (the ratio's `to` must equal `unit`, else `UnitMismatch`).
    - Flat takes `Manual(total)`, or `Resolve` for a unit of kind Flat; quantity is 1.
    - Free has no rate.
  - `ItemPreview { client, currency, service?, pricing }`.
  - **`PricingView { mode, currency, quantity, unit?: UnitSnapshot { id, kind, name }, conversion?: { ratio, source_quantity, source_unit: UnitSnapshot }, rate?, price_source: Client|General|Manual|None|Legacy, price?: PriceId, minimum_fee_applied?: Amount, total: Amount }`**.
- **Work**
  - `WorkflowView { mode: Project|Independent|Mixed, revision, projects: u64, jobs: u64 }` (V75 counts).
  - `NewSpecialStatus { name, colour: Amber|Blue|Green|Red|Violet|Grey, applies_to: Jobs|Projects|Both }`.
  - `NewProject { client, name, description?, start_at?, deadline_at?, special_statuses }`.
  - `ProjectView { id, code, client, name, description, start_at, deadline_at, completed_at, cancelled_at, status: WorkStatus, special_statuses, origin_quote, created_at, revision }`.
  - `NewJob { client, project?, contact?, name, client_reference?, po_number?, service_group?, service?, currency?, pricing: ItemPricing, assigned_at?, deadline_at?, work_notes?, instructions?, special_statuses }`.
  - `JobPatch` excludes `client`, `project` (use `reassign_job`) and `currency` (OQ-29). `pricing: Option<ItemPricing>`: None keeps the snapshot byte for byte (MC-03).
  - `JobView { id, code, client, project, contact, name, client_reference, po_number, service_group, service, pricing: PricingView, assigned_at, deadline_at, completed_at, cancelled_at, status, work_notes, instructions, special_statuses, origin?: { quote, item }, created_at, revision }`.
  - `JobRow { id, code, name, client, project, deadline_at, status, total, revision }`.
- **Quotes**
  - `QuoteItemInput { id?: QuoteItemId, name, service_group?, service?, pricing: Option<ItemPricing>, notes? }`. Pricing is required for a new item; None keeps an existing item's snapshot.
  - `NewQuote { client, contact?, title, currency?, requested_on?, answered_on?, notes?, items (≤ 200) }`.
  - `QuotePatch { contact, title, status: Option<Unknown|Received|Corrected>, requested_on, answered_on, notes, items: Option<Vec<QuoteItemInput>> }`. Items form the full ordered list: ids left out are removed.
  - `QuoteView { id, code, client, contact, title, currency, status, requested_on, answered_on, notes, items: Vec<QuoteItemView { id, position, name, service_group, service, pricing, notes }>, total, conversion?: ConversionView, cloned_from, created_at, revision }`.
  - `ConversionTarget { Project { name: Option<String> }, Independent }`.
  - `ConversionView { quote, converted_at, target, project?, jobs: Vec<JobId> }`.

**Behaviour fixed by the contract**
- **Pricing (FR-09–FR-13).**
  - `Resolve` takes the active client price for the exact (service, unit, currency), else the active general price, else `NoPrice`. No unit or currency conversion happens.
  - The total is `round_half_up_away(quantity × rate, scale(currency))`. A Flat total must fit the currency scale (`ExcessScale`).
  - Job-scope minimum fee: it applies when the mode is PerUnit, the item currency equals the client currency and the total is below the minimum; the total is raised to the minimum, recorded in `minimum_fee_applied` (OQ-26). Invoice scope is stored and never applied.
- **Mode (FR-14, FR-17).**
  - Create project: Project or Mixed, else `ModeForbidsProject`.
  - Create a job with a project: Project or Mixed, else `ModeForbidsProjectJob`.
  - Create a job without a project: Independent or Mixed, else `ModeRequiresProject`.
  - Reassign: attaching to or moving between projects follows the project-job rule; detaching follows the without-project rule, giving `ModeForbidsDetach` in Project mode.
  - Convert: target Project or Independent follows the same rules.
  - Updates, completion, reopening and cancelling never check the mode (FR-16).
- **Same client and references (FR-15, FR-05).**
  - A job's project and contact, and a quote's contact, must belong to that client (`ClientMismatch`).
  - New work refuses an archived client, contact, service, unit, ratio or price (`ArchivedReference`) and a prospect (`ProspectNotAllowed`). A quote may address a prospect, but converting it gives `ProspectNotAllowed`.
- **Lifecycle (FR-24).**
  - `complete` sets `completed_at` (and stored job code `delivered`).
  - `reopen` clears it.
  - `cancel` sets `cancelled_at` and keeps the snapshot.
  - A cancelled record refuses complete, update and reassign (`RecordCancelled`). Nothing reopens a cancel in M3.
- **Quotes (FR-18–FR-21).**
  - Items are editable only while the status is Unknown, Received or Corrected and the quote is not converted (`QuoteNotEditable`).
  - `decide` is allowed until conversion.
  - `convert` needs Accepted (`QuoteNotAccepted`) and at least one item (`QuoteEmpty`), never `QuoteAlreadyConverted`, and creates one job per item.
  - `total` is the exact sum of item totals.
  - `clone` copies the header and the item snapshots into a new code with status Unknown and `cloned_from`.

**Mock** (`wl_backend_api::mock::MockBackend`, feature `mock`): in memory, it implements the demo, clients and jobs: create, get, list with paging and cursors, update with revisions, `NotFound`, and keyed replay and mismatch. Every other method returns `Unsupported`. `backend-local/tests/conformance.rs` runs the contract cases (paging bounds, cursor errors, `NotFound`, `Conflict`, replay, `IdempotencyMismatch`) against `MockBackend` and `LocalBackend` and requires identical outcomes (AUTH-T07, OQ-31).

#### 5.1.8 Application contract (`runner.rs`, ports)

```rust
pub struct Grant { pub policy_revision: Option<i64> }           // None for GUI and diagnostics
pub trait AccessGate: Send + Sync {                               // ~ replaces guarded(Capability, ..)
    fn guarded<T>(&self, op: OperationId, fields: &[FieldId], action: impl FnOnce(Grant) -> Result<T>) -> Result<T>;
}
pub trait Fingerprinter: Send + Sync { fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String>; } // 64 hex
pub struct Ctx<'a> { pub now: UtcTimestamp, pub actor: AuditActor, pub ids: &'a dyn IdSource, pub grant: Grant }
pub trait Audited { fn subject(&self) -> AuditSubject; fn result_ids(&self) -> Vec<RecordId>; }
impl<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter> UseCase<S, L, G, F> {
  pub fn read<T>(&self, op: OperationId, work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>) -> Result<T>;
  pub fn write<T: Audited>(&self, op: OperationId, fields: &[FieldId],
      work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>) -> Result<T>;
  pub fn write_keyed<T: Audited, P: Serialize>(&self, op: OperationId, fields: &[FieldId], key: Option<&IdempotencyKey>, payload: &P,
      work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
      replay: impl FnOnce(&mut S::Tx<'_>, &[RecordId]) -> Result<T>) -> Result<T>;
  pub fn sensitive<T: Audited, P: Serialize>(&self, op: OperationId, fields: &[FieldId], execution: Execution, payload: &P,
      plan: impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
      apply: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>) -> Result<Outcome<T>>; // keyed variant: sensitive_keyed
}
// ports.rs
pub trait BusinessStore: Send + Sync {
    type Tx<'a>: BusinessTx + ReferenceTx + CrmTx + PricingTx + WorkTx + QuoteTx + SettingsTx + IdempotencyTx where Self: 'a;
    /* read / write unchanged */
}
```

**Port pattern.** No method has a default body. For each stored record type `StoredX` (raw codes, stored revision, no epoch), the port offers:
- `x(id) -> Option<StoredX>`
- `list_x(&Query, after: Option<&Keyset>, limit: u16) -> Vec<StoredX>`
- `insert_x(&StoredX)`
- `update_x(&StoredX)`, a whole-row write whose revision the service has already advanced

`Keyset { key: String, id: RecordId }` is decoded from the `Cursor` by `application::query`.

| Port | Record types | Extras |
|---|---|---|
| `ReferenceTx` (S0c) | none | `lineage_id()`, `party(ClientId) -> Option<PartyRef { kind, archived, currency, minimum_fee, minimum_fee_scope }>`, `contact_owner(ContactId) -> Option<(ClientId, archived)>`, `project_owner(ProjectId) -> Option<(ClientId, status)>`, `service_ref`, `unit_ref`, `ratio_ref`, `special_status_ref` |
| `CrmTx` | client, contact, history entry | `channels(owner, kind)` and `replace_channels(owner, kind, &[StoredChannel])`; `categories(client)` and `replace_categories` |
| `PricingTx` | service group, service, unit, unit ratio, price | `active_price(&StoredPriceKey)`, `active_ratio(from, to)`, `open_items_referencing(PricingRef) -> u32`, `group_ancestors(id)` |
| `WorkTx` | project, job, special status | `replace_special_statuses(owner, &[id])`, `insert_membership_change(&StoredMembershipChange)`, `count_projects()`, `count_jobs()` |
| `QuoteTx` | quote | `items(quote)`, `replace_items(quote, &[StoredQuoteItem])` (refused after conversion), `mark_converted(quote, &StoredConversion) -> bool` (false if already converted) |
| `SettingsTx` | none | `business_settings()`, `update_business_settings(&StoredSettings)` |
| `IdempotencyTx` (S0c) | none | `idempotency(actor, op, key)`, `insert_idempotency(&StoredIdempotency)` |

**Shared function (Pricing slice):** `pricing::snapshot(tx, client: ClientId, currency: CurrencyCode, &ItemPricing) -> Result<StoredPricing>`. Work and Quotes call it and never build a snapshot themselves.

**Audit (§5.3):** `AuditAction::Business(OperationId)` has code `op.code()` and category `Business`; the subject is `(RecordKind code, id)` of the primary record.

#### 5.1.9 CLI surface (`wordledger-cli <entity> <action>`)

The entity nouns are:
- `clients`: list, show, create, update, convert, archive, unarchive
- `contacts`: list, show, create, update, archive, unarchive
- `history`: list, create, update
- `service-groups`: list, create, update, archive, unarchive
- `services`: list, show, create, update, archive, unarchive
- `units`: list, create, update, archive, unarchive
- `ratios`: list, create, update, archive
- `prices`: list, show, create, update, archive, unarchive, copy, resolve, preview
- `workflow show`
- `special-statuses list`
- `projects`: list, show, create, update, complete, reopen, cancel
- `jobs`: list, show, create, update, complete, reopen, reassign, cancel
- `quotes`: list, show, create, update, accept, reject, clone, convert
- `demo`: show, increment

Options:
- `--format json|csv|table` (default `json`)
- `--input <file>`: a typed JSON request of at most 1 MiB
- `--expected-revision`
- `--idempotency-key` (keyed operations)
- `--dry-run` or `--confirm <token>`, mutually exclusive, Confirm operations only
- `--limit 1..=500` and `--cursor`
- `--client`, `--project`, `--independent`, `--status`, `--kind`, `--archived active|archived|all`, `--search`

There is no `--profile` and no path option. Tests select a synthetic profile only through the existing `WORDLEDGER_DEV_PROFILE` test wiring.

Each subcommand declares `const OP: OperationId`. A unit test requires the set of declared `OP`s to equal `OperationId::ALL` filtered to `cli != Hidden` (FR-30).

Output:
- JSON is the DTO's serde form: `Page` is `{"rows":[…],"next":…}` and `Planned` is `{"plan":{…}}`.
- CSV and table output flatten rows with language-neutral dotted keys (`total.amount`).
- Diagnostics go to stderr only.

### 5.2 Data model changes

Migration `crates/persistence/migrations/0004_business_core.sql`, version 4, name `business_core`, appended to `CHAIN`. All tables are STRICT with 32-hex text ids, raw code columns without CHECK lists, and decimals stored as canonical TEXT. `P` is the pricing snapshot column group, shared by `job` and `quote_item`.

```
P = pricing_mode TEXT (per_unit|flat|free; NULL only on schema-3 jobs), rate TEXT, quantity TEXT,
    unit_id TEXT REFERENCES unit(id), unit_kind TEXT, unit_name TEXT,
    source_quantity TEXT, source_unit_id TEXT REFERENCES unit(id), source_unit_kind TEXT, source_unit_name TEXT,
    conversion_ratio TEXT, price_source TEXT (client|general|manual|none), price_id TEXT REFERENCES price(id),
    minimum_fee_minor INTEGER (applied minimum; NULL when not applied), amount_minor INTEGER

Table: code_series          + rows ('project','PJ',1), ('quote','QT',1)
Table: business_setting     + id INTEGER PK CHECK(id=1), workflow_mode TEXT NOT NULL, default_currency TEXT NOT NULL,
                              revision INTEGER NOT NULL DEFAULT 0;  row (1,'mixed','EUR',0)
Table: client               ~ display_name = name, default_currency = currency (meaning unchanged, no rename)
                            + kind TEXT NOT NULL DEFAULT 'client', company, salutation, address, country, website,
                              application_info, vat_id, tax_code, notes, locale TEXT,
                              minimum_fee_minor INTEGER, minimum_fee_scope TEXT, invoice_threshold_minor INTEGER,
                              invoice_period TEXT, payment_terms_days INTEGER,
                              pm_contact_id TEXT REFERENCES contact(id), converted_at TEXT, archived_at TEXT
Table: contact              + id, client_id NOT NULL → client, salutation, name NOT NULL, role, notes,
                              archived_at, created_at NOT NULL, revision
Table: party_channel        + id, client_id NOT NULL → client, contact_id → contact, kind NOT NULL (email|phone),
                              value NOT NULL, label, is_primary INTEGER NOT NULL CHECK(IN (0,1)), position INTEGER NOT NULL
                              UNIQUE INDEX party_channel_primary(client_id, coalesce(contact_id,''), kind) WHERE is_primary=1
Table: client_category      + client_id NOT NULL → client, category TEXT NOT NULL, PK(client_id, category)
Table: client_history       + id, client_id NOT NULL → client, kind NOT NULL (note|follow_up), occurred_on NOT NULL,
                              text NOT NULL, due_on, done_at, created_at NOT NULL, revision
Table: service_group        + id, parent_id → service_group, name NOT NULL, archived_at, created_at, revision
Table: service              + id, group_id NOT NULL → service_group, name NOT NULL, service_type NOT NULL,
                              source_language, target_language, archived_at, created_at, revision
Table: unit                 + id, kind NOT NULL, name NOT NULL, archived_at, created_at, revision
                              UNIQUE INDEX unit_active_name(name) WHERE archived_at IS NULL
Table: unit_ratio           + id, from_unit_id NOT NULL → unit, to_unit_id NOT NULL → unit, ratio TEXT NOT NULL,
                              archived_at, created_at, revision, CHECK(from_unit_id <> to_unit_id)
                              UNIQUE INDEX unit_ratio_active(from_unit_id, to_unit_id) WHERE archived_at IS NULL
Table: price                + id, client_id → client (NULL = general), service_id NOT NULL → service,
                              unit_id NOT NULL → unit, currency NOT NULL, unit_price TEXT NOT NULL,
                              copied_from_id → price, archived_at, created_at, revision
                              UNIQUE INDEX price_active_key(coalesce(client_id,''), service_id, unit_id, currency)
                                WHERE archived_at IS NULL
Table: special_status       + id, name NOT NULL, colour NOT NULL, applies_to NOT NULL, archived_at, created_at, revision
                              UNIQUE INDEX special_status_active_name(name) WHERE archived_at IS NULL
Table: project              + id, code UNIQUE → code_allocation, client_id NOT NULL → client, name NOT NULL,
                              description, start_at, deadline_at, completed_at, cancelled_at, status NOT NULL,
                              origin_quote_id → quote, created_at NOT NULL, revision
Table: quote                + id, code UNIQUE → code_allocation, client_id NOT NULL → client, contact_id → contact,
                              title NOT NULL, currency NOT NULL, status NOT NULL, requested_on, answered_on, notes,
                              total_minor INTEGER NOT NULL, converted_at, conversion_target, project_id → project,
                              cloned_from_id → quote, created_at NOT NULL, revision
Table: quote_item           + id, quote_id NOT NULL → quote, position INTEGER NOT NULL CHECK(>= 1), name NOT NULL,
                              service_group_id → service_group, service_id → service, notes, P (pricing_mode,
                              quantity, price_source, amount_minor NOT NULL)
Table: job                  ~ title = name; status codes open|delivered|cancelled (delivered = Completed)
                            ~ unit_price_minor: frozen legacy, 0 on rows written from schema 4 (AD-03)
                            ~ quantity, amount_minor: now part of P
                            + project_id → project, contact_id → contact, client_reference, po_number,
                              service_group_id → service_group, service_id → service, assigned_at, deadline_at,
                              completed_at, cancelled_at, work_notes, instructions, origin_quote_id → quote,
                              origin_quote_item_id → quote_item, and the remaining P columns
                              UNIQUE INDEX job_origin_item(origin_quote_item_id) WHERE origin_quote_item_id IS NOT NULL
Table: job_special_status   + job_id NOT NULL → job, special_status_id NOT NULL → special_status, PK(both)
Table: project_special_status + project_id NOT NULL → project, special_status_id NOT NULL → special_status, PK(both)
Table: job_membership_change + id, job_id NOT NULL → job, from_project_id → project, to_project_id → project,
                              changed_at NOT NULL, audit_seq INTEGER NOT NULL
Table: idempotency_record   + actor, operation, key (all TEXT NOT NULL), payload_sha256 TEXT NOT NULL CHECK(length=64),
                              result_ids TEXT NOT NULL (JSON array), created_at NOT NULL, PK(actor, operation, key)
Indexes (NFR-01): client(created_at,id); contact(client_id,name,id); client_history(client_id,occurred_on,id);
  service(group_id); project(client_id); project(created_at,id); job(project_id); job(status,created_at,id);
  job(created_at,id); quote(client_id); quote(created_at,id); quote_item(quote_id,position)

Migration: irreversible (forward-only, checksummed; ledger row 4; fingerprint added to SCHEMA_FINGERPRINTS)
Backfill:  yes. Only the business_setting row and the two code_series rows. Existing client and job rows keep
           every value; new columns are NULL or default (kind 'client'); schema-3 jobs are recognised by
           pricing_mode IS NULL (AD-03)
Downtime:  the upgrade runs under the maintenance lock after the verified pre-operation backup (AD-01).
           One transaction; an interrupted run leaves a valid schema-3 store
```

**Registration lists.** The S0c owner updates these in the same change:
- `migrations.rs` (`CHAIN`, `SUPPORTED_SCHEMA`, `SCHEMA_FINGERPRINTS`)
- `dictionary/*` (IT and EN text, `since: 4`)
- In `records.rs`:
  - `TOTALS` += `client.minimum_fee_minor` and `client.invoice_threshold_minor` (client currency); `job.minimum_fee_minor` (job currency); `quote.total_minor`; `quote_item.amount_minor` and `quote_item.minimum_fee_minor` (quote currency)
  - `CODED` += every new code column
  - the counts
  - `probe_query`
- `bulk_load.rs`
- `domain::RecordCounts` gains `#[serde(default)]` counters for each new table except `business_setting`
- `application::reconcile::tables()`
- `fixtures::manifest`
- `apps/diagnostics` literals
- `tests/fixtures/expected-manifests.json`

Completeness tests:
- every `sqlite_schema` table is counted or listed as exempt (`schema_migration`, `dataset_info`, `code_series`, `code_allocation`, `demo`, `business_setting`)
- every `*_minor` column is in `TOTALS`
- every code column is in `CODED`
- the test forbidding SQL `SUM` and `TOTAL` stays

### 5.3 Events / Messages (if applicable)

There are no events or messages: the system is a single process with no broker. Audit records stand in for them:

```
Record:    audit_event (existing table, unchanged)
Payload:   actor, category 'business', action = OperationId::code(), subject_kind = RecordKind code, subject_id,
           outcome 'succeeded', detail_code ∈ {NULL, 'attach','detach','move' (job.reassign), 'confirmed' (Confirm ops)}
Producer:  UseCase runner, inside the mutation transaction (FR-37); code.allocate rows as today
Consumers: restore unbacked-writes warning (category business), traceability, MC-01 checks
Ordering:  global by seq (AUTOINCREMENT)
Idempotency: a keyed replay writes no audit row; a failed or refused mutation writes none (the transaction rolls back)
```

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

UI states use canon IDs from `docs/canon/ui-design-bible.md` (UI-CANON-0.6).

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | **Empty dataset**: a list or picker with no records | Page `{rows: [], next: null}` and CLI exit 0. The GUI shows C47 in its no-data variant with one create action. A job form with no clients shows C47 inside the C19 picker. |
| EC-02 | **No matches**: filters or search exclude everything | C47 no-matches variant, with the search kept; never the no-data variant. |
| EC-03 | **Load error**: backend error while a list or detail loads | C74 or V71 with the localized code, never C47. `MAINTENANCE_BUSY`, `ACCESS_DENIED` and storage errors are distinguished. V72 or C48 shows while loading. |
| EC-04 | **Unauthorized external caller**: Disabled, missing, corrupt or unknown policy | Exit 3 from the AD-12 pre-check. No profile directory, lock file, permission change or dataset open; this is proven by comparing filesystem snapshots. |
| EC-05 | **Field allowlist**: MCP-caller `client.update` carrying `currency`, alone or with allowed fields | `ACCESS_DENIED` for the whole request. Nothing written, no audit row. |
| EC-06 | **Two-process race on a record**: an edit from another process at the same revision | One commits. The other gets `REVISION_CONFLICT` (exit 6); the GUI shows C53 or V73, keeps the draft and focuses the conflict. |
| EC-07 | **Concurrent conversion**: two processes convert one quote, with the same or different keys | Writers are serialized (BEGIN IMMEDIATE). The second gets `QuoteAlreadyConverted`, or for the same key with the same payload the original ids. `job_origin_item` makes a duplicate job impossible even if application code is wrong. |
| EC-08 | **Conversion fails mid-way**: e.g. item 2 references an archived service, or a code allocation fails | The whole transaction rolls back: no project, jobs, codes or audit rows; the quote stays Accepted and unconverted. |
| EC-09 | **Restrictive mode change during a write**: GUI downgrades CLI to Read-only while a CLI `job.create` holds the guard | The GUI acknowledges only after the CLI transaction commits or rolls back (AUTH-T02/T04). Every later CLI mutation gets exit 3; an earlier one is never reported as denied. |
| EC-10 | **Restore during editing**: restore activation while a GUI draft or CLI script holds old revisions | The epoch changes, so every old revision gives `REVISION_CONFLICT` and old plan tokens give `PLAN_STALE`. The GUI drops cached pages; drafts are kept and their next save routes to V73. |
| EC-11 | **Stale plan**: price, policy revision, dataset lineage or epoch changes between `--dry-run` and `--confirm` | `PLAN_STALE` (exit 6), nothing written. A token from another dataset with the same epoch 0 also fails, because of `lineage_id`. |
| EC-12 | **Confirm operation without a flag**: `--confirm` with a token for another operation, or `Owner` from CLI/MCP | No flag: exit 9 after the access, existence and revision checks. Wrong token: exit 6. `Owner` from an external caller: exit 3. |
| EC-13 | **Idempotency**: replay after the record was edited, key reuse with a different payload, or the same key from GUI and CLI | Replay returns the original ids with the record's current state. A changed payload gives exit 5 with nothing written. Keys are scoped per actor and operation. |
| EC-14 | **Paging under inserts**: inserts and malformed or foreign cursors during paging | Keyset order `(key, id)` means no duplicates or gaps for rows that existed at the first page; new rows appear only after the cursor position. `limit` 0 or 501, a cursor from another list, or a tampered one gives exit 2 with no rows. |
| EC-15 | **Upgrade with backup configured**: a schema-3 store with a destination | The pre-operation archive is taken at schema 3 and verified; then 3 → 4. If the archive fails or verification fails, the store stays valid schema 3 and the GUI shows V126 or C74. A fault injected after step 4, before commit, leaves schema 3. |
| EC-16 | **Schema-3 archive restore** | The v3 archive is verified at 3 and the staged copy migrated and verified at 4; the archive bytes stay unchanged. A tampered v3 archive gives `HASH_MISMATCH` or `INTEGRITY_FAILED`. A schema-5 archive gives `SCHEMA_TOO_NEW`. A v3 manifest without the new counters decodes (`serde(default)`). The active dataset is never touched on refusal. |
| EC-17 | **Schema-3 rows after the upgrade**: legacy jobs (`pricing_mode IS NULL`), unknown status and currency codes | Shown read-only with `price_source = legacy` and C43 needs-review. A patch that leaves the field as `Keep` preserves the raw value. Editing pricing writes a full snapshot (OQ-30). A pricing edit on an unknown currency gives `NEEDS_REVIEW_READ_ONLY`. |
| EC-18 | **Price or unit changes after posting**: price change, unit rename or archive, ratio change | Every job and quote-item column stays byte-identical, because projections never join live pricing (MC-03). The plan reports `OpenItemsReferencing` as information only. |
| EC-19 | **Rounding boundaries**: a 0.5 minor-unit tie, a negative quantity, or overflow | 1000 × 0.0855 EUR gives 85.50; 1 × 0.005 EUR gives 0.01 (ties away from zero). A negative quantity gives `Validation(OutOfRange)`. The product overflow gives `ARITHMETIC_OVERFLOW` (exit 5). A unit price with 7 decimals gives `ExcessScale`. A Flat total of 10.005 EUR gives `ExcessScale`. |
| EC-20 | **Conversion ratios**: wrong direction, or the target differs from the item unit | Words with a pages→words ratio gives `UnitMismatch`; only the stored direction applies. The ratio value and source quantity are snapshotted. |
| EC-21 | **Minimum fee**: currency mismatch or invoice scope | An item currency other than the client currency, or invoice scope, never raises the total. A raised total shows `minimum_fee_applied` (C32 derived amount, labelled). |
| EC-22 | **Mode rules at save**: the mode changes while a job draft is open, or Project mode with a detach | The save is validated against the committed mode and gives the `Mode*` rule; the GUI keeps the draft and shows C30 beside Project (V75 rule). Detach in Project mode gives `ModeForbidsDetach`. |
| EC-23 | **Same client**: project or contact from another client, including after prospect conversion | `ClientMismatch` (exit 5). Conversion keeps the id, so existing links stay valid. |
| EC-24 | **Archived references** in new work; an existing job that references an archived service | New work gives `ArchivedReference`. The existing job stays readable and editable in other fields; the C19 picker shows archived items only when they are the current value. |
| EC-25 | **Primary channel**: zero or two primaries in a non-empty list, or removing the primary | `PrimaryChannelRequired` (exit 5); the partial unique index backs this up. |
| EC-26 | **Service hierarchy**: a group made its own ancestor | `HierarchyCycle`. |
| EC-27 | **Quote state**: editing items of an accepted or converted quote, or converting a rejected or empty one | `QuoteNotEditable`, `QuoteNotAccepted` or `QuoteEmpty`; the header stays editable until conversion. |
| EC-28 | **Verbatim text**: notes with CRLF, emoji, RTL, NUL or 65 537 chars | Stored and returned byte for byte, identically in GUI and CLI JSON. NUL and over-length text give `Validation(Malformed or TooLong)`. |
| EC-29 | **Regional input**: `1.5` under it, `31/02/2026`, a two-digit year, or `1,234.5` under it | Field error (C30); never silently reinterpreted. Stored and CLI values are canonical. |
| EC-30 | **Dirty form**: navigation, window close, retry or restore while a form is dirty | V43 with Keep editing focused. Save navigates only on success. Repeated activation sends at most one write. |
| EC-31 | **Registry drift**: a new `OperationId` without a spec row, CLI command or sample request | Compile error (exhaustive match) or a failing test (registry coverage, mode matrix). An unregistered MCP tool is denied. |
| EC-32 | **Mock limits**: an unsupported method in `MockBackend` | `UNSUPPORTED_FEATURE` (exit 10 in CLI unit tests). |
| EC-33 | **Special statuses**: an archived special status still assigned; a duplicate name | It stays displayed on existing records (name, colour and text, never colour alone); it cannot be newly assigned (`ArchivedReference`). A duplicate active name gives `DuplicateName`. |

<!-- CANON GAP: C20 requires an explicit "Now" shortcut; M3 has no local time-zone source without a new dependency (AD-10). See §8 OQ-24. -->
<!-- CANON GAP: V137 names a colour ("Amber") for special statuses but the canon defines no custom-status palette; M3 uses six named colours mapped to canon semantic tokens. See §8 OQ-27. -->

### 6.3 Help Impact (conditional)

`AGENTS.md` declares no `help-root` and the `docs/help/` fallback does not exist (OQ-32). The user-facing recovery guide is shipped in two places: in `docs/recovery/` and, embedded in the GUI, in `apps/gui/recovery/`. Its "Check the database" steps list the tables to count and the `*_minor` columns to sum against `manifest.json`. With schema 4, those lists are incomplete. The paths below are relative to the repository root, and each entry applies to the copies in both locations, which must stay identical.

```yaml
help-impact:
  - page: docs/recovery/recovery.en.md
    section: 4-check-the-database
    change-type: update
    summary: "The count and sum commands for Windows and Linux (both '4. Check the database' sections) also cover the new tables and *_minor columns, and say which command set fits a schema-3 and which a schema-4 archive (manifest schema_version); same edit in apps/gui/recovery/recovery.en.md"
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: 4-controllare-il-database
    change-type: update
    summary: "Come per la guida inglese: i comandi di conteggio e somma includono le nuove tabelle e colonne *_minor e distinguono gli archivi di schema 3 e 4; stessa modifica in apps/gui/recovery/recovery.it.md"
    related-deltas: []
```

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

Synthetic data only. Do not rename tests cited in `docs/traceability`. Extend the existing money, rounding, demo, dataset and policy tests instead of duplicating them. REG-n marks a regression test for a defect found by the pre-implementation assessment.

**Domain**
- [ ] `UnitPrice` (FR-08, FR-11; REG-1) — accepts `0`, `0.0855` and 6 decimals, and round-trips the canonical text; 7 decimals gives `ExcessScale`; negative, exponent form, empty and unknown currency are rejected, never rounded.
- [ ] `price_item` (FR-11, EC-19) — 1000 × 0.0855 EUR = 85.50; 1000 × 0.085 = 85.00; 1 × 0.005 = 0.01; scale-0 and scale-3 currencies; overflow gives `ARITHMETIC_OVERFLOW`; negative quantity `OutOfRange`; flat 10.005 EUR `ExcessScale`.
- [ ] `price_item` properties (FR-11, NFR-07) — for generated inputs the total equals one half-away-from-zero rounding of the exact product, is monotonic in quantity, and never panics.
- [ ] `CivilDateTime` (FR-23, FR-43) — `YYYY-MM-DDTHH:MM` round-trips without zone shift; 24:00, `31/02` equivalents and seconds or zone suffixes are rejected.
- [ ] `input::{parse,format}_{decimal,date,date_time}` (FR-43, EC-29, NFR-06) — it `1.234,5` and en `1,234.5` give canonical `1234.5`; `1.5` under it, `1,234.5` under it, bad grouping, two-digit year and `31/02/2026` are `Malformed`; property: parse(format(x)) = x in both languages.
- [ ] Code sets and `Coded` (FR-07, FR-18, FR-22, EC-17) — every known code round-trips; an unknown code gives `value: None`, the raw code and `needs_review: true`; `delivered` maps to `Completed`.
- [ ] Version-aware verification (FR-39, EC-16) — schema 3 and 4 each select their own dictionary columns (`since`), fingerprint and ledger prefix; versions below 3 and above 4 are refused.
- [ ] `RecordCounts` (FR-40, EC-16; REG-2) — a schema-3 manifest without the new counters decodes to zeros; an unknown key is still rejected.

**Contract (`backend-api`)**
- [ ] `OperationId::spec` (FR-26, FR-27, EC-31) — codes are unique and `<entity>.<action>`; class and CLI/MCP exposure equal a literal copy of the §5.1.1 table; every mutation is `audited`; every non-create mutation is `Expected` except where the table says otherwise; MCP client fields contain no FIN field.
- [ ] `Exposure::permits` (FR-28) — the full Exposure × AccessMode table.
- [ ] `Fields` implementations (FR-27, EC-05) — `Keep` is not reported; `Clear` and `Set` are; required create fields always are; a DTO with every field set reports every writable field of its operation.
- [ ] Request DTOs and `Patch<T>` (FR-26, FR-36) — absent/`null`/value give Keep/Clear/Set; unknown fields, including caller identity, are rejected.
- [ ] `BackendError` (FR-32) — each variant and nested reason has the §5.1.2 code, `reason_code` and `field_code`; serialized errors carry no paths, SQL or entered text.
- [ ] `PageRequest`, `IdempotencyKey`, `PlanToken` (FR-33, FR-35, EC-14) — limit absent = 100, 1 and 500 pass, 0 and 501 fail; key lengths 1 and 64 pass, 0, 65 and other characters fail; token must be 64 lowercase hex.
- [ ] `MockBackend` (FR-26, EC-32) — unsupported methods return `Unsupported`; keyed replay and mismatch as §5.1.4.

**Application**
- [ ] `UseCase` runner (FR-29, FR-37) — order is lock, gate, transaction, audit; a denying gate means no transaction; a failing `work` or audit insert commits nothing.
- [ ] `UseCase::write_keyed` / `sensitive` (FR-34, FR-35, EC-11, EC-12, EC-13) — Unconfirmed, DryRun, Confirm and Owner paths; DryRun writes nothing; replay calls no `work` and writes no audit; changed payload gives `IdempotencyMismatch`; a retried keyed Confirm replays before the plan is recomputed (OQ-33).
- [ ] `Fingerprinter` / plan token (FR-34, EC-11) — stable across key order; changes with operation, payload, lineage, epoch, policy revision, any affected revision or consequence.
- [ ] `application::query` cursor (FR-33, EC-14) — round-trip; a cursor from another operation, tampered, non-ASCII or over 512 bytes gives `InvalidRequest(Cursor)`.
- [ ] CRM service (FR-01, FR-02, FR-03, FR-04) — channel rules (zero or two primaries, bad email or phone, empty list allowed); PM contact of another client refused; currency change without restating money gives `FinancialRestatementRequired`; converting a client gives `NotAProspect`; `due_on` on a Note refused.
- [ ] Archive rules (FR-05, EC-24) — archived client, contact, service, unit, ratio or price refuses new work with `ArchivedReference`; unarchive restores use; unarchiving into a taken active key gives `DuplicateActive*` or `DuplicateName`; no delete method exists.
- [ ] Catalogue rules (FR-06, FR-07, EC-20, EC-26) — self and transitive group cycles give `HierarchyCycle`; ratio zero, negative, over 10 decimals or from = to refused; reverse or wrong-target ratio gives `UnitMismatch`.
- [ ] `pricing::snapshot` and resolution (FR-08, FR-09, FR-10, FR-13, EC-18, EC-21) — client, then general, then `None`; other unit or currency gives `NoPrice`; per-unit, flat, free and manual record the right `price_source`; quantity xor conversion; ratio and source quantity are captured.
- [ ] Minimum fee (FR-12, EC-21) — job scope raises EUR 10 to 30 and records `minimum_fee_applied`; not raised at exactly 30, in another currency, at invoice scope, or for flat or free.
- [ ] `work_rules` (FR-14, FR-15, FR-16, FR-17, EC-22, EC-23) — table over 3 modes × {create project, create job with and without project, attach, move, detach, convert to each target} with the exact `Mode*` rule; update, complete, reopen and cancel ignore the mode; other-client project or contact gives `ClientMismatch`; prospect gives `ProspectNotAllowed`.
- [ ] Lifecycle (FR-22, FR-23, FR-24) — complete sets `completed_at`, reopen clears it, cancel keeps the snapshot; complete, update and reassign on a cancelled record give `RecordCancelled`; repeated complete or reopen of an open record gives `InvalidTransition` (OQ-34); name required; dates out of order give `DateOrder` (OQ-35).
- [ ] Special statuses (FR-25, EC-33) — assignment leaves status and timestamps unchanged; archived one stays readable and cannot be newly assigned; duplicate active name gives `DuplicateName`.
- [ ] Quote service (FR-18, FR-19, FR-20, FR-21, EC-27) — total equals the exact item sum at 0, 1 and 200 items; 201 refused; omitted ids removed, order kept; `pricing: None` keeps bytes; accepted or converted items give `QuoteNotEditable`; clone has new code, status Unknown, `cloned_from`; convert gives `QuoteNotAccepted`, `QuoteEmpty`, `QuoteAlreadyConverted`.
- [ ] Text limits (FR-23, EC-28) — 512 and 65 536 chars accepted, one more `TooLong`; NUL `Malformed`; CRLF, emoji and RTL unchanged.
- [ ] Code allocation property (FR-22, FR-23, NFR-07) — generated interleavings of successful and rolled-back creates give unique, strictly increasing PJ, QT and job codes.

**Persistence, authorization, adapters**
- [ ] Dictionary and registration lists (FR-38, FR-40) — the §5.2 completeness tests (every `sqlite_schema` table, `*_minor` column and code column); every entry has `since` and IT and EN text; removing one entry fails.
- [ ] Partial unique indexes (FR-02, FR-07, FR-08, FR-21, EC-25) — direct inserts bypassing the service fail for a second primary channel, active price key, active ratio and `origin_quote_item_id`.
- [ ] `precheck` (FR-28, EC-04; REG-3) — Disabled, missing, corrupt or unknown policy denies without creating files, taking locks or changing permissions (compare a recursive listing with modes and mtimes).
- [ ] `guarded` busy mapping (FR-29; REG-4) — `SQLITE_BUSY` gives `Busy`, never `AccessDenied`, and the action does not run.
- [ ] Policy `initialize` (FR-28; REG-5) — a store with `user_version=0` and existing permissive rows gives `AccessDenied` and is not rewritten (OQ-36).
- [ ] CLI registry coverage (FR-30, EC-31) — declared `OP`s equal `OperationId::ALL` with `cli != Hidden`.
- [ ] CLI `args`, `exit`, `output` (FR-31, FR-32, EC-32) — every error to its exit code, with `DatasetNotInitialized` = 1 (REG-6); `--input` over 1 MiB, unreadable, ill-typed or with unknown fields exits 2; `--dry-run` with `--confirm` exits 2; CSV escapes delimiters, quotes and newlines and neutralizes nothing silently; JSON, CSV and table share dotted keys.
- [ ] `check_architecture.py` (FR-26, FR-41; REG-7) — `tests/test_check_architecture.py` fixtures: each banned name in non-test CLI/MCP code fails, in test code passes; floats in `backend-api` fail; SQL in an adapter or GUI fails.
- [ ] GUI `Draft<T>` and view models (FR-41, FR-42, EC-02, EC-30) — dirty tracking; failed save keeps every entry; one save in flight; V43 focus on Keep editing; no-data and no-matches stay distinct.
- [ ] GUI worker (FR-42, EC-03, EC-10) — a reply with a stale `RequestTag` is dropped; error events never become empty state; epoch change drops cached pages and keeps drafts.
- [ ] GUI i18n fragments (FR-41, NFR-06) — duplicate msgctxt and msgid across fragments, a missing it or en entry, or mismatched placeholders fails; every error, reason and field code has a message.

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

**Upgrade, backup and restore** (first, on the committed v3 fixtures)
- [ ] Upgrade with destination (FR-38, EC-15; REG-8) — schema-3 store: pre-operation archive has `schema_version` 3 and verifies, then schema 4; every old row and value equal; mode `mixed`.
- [ ] Upgrade failures (FR-38, EC-15) — destination unwritable, verification failure, fault before commit and process kill each leave a valid, reopenable schema-3 store with `PreOperationBackupFailed` or the migration error; a schema-5 store refuses writes.
- [ ] Restore of `v3-plain.zip` (FR-39, EC-16; REG-9) — verified at 3, migrated copy verified at 4, activated; archive SHA-256 unchanged; old counts and totals equal.
- [ ] Refused restores (FR-39, EC-16) — tampered (`HASH_MISMATCH`/`INTEGRITY_FAILED`), schema 5 (`SCHEMA_TOO_NEW`), wrong fingerprint or ledger prefix, fault in staged migration: active dataset byte-identical.
- [ ] Round trip at schema 4 (FR-40) — rows in every new table: export, archive, restore; counts, `TOTALS`, data dictionary and values reconcile; diagnostics `check` passes; fixtures give the new manifest hashes.
- [ ] Legacy rows (FR-13, EC-17) — upgraded schema-3 job reads `price_source = legacy` with the exact rate; unknown codes are needs-review; a `Keep` patch preserves raw bytes; the first pricing edit writes a full snapshot and `unit_price_minor = 0`; an unknown currency gives `NEEDS_REVIEW_READ_ONLY`.
- [ ] Recovery guides (FR-40) — run the documented count and sum commands with `sqlite3` against schema-3 and schema-4 exports and compare with `manifest.json`; both guide copies are identical.

**Per-operation contract on `LocalBackend`** (each listed operation: one success asserting the §5.1.7 response and one audit row for mutations, zero for reads; one error with the exact code and unchanged database; `REVISION_CONFLICT` for every `Expected` operation)
- [ ] CRM (FR-01..FR-05) — `client.list|get|create|update|convert_prospect|archive|unarchive`, `contact.list|get|create|update|archive|unarchive`, `history.list|create|update`: unknown id `NotFound`, invalid field `Validation`, rule breach `Rule`; conversion keeps id, contacts, quotes and history.
- [ ] Catalogue and prices (FR-06..FR-09) — `service_group.list|create|update|archive|unarchive`, `service.list|get|create|update|archive|unarchive`, `unit.list|create|update|archive|unarchive`, `ratio.list|create|update|archive`, `price.list|get|create|update|archive|unarchive|copy_to_client|resolve|preview_item`: duplicates, cycles, `ConfirmationRequired` on every Confirm operation; copy is atomic when one source fails (OQ-37).
- [ ] Work (FR-22..FR-25) — `workflow.get`, `special_status.list`, `project.list|get|create|update|complete|reopen|cancel`, `job.list|get|create|update|complete|reopen|reassign|cancel`; GUI-only `workflow.set`, `special_status.define|update|archive` with stale revision and duplicate name.
- [ ] Quotes (FR-18..FR-21) — `quote.list|get|create|update|decide|clone|convert`.
- [ ] Sample coverage (FR-27, EC-31) — `tests/support/samples.rs` matches `OperationId` exhaustively; a test fails for any operation without success and error cases. Demo and `session.check` stay covered by existing tests.

**Access** (existing demo mode-pair and guard tests remain)
- [ ] `mode_matrix.rs` (FR-28, MC-02, AUTH-T01) — 9 mode pairs × every `OperationId` × CLI and MCP caller: outcome equals the §5.1.1 exposure for the caller's mode only; each denial leaves database, audit and profile unchanged; GUI caller always allowed.
- [ ] Field allowlist (FR-27, EC-05) — MCP `client.create` and `client.update` with each FIN field, alone and mixed with allowed fields: `ACCESS_DENIED`, no write.
- [ ] No side effect (FR-28, EC-04; REG-3) — real CLI binary against absent, schema-3, corrupt-policy and Disabled profiles, and during a held maintenance lock: exit 3 (not `MAINTENANCE_BUSY`), filesystem snapshot identical.
- [ ] Check order (FR-32, FR-36, EC-12) — requests violating two stages at once report the earlier: access 3, shape 2, existence 4, revision 6, confirmation 9, validation 5 (OQ-38).
- [ ] AUTH-T02 (FR-29, EC-09) — a child process holds the guard in `job.create`, then in `quote.convert`; GUI restriction returns only after commit or rollback; the next call exits 3; audit order matches.
- [ ] AUTH-T03 (FR-29) — kill a guard holder mid business write and a policy writer mid update: no partial rows or codes, policy is wholly old or new, hot journal on a read-only store denies.
- [ ] AUTH-T04 (FR-29) — concurrent writers plus repeated revocation: bounded timeouts (`Busy`), no commit after an acknowledged restriction, no success reported for a rolled-back write, revocation is not starved.
- [ ] AUTH-T05 (FR-28) — the read-only connection used by reads and dry-runs cannot mutate, including with a WAL/SHM present.
- [ ] AUTH-T06 (FR-29) — restriction during a max-page read and a 200-item conversion; MCP demo call with stale discovery denied and session closed (existing runtime tests).
- [ ] AUTH-T07 (FR-26) — `conformance.rs` runs paging bounds, cursor errors, `NotFound`, `Conflict`, replay and mismatch against `MockBackend` and `LocalBackend` with identical results, with no GUI.
- [ ] MCP (FR-28) — tool list is unchanged (demo only); an unregistered tool name is denied.

**Concurrency, transactions and rules**
- [ ] Two-process update (FR-36, EC-06) — same revision: one commit, one exit 6.
- [ ] Concurrent conversion (FR-21, EC-07) — same and different keys, many iterations: exactly one set of jobs; same key replays the ids, other gets `QuoteAlreadyConverted`.
- [ ] Atomic conversion (FR-20, EC-08) — inject failure at item 2 and at code allocation: no project, job, code or audit row; quote unconverted. Success: snapshots byte-equal, origins set, both targets in allowed modes.
- [ ] Restore with old state (FR-36, EC-10) — old revisions give `REVISION_CONFLICT`, old tokens `PLAN_STALE`; an old idempotency key behaves as the restored `idempotency_record` says.
- [ ] Stale plan (FR-34, EC-11) — change record, price, policy revision or dataset between dry-run and confirm: exit 6, nothing written.
- [ ] Idempotency (FR-35, EC-13) — every keyed operation replays with the same ids and no second audit row or code; replay after edit returns current state; keys separate per actor and operation.
- [ ] MC-03 immutability (FR-13, EC-18) — snapshot all `job` and `quote_item` pricing columns, then change and archive price, unit, ratio, client currency and minimum fee, and edit job notes: columns byte-identical.
- [ ] Mode switching (FR-14, FR-16, FR-17, EC-22; WF-T01, WF-T02, WF-T03) — Mixed default with bound and independent jobs; each switch changes no existing row; reassignment writes one membership change and audit `attach|detach|move`; the cross-project invoicing of WF-T01 is M4.
- [ ] Audit (FR-37) — category `business`, identifiers only (no entered text in any audit column), `confirmed` on Confirm operations; restore warns about unbacked business writes; forced audit failure rolls the change back.
- [ ] Paging (FR-33, EC-01, EC-02, EC-14) — every list: empty gives `{rows: [], next: null}`; all filters; 250 rows give 100/100/50 in keyset order with inserts between pages and no duplicate or gap.
- [ ] Verbatim parity (FR-23, EC-28) — CRLF, emoji and RTL notes written by GUI caller read byte-equal in CLI JSON and after restore.

**Adapters and end to end**
- [ ] `cli_process.rs` (FR-30, FR-31, FR-32) — per noun one success and one failure on the real binary; json, csv, table; empty stdout and one JSON stderr line on failure; `--profile` or a database path exits 2; exit codes 0–9 triggered (10 via the mock unit test).
- [ ] `m3_mc01.rs` (FR-30, FR-41, MC-01) — create client, price and job through `GuiBackend` on a named synthetic profile; the CLI binary shows equal price snapshot, notes, timeline, client, project, contact and totals in each of the three modes; a forbidden creation is refused identically.
- [ ] Headless GUI (FR-41, FR-42, NFR-05) — keyboard-only job creation in each mode using the existing `ctx.run` input harness; visible ordered focus; every control has AccessKit name, role and value; it and en at 900x640 and 200 % without clipping; V43 on navigation, close, retry and restore.

**Non-functional verification**
- [ ] NFR-01 (FR-33) — ignored release-mode test on a 100k-job synthetic fixture: first page p95 ≤ 500 ms and detail p95 ≤ 150 ms over ≥100 runs; no page above 500; record dataset, hardware and git SHA.
- [ ] NFR-05 — contrast of new tokens ≥ 4.5:1 text and ≥ 3:1 non-text (unit test on token pairs); screen-reader sessions recorded or listed as not run.
- [ ] NFR-06 (FR-43) — `msgfmt --check` on every fragment; identical stored amounts and CLI output under it and en.
- [ ] NFR-07 — fmt, clippy `-D warnings`, cargo test and `check_architecture.py` green; no `unwrap` on user input.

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

Canon: docs/canon/ui-design-bible.md (UI-CANON-0.6); V = view, C = component.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | Fresh synthetic dataset | A client with all listed fields is saved | All values read back identically; GUI follows canon V05–V07/V57 with C26–C31 and C31 commit bar |  |
| FR-01 | New client form | Name is empty or currency unknown | Save refused with field errors; nothing written |  |
| FR-02 | Client with two emails | Second is made primary; a PM contact is assigned | Exactly one primary; PM shown; canon V08/V09/V58, C19 picker |  |
| FR-02 | Client A | A contact of client B is assigned as its PM, or two primaries are sent | Refused; no change |  |
| FR-03 | Prospect with contacts, follow-up and quote | Converted | Same id, history intact, now a client; canon V52 and V78 review with C51 |  |
| FR-03 | Already converted client, or stale revision | Converted again | Refused (rule violation or revision conflict); no duplicate |  |
| FR-04 | A client | A history entry and a follow-up are added and the follow-up marked done | Both listed by date with state; canon V92/V94 |  |
| FR-04 | A follow-up form | Due date is invalid | Field error; draft kept |  |
| FR-05 | Client referenced by a job | Archived, then unarchived | Job still shows it; picker hides it while archived; archived status is textual (C43), GUI per canon V05/V06 |  |
| FR-05 | Archived client or price | Used for a new quote or job; or any delete is attempted | Refused; no delete operation exists in the registry |  |
| FR-06 | Service catalog | A group, subgroup and service with it→en and type DTP are saved | Hierarchy and pair read back; canon V33/V34 |  |
| FR-06 | Service form | A group is made its own descendant, or name is empty | Refused with field error |  |
| FR-07 | Units words and pages | A ratio 250 words per page is saved and explicitly applied to a volume | Converted volume exact; ratio kept in the item snapshot; canon V33/V34, C21 |  |
| FR-07 | Conversion ratio form | Ratio is zero, negative or self-referencing | Refused with field error |  |
| FR-08 | General price EUR 0.085 per word | Copied to a client and overridden to 0.092 | Both exact; general unchanged; canon V10/V11/V59 |  |
| FR-08 | Active price for a key | A second active price with the same key is saved | Rule violation; one price remains |  |
| FR-09 | Client and general prices for one key | Rate resolved | Client price and source "client" returned; without it, the general price; canon C22 and V41 |  |
| FR-09 | Only a price in USD or in another unit | Rate resolved for EUR words | "No price" result, not zero; no implicit conversion; GUI shows it per canon C22 |  |
| FR-10 | A job draft | Priced flat, then free, then with manual override | Totals are flat amount, 0 marked free, override marked manual; canon V03/V04 pricing region (C21, C32) |  |
| FR-10 | A job draft | Rate is negative or unit price has no currency | Refused with field error |  |
| FR-11 | Quantity 1000 at EUR 0.085; boundary 1 at EUR 0.005 | Totals computed | EUR 85.00 and EUR 0.01; total read-only in GUI (C32) |  |
| FR-11 | Currencies with scale 0 and 3; an overflowing quantity | Totals computed | Correct scale; overflow returns an error and writes nothing |  |
| FR-12 | Client minimum EUR 30 at job scope | Item computes EUR 10 | Total 30, minimum indicated beside total (C32) |  |
| FR-12 | Same minimum at invoice scope, or a different currency | Item computes EUR 10 | Total stays 10; no conversion |  |
| FR-13 | Jobs and quote items created at known prices (MC-03) | Price, unit name, ratio and client currency are then changed or archived | Every stored snapshot and total is byte-identical; opening the job shows the stored rate (canon V04), no reprice | Fixture manifest hashes (GENERATOR_VERSION bump) |
| FR-13 | A job edited for notes or deadline only | Saved after a price change | Snapshot unchanged; reprice only after explicit Choose rate |  |
| FR-14 | New dataset | Mode read; then each mode exercised | Mixed by default; project/independent creation allowed per v0.18 table; GUI per canon V35, V75 and C81 (selection is a draft until Apply) |  |
| FR-14 | Each restricting mode, via GUI, CLI and MCP caller (WF-T01, WF-T02) | A forbidden project or job is created; CLI/MCP attempts a mode change | Creation refused as rule violation, mode change denied; existing records untouched |  |
| FR-15 | Client A with project and contact | Job for A uses them | Saved; pickers list only A records (canon C19) |  |
| FR-15 | Client B project or contact | Used on a job for A, directly, by update or reassignment | Rule violation; nothing written |  |
| FR-16 | Project jobs and independent jobs exist | Mode switched to each of the three | All listed and editable; canon V01/V02/V12/V13 |  |
| FR-16 | Independent mode with a historical project job | Its notes are saved; then a new job is added to that project | Edit succeeds; new project job refused |  |
| FR-17 | Mixed mode, independent job | Reassigned to a same-client project and detached (WF-T03) | Both succeed, audited; canon V109 review |  |
| FR-17 | Project mode, or Independent mode | Detach, or assign to a project, respectively | Rule violation; job unchanged |  |
| FR-18 | A prospect | A quote with three items is created and accepted | Total equals sum of items; items read-only; canon V15–V17, V61/V62 |  |
| FR-18 | Accepted or converted quote, or draft item with other currency | Item edit or save | Refused; quote unchanged |  |
| FR-19 | A converted quote | Cloned | New editable quote, new code, same item snapshots, no origin link; canon V15/V16 |  |
| FR-19 | A missing quote id | Cloned | Record not found (CLI exit 4) |  |
| FR-20 | Accepted two-item client quote, Mixed mode; prices changed since | Converted to project plus jobs | One project, two jobs, origins set, quoted snapshots kept; canon V74 preview, no commit before confirm |  |
| FR-20 | Unaccepted quote, prospect quote, mode-forbidden target, or failure on item 2 | Converted | Refused or rolled back; no project or job created |  |
| FR-21 | A converted quote | Converted again, or same key retried | Second attempt refused; keyed retry returns original ids; GUI shows converted state (canon V16) |  |
| FR-21 | Two processes convert one quote concurrently | Both commit | Exactly one set of jobs exists |  |
| FR-22 | A client, Mixed mode (MC fields) | Project saved with all fields | All read back; code unique; canon V12–V14/V60 |  |
| FR-22 | Project form | Deadline precedes start, or name empty | Field error; nothing written |  |
| FR-23 | Keyboard only, each of the three modes | Job created on the canon fast path with multiline Unicode notes | All fields and notes read back verbatim; canon V03/V04 regions and order, C28 notes |  |
| FR-23 | Job form | Required client, name or (Project mode) project missing; unknown field sent | Refused with field error; nothing written |  |
| FR-24 | Open job | Completed, then reopened | Completion timestamp set then cleared; no billing state involved; canon V02 status (C43) |  |
| FR-24 | A job in Read & write CLI | Cancelled without --confirm; then confirmed | Exit 9 then cancelled, record and snapshot retained; GUI confirms with C51 |  |
| FR-25 | Special status "On hold" with colour | Assigned to a completed job | Name shown with colour, completion unchanged; canon V137, C43 |  |
| FR-25 | Special status form | Name empty or duplicate; or CLI/MCP tries to define one | Refused or denied |  |
| FR-26 | Mock and local backends (AUTH-T07) | Conformance suite and headless CLI run | Identical results and errors; no GUI needed | tests/check_architecture.py EXPECTED_INTERNAL |
| FR-26 | An external adapter naming GuiBackend or PolicyAdmin, or adding SQL | Architecture check runs | CI fails |  |
| FR-27 | The registry (AUTH-T01) | Completeness test enumerates backend operations | Each, demo operations included, has exactly one full declaration | Demo operation tests |
| FR-27 | MCP caller, Read & write | Calls client archive, price change, quote accept, or sends client financial fields; an unclassified operation is requested | Denied; nothing written |  |
| FR-28 | All nine mode pairs (MC-02, AUTH-T01) | Registry-driven table test runs every operation as CLI and as MCP caller | Outcome matches registry and only the caller mode; GUI unaffected; GUI mode control per canon V38/C57 and V87 | backend-local mode-pair tests |
| FR-28 | Missing, corrupt or unknown policy; or caller Disabled | Any business command is run | Access denied (exit 3); no dataset opened, created or migrated | apps/cli/tests/cli_process.rs; MCP process tests |
| FR-29 | Separate processes holding a mutation (AUTH-T02, T04, T06) | GUI restricts the mode; concurrent load applies | Acknowledged only after commit or rollback; no later denied commit, batch conversion included; bounded timeout, no false success; canon V38 shows pending state |  |
| FR-29 | Killed guard holder or policy writer; read-only connection (AUTH-T03, T05) | Recovery and write attempted | Old or new policy consistent, no partial business write; read-only connection cannot write |  |
| FR-30 | A job created via GuiBackend on a named synthetic profile (MC-01) | The real CLI binary with that isolated test wiring shows it | Price snapshot, notes, timeline, client/project/contact and mode behaviour equal the GUI projection | cli_process.rs |
| FR-30 | Production CLI | --profile, a database path, or an unexposed operation is requested | Exit 2 (or denied); nothing opened |  |
| FR-31 | Listed records | Run with each --format, under it and en | Same data; identical JSON keys; stdout parses; stderr empty on success | cli_process.rs output assertions |
| FR-31 | A failing command with --format json | Run | Stdout has no partial data; structured error and diagnostics on stderr |  |
| FR-32 | One trigger per error class | CLI-04 cases run | Codes 2–10 as specified (1 for application error) | cli_process.rs exit-code assertions |
| FR-32 | Unknown id; stale revision; rule breach | Commands run | Exit 4, 6 and 5 with stable error code; nothing written |  |
| FR-33 | 250 jobs | Listed with defaults and by client and status | Pages of 100/100/50, no duplicates or gaps; GUI list per canon C38/C42 |  |
| FR-33 | Any list | Page size 501 or a malformed cursor | Exit 2; no data |  |
| FR-34 | Client, Read & write CLI | --dry-run then --confirm with its plan | Dry-run writes nothing and lists affected ids, revisions, consequences; confirm applies exactly that |  |
| FR-34 | A plan, after record, policy or dataset change; or no --confirm | Confirmed | Stale plan rejected (exit 6) or confirmation required (exit 9); nothing written |  |
| FR-35 | A create with key K | Repeated identically | One record; same id returned |  |
| FR-35 | Key K already used | Reused with different payload | Rejected (exit 5); nothing written |  |
| FR-36 | Record at revision r | Updated with r | Succeeds and revision advances |  |
| FR-36 | Record changed by another interface, or restored dataset | Updated with old revision | Exit 6; GUI shows conflict per canon V73/C53 |  |
| FR-37 | Any business mutation | Committed | One business-category audit row with ids only; restore warns of it if unbacked |  |
| FR-37 | A mutation that fails validation, or audit write fails | Run | No business change and no orphan audit row |  |
| FR-38 | Committed schema 3 fixture store with a backup destination | Opened by the new build | Verified pre-migration backup, then upgrade; old rows retained; mode Mixed | migration_tests.rs; export.rs TABLES; records.rs strict list; codec, inspection, diagnostics_tests.rs schema literals |
| FR-38 | Same store, backup destination fails or migration is interrupted | Upgrade attempted | Store remains valid schema 3; actionable error; newer-schema stores refused for writes |  |
| FR-39 | Committed schema 3 archive fixture | Restored | Verified as schema 3, staged copy migrated and activated; archive bytes unchanged | restore_tests.rs |
| FR-39 | A tampered schema 3 archive, or newer-schema archive | Restored | Refused; active dataset untouched |  |
| FR-40 | Dataset with rows in every new table | Exported, archived and restored | Counts and values reconcile; completeness test covers each table | summary/diagnostics key tests |
| FR-40 | A new table omitted from any registration list | Tests run | Completeness test fails |  |
| FR-41 | Italian then English, keyboard only, 900x640 | Each FR-41 action is performed | All complete; every surface uses canon view ids and components (V01–V17, V33–V35, V43, V52, V57–V62, V74, V75, V109, V137); NFR-05/06 hold |  |
| FR-41 | No data, no matches, or backend failure | A list opens | Distinct C47 empty states and C74 error state; never an empty state for an error |  |
| FR-42 | A dirty form | User navigates away | Canon V43 dialog with Keep editing focused; Save navigates only on success |  |
| FR-42 | Failed or stale save | Submitted | Every entry kept, first invalid field focused (C30), conflict per V73; one write at most on repeated activation |  |
| FR-43 | Italian regional format | 1.234,5 and a date are entered | Stored canonically, displayed localized (canon C20/C21); CLI shows canonical values |  |
| FR-43 | Ambiguous or malformed number or date | Submitted | Field error; value not silently reinterpreted |  |
| FR-01 | MCP caller, Read & write | Creates or updates a client with a financial field, then without it (MC CAP-03) | First denied with nothing written; second saved |  |
| FR-02 | Client with a primary email | The primary is removed while other emails remain | PRIMARY_CHANNEL_REQUIRED; C30 beside the channel list per canon; nothing written |  |
| FR-05 | Archive action on a client or price in the GUI | Activated, then cancelled or confirmed | C51 confirmation per canon; nothing changes on cancel; archived state shown as text (C43) |  |
| FR-10 | A per-unit job draft | Both a quantity and a conversion, or neither, are sent | Field error (C30); nothing written |  |
| FR-13 | Upgraded schema-3 job with unknown status and legacy pricing | Opened and its notes saved | Read-only legacy price and needs-review status per canon C43; raw values unchanged | migration_tests.rs |
| FR-17 | Cancelled job | Reassigned | RECORD_CANCELLED; no membership change or audit row |  |
| FR-22 | Project in Independent mode | A new project is created | MODE_FORBIDS_PROJECT; GUI keeps the draft and shows C30 (canon V75 rule) |  |
| FR-24 | Cancelled job | Completed or edited | RECORD_CANCELLED; GUI shows the cancelled status as text per canon C43 with those actions unavailable |  |
| FR-25 | Archived special status assigned to a job | Job opened, then the status is assigned to another job | Still shown with name and colour (canon C43, V137); new assignment refused |  |
| FR-29 | CLI holds a write while the GUI restricts its mode | Restriction times out | GUI reports it as not applied, never as acknowledged (canon V38); old mode stays effective |  |
| FR-33 | No records, then filters matching nothing | A list is requested in CLI and GUI | CLI returns an empty page with exit 0; GUI shows the matching C47 variant |  |
| FR-34 | Price change in the GUI and the same change from MCP | Submitted | GUI applies after C51 confirmation; MCP is denied |  |
| FR-37 | A keyed retry, a dry-run and a denied call | Run | No audit row is added by any of them |  |
| FR-38 | Upgrade where the pre-operation backup fails, in the GUI | Upgrade is confirmed | Blocked surface per canon V126; dataset stays schema 3; no business view opens |  |
| FR-41 | Archived, needs-review, loading and conflict states | Each is rendered in it and en | C43 text status, C48/V72 loading, C53/V73 conflict per canon; no state conveyed by colour alone |  |

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [ ] **OQ-01** — [ASSUMED] No product vision file (docs/canon/product-vision.md) exists: alignment was checked against parent §2 Goals/Non-Goals and v0.18; no conflict found (vision gap, non-blocking).
- [ ] **OQ-02** — [ASSUMED] M3 adds no MCP business tools (M6). MC-02 is proven by the registry-driven table test with an MCP caller plus the existing process-level demo tests.
- [ ] **OQ-03** — [ASSUMED] The AUTH-T01–T07 subset means the parts exercisable by M3 operations on CI: large export, file-operation and managed-file cases of T02/T06, the Windows/Flatpak repetition of T04, and T08 are not M3 exit evidence.
- [ ] **OQ-04** — [ASSUMED] The M3 GUI is functional, keyboard-complete and it/en, limited to MC-01 and in-scope FRs; polish, 100k grid behaviour and FR-UX-01–05 close later. Canon views are followed for structure, not pixel parity.
- [ ] **OQ-05** — [ASSUMED] Marketing history and follow-ups are in scope at data and basic-form level (no reminders or notifications).
- [ ] **OQ-06** — [ASSUMED] "Posted history" in M3 is the agreed snapshot on jobs and quote items; "timeline" in MC-01 is the assigned/deadline/completed timestamps.
- [ ] **OQ-07** — [ASSUMED] The operating mode is a business setting stored in the dataset (travels with backup/restore), separate from the access policy; CLI and MCP can read it but not change it.
- [ ] **OQ-08** — [ASSUMED] Special-status definitions are managed in the GUI only; assigning a status is an ordinary work edit.
- [ ] **OQ-09** — [ASSUMED] CLI confirmation applies to the FR-34 operations (v0.18 §10.10 "C" rows). Quote accept/reject, conversion, reassignment, client financial settings, prospect conversion and service edits are "W" without a plan.
- [ ] **OQ-10** — [ASSUMED] A dry-run of a write operation requires Read & write mode.
- [ ] **OQ-11** — [ASSUMED] Price resolution never converts units or currencies; a conversion ratio is applied only by explicit user action and is then snapshotted (ratio 1 / none otherwise).
- [ ] **OQ-12** — [ASSUMED] Minimum fee has an explicit job or invoice scope per client; job scope applies per job or quote item in the client currency. Invoice-scope behaviour and the TO3000 comparison are M4.
- [ ] **OQ-13** — [ASSUMED] Quotes may address prospects, but conversion requires prior prospect conversion; conversion takes all items (one job each), once, and each quote has a single currency without taxes or discounts.
- [ ] **OQ-14** — [ASSUMED] No delete operation for business records in M3 (archive or cancel only); removing an item from an unaccepted quote is an ordinary edit. Job duplicate/clone is M6; quote clone is Should.
- [ ] **OQ-15** — [ASSUMED] Unknown stored codes follow parent FR-DOM-03: shown read-only as needs-review (canon C43) and never rewritten.
- [ ] **OQ-16** — [ASSUMED] NFR-01 M3 thresholds and page sizes (100 default, 500 maximum) have no source in v0.18.
- [ ] **OQ-17** — [ASSUMED] The mock backend and conformance suite of parent FR-ARCH-06 are delivered for M3 operations because FR-26/AUTH-T07 need them; FR-ARCH-06 itself closes in M6.
- [ ] **OQ-18** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] MCP tool catalogue, Action Proposals, FR-CAP-01 completion (FR-MCP-01/02, FR-PROP-01/02; M6).
- [ ] **OQ-19** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Invoicing, billing eligibility and locks, taxes, discounts, payments, FX (FR-FIN-01–16; M4). WF-T01 cross-project invoicing closes there.
- [ ] **OQ-20** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Managed folders and documents, including folder effects of reassignment (FR-FILE, FR-TPL; M5).
- [ ] **OQ-21** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Grid/saved views, async executor, dashboard, calendar, time tracking, import/export scenarios, full localization sign-off (FR-UX, FR-OTHER, FR-I18N-05; M6).
- [ ] **OQ-22** — [ASSUMED] (sp-architect) There is no spec canon (`docs/canon/spec/` does not exist). M3 changes user-visible behaviour and the CLI contract, so the Spec Impact trigger fires, but there is no slice to anchor a delta: §6.2 is omitted and this is recorded as a canon gap. Bootstrapping the canon (`canon-bootstrap`) is a follow-up.
- [ ] **OQ-23** — [ASSUMED] (sp-architect) Unit prices allow at most 6 fractional digits (FR-08 asks for at least 6) and conversion ratios at most 10. Quantities follow the domain `Quantity` limits.
- [ ] **OQ-24** — [ASSUMED] (sp-architect) Start, assigned, deadline and completion values are naive wall-clock date-times, with no zone. The C20 "Now" shortcut is not offered in M3, because getting a local time-zone source would need a new dependency (CANON GAP C20); the user types the value.
- [ ] **OQ-25** — [ASSUMED] (sp-architect) The CLI exit code for `DATASET_NOT_INITIALIZED` changes from 4 to 1, so that 4 means only "record not found" (CLI-04). This breaks scripts that rely on the M2 exit code.
- [ ] **OQ-26** — [ASSUMED] (sp-architect) A job-scope minimum fee raises per-unit items only, and only when the item currency equals the client currency. Flat and free items are never raised.
- [ ] **OQ-27** — [ASSUMED] (sp-architect) Special-status colours are a closed set (Amber, Blue, Green, Red, Violet, Grey) mapped to canon semantic tokens and always shown with their name (CANON GAP V137).
- [ ] **OQ-28** — [ASSUMED] (sp-architect) The regional format follows the UI language until a separate regional preference exists. Italian uses `1.234,56` and English `1,234.56`; both use DD/MM/YYYY with four-digit years. Any other shape is a field error.
- [ ] **OQ-29** — [ASSUMED] (sp-architect) A job's client and currency are fixed when it is created in M3; changing either means cancelling the job and creating a new one.
- [ ] **OQ-30** — [ASSUMED] (sp-architect) Schema-3 jobs keep `pricing_mode` NULL and are shown as legacy pricing, with the rate derived exactly from `unit_price_minor`. The first explicit pricing edit writes a full M3 snapshot and sets `unit_price_minor` to 0.
- [ ] **OQ-31** — [ASSUMED] (sp-architect) The mock backend implements the demo, clients and jobs, and returns `UNSUPPORTED_FEATURE` for everything else. The AUTH-T07 conformance suite compares contract behaviour (paging, not found, conflicts, idempotency, request errors). Business rules are proven against `LocalBackend` only.
- [ ] **OQ-32** — [ASSUMED] (sp-architect) `AGENTS.md` declares no `help-root` and `docs/help/` does not exist. §6.3 therefore points straight at the recovery guides (`docs/recovery/`, mirrored in `apps/gui/recovery/`).
- [ ] **OQ-33** — [ASSUMED] (sp-qa) For keyed Confirm operations (`unit.create`, `ratio.create`, `price.create`, `price.copy_to_client`), §5 does not say whether the idempotency lookup precedes the plan comparison. Tests assume it does, as it must precede the revision check for keyed conversion; otherwise a retry returns PLAN_STALE and breaks FR-35. Testability-affecting: confirm before the runner is written.
- [ ] **OQ-34** — [ASSUMED] (sp-qa) Completing a completed record or reopening an open one gives INVALID_TRANSITION. Whether a completed job or project may be cancelled is unspecified and needs an owner decision before that case is tested. Returning an accepted, unconverted quote to Received through `quote.update` (which would reopen its items) is also unspecified.
- [ ] **OQ-35** — [ASSUMED] (sp-qa) DATE_ORDER applies to deadline before start (project) or before assigned (job), answered before requested (quote) and due before occurred (follow-up). §5 names the reason but not the pairs.
- [ ] **OQ-36** — [ASSUMED] (sp-qa) The permissive unversioned policy store defect (access-review I3, AUTH-01) is fixed in M3 in `wl-authorization`; §4.1 does not list it. If the planner excludes it, record it as a blocker and drop REG-5.
- [ ] **OQ-37** — [ASSUMED] (sp-qa) `price.create` and `price.copy_to_client` refuse an existing active key with DUPLICATE_ACTIVE_PRICE and copy nothing. §5.1.4 also defines ACTIVE_PRICE_REPLACED without saying which operation replaces; the architect should confirm or remove it.
- [ ] **OQ-38** — [ASSUMED] (sp-qa) The fixed check order applies to the backend. CLI parse and `--input` errors exit 2 before any backend call, even for a Disabled caller, and open nothing.
- [ ] **OQ-39** — [ASSUMED] (sp-qa) Conversion and clone do not fail because a price, unit or ratio referenced only by a copied snapshot was archived (FR-13, FR-20); an archived client, contact or service still refuses them (EC-08). Also unspecified: the error for assigning a status whose `applies_to` excludes the record.
- [ ] **Orchestrator resolutions (--auto, [ASSUMED], owner may revisit)** — OQ-33: authorization, then idempotency lookup, then plan/revision checks. OQ-34: cancelling a completed job or project gives INVALID_TRANSITION (reopen first); an accepted quote with no conversion may return to Received and reopens its items, a converted one gives INVALID_TRANSITION. OQ-36: the permissive unversioned policy-store fix is in scope. OQ-37: `ActivePriceReplaced` is dropped unless an operation actually emits it. OQ-39: conversion/clone are not blocked by archived price, unit or ratio; assigning a status whose `applies_to` excludes the record is a field validation error.
- [ ] **OQ-40** — [ASSUMED] (sp-qa) AUTH-T06 large export and file-operation cases and the Windows/Flatpak repetition of AUTH-T04 stay unexecuted per OQ-03 and must not be reported as passed. There is no GUI test crate and AD-13 forbids adding one, so visual canon conformance, clipping at 200 % and screen-reader behaviour may need recorded manual sessions.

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
