# Plan A item (1): global search never returns results

Scope: static analysis of main 97633ff. Nothing built or run; no source modified. Security scanners not run (not relevant to this functional defect).

## Root cause (confirmed)

No production code ever builds the index.

- `SearchService::ready` (crates/application/src/search/service.rs:128) returns `SearchIndexRebuilding` when `<dataset>/derived/search.sqlite` is missing, unfinished, of another format or instance, ahead of the audit trail, or more than 20,000 entries behind.
- Only `SearchService::rebuild` (service.rs:96) creates it. Its one route is `SearchAdmin::rebuild_search_index` on `GuiBackend` (crates/backend-local/src/business/mod.rs).
- apps/gui never calls it: `search::worker::Request` has only `Search`, and `handle` discards the `SearchAdmin` argument (apps/gui/src/features/search/worker.rs:31).
- On the error the model only sets `awaiting_rebuild` and waits for `invalidate()` (mod.rs:196-231). `invalidate()` is reached by `stale::mark` for `SearchRebuild` (executor/invalidation.rs:296), an event nothing emits, so the wait never ends. Retry and typing repeat the same error.
- The contract was split and the GUI half was never written: the service doc says "the composition runs rebuild as an executor job", and `BackendError::SearchIndexRebuilding` is documented as "a rebuild was started", which is false.

## Who should rebuild, and when

The GUI (owner). `search.rebuild` is Maintenance and Hidden for CLI and MCP (registry.rs); a query must not rebuild inside itself (service.rs header).

Recommended trigger: **reactive**, in `search::Model`, when a search answers `SearchIndexRebuilding`. One trigger covers fresh profile, restore, migration activation, upgrade, format bump, corrupt file and the 20,000 lag. A trigger at dataset-ready is optional, adds startup work and still needs the reactive one. No adapter SQL or backend API change is needed.

Traps for the implementer:

1. `stale::mark` skips the writer (executor/stale.rs:63). Reporting the rebuild as written by `Module::Search` would do nothing. Let `Model::apply` handle the `Rebuilt` reply and re-send the query itself.
2. `apply` drops every tag but `pending`. Keep a separate rebuild tag; a new query must not orphan the rebuild reply.
3. `edit()` and `reset()` clear `awaiting_rebuild`. Use a separate "rebuild in flight" flag they do not clear, so typing cannot queue a second rebuild.
4. Loop guard: at most one automatic rebuild per user-initiated query. If the retry still answers Rebuilding, or the rebuild fails, show the error with Retry (Retry may start one more rebuild).
5. `Features::invalidate` (worker lost, dataset change) must reset the in-flight flag, or a lost reply leaves it stuck.
6. Lane: `is_read` must answer false for the rebuild (write lane, one thread, serialises rebuilds). Cost: user saves queue behind it. A read-lane rebuild avoids that (the final `catch_up` picks up concurrent writes) but then the single-flight flag is the only protection, with 2 read threads. Prefer the write lane.

## Progress and failure handling

- `GuiBackend` ignores the `ProgressSink` and the source has no total: show indeterminate progress with a stage label (bible 4.5, C48), no percentage.
- Pass `JobContext::cancel()` through to the rebuild. `search::worker::handle` takes no context today, and a fresh `CancelToken` would make window close wait for the whole scan (`Executor` drop cancels registered tokens, then joins). A cancelled rebuild stays `ready=0` and is redone next time, which is safe.
- A Cancel button is not required for correctness.
- Failure: show the mapped error, not "is being rebuilt". New or changed strings need Italian and English parity.
- While it runs, further queries answer Rebuilding (state `Building`): keep showing the progress state, not the error.

## Why the tests miss it

- `fr_ux_02_global_search_rebuilding_notice_retries_once` (search_tests.rs:238) injects the error and then calls `invalidate()` by hand, simulating a completion production never produces. It never asserts that a rebuild command is sent.
- GUI tests use `MockBackend` or a forwarding runner; none runs the GUI against a real backend over a missing index.
- Backend tests call rebuild themselves (crates/backend-local/tests/m6_search.rs:73, support/samples/search.rs "the owner rebuilds the index").
- `fr_other_01_local_stub` asserts the Rebuilding answer as the expected end state.

Tests to add: (a) Rebuilding reply sends exactly one Rebuild command on the write lane; (b) Rebuilt Ok re-sends the latest text, Err shows the error, no loop; (c) typing during a rebuild queues no second one; (d) integration through the executor runner with a real `GuiBackend` on a fresh dataset: create a client, search, get the hit; (e) article body and contact cases below.

## Related latent bugs

[HIGH] BUG-001: knowledgebase article text is never indexed (confirmed)
File: crates/backend-local/src/search_index.rs:29. Category: logic-error.
Evidence: `SqliteSearchSource::new(database, None)`; `ArticleText` has no implementation outside tests.
Trigger: save an article whose body holds a unique word, search it: no hit, even after a rebuild. Violates FR-OTHER-01 and V39 ("Markdown article text"). It will surface as soon as item (1) is fixed. Small backend change.

[MEDIUM] BUG-002: an invoice hit can open an empty list (confirmed by reading)
File: apps/gui/src/features/search/open.rs (Invoice arm); crates/persistence/src/repo/finance/invoices.rs:159.
Evidence: the hit is opened by filtering the grid with the search text, but `LIST_SEARCH` is `number_text, code, client_name`; the index also matches `notes`.
Trigger: search a word found only in an invoice's notes, click the hit: no rows.

[MEDIUM] BUG-003: an article hit only navigates to Knowledge (confirmed)
File: apps/gui/src/features/search/open.rs:65, `_ => {}`. The article is not opened although the hit carries its id.

[LOW] BUG-004: CLI and MCP search fail until the GUI has built the index, and after every dataset replacement until the GUI searches again (by design of the Hidden rebuild). The error text promises a rebuild that nobody starts. A GUI trigger at dataset-ready would narrow this; owner decision.

[LOW] BUG-005: open search results are not dropped by record writes (confirmed). Only `SearchRebuild` invalidates `Module::Search` (invalidation.rs:119), and `reopen()` re-reads only from `Idle`, so an edited or voided record can be shown with old text until the query changes. Relates to item (6).

[MEDIUM, unconfirmed] BUG-006: `SqliteSearchIndex::reset` deletes the index files with no coordination (index.rs:117, 198). Read threads (`catch_up` writes the index) or a CLI/MCP process may hold them; on Windows the delete can fail with a storage error, on Linux an in-flight writer may write to an unlinked file. Needs a concurrency test once a rebuild trigger exists.

[LOW, scope question] BUG-007: contacts produce no search document (crates/persistence/src/search/source.rs `client_documents`). V39 says "structured records"; confirm whether contacts are meant.

Not verified: behaviour of a rebuild running while a restore is activated; whether backups exclude `derived/`.

## Spec Inputs

**Root cause (confirmed):** the GUI has no request, job or completion for `SearchAdmin::rebuild_search_index`; the index is never created and the model waits for an invalidation nothing emits.

**Affected files**
- apps/gui/src/features/search/worker.rs: `Rebuild` request, `Rebuilt` reply, use the owner side, `is_read` false, cancel token.
- apps/gui/src/features/search/mod.rs and view.rs: single-flight trigger, loop guard, progress and failure states.
- apps/gui/src/executor/business.rs: pass the job context/cancel to the search handler.
- apps/gui/src/i18n: any new strings, IT and EN.
- apps/gui/src/features/search/search_tests.rs and an integration test with a real backend.
- Follow-ups: crates/backend-local/src/search_index.rs plus an `ArticleText` implementation (BUG-001); search/open.rs (BUG-002, BUG-003).

**Related latent bugs:** BUG-001 to BUG-007 above. BUG-001 should be in Plan A, since search is otherwise still incomplete against its requirement; 002 and 003 are cheap to include.

**Constraints**
- AGENTS.md: no SQL or financial formulas in the UI, CLI or MCP adapters; typed backend requests; fail-closed; no arbitrary filesystem access; IT/EN parity; synthetic fixtures; record real test results.
- tests/check_architecture.py: SQLite only in `wl-authorization` and `wl-persistence`, so the GUI gets no rusqlite dependency; index handling stays behind `SearchAdmin`. An `ArticleText` implementation belongs in the composition or persistence side, reading only under the Business root.
- Keep `search.rebuild` Hidden for CLI and MCP (registry and conformance tests pin it); do not make queries rebuild inline.
- Canon 0.8 amendments treated as binding; Plan B layout work excluded.
