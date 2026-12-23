# M3 pre-implementation assessment: GUI, design system, UI canon

**Summary:** The startup, backup and restore code follows a sound pattern: pure state machines, a catalog-driven view model and one worker that owns the backend. It contains no business UI layer. There is no navigation shell, grid, form, picker, draft, theme or list query, so M3 builds the GUI foundation as well as the screens. This was a static review with no tests or lint run, and canon views V58, V59 and V62 were not read in detail.

## Findings

### Critical (resolve in the spec before implementation)

**C1. The M2 query contract was never defined.**
- **Where:** `crates/backend-api/src/lib.rs:38-41`. `Backend` has only `read_demo` and `increment_demo`.
- **Issue:** The LP plan (AR-04, line 80) and LP spec (line 387) say M2 fixes the query contract and M6 delivers the async executor and paged grid. I found no page, cursor or sort type in `crates/`, and no mention in the archived M2 spec or plan.
- **Why it matters:** M3 lists (V01, V05, V10, V12, V15, V33) and pickers would invent unbounded `Vec` reads that M6 has to replace.
- **Fix:** Define it in M3. Suggested shape, to be confirmed by the architect:
  - `ListQuery { filters, search, sort: Vec<(ColumnId, Dir)>, cursor, limit }` with typed enums and a capped limit.
  - `Page<T> { rows, next, total }` with a stable ID tie-break.
  - One contract shared by GUI, CLI and MCP. Record that the grid widget and executor stay in M6, or move that line explicitly.

**C2. The error contract cannot support business forms.**
- **Where:** `crates/backend-api/src/error.rs:93`, `apps/gui/src/messages.rs`.
- **Issue:** `BackendError` has `InvalidValue` but no field identity, not-found, referenced or archived, workflow-mode violation, client mismatch, already-converted or duplicate-key reason.
- **Why it matters:** Canon 4.2 requires field-level messages and first-invalid focus. FR-WF-02, WF-04 and CRM-02 need distinct refusals.
- **Fix:** Add payload-free codes such as `Validation { field: FieldId, reason: RuleCode }`. Update `backend_context`, the CLI `exit_code` (`apps/cli/src/main.rs:42`), `EVERY_BACKEND_ERROR` and both catalogs together.

**C3. Drafts would be lost silently.**
- **Where:** `apps/gui/src/app.rs:94-118` (`retry`), `:225-245` (`guard_close`).
- **Issue:** The close guard asks only startup, backup and restore. `retry` resets the whole window state, and the existing counter and policy "Retry" buttons call it.
- **Why it matters:** Once editors exist, closing the window or retrying discards a job draft. Canon 4.1 and V43 require a dirty guard.
- **Fix:** Give each editor a pure draft with `is_dirty()`. Consult it in `guard_close`, on navigation, on overlay open and in `retry`. Offer Keep editing, Save and continue, Discard.

**C4. The GUI cannot turn typed input into exact values.**
- **Where:** `crates/domain/src/decimal.rs:50-56`, `tests/check_architecture.py:11`.
- **Issue:** `ExactDecimal::parse` rejects trailing fraction zeros, so `1.50` fails. It is a canonical parser, not an input parser. The GUI may not depend on `wl-domain`, and `backend-api` does not re-export `Money` or `Quantity`.
- **Why it matters:** Italian users type `1.500,50`. Canon 4.2 requires locale-aware parsing that preserves the typed text.
- **Fix:** Put one locale-aware normalizer behind the typed API, in the application or domain layer, with GUI and CLI sending strings plus an explicit locale. Return C2 field errors. Totals come from a backend preview operation.

### Important

**I1. Storage for unit prices and M3 entities is insufficient** (the persistence reviewer should confirm).
- **Where:** `crates/persistence/migrations/0003_core_audit.sql:7-24`.
- **Issue:** `client` and `job` are minimal stubs. There are no contact, prospect, project, quote, service, unit or price tables. `unit_price_minor INTEGER` cannot hold a sub-cent rate such as EUR 0.085 per word.
- **Fix:** Decide unit-price precision (a decimal rate string versus minor units) before designing V10, V11 and V17. I did not find a product requirement that settles it.

**I2. The capability model has only `Read` and `Write`.**
- **Where:** `crates/domain/src/lib.rs:74-87`.
- **Issue:** FR-ARCH-02 needs eight capabilities plus interface and field allowlists. The GUI caller bypasses the gate (`crates/backend-local/src/lib.rs`, `CallerGate`).
- **Fix:** Design the registry first. GUI DTOs are the full set, and external projections are filtered. The GUI must not infer eligibility from mode. It renders backend-reported `eligible_actions`.

**I3. The worker protocol will not scale to many screens.**
- **Where:** `apps/gui/src/worker.rs:44-95, 298-308`.
- **Issue:** It has flat `Command` and `Event` enums, one `Snapshot` re-read after every write, one `Busy` slot and a `generation` used only for startup. Commands run serially, and copy-aside and restore block the queue.
- **Fix:** Nest per feature, as `Command::Backup(Request)` already does: `Command::Jobs(jobs::Request)`. Tag each query with `view_id` and `request_seq` and drop stale replies (canon 8.3). Reload only the affected view. Do not extend `Snapshot`.

**I4. There is no design system, and there is no shell.**
- **Where:** `crates/design-system/src/lib.rs` (two comment lines), `apps/gui/src/main.rs:44-45`, `app.rs:300-400`.
- **Issue:** No theme or `ColorRole` is applied. The window is 560x520 with a 360x320 minimum, while canon 3.1 assumes a shell from 900 upward. Navigation is two `selectable_value` tabs. I found no keyboard shortcuts. `ACTION_HEIGHT` and `SECTION_GAP` are redeclared per view.
- **Fix:** Build first, in this order:
  - Theme tokens (canon 2.2-2.4).
  - Shell with sidebar and route stack.
  - `LabeledTextField`, `EntityPicker` (C19), `CommitBar` (C31), `DataGrid` (C38-C42) and state panels (C47, C48).

**I5. Dependency rules block the obvious moves.**
- **Where:** `tests/check_architecture.py:11, 24, 39-40`.
- **Issue:** `wordledger` may use only `backend-api`, `backend-local`, `eframe` and `wgpu`. `wl-design-system` may have no dependencies.
- **Fix:** If widgets go in `wl-design-system`, update `EXPECTED_INTERNAL` and add `ALLOWED_EXTERNAL["wl-design-system"] = {"eframe"}` with its self-test. Keep it free of backend types. Prefer `egui::ScrollArea::show_rows` for virtualization. `egui_extras` would also need allowlist, lockfile, container crate-seed and Flatpak vendor changes.

**I6. The i18n scanner constrains code and does not cover new locations.**
- **Where:** `apps/gui/src/i18n/mod.rs:249-274`.
- **Issue:** Every lower-case dotted string literal in GUI production code must be a catalog key, so column IDs such as `"job.deadline"` fail the parity test. Only `apps/gui/src` is scanned, and scanning stops at the first `#[cfg(test)]` in a file.
- **Fix:** Use enums for column, field and view IDs, or use catalog keys as their labels. Extend the scan to `design-system` if it gains strings. Keep strings out of it where possible.

**I7. There is no date, number or money display formatting.**
- **Where:** `apps/gui/src/view_model.rs:160, 405-413` show RFC 3339 and raw integers.
- **Issue:** M3 grids need localized dates, decimal commas and currency. `to_rfc3339` is UTC only.
- **Fix:** Add one formatting module keyed by `Language`. Decide the local-timezone and DST source (canon 4.2) in the spec, since it may need a `wl-platform` port.

**I8. Canon coverage is incomplete for M3.**
- **Where:** `docs/canon/ui-design-bible.md`.
- **Issue:** V35 is read-only and changes mode only through V75, which the task's view list omits. New job (V03) depends on V41 (rate choice), V43, V73 (conflict) and V109 (membership change). Clients also need V06, V52 and V78. The V07 and V35 images predate 0.6.
- **Fix:** List the in-scope views explicitly in the spec, with a minimum set for MC-01. State which of V02/V04, V08/V09, V92 and V94 are deferred. Treat canon text as authoritative over images.

### Suggestion

- **S1.** `app.rs` (480 lines) already mixes worker lifecycle, routing and drawing. Add one module group per feature, `jobs/{model,view,worker}.rs`, rather than more `impl App` blocks as in `main_view.rs`.
- **S2.** `backend-api` is not in `FLOAT_FREE_CRATES` (`check_architecture.py`). Add it, because it will carry money DTOs.
- **S3.** Replace the demo counter screen with the shell, but keep the policy controls. MC-02 depends on them.
- **S4.** A full `FakeOwner` must implement every trait (`worker.rs` tests). Put M3 operations in per-feature traits to keep fakes small. FR-ARCH-06 also asks for a mock backend.

## What was done well

- The state machines in `startup.rs` and `view_model.rs` are pure and tested without widgets. This is the pattern to copy.
- Headless `egui::Context` tests in `startup_view.rs` and `backup_view.rs` prove Tab order and that Enter never triggers risky actions.
- The catalog parity test (equivalence, placeholders, template and code usage) plus `msgfmt` in CI is a strong guard for NFR-06.

## Verdict

**REQUEST CHANGES** to the M3 scope before implementation: C1-C4 need spec decisions. These are readiness gaps, not defects in shipped M2 behaviour.

## Spec Inputs

**Affected components and files**
- `apps/gui/src/`: `app.rs`, `main.rs`, `main_view.rs`, `worker.rs`, `messages.rs`, `i18n/mod.rs`, plus new feature modules.
- `crates/design-system/`.
- `crates/backend-api/src/` and `crates/backend-local/src/lib.rs`.
- `locales/wordledger.pot` and both `.po` files.
- `tests/check_architecture.py` and `tests/test_check_architecture.py`.

**Patterns to follow**
- Pure state or model, then a view that returns an intent, then `App` sends a `Command`, then an `Event` updates state.
- No backend calls in view code.
- Nested per-feature request and event enums.
- Optimistic `expected_revision` on every write.
- `tr`, `tr_args` and `tr_plural` with `msgctxt` keys.
- `labelled_by` on every field.
- Safe action focused first.
- Mark unspecified UI with `// CANON GAP:`.

**Integration constraints**
- The GUI depends only on `backend-api` and `backend-local`. No SQL, formulas or totals in the GUI.
- `backend-api` stays pure and serde-friendly. Amounts and quantities cross as strings or minor units with currency.
- Revisions embed the restore epoch, so drop cached pages and drafts after restore activation.
- Caller identity is never a request field.
- Unknown stored codes render read-only as needs-review (C29, C40), and saves must not rewrite them.
- MC-01 needs identical DTOs and projections for GUI and CLI, including notes, timeline and price snapshot.

**Blocking tech debt**
- No query or paging contract (C1).
- No field-level or business error codes (C2).
- No dirty guard (C3).
- No localized input parsing (C4).
- Stub schema and price precision (I1).
- Two-value capability model (I2).
- No shell or widgets (I4).

**Test coverage baseline**
- GUI tests cover startup, view model, worker, backup, restore, i18n and messages, plus headless focus tests for startup and backup screens.
- `app.rs`, `main_view.rs` and `backup_worker.rs` have no `#[test]` in their own files. `backup_worker.rs` may be exercised through `worker.rs`.
- No tests exist for grids, pickers, forms, shortcuts, dirty guard, 150-200% scaling or the AccessKit tree. I found no `egui_kittest`.
- M3 should add:
  - Pure draft and grid-state tests.
  - Stale-reply tests.
  - A keyboard-only job-creation path in each of the three modes.
  - Italian and English rendering at 900x640.
  - A GUI-to-CLI parity test for MC-01.
