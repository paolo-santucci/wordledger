# Consolidated assessment inputs - Plan B (ui-canon-compliance)

Branch ui/plan-b-canon-compliance (stacked on PR 18, HEAD 22e3d4e). Static reviews, nothing run. Per-module reports sit beside this file.

## Cross-module findings
- Selected row is nearly invisible in the canon grid (gamma_multiply(0.4) of Selection at ~1.2:1): fix before migrating any list (grid-lists C1).
- Only Jobs and Invoices use the canon grid; 21 call sites in 20 files use the legacy index-based grid. GridModel is bound to GridQuery/ListQuery with sort keys that exist only for Job and Invoice: owner decision needed (query-free core recommended).
- Key handling is scattered over six files; Ctrl+N does not exist; Ctrl+K and Ctrl+Shift+F exist but plain Ctrl+F (local search) does not; navigation keys (Alt+Left, Ctrl+W, Esc drawer) ignore open modals. A single shortcut registry gated by form::modal_open is recommended.
- Preferences exist only as the last group of Settings; theme has no model or storage.
- "Lavoro" rename: bible glossary (section 13) says Job=Incarico and must be amended (0.9) first; the catalogs mix Commessa/Incarico/Lavoro; "lavoro" already appears in Note di lavoro, Stato del lavoro, Modalita di lavoro; CLI and MCP contain no Italian (English identifiers stay language-neutral).
- Issued-invoice actions: backend supports record payment and credit note; GUI needs a parameterised start (refund_asked hand-off pattern); the Void blocker flag currently disables the whole action row.
- Layout: pages and record views shrink to content width (nested default auto_shrink ScrollAreas); the acceptance harness only checks x-overflow at 900x640 on about 14 of 27 routes; no shared 900x640/1440x900 harness.

## grid-lists-review.md

## Spec Inputs

### Components and files affected
- Grid core, `apps/gui/src/widgets/grid/`: `view.rs` (selected state, check, focus, row navigation, split), `model.rs` (query-free core or `NoSort`), `selection.rs` (add `only()`), `header.rs`, `mod.rs` (remove `mod legacy; pub use legacy::*`), delete `legacy.rs`. Tests: `view_tests.rs`, `model_tests.rs`, `widgets/widgets_tests.rs` (lines 10, 150, 209).
- Legacy call sites to migrate (20 files, 21 calls): `features/` accounts/view.rs (3 tables, lines 300, 671 and one more), batch/view.rs:276 (3 tables, read-only), catalog/view.rs:218, clients/view.rs:205, clients/view_record.rs:240,343 (scoped), credit_notes/view.rs:255, files/browse.rs:316, payments/view.rs:202, prices/view.rs:266, projects/view.rs:177, projects/view_record.rs:271 (scoped), proposals/view.rs:64, quotes/view.rs:193, rates/view.rs:148, refunds/view.rs:187, settings/numbering.rs:735, settings/view.rs:472, templates/catalogue.rs:188, templates/history.rs:119, templates/legacy.rs:195. Already canon: jobs, invoices.
- Models holding `selected: Option<usize>`: clients, prices, proposals, payments, refunds, quotes, catalog, rates, projects, credit_notes, accounts, templates, files (check each `model.rs` for `Intent::Select(usize)`).
- Shell and metrics: `widgets/metrics.rs`, `crates/design-system/src/lib.rs` (if a `SelectionMarker` token or on-selection role is added; Selection role stays at C-roles in bible 2.1 line 104), `widgets/palette.rs` (focus).
- Locales: `locales/fragments/shell.pot`, `locales/it/LC_MESSAGES/fragments/shell.po`, `grid.pot` and its `.po`. Docs and checks: bible section 22 AM-05, `tests/test_canon_amendment.py:33-36`.

### Patterns to follow
- Column catalogue as data and `GridRows` reader, as in `jobs/grid.rs`, `invoices/grid.rs`; `GridSpec` (not positional args); default widths sum to at most 750 plus 36 (AM-05); one-line 36pt rows (C40); status cell as words plus mark (`Cell::status`, C43); loading, empty and error shown by `state::show` panels outside the grid.
- Selection by record id; single-record actions read `Selection`, not an index. Keep the selected id across refresh (bible 4.3); drop it only when the id is gone.
- Selected = `selection` fill at full strength + leading marker + check (AM-05, state precedence line 118); focus is the independent 2pt outline.
- Adapter files contain no SQL or arithmetic (AGENTS.md): rows are formatted backend values only.

### Anti-patterns to avoid
- Do not add per-row clones or string allocation in the paint path; do not sort or count loaded rows in the view; do not wrap legacy `Column`/`Row` in a shim that keeps the index API (it would keep positional selection alive); do not invent sort keys or `OperationId`s for lists the backend does not sort; do not show a check column on lists with no row action; do not use colour alone for selected or status.

### Integration constraints
- `GridQuery: ListQuery + Clone + PartialEq` and `ListQuery { OPERATION, canonical() }` live in `crates/backend-api/src/query.rs`; only Job and Invoice implement it. `GridModel::generation`, `apply_saved`, `edit_filters` assume a query.
- `GridRows::id` must return `I: Ord + Clone + Hash`; lists keyed by row position (batch preview, numbering rows, history rows) need a stable key from the backend row, or the spec must say they are not selectable.
- Row activation: double click or Enter opens (C40); `GridAction::Open(id)` replaces `GridEvent::Open(index)`. Page-more: `GridAction::More` replaces `GridEvent::More`.
- Back must restore selection, filters, scroll (bible line 193); the grid's `Memory` (anchor, notice) lives in egui temp data under `(id_salt, "memory")`; ids must be stable per route.
- Shell scroll: lists on `PageLayout::ShellScroll` nest the grid's vertical `ScrollArea` with `max_height(available_height - footer)`; check that the table gets bounded height at 900x640 (clients/tests.rs and projects tests already use a 900x4000 screen, which would hide that clipping).

### Tech debt that blocks or complicates
- Query coupling in `GridModel` (finding 2), positional selection (3), no arrow navigation and double tab stops (5), invisible selected state (1), 917-line `view.rs` (9), dead saved-view bar (10), legacy i18n keys and canon-amendment test references (12).

### Test coverage baseline
- Canon grid: 25+ `fr_ux_02_view_*` tests in `widgets/grid/view_tests.rs` (sort, resize, reorder, selection cap, group, footer, bulk, saved views, 100k rows), plus `model_tests.rs`, `view_codec_tests.rs`. None asserts the selected-row fill contrast, the check mark being visible, or focus over selection; the paint path is not asserted anywhere.
- Legacy grid: only `widgets_tests.rs` (`row_key`: Space selects, Enter opens; accessible names) plus per-feature tests that press row labels or `shell.grid.more`.
- 900x640 layout: some features test at 900x640 and 1440x900 (quotes, credit_notes, projects, prices, clients, forms/flow, shell); many others render a 900x4000 or 900x2000 canvas that cannot show vertical clipping (clients/tests.rs:118,1094, projects_tests.rs:253,1224, proposals/tests.rs:205, widgets_tests.rs:232). No test asserts that the grid's header, footer, "more" button and last column are inside the visible rect for every list. Plan B needs one shared headless harness that iterates all routes at both sizes.
- No run was made here; the author must report fmt, clippy, the full `cargo test` for the gui crate, `tests/check_catalogs.py`, `tests/check_architecture.py` and `tests/test_canon_amendment.py` results after the change. Deferred: Italian "Lavoro" strings in grid column titles were not reviewed (jobs.column.*, field.job.* keys are in the same fragments).


## issued-invoice-actions-review.md

## Spec Inputs

**Affected components and files**
- apps/gui/src/features/invoices/view_record.rs (`actions()`), invoices/model.rs (`Intent`, enum at line 38), invoices/operation.rs (`ask_document` as handoff model).
- apps/gui/src/features/payments/model.rs (`Intent::New`, `Recording`, `Invoices`), payments/view_form.rs.
- apps/gui/src/features/credit_notes/model.rs (`Editor::new`, `Intent::New`, `editor_invoice`), credit_notes/view_form.rs.
- apps/gui/src/app.rs (~line 787, handoff drain), apps/gui/src/features/mod.rs (`Context::navigate`).
- apps/gui/src/i18n catalogs (EN and IT keys for the two new actions; IT "Registra pagamento", "Nota di credito").
- No changes needed in crates/backend-api; `record_payment` (finance.rs:1456), `create_credit_note_draft` (1395), `issue_credit_note` (1438) exist.

**Patterns to follow**
- `RefundStart` handoff (credit_notes -> app.rs -> refunds `start_for`), with its shell test.
- `action_button(ui, role, enabled, label)` and `ActionRole`; a disabled button plus reason label for unavailable actions.
- Dry-run -> plan -> confirm for financial writes; the keyed idempotency pattern. The flow reuses existing review stages (V63-V66), so the invoice view adds only entry points.
- Bible: V20 (line 2348), V24, V22, V90, V123, and the shortcut table (~219-234). Bible wins over mockups.

**Anti-patterns**
- A single `blocked` flag disabling every action (I1).
- A new ad hoc handoff field per target (I2).
- Computing creditable or payable amounts in the view, or via f32/f64 (AGENTS.md; bible exact-decimal rules).
- Document buttons drawn with a raw `egui::Button` outside `action_button` (I5).
- Showing actions the backend would refuse for reasons the view can know from the detail (void invoice: no payment or credit).

**Integration constraints**
- `InvoiceDetail` (finance.rs ~800) gives `status`, `balance.outstanding`, `client`, `currency`, `revision`, `original`, `void_blockers`. There is no capability or eligibility flag beyond `void_blockers`.
- `NewCashMovement` needs client, currency, date, amounts and allocations; the allocation holds `document_amount` as a string. A foreign-currency invoice needs `cash_amount` and a rate (FX), which the existing payment form already handles; prefill only for same-currency or leave the cash fields empty.
- Registry (registry.rs ~753-762): PaymentRecord and InvoiceVoid are Financial/Confirm, hidden from CLI and MCP; credit draft creation is Draft/Write. Only the GUI can do these, which matches the bible's rule that MCP cannot execute definitive financial actions.
- `Context::navigate` is guarded (dirty drafts); a handoff must not bypass the leave guard.
- Worker lanes: finance writes run on the records worker, documents on the library lane; do not mix.

**Tech debt that blocks or complicates the feature**
- The single-flag `blocked` logic (I1); the three-table `actions()` (I5); no generic start-with-context API (I2); `view_record.rs` size (S1); related records as text (S2). The file chooser gap for export is pre-existing and not a blocker.

**Test coverage baseline**
- #[test] counts: invoices 18 (invoices_tests) + 20 (write_tests) + 9 (documents_tests) + 7 (grid_tests); credit_notes 14 + 3; payments 20 + 5; documents 27. The shell handoff has one test (shell_tests.rs:410).
- Covered: void flow and blockers (write_tests 359, 403, 854), destructive role (918, 943), action set (invoices_tests 389), archive from the record (documents tests). Window-fit checks exist (invoices_tests 890 `assert_actions_inside`, 992) and can be reused at 900x640.
- Missing: any test for Record payment or Credit note from an invoice; prefilled start state in payments and credit_notes; eligibility (zero balance, void status); handoff through the leave guard with a dirty draft; EN/IT parity for the new keys; a layout test with all issued-invoice actions plus blockers at 900x640 and 1440x900.
- Not run by this review: format, lint, type-check or tests (static mandate). The author must run them before merge.


## layout-900x640-review.md

## Spec Inputs

**Affected components and files**
- Shell frame: `app.rs` (`show_ready`, `show_body`, `show_route`, `show_feature` at ~620-780), `shell/navigation.rs`, `shell/strip.rs`, `shell/search_box.rs`, `shell/routes.rs`, `features/mod.rs` (`PageLayout`, `Feature::page_layout`).
- Widgets: `widgets/form.rs` (`editor`, `commit_bar`, `columns`), `widgets/scroll.rs`, `widgets/metrics.rs`, `widgets/state.rs`, `widgets/picker.rs`, `widgets/grid/{view,view_bar,legacy}.rs`.
- Views with layout work: all `features/*/view_record.rs` (C1), `features/dashboard/view.rs` (I1), `features/jobs/view.rs` and the other list views (I2), `features/invoices/view_review.rs`, `features/credit_notes/view_review.rs`.
- Tests: `acceptance_tests.rs` (`Window`, `outside`, `walk`, `views`, `m4_views`), `a11y_dump_m6.rs`, `widgets/widgets_tests.rs`, `shell/shell_tests.rs`, `perf_m6.rs` (uses 1440x900).

**Patterns to follow**
- Editors: `form::editor(ui, id, body, bar)` with `PageLayout::OwnScroll`; reviews and drafts already use it (invoices, credit notes, quotes, projects, prices, rates, catalog, settings, templates defaults, files associate).
- Scroll: only `scroll::show`; `auto_shrink([false, false])` as default; one vertical owner per page.
- Widths: `available_width()` and the `TWO_COLUMNS` (960) branch in `form::columns` (bible 3.1: use content width, not window width); modal width `PICKER_WIDTH.min(0.9 * content_rect().width())`.
- Dimensions come from `metrics.rs` (re-exports `wl-design-system`); colours from `widgets/palette.rs` roles only.
- States through `widgets/state.rs` (C47/C48/C74); actions through `widgets/button.rs` roles (Primary, Destructive).

**Anti-patterns to avoid propagating**
- `horizontal_wrapped` around `Frame` tiles (I1); literal pixel widths in views (I4); a second vertical `ScrollArea` inside a `ShellScroll` page (C1); direct `egui::ScrollArea` instead of `scroll::show`; per-view radio filter rows beside the grid's own filters (I2); `ui.add_sized` with a fixed column width for a data cell (`widgets/grid/legacy.rs:136` centres the first cell; do not copy it, delete it per the grid review).
- Raw `RichText::size(28.0)` instead of a type-scale token (`dashboard/view.rs:141`).

**Integration constraints**
- Views draw from typed view models and emit `Intent`s; no SQL or formulas in views (AGENTS.md). Layout changes must not change `Intent` or `Command` types. Tiles and rows use only fields the backend already returns.
- `PageLayout` is queried per frame from `Feature::page_layout`; a view that switches between a list and an editor must keep that method in step (see `quotes/view.rs:62-66`, `jobs/view.rs:72`).
- Keyboard: `form::modal_open` and `set_shell_modal` already gate Ctrl+S; Ctrl+N, Ctrl+F and the shortcuts list must use the same gate (bible 4.4).
- `main.rs:59-60` sets 1440x900 initial and 900x640 minimum; width bands (rail below 1040, `metrics.rs:21`) must be tested at 899, 900, 1039, 1040, 1279, 1280, 1440 to cover every branch of bible 3.1.
- Italian and English strings must be equivalent; layout tests must run both (existing `LANGUAGES`). Italian is the longer text and is the real clipping case.

**Tech debt that blocks or complicates the feature**
- Two grids (21 legacy call sites); the canon grid's row selection is nearly invisible (see `grid-lists-review.md`).
- `outside()` and `walk()` limited as in C2; `Window::frame` takes fixed `WIDTH`/`HEIGHT` constants, so a size parameter has to be threaded through `Window::open`, `frame`, `walk` and `outside` (about 6 call sites in `acceptance_tests.rs`, 1 in `acceptance_m6_tests.rs`).
- Persistent banner, strip, header and footer are drawn by `app.rs` outside any layout budget; their heights are not constants, so a vertical-budget test must measure them.
- 110 `CANON GAP` markers without owner decisions.

**Headless layout test approach (recommended)**
1. Parameterise `Window::open(language, scale, size)`; run every view at `[(900,640),(1440,900)]`, both languages, scale 1.0 (and 2.0 at 900x640 only, to keep run time down; the current M3 test already runs 4 combinations x about 60 views).
2. Add a layout audit beside `unnamed/outside/walk` using the egui `Context` (not only AccessKit): after settle, read `ctx.read_response` rects and the shapes, and assert per view: (a) no control rect leaves the central panel rect vertically or horizontally unless inside a scroll area whose content is reachable; (b) the central scroll area outer width equals the panel width (C1); (c) no two focusable controls overlap by more than 1 pt; (d) the commit bar rect, when present, is 56 pt high and touches the page bottom; (e) the first grid row top is within budget (I2); (f) no text galley in a control is truncated (compare `galley.rows` count or `Label::truncate` result) except in grid cells that declare truncation.
3. Extend the route list to the 13 uncovered routes and the startup, restore and backup screens; fail the test if a `Route` variant is not in a list or an explicit allowlist, so new routes cannot escape (use `Route::ALL`, 27 entries).
4. Dump bounds JSON at both sizes with `a11y_dump_m6.rs` (it already writes bounds, `WL_A11Y_DIR`) as the screenshot-sweep companion; diffing JSON catches regressions without images.
5. Screenshot sweep: no capture harness exists in the repo; the Plan A sweep used a private Xvfb with lavapipe on a scratchpad copy of the source (audit-egui section 1). The container (`container/Containerfile`, `scripts/doctor.sh`) mentions both, but I did not verify that they are installed. Spec it as a script (`scripts/ui-sweep.sh`, not CI-blocking) that runs the real binary under Xvfb at the two sizes, EN and IT, light and dark, and writes PNGs plus an index; compare by eye against `docs/canon/mockups` (V01 to V138). Headless egui tests prove geometry; they do not prove contrast, glyph coverage or the look of the selected row, so both are needed and the report must say which was run.

**Test coverage baseline**
- 918 `#[test]` functions in `apps/gui/src` (counted by grep, not run). Audit-egui ran `cargo test -p wordlegger -p wl-design-system --locked` on 97633ff: 759 passed, 0 failed, 2 ignored; the current branch has not been run by this review.
- Layout-specific tests: editor frame (`widgets_tests.rs:335-440`), wrapped buttons at 900x640 (`:255`), navigation at narrow widths (`shell_tests.rs:510-653`), grid at 900x600 (`grid/view_tests.rs:160,782`), M3/M4 acceptance at 900x640 for about 60 views. No test at 1440x900 except `perf_m6.rs`; none for dashboard, calendar, time, knowledge, files, templates, search, transfer, migration, protection, startup.
- Missing and needed before sign-off: C1 width test; dashboard wrap test at both sizes; vertical-budget test (I2); route-completeness test; Italian truncation test for rail labels (audit-egui item 14: "Estratti conto cli...").
- Verification the author must report (verification-workflow): `cargo fmt --check`, `cargo clippy -p wordlegger -p wl-design-system --all-targets --locked`, `cargo test -p wordlegger -p wl-design-system --locked`, and the sweep script; do not claim a sweep that was not run (AGENTS.md).

**Verdict: REQUEST CHANGES to the plan's test strategy** (C2 must be in scope), APPROVE WITH NOTES for the layout architecture.


## preferences-i18n-lavoro-review.md

## Spec Inputs
**Affected components and files**
- GUI: apps/gui/src/features/settings/{preferences.rs, preferences_tests.rs, view.rs, model.rs, mod.rs, worker.rs}; apps/gui/src/app.rs (show_language 557-590, Event::Loaded 385-400, palette::install at 120); apps/gui/src/worker.rs (Command::SetLanguage/SetFormatRegion 223-226, 515-519, Event::Preference); apps/gui/src/executor/business.rs:134; apps/gui/src/widgets/palette.rs; apps/gui/src/help/view.rs (shortcuts list, shown from the Help dialog).
- Backend: crates/backend-api/src/admin.rs (PreferenceAdmin, Language, FormatRegion), crates/persistence/src/profile/settings.rs, crates/backend-local (impl), crates/backend-api/src/mock.
- Catalogs: locales/it, locales/en, locales/*.pot, fragments jobs, dashboard, time, calendar, shell, settings, projects, quotes, help, invoices, transfer, proposals, templates; tests/check_catalogs.py and tests/test_check_catalogs.py.
- Outside the catalogs: crates/persistence/src/dictionary/*.rs, templates/builtin/job_confirmation/*, packaging/flatpak/*.desktop, docs/canon/ui-design-bible.md (section 13 glossary; V31/V93 rows), locales/README.md, docs/traceability/m6-run-log.md.
- Not affected, on purpose: apps/cli, apps/mcp, crates/backend-api/src/registry.rs (stable ids and operation names).

**Patterns to follow**
- Preference writes: typed Command, worker round trip, applied only after the store answers, failure shown in place and old value kept (app.rs:555-590, preferences.rs apply()).
- Page-owning sub-editors in settings::Model with PageLayout::OwnScroll; register new sub-models in is_dirty/is_saving/save/invalidate.
- Catalog: new msgctxt in all three files of one fragment; Italian reviewed by owner; glossary row amended in the bible first.
- Tests drive the real view through accesskit (preferences_tests.rs Frames/click by accessible name).

**Anti-patterns**
- Search and replace of Italian words (three terms and gender agreement; see 3 and 4).
- Renaming ids, commands, schema keys or msgctxt to match the Italian word.
- A second pending state or second writer for language.
- Literal widths and id salts (preferences.rs:26, "settings-format-region").
- Dead V31 controls (Density, Text scale, Notifications).

**Integration constraints**
- Stable contexts and machine names are fixed (bible section 13, locales/README.md). Italian and English must stay equivalent (AGENTS.md); English keeps "Job".
- PreferenceAdmin must stay readable when the business store is damaged. Registry has no upgrade runner; use profile_setting, not a new column, unless a migration is accepted.
- Theme is applied after the write is stored; System follows the OS only when selected (bible line 89).
- Built-in template text changes may need version/manifest handling; issued documents must not change.

**Tech debt that blocks or complicates**
- Inconsistent Italian term across catalogs (open owner item since M6) and no real glossary file.
- Preferences embedded in Settings and the language radio in the footer; the note text depends on this.
- No ThemeMode type or storage; PreferenceAdmin has two implementors to extend.
- Gate checks structure only; no term check; test fixtures still use "Commesse".
- The legacy grid (apps/gui/src/widgets/grid/legacy.rs, still used by features/templates) is outside this area.

**Test coverage baseline**
- Covered: language persistence and refusal, region independence, time-zone read-only, fresh default Italian (preferences_tests.rs: fr_i18n_01_*, fr_i18n_03_*; worker.rs tests for SetLanguage/SetFormatRegion at ~1460-1480; i18n::tests catalog equivalence, placeholders, registered fragments; tests/test_check_catalogs.py for the gate).
- Missing: theme model/storage/command tests (new); application of ThemePreference at start and on change; Preferences at 900x640 and 1440x900 (no headless layout test exists for settings groups; preferences_tests uses an 900x1200 frame only); a term gate for "Lavoro"; a test that "Stato del lavoro" and similar compounds are the agreed ones; persistence round trip of theme with unknown stored value; mock backend parity.
- Verification not run: no lint, type-check or tests were executed in this review (static only); request test-writer-fixer or the author to run cargo test -p wordlegger, python3 tests/check_catalogs.py and the Python gate tests after the change.


## shell-shortcuts-review.md

## Spec Inputs

**Affected components and files**
- `apps/gui/src/shell/mod.rs` (navigation(), header(), leave/arrive), `shell/search_box.rs` (jumped), `shell/navigation.rs` (Esc), new `shell/keys.rs`.
- `apps/gui/src/app.rs` (show_ready, show_body, show_status, show_language, preference), `main_view.rs` (Home/policies), `widgets/form.rs` (commit_bar, modal_open), `widgets/metrics.rs`.
- `apps/gui/src/help/view.rs` (SHORTCUTS), `help/mod.rs` (F1), `features/mod.rs` (Feature trait), every list module's New intent, `features/search/mod.rs:13` (CANON GAP note to resolve).
- Catalogs: `apps/gui/locales/it/LC_MESSAGES/wordlegger.po` and `fragments/`, `wordlegger.pot` (shortcut texts, header action labels).

**Patterns to follow**
- Typed intents (`Leave`, `Commit`, `DialogAction`); views only draw and report. Shortcut = typed intent into the same path as the button.
- Modal gate via `form::modal_open`; consume a key only when it will be acted on (comment at `form.rs:271`).
- Test through `acceptance_tests.rs` window helper (`window.key(Key, Modifiers)`) and `shell_tests.rs` frame helpers; assert on emitted `Command`s, not pixels.
- Catalog contexts, never literal text; IT and EN added together (AGENTS.md).

**Anti-patterns**
- A new `consume_key` call inside a view (as `quotes/view_record.rs:258`); a shortcut without modal gate; Ctrl+K or any key outside bible 4.4; a Ctrl+S that issues a document; hard-coded key text in help; adding more state fields to `App`; a second language storage path.

**Integration constraints**
- Preferences: `Command::SetLanguage`, `Preference::{Language, FormatRegion}`, `PreferenceAdmin` (`worker.rs:230,327,517`). Theme storage: confirm in the preferences review before the spec.
- `Feature` trait defaults keep existing modules compiling; new hooks need a default.
- `Route::Home` is the default route; changing it touches `Routes::default`, help topics and tests.
- Guard: `Shell::leave(Leave)` must stay the only way to change route; Ctrl+N opening an editor in another route must go through it.
- Policy UI (`main_view.rs`) is fail-closed with a confirmation; do not weaken when relocating.

**Tech debt that blocks the feature**
- No shared key registry (finding 5); no New/local-search hooks on `Feature` (1, 2); header/footer ad-hoc (7, 8); language state in `App` (10); `app.rs` size (11); canon grid arrow navigation absent (see `grid-lists-review.md` finding 5), which Esc/Enter/arrow rules depend on.

**Test coverage baseline**
- `shell_tests.rs`: 34 tests (guard, records strip, Tab/Enter to every module, Alt+Left, Ctrl+W, narrow menu). `help_tests.rs`: 7 (F1, Esc closes, flows). `acceptance_m6_tests.rs`: 17 (Ctrl+S behind modals, Ctrl+W, Tab trap). Unclipped-at-900x640 walks exist for M3 and M4 views (`acceptance_tests.rs:1028,2061`) and `widgets_tests.rs:399` runs 900x640 and 1440x900 for editors.
- Gaps: no test for Ctrl+N, Ctrl+F, Ctrl+Shift+F, Ctrl+K removal, Esc clearing search, shortcuts behind modals other than Ctrl+S, the shortcuts list content, header/footer at 1440x900, footer overflow with Italian text, Preferences. No 1440x900 walk of all views found in the files I read; the screenshot sweep script was not located (`rg screenshot` hit only unrelated crates). Nothing was executed in this review.


