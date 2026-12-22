# Grid and list views review (Plan B pre-implementation)

Branch `ui/plan-b-canon-compliance` (the task named fix/ui-canon-defects; HEAD is 22e3d4e). Static review only; nothing was run. Scope: `apps/gui/src/widgets/grid/` and every list under `apps/gui/src/features/`. Bible refs are to `docs/canon/ui-design-bible.md` (C38-C42, section 4.3, AM-05 at section 22).

## Summary

Two grids coexist. The canon grid (`widgets/grid/view.rs`, 917 lines, with model, layout, selection, header and view_bar) is used only by Jobs (`features/jobs/grid.rs`) and Invoices (`features/invoices/grid.rs`). Everything else (21 call sites in 20 files) uses `legacy::show`, an index-based table with positional selection. Migrating them is mostly mechanical per view, but the canon grid is bound to `GridQuery: ListQuery` and sort keys that exist only for `JobQuery` and `InvoiceQuery`. That coupling is the main design decision for Plan B. The canon grid's own selected-row rendering is nearly invisible, so migrating without fixing it would spread the defect to every list.

## Findings

### Critical

1. **Selected row is not visibly distinct in the canon grid (both themes).**
   `widgets/grid/view.rs:821-826` paints the selected row with `visuals.selection.bg_fill.gamma_multiply(0.4)`. `bg_fill` is the `Selection` role (`crates/design-system/src/lib.rs:58`: light #DCEFF0 on surface #FFFFFF, dark #244B50 on #212B37). The raw pair is about 1.2:1 and the 0.4 alpha makes it weaker. AM-05 requires "selected `selection` plus a leading check, never tint alone" and the task requires contrast, not colour alone.
   The leading check does not rescue it. `paint_check` (`view.rs:573-586`) fills the checked box with the same `selection.bg_fill`, which is nearly invisible on a white or dark surface. Only the 18pt outline stays, so checked and unchecked look alike.
   Fix: in `paint_row`, drop `gamma_multiply` and paint `Selection` at full strength. Add a 3pt `Accent` leading marker (the bible uses one for nav selection, C-nav line 459). In `paint_check`, fill with `Accent` and draw a tick in `OnAccent`. Add a unit test asserting contrast of at least 3:1 between the selected-row fill or marker and `Surface`, using `Role::of_role(...).of(dark)`, for light and dark.

2. **No listed non-jobs/invoices view can move to the canon grid as the types stand.**
   `GridModel<Q: GridQuery, I>` needs `ListQuery` (`crates/backend-api/src/query.rs:196`, implemented for Job and Invoice only) and a sort-key enum (`JobSortKey`, `InvoiceSortKey`). The other lists (Client, Project, Quote, CreditNote, Cash, Rate, Price, Catalog, Proposal, Template, File, Account) have query structs but no `ListQuery` impl and no sort keys. Plan B says "show only data the backend already gives", so adding sort keys is out of scope.
   Fix options for the spec (owner decision needed):
   - (a) Make the sort optional: add a never-sortable key type (`enum NoSort {}`) and implement `GridQuery` for each existing query struct with `ColumnSpec.sort: None`. This needs only `ListQuery::canonical()` and `OPERATION` impls in backend-api, which are additive.
   - (b) Split `GridModel` into a query-free core (layout, selection, footer) and a query layer used only by Jobs and Invoices. Static or read-only lists (batch, accounts, history, numbering, proposals) would use the core.
   I recommend (b): it avoids inventing `OperationId`s for lists that never page by cursor with saved views. A `GridModel<(), I>` is not possible today because `generation`, `apply_saved` and `edit_filters` all assume `Q`.

3. **Selection identity is positional in every legacy list.**
   All legacy models store `selected: Option<usize>`: clients `model.rs:337`, prices `:224`, proposals `:72`, payments `:187`. They reset it on search and invalidate (clients `model.rs:400,886`). Bible 4.3 requires "Keep selected record by stable ID on refresh if still present", and C40 requires "Row recycling does not mix record IDs or selection". Positional selection can point at a different record after a refresh, and actions such as Archive or Edit then act on it (prices `view.rs:202-230`). Moving to `GridRows::id` plus `Selection<I>` fixes this, but every `Intent::Select(usize)`, `Open(usize)`, `Edit(usize)` and `Archive(usize)` in those modules must become id-based, and their tests rewritten.

### Important

4. **Legacy default widths exceed AM-05's "at most 750pt plus the 36pt check column".** Sums: payments and refunds 1120, accounts 1000-1190, batch about 1100, numbering 1040, credit notes 1000, prices 1180 (8 columns at 120-130, `prices/view.rs:251`), templates catalogue 990, files 900. At 900x640 the content width is about 844 (56pt rail, bible section 5 line 173), so these scroll horizontally with no column chooser and no sticky identifying column (bible line 176). When migrating, set per-column `(min, default)` widths so defaults total 750 or less, as `jobs/grid.rs` does (min 72-120, default 96-150).

5. **Canon grid has no Up/Down/Home/End/PageUp/PageDown row navigation.** Bible line 229 requires arrows to navigate a focused grid. A grep found arrow keys only in `header.rs` (column move and resize). Each row has two Tab stops (row interact and `id.with("check")`, `view.rs:709-711`) and `scroll::unfocusable` is applied to the scroll areas. A 36-row page is about 72 Tab stops. Legacy had one stop per row (button). Add a roving-focus model (one tab stop, arrows move) before migrating 20 views; test it in `view_tests.rs`.

6. **Selection does not reach list actions through the canon-grid API for the "select then act" lists.** Legacy lists put Open, Edit and Archive buttons above the grid, enabled by `model.selected` (payments `view.rs:164-170`, prices `:202-225`). The canon grid exposes `model.selection()` as a set of up to 500 ids, with multi-select. The migration spec must say how a single-record action reads it: the jobs pattern is `selection.len() == 1` then `ids().next()` (`jobs/view.rs` `actions()`). Provide a helper such as `Selection::only() -> Option<&I>` rather than repeating that three-line idiom in 15 views (rule of three is met).

7. **`paint_row` allocates and clones per row** (`view.rs:814-868`): `ui.visuals().clone()` per row (a large struct), a `Vec<String>` of cell texts, `spec.columns.iter().any(...)` per cell (O(columns squared)), and `tr_args("grid.select.row")` per row in `row_line:712-716`. C38 says "avoid per-row allocation". Fine for jobs and invoices at 36 visible rows, but it multiplies once every list uses it. The 100k-row bench (`perf_m6.rs`, `scripts/ci/native-perf.sh`) covers row count, not allocation. Read `ui.visuals()` by reference, precompute a `numeric` flag per visible column once per frame, and build the accessible name lazily inside the `widget_info` closure (already a closure, so move the join into it).

8. **Focus is painted twice and with a 1pt stroke on the row.** `paint_row` draws `selection.stroke` (`STROKE` = 1pt, text colour, `palette.rs:240`) when focused; the global `paint_focus` (`palette.rs:278`) already draws the 2pt `Focus` outline. AM-05 says "2pt `focus` outline ... visible over selection". Remove the row's own focus stroke and let the global one render, then test that a focused selected row shows the 2pt outline.

9. **`view.rs` is 917 lines with several jobs** (toolbar, group, export, date chip, selection bar, header, row, footer, painting). `paint_row` and `row_line` exceed 20 lines (about 50 and 60). Split into `view_row.rs` (row, check, paint) and `view_toolbar.rs` before adding the selected state, arrow navigation and any per-list variations. This is the file Plan B will touch most.

10. **Saved-view bar is not drawn by any list.** `view_bar.rs` carries `#[allow(dead_code, reason = "no list draws the saved-view bar yet")]` on four items; only `dashboard/worker.rs` calls `execute`. Do not make the migration depend on it, and do not propagate it to the other lists (AM-06 is not in the Plan B brief). Either wire it for Jobs and Invoices or leave it out of scope; record the decision.

11. **Legacy `show` takes 8 positional arguments** with `#[allow(clippy::too_many_arguments)]` (`legacy.rs:73`). That is the anti-pattern the canon `GridSpec` struct already avoids. Do not write a new adapter that imitates it.

12. **i18n and check scripts reference the legacy path.** `shell.grid.loaded` is used only by `legacy.rs:178`; `shell.grid.more` is also used by `widgets/picker.rs:128`, `invoices/view_draft.rs:204` and by tests (`clients/tests.rs:924`, `projects_tests.rs:703,835`, `catalog_tests.rs:316`, `templates_tests.rs:1098`). Deleting `legacy.rs` orphans `shell.grid.loaded` (remove from `locales/fragments/shell.pot` and `locales/it/.../shell.po`; `tests/check_catalogs.py` will flag it). Keep `shell.grid.more` or move the other users to `grid.footer.more` in the same change; the tests that press the legacy key then change. `tests/test_canon_amendment.py:33-36` lists `widgets/grid/legacy.rs` as a source file that must cite AM-05; remove it there and rewrite AM-05's "legacy grid" sentence (the comment at `legacy.rs:3-5`). Edits must land after the section 22 heading, because `BODY_SHA256` pins the 0.6 body.

### Suggestion

13. The canon `paint_check` hit area and 18pt box are right (C41), but the header "select all" check (`view.rs:540-558`) is not described in the bible for scoped, read-only and settings tables (batch preview, numbering, history). Decide whether those lists show a check column at all. Read-only lists with no row action (batch `view.rs:276` passes `selected = None`) need a no-selection mode; otherwise a check column implies actions that do not exist.
14. `mod.rs` doc and `pub use legacy::*` make `Column`, `Row` and `GridEvent` appear to be the grid's public vocabulary. After deletion, `widgets_tests.rs:10,150,209` also needs porting (it uses `grid::show` and `row_key`).

## What was done well

- The canon grid separates pure state (`model`, `layout`, `selection`: no egui types) from drawing, selection is by stable id with a 500 cap, and "all matches" is a token that dies with the query (`selection.rs`). This is the right base for the 20 views.
- Row ids come from the record (`row_id(salt, &record)`), so widget ids survive refresh and recycling, and the accessible name of each row and check is set explicitly (`view.rs:716-729`).
- `jobs/grid.rs` and `invoices/grid.rs` are good templates: column catalogue as data with sort key and (min, default) widths, `ColumnInfo` built from i18n keys, and loaded rows read through `GridRows` with nothing sorted or counted in the adapter.

**Verdict:** REQUEST CHANGES for Plan B as scoped; the plan needs the three Critical items resolved first. No code was changed.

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
