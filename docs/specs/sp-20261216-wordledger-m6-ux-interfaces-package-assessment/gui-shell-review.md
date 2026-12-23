# GUI shell review (pre-implementation assessment, M6)

Reviewer: code-reviewer. Scope: apps/gui (app shell, features/, forms/, widgets/, shell/, i18n/, worker, preview_thread, backup*, restore). Method: static read only; no test, lint or build was run, so every coverage figure below is a count from the source, not a result. Branch claude/m6-ux-interfaces-package. Spec FR text: docs/specs/lp-20261207-wordledger-mvp-spec.md lines 229-238. Matrix rows FR-UX-01..05, FR-I18N-01..03, FR-I18N-05 are PLANNED; FR-I18N-04 is PARTIAL (M5 evidence).

## Summary

The GUI has a sound base for M6: a single backend worker thread with tagged requests and stale-reply rejection (RequestTag, Remote, PagedList), a Draft type that keeps input across failed saves, a V43 leave guard, a C53 conflict compare, a gettext-style catalog with a CI-grade parity test, and AccessKit tree tests. It is not yet a grid, saved-view, multi-record or generic-job application. The largest M6 work items (FR-UX-02, -04, -05, FR-I18N-01 persistence) need structural change in widgets/grid.rs, features/mod.rs, shell/mod.rs and worker.rs, not additive feature code. AR-04 is only partly accurate for the current code: GUI code does not call the backend synchronously (all calls go through the command channel), but the channel is serialized and uncancellable, which gives the same user-visible stall.

## Findings

### Critical (blocks a Must requirement as the code stands)

C1. Language choice is never persisted (FR-I18N-01).
- apps/gui/src/app.rs:531-540 is a radio pair that assigns self.language and requests a repaint. No Command variant calls PreferenceAdmin::set_language (worker.rs:118-160; the only "set_language" in apps/gui is the test mock, worker.rs:757). The language is read once at start (app.rs:385-390, Event::Loaded).
- Why it matters: a chosen language is lost on restart, so the Must row cannot pass. Header strings "WordLedger" and app.prototype_notice (app.rs:529-530) show this selector is still the M1 demo screen, not a product settings control.
- Fix: add Command::SetLanguage(RequestTag, Language) handled in worker::execute via PreferenceAdmin; on failure revert self.language and show Failure. Move the selector into the settings module/shell chrome; keep OS locale out of it (Language::default() is It, admin.rs:140, which already satisfies the fresh-install default).

C2. No open-record model: at most one editor per module, one dirty route reported (FR-UX-04).
- features/mod.rs:Features holds one Model per module; jobs::Model (jobs/model.rs:96-117) has a single Editing<JobForm>, single "shown"/"wanted" id and fixed view-name tags ("jobs_record", "jobs_write"). Features::dirty() (mod.rs) returns the first dirty Route only; Shell::guarded is one Option<Route>; Routes is a module stack, not a record stack. Back/leave guard therefore cannot name which of three drafts is dirty.
- Why it matters: three simultaneous records with independent drafts, base revisions and conflict state cannot be built by adding a list of records to the existing Model without breaking the single-valued Tags view strings (RequestTag.view is &'static str, so replies cannot be routed to record N).
- Fix: introduce a shell-level OpenRecords collection (key: kind + id + profile epoch, per canon line 193 of docs/canon/ui-design-bible.md) owning one Editing<F> per entry; extend RequestTag with an owner key (u64) instead of a per-feature static string; change Features::dirty() to return all dirty keys and make Guard::Question name one. Do this once, before any new editor, and migrate jobs and invoices first (the two spec-named editors).

C3. No sort, filter, reorder, resize, grouping, saved views or global search anywhere, and the backend contract has none (FR-UX-02).
- widgets/grid.rs:1-5 documents this ("the backend fixes the order"). Column has only title, width, numeric; the grid takes closures and returns Select/Open/More. Query types (backend-api/src/query.rs: JobQuery, InvoiceQuery) have client/status filters only and keyset paging by an opaque Cursor; no sort key, no text search, no date range, no saved-view type exists in crates/backend-api.
- Why it matters: the grid cannot be completed in apps/gui alone. A sort key changes the cursor semantics (cursor must bind to the sort and filter, or paging breaks silently when either changes). AGENTS.md forbids SQL/formulas in adapters, so sorting cannot be done client-side beyond loaded rows, and the footer rule "loaded count never presented as total" (grid.rs footer) forbids faking it.
- Fix: the wave order in decision (1) must put the typed ListQuery {sort, filters, search, date_range} and SavedView backend contract before the grid UI. Bind Cursor to a hash of (sort, filter); PagedList::refresh must be called on any query change (it already resets state). Persist saved views and column layout through the backend, not a GUI file (source-independent recovery; backup must include them).

C4. No generic long-operation executor, progress or cancellation for business commands (FR-UX-05).
- worker.rs: business commands run inline on the one serialized thread (execute, worker.rs ~430-520). ProgressSink and CancelToken exist only for startup upgrade, backup, restore and the preview thread (preview_thread.rs) and the second "lane" for file/template/document calls. A batch commit (up to 500 items, REVOCATION_WAIT 120 s, worker.rs:15) blocks every later command, including reads of the open grid.
- Why it matters: FR-UX-05 requires progress, cancellation and repaint-on-completion for expensive operations; today only those four ad hoc paths have them and each re-implements its own Event/Request pair (Backup, Restore, Progress{generation}, Preview+CancelPreview).
- Fix: one Job registry in worker.rs (JobId, kind, stage, CancelToken, state) with Event::JobProgress/JobDone and Command::CancelJob(JobId); route batch, rescan, export/import, report and the new TO3000 import through it; keep reads on a separate lane so a long write never blocks paging. Existing ad hoc paths can migrate later, but must not be copied for the new import and export features.

### Important

I1. Catalog registration is shotgun surgery and a hidden M6 cost (FR-I18N-02/05).
- i18n/mod.rs:17-80: FEATURES array (length 18, a const generic in two array types), 19 include_str! lines per language, plus a .pot template per fragment checked by tests. Each new M6 module (dashboard, calendar, knowledgebase, time tracking, import/export, MCP proposals review) needs edits in three places in this file and in the parity test set. Note FEATURES lists 18 names while the arrays hold 19 files (shared catalog + 18); adding one off-by-one produces a compile error only, which is fine, but is easy to get wrong.
- Fix: generate the arrays with a macro: fragments!["shell", "clients", ...] expanding to both language arrays and the test Set list from one name list.

I2. Missing-translation behaviour fails open in release (FR-I18N-05: "a missing application string is a release defect").
- Catalog::form (i18n/mod.rs) returns the context key when missing; Catalog::new falls back to English for an empty Italian msgstr. The parity test (i18n/mod.rs tests, 15 tests) catches this at build time only if a context is in both catalogs; a context used in code but absent from both is not detected.
- Fix: add a test (or build-time scan with rg over tr("...") literals) that every context string used in apps/gui/src exists in the English catalog. Contexts built at run time (concatenation) must be banned; Failure::message and field_reason_context map by match, which is correct.

I3. Blanket dead-code suppression hides unfinished wiring (clean-code: no dead code).
- main.rs:10-29 allows dead_code/unused_imports on features, forms, preview_thread, shell, widgets; worker.rs:118 allows it on Command with a stale reason ("no feature has a request to send yet"); widgets/mod.rs:4 likewise. With M6 adding many modules these allows will mask unreachable views (the exact failure of AR-04 "no grid").
- Fix: remove the module-level allows now and let the compiler list what is unused; delete or wire each item before M6 adds more. Track the stale-reason comments as part of the wave-1 clean-up.

I4. Cross-module invalidation is hand-written per event (app.rs:~262-340, Event::CreditNotes/Payments/Refunds/Batch).
- Each write event lists which other lists to invalidate (features.invoices.list.invalidate(), jobs.record.invalidate(), ...). Adding calendar, time tracking, expenses or imports means touching every handler, and a miss shows stale balances.
- Fix: introduce a typed Change event (Changed{kinds: RecordKinds}) emitted by the worker per write, and let each Model declare which kinds it depends on; apps/gui only routes it. Do before OTHER-01..06 modules land.

I5. Hard-coded user-facing strings remain: ui.heading("WordLedger") and window title (app.rs:529, main.rs:~55) are brand names and acceptable; the real defects are Italian/English literals built in code: features/templates/mod.rs:503-504 ("(copia)"/"(copy)") and format! compositions in templates/editor.rs:768 and transfer.rs:152. FR-I18N-02 says no user-facing literal outside catalogs.
- Fix: move the suffix to catalog contexts with a {name} placeholder; keep paths/line numbers as arguments.

I6. Locale handling is not centralised (FR-I18N-03). Locale/decimal/timezone terms occur in clients, templates/defaults, documents/stages and widgets/amount.rs separately; there is no single UI-boundary formatter type. The spec requires interface language, regional formats, client document locale, currency and timezone to be independent.
- Fix: one formats module (RegionalFormat, parse and display only) owned by widgets/ with property tests for independence of the five settings; amounts must stay exact decimals (widgets/amount.rs already parses into strings; keep it that way).

I7. AccessKit coverage is test-gated but the grid is thin (FR-UX-01). Grid rows expose WidgetInfo::selected with a joined cell string (grid.rs:147-150): a screen reader gets one flat label, no column headers, no row/column indices, no sort state. Sorting/reordering/multi-select (FR-UX-02) will need Role::Table/Row/Cell semantics via ctx.accesskit_node_builder (already used in widgets/scroll.rs:81). Keyboard: grid has Enter/click only; no arrow/Home/End/PageUp/PageDown navigation, no Ctrl+A or multi-select keys (canon lines 229-232).
- Fix: build the keyboard model and semantics before the visual features; extend the existing widgets_tests/acceptance_tests AccessKit walkers to assert roles and names for grid headers and rows.

I8. Idle CPU is unmeasured (FR-UX-05). No code requests repaint in a loop (good: reactive mode; repaint only from emit and a few request_repaint calls) but worker.rs has a 60 s CHECK_EVERY timer and no test or script measures idle wake-ups. Add a frame-count or wake-up probe in the native CI job; record PARTIAL until it has run (owner decision 4).

I9. worker.rs is 1351 lines with Command/Event enums that every module extends (and acceptance_tests.rs is 2112 lines). Adding about 8 modules grows both enums by 8+ variants and the execute match each. Prefer a trait object per module (Handler registered once) before the enum reaches 30 variants; otherwise accept and split file by module group.

### Suggestions

S1. Route/Routes::ALL (shell/routes.rs) is a fixed [Self; 19] array with an unlisted Documents entry; derive it with a macro or strum-like helper so a new route cannot be forgotten in title()/get()/ALL (three match sites).
S2. Grid::show takes 8 positional arguments (#[allow(clippy::too_many_arguments)], grid.rs:69). Replace with a GridSpec builder before adding sort/reorder state; this is the natural place for column ids and widths that saved views need to persist.
S3. Previews (preview_thread.rs) has a debounce-and-cancel design worth reusing as the generic latest-wins executor for search-as-you-type in the new global search.
S4. app.rs holds Overlay/startup/backup state next to the ready shell (App has 14 fields); split ReadyWindow out of App when open-record state is added, to keep App from becoming the next god object.

## What was done well

- Stale-reply safety is systematic: RequestTag {view, seq}, Remote::accept and PagedList::accept drop late replies, and failures are never shown as an empty list (Panel::Error vs NoData vs NoMatches). This is the right foundation for paged grids and concurrent records.
- Draft<T> keeps typed input on failure, records one in-flight copy, maps backend Validation errors to FieldId and focus, and the leave guard refuses Enter-to-discard; unit-tested (forms/draft.rs, shell_tests.rs). Conflict handling never forces a save (C53).
- Catalog parity tests check msgid equality, placeholder sets, plural counts and empty msgstr across it/en/pot for every fragment, and AccessKit-tree walkers (widgets_tests.rs, shell_tests.rs, acceptance_tests.rs) assert that every focusable node has a role and name; real keyboard-only acceptance flows exist (acceptance_tests.rs:952, 1900).

**Verdict: REQUEST CHANGES** for the plan as a start state: C1 to C4 must be designed into wave 1 and wave 3 of the plan before feature code; none is a defect of merged work, they are unbuilt Must requirements. Not an assessment of any diff.

## Spec Inputs

### Components and files affected
- apps/gui/src/widgets/grid.rs (rewrite to a state-bearing GridView: sort, filter, column layout, grouping, multi-select, keyboard), widgets/paged.rs (query-bound cursor), widgets/metrics.rs, widgets/picker.rs.
- apps/gui/src/features/mod.rs (Feature trait, Features, dirty()), shell/mod.rs, shell/guard.rs, shell/routes.rs (open-record strip C66, guard naming one record), features/jobs/* and features/invoices/* (editors on the new OpenRecords model), forms/draft.rs, forms/flow.rs, widgets/conflict.rs.
- apps/gui/src/worker.rs (Command/Event, Job registry, SetLanguage, lanes), app.rs (language control, event routing, invalidation), main_view.rs (demo leftovers), preview_thread.rs (reuse pattern), backup_worker.rs/restore.rs (migrate to Job later).
- apps/gui/src/i18n/mod.rs and locales/{it,en}/LC_MESSAGES/** (new fragments for dashboard, calendar, knowledgebase, time, import/export, proposals); new module folders under features/ for OTHER-01..06.
- Outside the module but required first: crates/backend-api/src/query.rs (ListQuery sort/search/date), a SavedView and column-layout contract plus persistence and backup coverage, and a PreferenceAdmin write path used by the GUI.

### Patterns to follow
- Tagged request/reply with latest-wins acceptance; views return Intents, models turn them into Commands (jobs/model.rs Intent); views contain no SQL or formulas.
- Draft<T> plus Editing<F> with typed FieldError focus; guard and conflict dialogs reuse dialog.rs/conflict.rs.
- Catalog contexts "module.view.element" with named placeholders and tr_plural; one .po fragment per module with .pot and parity test.
- Reactive repaint only from emit(); cancellation through CancelToken; ProgressSink for stages.
- AccessKit via WidgetInfo/accesskit_node_builder and tests that walk the tree.

### Anti-patterns present to avoid propagating
- Per-feature static view strings as the only reply routing key; one-editor-per-module Models.
- Ad hoc long-job channels (Backup, Restore, Preview each separate); a single serialized thread for reads and long writes.
- Hand-listed cross-module invalidation in apps (app.rs); module-wide dead_code allows; stale allow reasons.
- Language literals in code (templates/mod.rs:503); radio selector that only mutates memory (app.rs:531).
- 8-argument draw functions and fixed-length arrays that must be edited in several places (i18n FEATURES, Route::ALL).

### Integration constraints
- Backend calls only via worker Command/Event; PageRequest limit 1..=500 (MAX_PAGE_SIZE), cursor max 512 ASCII bytes, deny_unknown_fields on queries.
- Language: PreferenceAdmin::language/set_language exists in the backend; GUI only reads it at generation 0. Default is It; OS locale must not be read.
- Activation epoch: Feature::invalidate() must keep drafts and fail in-flight saves; any open-record model must honour it and survive restore/retry.
- Canon: docs/canon/ui-design-bible.md C38 (grid), C66 (open-record strip), V43 (guard), C53 (conflict); the CANON GAP comments in grid.rs, routes.rs, settings/issuer.rs (OQ-28) and templates/transfer.rs (OQ-16) are the gaps to revise.
- Release evidence: matrix rows must stay PLANNED/PARTIAL until commands run; idle CPU and accessibility need the native CI job.

### Tech debt that blocks or complicates the feature
- Blocking: no sort/search/saved-view backend contract (C3); no open-record keying (C2); no language persistence (C1); no generic job executor (C4).
- Complicating: catalog registration boilerplate (I1); invalidation fan-out (I4); worker.rs/acceptance_tests.rs size (I9); module-wide dead-code allows (I3); the demo-era selector and prototype notice in app.rs.

### Test coverage baseline (counted, not executed)
- 535 #[test] attributes in apps/gui/src (rg count). Jobs 25, invoices 30, widgets 13, shell 18, forms 20, i18n 15, acceptance_tests.rs 12 long flows (keyboard job creation in each workflow mode, dirty-form guard, full invoice cycle by keyboard, Italian and English).
- Covered: stale replies, drafts, guard, conflict compare, catalog parity and placeholders, AccessKit role/name walk, preview debounce/cancel, worker routing with a mock backend.
- Gaps: no test for grid sort/filter/reorder/group/saved views/multi-select (not built); no multi-record or three-draft test; no language-persistence test (C1); no job progress/cancel test for business commands; no idle-CPU measurement; no check that every tr() context in code exists in the catalog (I2); no test for client-locale versus UI-locale independence (FR-I18N-03); no native Windows/Flatpak accessibility run (owner decision 4: record PARTIAL).
- Not verified here: that the 535 tests pass, lint/format state, or the CI status; the author must run scripts/test.sh and report results (verification-workflow).
