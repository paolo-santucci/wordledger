# Consolidated pre-implementation inputs — M6 (sp-20261216-wordledger-m6-ux-interfaces-package)

Merged from six module reviews in this folder (read-only, static; nothing was executed by the reviewers). Owner decisions of 2026-12-16 (STATUS.yaml short-plan.feature) apply.

## Cross-module concerns (orchestrator)

1. **Proposal entity is the keystone.** ActionProposal exists in no crate (cli-mcp C4, registry F-*, gui). It needs: domain type, application use cases, persistence migration 0007+, backend-api trait + mock, registry rows (propose/approve/reject/execute), CLI/MCP prepare tools, GUI review. It gates FR-PROP-01/02, FR-MCP-01 proposal tools and the GUI inbox. Migration 0007 is shared with ancillary services (OTHER-01..06) and migration/import provenance: number migrations sequentially in the plan; every new table fans out to MUST_BE_EMPTY (bulk_load.rs), export.rs, DatasetSummary pinned JSON, recovery guides, v3/v4/v5 compat tests.
2. **Registry is the single source (FR-CAP-01).** apps/mcp advertises a hand-written two-tool demo list; ~70 operations already carry MCP exposure in registry.rs. Generate tools/list and call routing from the registry; add "mcp list equals registry-offered set" like the CLI "declared equals offered" test. Access-mode accessor in backend-local needed so tools/list filters by mode.
3. **C1 reversal (owner-decided in Q2):** document.preview, issuer.get, template.get, template.resolve are Hidden for the CLI by an earlier owner decision pinned in four test sites (registry.rs TABLE, tests/registry.rs:44, m5_contract.rs:22, m5_templates.rs:269, samples.rs). The owner reversed it on 2026-12-16: flip to Read for the CLI, update all four sites, add commands (documents.rs, templates.rs, new issuer noun). Do NOT widen MCP exposure. document.preview returns RGBA rasters: CLI needs a binary/pages output form (AD-18: stdout only, no host path option).
4. **GUI blockers precede UI work:** (a) language radio only mutates memory — no Command calls PreferenceAdmin::set_language (FR-I18N-01); (b) JobQuery/InvoiceQuery carry only client+status filters — need sort/search/date/saved-view/column-layout contract (query.rs ListQuery) + persistence + backup coverage (FR-UX-02); (c) one serialized worker thread, no CancelToken/progress for business commands, RequestTag.view is a static string so replies cannot target one of several open records (FR-UX-04/05). ProgressSink and CancelToken already exist in backend-api.
5. **Stale carry-over claims to re-verify, not assume:** the traceability README says 57 operations lack conformance samples and test_package_sources.py fails on a concat! include; the registry and packaging reviewers found document_ports.rs already uses plain literals and the architecture check passes. The planner must make the first task of each a re-verification with a command, and fix only what still fails. Docs/traceability/README.md lines ~51 and ~53 are stale and are corrected in the same wave.
6. **Import engine:** crates/migration is 2 lines; no provenance/id-map/opaque-payload tables exist through migration 0006; no encoding crate (CP1252/UTF-16LE); no FIN-FX-T06 oracle; fixtures generator output is pinned (GENERATOR_VERSION + 3 SHA-256 manifests) so new generators live in separate modules not wired into generate(); oracles hand-written in tests/fixtures. 5D column mappings are not in the repo: [ASSUMED] derive a synthetic mapping from the spec text and mark real-dataset validation as M7/owner.
7. **Security gaps to fix before new export/import writers:** Rfc4180Renderer does not neutralise CSV cells starting with = + - @ (formula injection); XLSX needs a new dependency (licence check; AGENTS.md: never accept a licence for the owner — a permissive licence already in the inventory policy may be added, otherwise record as blocker) and a Markdown parser. FTS5 index must be derived data rebuilt from stored data; free text never reaches MATCH/SQL unescaped.
8. **i18n gate is weak:** CI step is msgfmt --check (syntax only); completeness lives in a Rust test in apps/gui/src/i18n/mod.rs that ignores fuzzy/orphaned entries and code outside apps/gui/src (CLI/MCP machine names stay untranslated by design). FR-I18N-05 needs a real gate (fuzzy, orphan, missing, placeholder parity, tr() contexts used in code exist in the catalog).
9. **Packaging:** no Flatpak or installer-run CI job exists; manifests lack metainfo/icon/VC runtime/Italian language; every packaging claim stays PARTIAL with the CI job named. "(development)" names need a not-releasable marker; licence decision pending. veraPDF stays out of scope.
10. **Size hazards:** BackendService is one large trait, finance.rs 1569 lines, worker.rs/acceptance_tests.rs large, bulk_load.rs 2042 lines: add new modules beside them. Module-wide dead_code allows exist in apps/gui.
11. **Traceability state:** requirement matrix 37 PASS / 145 PARTIAL / 67 PLANNED / 1 FAIL; FR-CAP-01 PARTIAL, FR-MCP-01 PARTIAL, FR-MCP-02/PROP-01/PROP-02/ARCH-05/06 PLANNED, FR-MIG-01/02/03/05 and FIN-FX-T06 PLANNED, FR-OTHER-01..06 PLANNED with zero tests. Status words stay fail-closed: PASS only with a recorded run and commit.
12. **Evidence limits (owner decision 4):** Flatpak build, installer run, native Windows perf/accessibility, desktop reminders on Windows/Flatpak, veraPDF, physical Windows: PARTIAL with named CI job.

## Merged Spec Inputs per module

### ancillary-application-services



#### Components and files that will be affected
- crates/domain/src: new modules for timer (elapsed arithmetic), search query newtypes, filter definition, calendar event kind, import row types. Existing: time.rs, decimal.rs, money.rs, unknown.rs (UnitKind).
- crates/application/src: new modules plus *_ports.rs per area (time_tracking, knowledge, search, filters, calendar, import_export, dashboard); extend files/ for Markdown reconciliation; extend finance/export.rs only through a shared renderer trait; documents/renditions/sheet.rs statement already exists.
- crates/persistence: migrations 0007+, dictionary/*, repo/* per area, an FTS5 index module, XLSX/CSV reader and writer, export.rs renderer additions, backup/restore and dictionary compatibility.
- crates/backend-api: registry.rs (OperationId and FieldId rows), new request/view types and query types, error codes, BackendService split, mock.rs, values.rs.
- crates/backend-local/src/business: new composition modules; lib.rs wiring; tests/support/samples.rs fixtures.
- apps/cli/src/commands, apps/mcp/src/main.rs (implemented_tools), apps/gui/src/features (dashboard, calendar, knowledge, time, import/export, help), locales/ (it and en equal), docs/traceability matrix.
- Cargo.toml: an XLSX dependency (pinned with = like the others; licence check needed, AGENTS.md says never accept licences for the owner) and a Markdown parser.

#### Patterns to follow (and anti-patterns to avoid)
- Follow: one registry row per operation; UseCase::read/write/write_keyed/staged; ports per aggregate; codec traits so the application crate has no serializer; injected clock and ids; RelPath and ManagedFs for every filesystem touch; keyset cursors; exact decimals; Italian and English strings added together; synthetic fixtures only.
- Avoid: SQL or formulas in adapters; free-text query strings reaching MATCH or SQL; f64 for hours or money; SystemTime in services; extending the oversized finance files and the single BackendService trait; derived data (FTS index, dashboard totals) stored as source of truth; CSV cells that start with formula characters; marking any evidence PASS without a run.

#### Integration constraints
- OperationId code is the audit action and is embedded in cursors; names must be final before release of a cursor format.
- Dashboard figures must come from the same finance views as the summaries (authoritative), not from a second calculation.
- Timer to quantity transfer goes through the existing job-line quantity path (work.rs:700, work_ports.rs:33) with expected revision, so it conflicts correctly with concurrent edits.
- Knowledgebase lives under the Business root as a managed subfolder; the file registry (fs_entry) is the identity source, and notes need a separate content-derived search index.
- Backup, restore and "source-independent recovery" must include new tables and be able to rebuild derived ones (FTS) from stored data.
- CLI and MCP exposure follows the capability class: exports are Export class, imports are Write or Confirm (staged with a plan); MCP default Hidden until reviewed (FR-MCP/PROP waves).
- Reminder delivery needs a desktop port; Windows and Flatpak behaviour differs (portal), not testable here.

#### Tech debt that blocks or complicates the feature
- No FTS or generic search layer; cursor format does not carry rank (M2).
- BackendService is one large trait and finance.rs is 1569 lines; adding ~40 operations without splitting will hurt (M6).
- CSV injection gap in Rfc4180Renderer (M3); no XLSX dependency or limits.
- Accounts GUI lacks the statement; canon gaps recorded (view.rs:13-16) need the OQ-16/OQ-28 revision before dashboard/calendar widgets reuse them.
- test_package_sources.py concat! handling (L4) must be fixed before new include!-based assets are added.
- The new migrations must pass the existing v3/v4 compat tests, which will need extension.

#### Test coverage baseline
- FR-OTHER-01..06: zero tests, all PLANNED. Reusable harnesses exist (backend-local tests/support/samples.rs, FixedClock, mode_matrix.rs, m4_atomicity.rs failing_store, proptest).
- Required new tests: attachment not indexed; search respects archived and access mode; timer survives restart (kill and reopen) and correction is audited; transfer needs confirmation; Markdown external edit yields incident and no overwrite; import dry-run, idempotent retry, locale decimals and dates, rejected formulas; export types and authorisation; statement equals authoritative totals in both languages; calendar filters and reminder due logic with FixedClock; guided flows open for six record types.
- Evidence limits: reminders on Windows/Flatpak and packaged install are CI-only, record as PARTIAL.


### capability-registry-backend-api



**Components and files affected**
- crates/backend-api/src/registry.rs (new rows, a propose/approve capability, a catalogue next to `OperationSpec`); crates/backend-api/src/plan.rs and error.rs (proposal states and error codes, with serialisation tests as in tests/errors.rs); a new typed `proposal` module in backend-api; the mock (mock.rs).
- crates/authorization (policy revision exposure for proposal revalidation; lock-duration decision, F-08).
- crates/backend-local: src/lib.rs (`CallerGate`, `offer`, a mode accessor for `list_tools`), src/business/mod.rs (`runner`, `internal_runner`), tests/support/samples.rs, tests/mode_matrix.rs, tests/conformance.rs.
- crates/application (use-case paths shared by the GUI and the proposal executor, e.g. runner.rs:804-841 for `Execution::Owner`), crates/persistence (migration 0007 and repo), apps/mcp/src/main.rs (replace the static tool list and match), apps/cli/src/commands/* (4 new commands, flip exposures), tests/check_architecture.py, docs/traceability/README.md (stale lines 51 and 53) and requirement-test-matrix.md rows FR-CAP-01 (PARTIAL), FR-PROP-01/02 (PLANNED), FR-ARCH-05/06 (PLANNED), AUTH-T07 (PARTIAL).

**Patterns to follow**
- Closed enums plus a macro table: add a row, and the compiler forces a sample, an audit code and a CLI declaration (`subcommands!` + `OPERATIONS`).
- Call sites name an `OperationId`, never a capability; the caller composition (`LocalBackend::cli()/mcp()`) selects the gate, never the request.
- Exhaustive, wildcard-free matches for conformance. Typed exemptions with a stated reason. Fail closed on any unreadable policy.
- `Execution` / `PlanToken` for dry-run then confirm; `IdempotencyKey` for keyed creates; code-only MCP errors (`failure_payload`).
Anti-patterns to avoid: hand-written advertise lists (apps/mcp), a hard-coded `matches!` of refusal exceptions (mode_matrix.rs), a private `Caller::Gui` gate inside an external caller (F-04), a mock that grows its own business rules.

**Integration constraints**
- `OperationSpec` fields: code, capability, cli/mcp `Exposure`, cli/mcp field lists, `RevisionRule`, `keyed`, `audited`. `audited` is derived from the class (Read and Export are not audited); a proposal prepare is a write with no business effect, so decide its audit rule explicitly.
- `Exposure::permits(mode)` knows only ReadOnly and ReadWrite; a propose exposure needs a defined mode rule (suggest ReadWrite only).
- The gate error for every denial is `BackendError::AccessDenied`; only that code ends an MCP session (`ends_session`).
- Policy lives in access.sqlite (`SCHEMA_VERSION` 1, history table); proposals belong in the business dataset (migration 0007), not the policy store.
- `ProgressSink` and `CancelToken` already exist in backend-api for the async executor; mock and contract traits must gain matching methods, which makes the trait-completeness test in tests/mock.rs (`other_operations_are_unsupported`) the first thing to update.
- Spec 5.1.6 CLI list must be extended for the 4 operations (decision 2); desktop-action operations stay Hidden and exempt.

**Tech debt that blocks or complicates**
- F-01 (two sources of advertised tools) and F-03 (no cross-backend conformance beyond 6 cases) block FR-CAP-01 and FR-ARCH-06.
- F-04 internal escalation path; F-07 hand list in the mode matrix.
- Stale docs: README.md lines 51 and 53 (and the matrix preamble) describe M5 items already fixed; fix them in the same wave so the traceability check does not mislead.
- tests/test_package_sources.py:25 reports `<computed include path>` for the `concat!` include in crates/backend-local/src/document_ports.rs (see the comment at :264); decision 2 already schedules this fix. No change to registry code is needed, but the packaging wave depends on it.

**Test coverage baseline** (counts of `#[test]`, from `rg -c`)
- backend-api/tests: registry 11, mock 14, errors 10, values 11, finance 10, crm_pricing 11, work_quotes 12, m5_contract 8. authorization: 11 unit + 9 hardening. backend-local: mode_matrix 9, conformance 6, access_m4 6.
- apps/mcp: 2 unit + 12 protocol tests, all on the 2 demo tools. apps/cli: 26 in commands/mod.rs plus about 60 in tests/.
- Covered: every operation has a success and a refusal sample (4 exempt); registry shape and field lists; the mode matrix for all operations and the nine mode pairs; mock only for demo, clients and jobs; MCP unknown tool and unknown argument for the 2 demo tools.
- Not covered: any proposal behaviour; MCP tools other than the demo; advertise-equals-registry; mock conformance for quotes, pricing, finance, documents, templates and files; unknown-alias and indirect-path denial (FR-CAP-01 "not proven" per the matrix); lock duration under long operations.
- Per the matrix, nothing here was executed in this review; the recorded commit for FR-CAP-01 is 7162af9 (cargo test --workspace --locked).


### cli-mcp



#### Components and files that will be affected
- **Registry:** `crates/backend-api/src/registry.rs` (4 CLI exposure flips; new proposal operations and fields). Tests: `crates/backend-api/tests/registry.rs`, `m5_contract.rs`; `crates/backend-local/tests/mode_matrix.rs`, `m5_templates.rs`, `support/samples.rs`.
- **CLI:** `apps/cli/src/args.rs` (new `Issuer`, `Proposal` nouns), `commands/documents.rs` (preview), `commands/templates.rs` (get, resolve), new `commands/issuer.rs`, new `commands/proposals.rs`, `commands/mod.rs` (dispatch, `Answer::Pages`, test list), `output.rs` (binary page form).
- **MCP:** `apps/mcp/src/main.rs` (split into `tools.rs`, `schema.rs`, `errors.rs`, `server.rs`; at about 260 lines it is already about to hold the 70-tool table), `apps/mcp/Cargo.toml` (schemars/serde derive, `BusinessBackend`), `apps/mcp/tests/stdio_protocol.rs`.
- **Outside the module but gating:** `ActionProposal` in `crates/domain`, `application`, `persistence` (migration), `backend-api` (new trait plus mock), `backend-local`; an access-mode accessor in `backend-local`.

#### Patterns to follow (and anti-patterns to avoid)
- Follow: `OperationId`-keyed tables; the `subcommands!` macro plus a "declared equals offered" test; typed request structs shared by CLI `--input` and MCP arguments (`deny_unknown_fields`); `BackendError::code()`/`reason_code()` as the one error vocabulary; `spawn_blocking` around the sync backend; `Page<T>` plus `Cursor` with `MAX_PAGE_SIZE`/`DEFAULT_PAGE_SIZE`.
- Avoid: a second hand-maintained tool list (C3); string matching on tool names; an in-band versus protocol error split (I2); adding any tool whose registry `mcp` is `Hidden`; reusing `Financial`/`Confirm` rows for proposals; any path or blob in a tool result; raw pixel arrays in JSON (C2).

#### Integration constraints
- `OperationSpec` fields `cli`, `mcp`, `cli_fields`, `mcp_fields`, `revision`, `keyed` and `audited` are the contract. `offer()` in `crates/backend-local/src/lib.rs:98` is the single lookup the guard uses. `Exposure::permits(mode)`: Write and Confirm need ReadWrite; Hidden never.
- Writes need an `expected_revision` (opaque i64, below 2^53) and keyed creates need an idempotency key. The MCP schema must surface both.
- `LocalBackend::mcp()`/`cli()` carry the caller identity; the guard re-reads policy on every call. Revocation (`ACCESS_DENIED`) alone ends the session.
- `rmcp = "=3.12.1"` pinned, features `server, macros, transport-io`. Stdio only. `ListToolsResult` and `PaginatedRequestParams` are the pagination hooks.
- MCP must never expose: Financial, Destructive, Maintenance, Admin or Export-with-content operations, or file bytes and paths (FR-MCP-02). PROP-01 says the GUI alone reviews, approves, rejects and executes; read-only mode can simulate only.
- AD-18: binary output to stdout only; no host path option on the CLI.

#### Tech debt that blocks or complicates the feature
1. C1 (owner reversal of "GUI only") must be recorded before registry edits, or the traceability matrix will contradict the code.
2. No proposal entity or persistence exists (C4); the MCP and CLI proposal tools wait on it.
3. No access-mode accessor, so `tools/list` cannot filter by mode (I1).
4. `commands/mod.rs` test and dispatch coupling (I6); `demo` surface still advertised (I7).
5. The 57 missing conformance samples (`support/samples.rs`, `is_exempt`) mean the MC-02 mode matrix does not cover every operation; new MCP-exposed operations will be exempt until sampled. Check `samples::is_exempt` before relying on `mode_matrix.rs` as evidence.

#### Test coverage baseline
- CLI: 9 integration files (about 2.9k lines) plus unit tests (`args.rs` L216 onward, `mod.rs` L199 onward, `output.rs`, `exit.rs`). They cover the registry-versus-tree equality, the paging bounds, the input file limits, revision flags and dry-run/confirm. There are no tests for `document.preview`, `issuer.get`, `template.get` or `template.resolve`, and none for proposals.
- MCP: 14 stdio tests, all against the two demo tools. Covered: startup and runtime revocation, argument narrowness, a busy or damaged dataset, absent-store immutability, and a finance-absent check. Not covered: catalogue, schemas, field allowlists, pagination, structured-error shape across tools, never-definitive property over the registry, and file content or paths.
- Matrix rows (`docs/traceability/requirement-test-matrix.md:163-167`): FR-MCP-01 PARTIAL, FR-CAP-01 PARTIAL, FR-MCP-02, FR-PROP-01 and FR-PROP-02 PLANNED. Do not mark PASS without a run. This review ran nothing; the cited tests have not been re-run by this reviewer.
- Proposed new gates: (a) "mcp list equals registry-offered set" and "cli declared equals offered", (b) a property test over `OperationId::ALL` for MCP refusal of hidden or definitive operations including aliases, (c) a pagination test with `MAX_PAGE_SIZE+1`, (d) a proposal test showing no balance, number or ledger change, GUI-only approval, stale on revision change or revocation, and idempotent execute.

#### Open items for the caller

- Owner confirmation of C1 (the reversal of "GUI only") is needed before the registry rows change.
- The evolving-agent REFLECT step could not be persisted by this read-only agent. Proposed lesson for acknowledged persistence: "When a task asks for CLI commands for registry operations, check that the registry exposure is not Hidden by an owner decision pinned in tests (registry.rs TABLE, m5_contract.rs) before sizing the work, because the change touches four test sites and the CLI declared-equals-offered test."


### gui-shell



#### Components and files affected
- apps/gui/src/widgets/grid.rs (rewrite to a state-bearing GridView: sort, filter, column layout, grouping, multi-select, keyboard), widgets/paged.rs (query-bound cursor), widgets/metrics.rs, widgets/picker.rs.
- apps/gui/src/features/mod.rs (Feature trait, Features, dirty()), shell/mod.rs, shell/guard.rs, shell/routes.rs (open-record strip C66, guard naming one record), features/jobs/* and features/invoices/* (editors on the new OpenRecords model), forms/draft.rs, forms/flow.rs, widgets/conflict.rs.
- apps/gui/src/worker.rs (Command/Event, Job registry, SetLanguage, lanes), app.rs (language control, event routing, invalidation), main_view.rs (demo leftovers), preview_thread.rs (reuse pattern), backup_worker.rs/restore.rs (migrate to Job later).
- apps/gui/src/i18n/mod.rs and locales/{it,en}/LC_MESSAGES/** (new fragments for dashboard, calendar, knowledgebase, time, import/export, proposals); new module folders under features/ for OTHER-01..06.
- Outside the module but required first: crates/backend-api/src/query.rs (ListQuery sort/search/date), a SavedView and column-layout contract plus persistence and backup coverage, and a PreferenceAdmin write path used by the GUI.

#### Patterns to follow
- Tagged request/reply with latest-wins acceptance; views return Intents, models turn them into Commands (jobs/model.rs Intent); views contain no SQL or formulas.
- Draft<T> plus Editing<F> with typed FieldError focus; guard and conflict dialogs reuse dialog.rs/conflict.rs.
- Catalog contexts "module.view.element" with named placeholders and tr_plural; one .po fragment per module with .pot and parity test.
- Reactive repaint only from emit(); cancellation through CancelToken; ProgressSink for stages.
- AccessKit via WidgetInfo/accesskit_node_builder and tests that walk the tree.

#### Anti-patterns present to avoid propagating
- Per-feature static view strings as the only reply routing key; one-editor-per-module Models.
- Ad hoc long-job channels (Backup, Restore, Preview each separate); a single serialized thread for reads and long writes.
- Hand-listed cross-module invalidation in apps (app.rs); module-wide dead_code allows; stale allow reasons.
- Language literals in code (templates/mod.rs:503); radio selector that only mutates memory (app.rs:531).
- 8-argument draw functions and fixed-length arrays that must be edited in several places (i18n FEATURES, Route::ALL).

#### Integration constraints
- Backend calls only via worker Command/Event; PageRequest limit 1..=500 (MAX_PAGE_SIZE), cursor max 512 ASCII bytes, deny_unknown_fields on queries.
- Language: PreferenceAdmin::language/set_language exists in the backend; GUI only reads it at generation 0. Default is It; OS locale must not be read.
- Activation epoch: Feature::invalidate() must keep drafts and fail in-flight saves; any open-record model must honour it and survive restore/retry.
- Canon: docs/canon/ui-design-bible.md C38 (grid), C66 (open-record strip), V43 (guard), C53 (conflict); the CANON GAP comments in grid.rs, routes.rs, settings/issuer.rs (OQ-28) and templates/transfer.rs (OQ-16) are the gaps to revise.
- Release evidence: matrix rows must stay PLANNED/PARTIAL until commands run; idle CPU and accessibility need the native CI job.

#### Tech debt that blocks or complicates the feature
- Blocking: no sort/search/saved-view backend contract (C3); no open-record keying (C2); no language persistence (C1); no generic job executor (C4).
- Complicating: catalog registration boilerplate (I1); invalidation fan-out (I4); worker.rs/acceptance_tests.rs size (I9); module-wide dead-code allows (I3); the demo-era selector and prototype notice in app.rs.

#### Test coverage baseline (counted, not executed)
- 535 #[test] attributes in apps/gui/src (rg count). Jobs 25, invoices 30, widgets 13, shell 18, forms 20, i18n 15, acceptance_tests.rs 12 long flows (keyboard job creation in each workflow mode, dirty-form guard, full invoice cycle by keyboard, Italian and English).
- Covered: stale replies, drafts, guard, conflict compare, catalog parity and placeholders, AccessKit role/name walk, preview debounce/cancel, worker routing with a mock backend.
- Gaps: no test for grid sort/filter/reorder/group/saved views/multi-select (not built); no multi-record or three-draft test; no language-persistence test (C1); no job progress/cancel test for business commands; no idle-CPU measurement; no check that every tr() context in code exists in the catalog (I2); no test for client-locale versus UI-locale independence (FR-I18N-03); no native Windows/Flatpak accessibility run (owner decision 4: record PARTIAL).
- Not verified here: that the 535 tests pass, lint/format state, or the CI status; the author must run scripts/test.sh and report results (verification-workflow).


### migration-import-engine



#### Components and files affected
- New code: `crates/migration/src/**` (decode, mapping, dry-run, stage, reconcile, signoff), `Cargo.toml` (csv, encoding decision, wl-domain, wl-application).
- Ports: `crates/application` (migration staging port, `DatasetOrigin::Imported`, signoff record), `crates/backend-api` (typed `MigrationAdmin`, request/response DTOs, error variants).
- Storage: `crates/persistence/migrations/0007_*.sql`, `migrations.rs` (supported schema, ledger, fingerprint), `staged.rs`, `bulk_load.rs` `MUST_BE_EMPTY`, `export.rs`, `inspection.rs`, `domain/src/summary.rs` and `value_tests.rs`.
- Composition: `crates/backend-local` (new `imports.rs` beside `restores.rs`; tests in `tests/m6_*.rs`), capability registry, CLI/diagnostics adapters.
- Fixtures: new `crates/fixtures/src/to3000/`, new `tests/fixtures/to3000/` (CSV in CP1252 and UTF-16LE, expected JSON), T06 entry in `tests/fixtures/financial/fin_fx_t.json`, `tests/fixtures/README.md`.
- Docs: ARCHITECTURE.md, recovery.en.md/it.md, requirement-test-matrix rows FR-MIG-01/02/03/05 and FIN-FX-T06 (all PLANNED), licence-inventory.md.

#### Patterns to follow
- Stage, verify, review lock, signoff, activate in one transaction; prior dataset retained (restore.rs).
- Typed requests, `UserConfirmed`, `ProgressSink`, `CancelToken` on every long operation.
- Exact decimals (rust_decimal pinned), canonical decimal text in storage, integer minor units for posted money; unknown = `Unavailable` with reason.
- Additive STRICT migrations with CHECK constraints; unknown source codes kept verbatim and shown as needing review (canon 0.6 amendment, V99).
- Hand-written oracles; generator in a separate module; deterministic, no I/O, no floats.
- Italian and English strings equivalent for every report and recovery line.

#### Anti-patterns to avoid
- SQL or financial formulas in adapters or in `wl-migration`; opening a source file for write; parsing MDF/BAK as SQLite.
- Recalculating imported posted totals; coercing NULL to zero or "today"; silent dedup or truncation.
- Importing access policy, mail/FTP credentials or secrets; logging raw cells.
- Hand-maintained table lists copied a third time; computing expected values with the code under test; widening the existing generator and re-pinning hashes without need.

#### Integration constraints
- Dependency direction: domain <- application/backend-api <- persistence <- backend-local; `wl-fixtures` depends on domain only and is consumed by backend-local; `wl-migration` is not yet referenced anywhere.
- `RestoreAdmin`/`StagedRestoreId`, `DatasetOrigin`, `ProfileLock`, `HeldLock`, `PreOperationBackup` (BAK-12), `fin_document_number.origin='legacy'`, `fin_*` schema (invoice, payment, rate snapshot, allocation, `legacy_phantom`), `code_allocation` (internal codes must not collide with preserved source numbers; non-reuse of numbers FIN-T09B).
- Export and archive formats must carry the new tables so independent recovery works without WordLedger (DATA-02, BAK-10).
- Exit codes are fixed (ARCHITECTURE.md): reuse 5 (validation), 6 (stale plan), 8 (staging failure), 9 (confirmation).
- Schema upgrade of older archives (v3, v4, v5 fixtures) must still pass.
- Windows: CP1252/UTF-16 paths and CRLF; Flatpak: any `include_str!` fixture must pass `tests/test_package_sources.py` (M5 carry-over; its INCLUDE regex flags computed `concat!` paths).

#### Tech debt that blocks or complicates
- No provenance schema (C1); no T06 oracle (C2); no encoding crate (I1); `DatasetOrigin` closed enum; `MUST_BE_EMPTY` literal list of 62 statements; `test_package_sources.py` `concat!` failure (carry-over); veraPDF out of scope (not related). Large files (`bulk_load.rs` 2042, `records.rs` 773, `profile.rs` 539 lines): add new code beside them, not in them.
- Owner inputs pending: sanitized 5D dataset (OQ-02, M7) and licence decision; 5D evidence files are outside the repository, so mappings must be derived from the spec text and the DB-0x inventories the owner holds [ASSUMED: owner supplies a column-level synthetic mapping sheet].

#### Test coverage baseline
- `wl-migration`: 0 tests, 0 lines of code. Matrix rows FR-MIG-01/02/03/05 and FIN-FX-T06: PLANNED, no run recorded; MC-04 unchecked.
- Related existing evidence: generator tests (`crates/fixtures/src/tests.rs`), FIN-FX-T01..05, T07..T20 over the real backend (`m4_fin_fx_t.rs`), restore and kill tests (`restore_tests.rs`, `restore_kill_tests.rs`, `m5_backup.rs`), compat tests v3/v4/v5, export round trip (`persistence/tests/export.rs`). These cover staging, activation and FX arithmetic, not decoding, mapping, reconciliation or payload preservation.
- Needed: decode (encoding, locale dates and decimals, NULL vs empty); dry-run is read-only (source bytes hash unchanged); signoff gate blocks activation; idempotent and interrupted retry; opaque payload byte-exact round trip through backup and restore; credentials excluded and skipped items reported; T06 through backup and restore; property tests on decimal parsing; both-language report text check.
- Not verifiable here: Windows native, Flatpak, packaged-install runs; record PARTIAL until CI runs.


### packaging-i18n-ci



#### Components and files that will be affected
- Packaging: packaging/windows/wordledger.iss; packaging/flatpak/*.json and *.desktop (add metainfo, icon placeholders); scripts/package.sh (list_flatpak_sources at lines 40-44; new inputs must be added here).
- CI: .github/workflows/ci.yml (new jobs: flatpak, windows-install-smoke, catalog-completeness, MC-01/MC-02 packaged gates, perf/accessibility scripts); container.yml is unaffected unless tools are added (AGENTS.md: container changes need CONTAINER.md in sync; veraPDF stays out).
- i18n: locales/{it,en}/LC_MESSAGES/fragments/*.po, locales/fragments/*.pot, locales/wordledger.pot, apps/gui/src/i18n/mod.rs (lists at 36-75), locales/README.md.
- Tooling: tests/test_package_sources.py, tests/check_architecture.py (dependency tables, CLI/registry coverage), tests/check_traceability.py + traceability_contract.py (only if new ID formats or CI-job spellings are needed), docs/traceability/{requirement-test-matrix,canon-coverage-matrix,licence-inventory}.md and README.md.
- Canon: docs/canon/ui-design-bible.md (amendment section only), canon-coverage-matrix rows listed in I5.

#### Patterns to follow (and anti-patterns to avoid)
- Follow: one fragment per feature with a unique msgctxt prefix in it, en and pot; `defects()`-style pure checkers with seeded-defect tests; tests named `fr_<area>_<nn>_*`; plain-literal `include_str!` unless I2 is fixed first; fail-closed status words (PASS only with a recorded run and commit).
- Avoid: marking MC rows PASS from unexecuted CI jobs; editing the ratified canon body; adding crates without updating ALLOWED_EXTERNAL and the licence inventory; `concat!` include paths before the staging test understands them; hard-coding "(development)" in shipped names without a not-releasable marker; relying on `msgfmt --check` as a completeness gate.

#### Integration constraints
- Catalog loader: single text domain merged from shared catalog plus fragments; contexts are dotted lower-case names (`is_context`); both languages use plural rule `n != 1`; placeholders are named `{name}`; CLI/MCP machine names and error codes are not localized (locales/README.md).
- Flatpak: offline build with vendored crates and the staged-tree allowlist; four executables (wordledger, -cli, -mcp, -render-worker) installed by name; the desktop file path is fixed in package.sh.
- Windows: Inno Setup built only on native windows-2022, per-user, ISCC located by PATH or `%ProgramFiles(x86)%\Inno Setup 6`; the version comes from the first `version =` in Cargo.toml.
- Traceability: matrix columns and status vocabulary are defined in tests/traceability_contract.py; PASS requires command, recorded commit and evidence; `planned:` cells may name unbuilt tests or CI jobs.
- Architecture: GUI/CLI/MCP depend only on wl-backend-api and wl-backend-local (EXPECTED_INTERNAL); no SQL or money formulas in adapters; render-worker depends on wl-documents only.

#### Tech debt that blocks or complicates the feature
1. test_package_sources.py cannot follow `concat!` (I2); resolve before any macro-generated include or new asset directory.
2. FR-I18N-05 gate is split between a syntax-only CI step and a Rust test without fuzzy/orphan/CLI-MCP coverage (C1).
3. No Flatpak or installer-run CI job exists (C2), so every packaging claim stays PARTIAL; manifests lack metainfo/icon/VC runtime/Italian language (I1).
4. Stale M5 notes: the concat! failure and possibly the CLI command/sample gaps are described as open in docs/traceability/README.md although check_architecture.py currently passes and document_ports.rs already uses literals. Re-verify the 57 missing samples and 4 CLI commands against `check_conformance_samples` and the registry-vs-CLI test before sizing the work (I could not confirm where the "reports them" check lives).
5. Canon numbering ambiguity (OQ-16/28/29) and the ratified-versus-amended status (I5); five canon rows overdue.
6. One FAIL row (NFR-01 500-job batch preview over 2 s) predates M6 and bears on the grid thresholds (OQ-17, assumed).
7. Handwritten fragment registry (I3).

#### Test coverage baseline
- Matrix: 37 PASS, 145 PARTIAL, 67 PLANNED, 1 FAIL (rows of requirement-test-matrix.md). Canon matrix: 81 COVERED, 17 PARTIAL, 33 NO-UI (131 rows).
- Tooling tests exist and pass in CI: tests/test_check_architecture.py (548 lines), tests/test_check_traceability.py (622 lines), test_package_sources.py (1 test, passes now, not run on Windows).
- i18n: 559 messages in the shared catalog plus 18 fragments, en and it line-identical in length (equivalence enforced by test); no Rust test names carry `fr_i18n_01/02/03/05` yet.
- Not evidenced and out of reach here: Flatpak build, installer install/uninstall, physical Windows 11, veraPDF (PDF/A-2u), AccessKit/Narrator/Orca, 200% scaling, frame timing, offline strace (NFR-04/05). Record as PARTIAL with the exact CI job that will produce evidence.
- Open blockers to record, not resolve: licence decision, native Italian review (OQ-17/NFR-06), canon ratification of M6 amendments.


## Per-module detail

See the six `*-review.md` files in this folder.
