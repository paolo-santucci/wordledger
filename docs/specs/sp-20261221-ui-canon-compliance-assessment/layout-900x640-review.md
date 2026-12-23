# Layout review at 900x640 and 1440x900 (Plan B pre-implementation)

Branch `ui/plan-b-canon-compliance`, HEAD 22e3d4e (Plan A fixes are in). Static review only: nothing was built, run or screenshotted. Paths are relative to `apps/gui/src/` unless they start with `docs/`, `crates/` or `scripts/`. "Bible" is `docs/canon/ui-design-bible.md` (0.6 plus AM-xx of 0.7/0.8); section and component numbers (C31, 3.1) are used rather than line numbers. The Plan A audits (`audit-egui.md`, `audit-ui-designer.md`) were read; items they list as open were re-checked in the code, and the result is marked CONFIRMED or FIXED. Grid migration and Preferences/Lavoro are covered by the two sibling reports in this directory and only cross-referenced here.

## Summary

Plan A fixed the worst structural layout fault: editors now use `widgets/form.rs::editor` (fixed 56 pt commit bar, scrolling body, unit-tested at 900x640 and 1440x900). What remains is in four places: record/list pages that shrink to content width, dashboard tiles that do not wrap, the 900x640 vertical budget of list pages, and a headless layout test that only checks horizontal overflow at 900x640. The test gap is the main risk for Plan B: the layout rules cannot be claimed met until the harness measures more than it does now.

## Critical

**C1. Pages and record views still shrink to content width (CONFIRMED open, audit-egui P1-5).** `app.rs:772` wraps every `ShellScroll` page in `scroll::show(ui, egui::ScrollArea::vertical(), ..)` with egui's default `auto_shrink = [true, true]`. The record views add a second, nested area with the same default: `features/invoices/view_record.rs:92-93`, `payments/view_record.rs:93`, `refunds/view_record.rs:82`, `credit_notes/view_record.rs:43`, `quotes/view_record.rs:45`. The `Home` route at `app.rs:731` does the same. Narrow content gives a narrow scroll area with its bar in mid-window, and wrapped action rows (`jobs/view_record.rs` `actions`, `horizontal_wrapped`) clip at the narrow width. Bible 3.1 asks for a workspace that fills the frame and for vertical scroll with persistent actions.
Fix: one scroll owner per page. Give `scroll::show` an `auto_shrink([false, false])` default (the `form::editor` area already does it, `widgets/form.rs:221-227`) so no caller can forget it, and remove the nested record areas (a `ShellScroll` page must not contain a second vertical `ScrollArea`). Test: headless frame at both sizes, assert the scroll area's outer rect width equals the central panel's content width.

**C2. The layout test cannot see most of what the task requires.** `acceptance_tests.rs:25-26` fixes `WIDTH`/`HEIGHT` to 900x640 and `Window::frame` (`:550`) uses them; there is no 1440x900 run of any view. `outside()` (`:795-816`) tests only `x0 < 0` and `x1 > WIDTH` on AccessKit bounds. Vertical overflow, text cut by a parent clip rect, overlap of two controls, a label ending in an ellipsis and a control narrower than its text all pass. AccessKit bounds are the unclipped widget rects. `walk()` (`:856`) does catch a focused control that is clipped (`interact_rect` against `rect`), but only for controls reachable by Tab, and a clipped but unfocusable label is invisible to it. Route coverage: `views()` (`:905`) and `m4_views()` (`:2046`) cover Jobs, Clients, Catalog, Prices, Projects, Quotes, Invoices, Credit notes, Payments, Refunds, Batch, Accounts, Rates and Settings. Not covered at all: Home, Dashboard, Calendar, Time, Knowledge, Files, Templates, Documents, Proposals, Search, Transfer, Migration, Protection, startup, restore, backup (routes enumerated in `shell/routes.rs:7-43`). Several of these have the worst layout faults in the audit (dashboard, Italian rail labels).
Fix: see Spec Inputs "Headless layout test approach".

## Important

**I1. Dashboard tiles do not wrap (audit-egui item 10, audit-ui P1-1; still open in code).** `features/dashboard/view.rs:~110-118` lays tiles out with `horizontal_wrapped`, and each tile is an `egui::Frame` with `set_min_size(180 x 104)` (`:27-28`, `:139`). egui's wrapped layout wraps at widget boundaries but a `Frame::show` inside it is one widget whose width is only known after layout, so wrapping is unreliable and the last tile runs past the right edge; the amount line is a 28 pt `RichText::size` (`:30`, `:141`) with no wrap or shrink, so money breaks onto a second line ("101,524.45 / EUR"). `reminder_list` forces `TILE_MIN_WIDTH * 2.0` (`:157`), wider than a 900 pt content area allows beside another tile. Mockup V44 has four equal cards. Fix: compute the column count from `ui.available_width()` (`floor((w + gap) / (TILE_MIN_WIDTH + gap))`, at least 1), allocate equal widths with `ui.columns`/`egui::Grid`, keep the amount in `Label::new(..).wrap_mode(Truncate)` plus a hover or a drop to a smaller tier of the type scale, and keep the currency on the same line (`format!("{amount} {currency}")` without a break). Replace the raw 28 pt with a token from `crates/design-system`.

**I2. Vertical budget of list pages at 900x640.** `jobs/view.rs` `list()` (`~line 195`) stacks: persistent backup banner (`app.rs show_route`, drawn on every page), open-record strip, header, an actions row, two radio rows of filters (`:216-243`), a search row with Apply and Clear (`:248-270`), then the grid with its own bar (`widgets/grid/view_bar.rs`, 691 lines), header and footer. The audit measured 2-3 visible rows at 900x640. The grid already owns search, filter and date chip (C23/C24/C25), so the radio rows and the separate search row are duplicate chrome (audit-ui P1-10, bible 4.3). Fix: remove the radio filter rows in favour of the grid bar's filter menu and filter summary, and put `New` in the page header (C03) instead of a body row. The banner is the C50 persistent banner and stays; make it one line with its action on the same row (audit-ui P2). Budget rule to put in the spec: at 900x640 the first grid row must start at or above y = 300 and at least 6 rows must fit; this is testable (see below).

**I3. Wrapped action rows and filter rows rely on content width.** Every record view uses `horizontal_wrapped` for actions (jobs, clients, invoices, payments). With C1 fixed this wraps correctly; until then it clips ("Cancel job...", audit-egui P1-5). After the fix, check Italian: the longest labels ("Operazioni multi...", "Data di emissio...") are the real stress case, and the bible requires no critical field hidden at 900-1039 (3.1).

**I4. Fixed pixel widths bypass the content-width rule.** `jobs/view.rs:236` `desired_width(280.0)`, `rates/view.rs:90` `desired_width(96.0)`, `shell/search_box.rs:58` `POPUP_WIDTH`, `widgets/picker.rs:65` (`PICKER_WIDTH.min(0.9 * content_rect().width())`, a good pattern; `invoices/view_review.rs:385` and `credit_notes/view_record.rs:225` repeat it by hand). Fix: one `metrics::clamped_modal_width(ctx)` helper used by all three, and no literal widths in feature views (token or `available_width()` fraction). At 900 pt the C51 dialog range 480-600 is the reference (audit-ui P1-7: the unsaved-changes dialog is about 390 pt).

**I5. Control height is 32 pt, the bible standard is 36 (2.4, C10/C11).** `widgets/form.rs:92` uses `CONTROL_HEIGHT_COMPACT`; `metrics.rs:7` exports `CONTROL_HEIGHT` but `line()` uses the compact one, and `spacing.interact_size.y` is 32 in the palette. Compact is legitimate only in the 900-1039 band; the code applies it at every width. Fix: pick the height from `ui.available_width()`/window width through one function in `metrics.rs` and apply it to buttons, inputs and rows together, otherwise 1440x900 stays denser than the mockups.

**I6. Home page is a bare scroll area that only shows External access.** `app.rs:729-733`. Plan B says "remove prototype material"; Home and Dashboard share the title "Overview" in the navigation (fixed by 22e3d4e per its message, not re-verified here). Decide in the spec whether Home survives; if it goes, `Route::Home` is the default route (`routes.rs:9`) and startup, `shown_page` and the Protection page logic (`app.rs show_body`) reference it.

**I7. Focus ring over the footer for a scrolled-out field (audit-egui item 10, cause not investigated).** `form::editor` clips the bar rect but the body area's own clip rect is the `max_rect` of `body_rect` plus egui's 3 pt margin (`widgets_tests.rs:339` `CLIP_MARGIN`); the 2 pt focus stroke of a field scrolled partly out of the body is drawn on a layer above the bar. Not proven. Add a test that focuses a field at the body edge and asserts that no shape of stroke width >= `FOCUS_WIDTH` intersects `bar_rect` (the harness already has `focus_outline()` at `acceptance_tests.rs:690-740`).

## Suggestion

- `features/documents/view_preview.rs:31` fixed grey `CANVAS` and the 112 `CANON GAP` markers (`rg -c` over `apps/gui/src`, 110 counted in this review) are tech debt; list them in the spec so Plan B does not add more. The preview canvas is a document page and may stay; the other markers need an owner decision each.
- `widgets/scroll.rs` re-implements focus-follow and bar stripping per area. Any new `ScrollArea` must go through `scroll::show`: 9 direct `egui::ScrollArea::vertical()` uses remain (`app.rs:731`, `backup_view.rs:123,369`, `restore_view.rs:38`, `manual.rs:73`, `startup_view.rs:37`, `features/transfer/view.rs:33`, `batch/view.rs:34`, `migration/view.rs:51`, `calendar/view.rs:70`, `templates/editor.rs:765`, `shell/search_box.rs:59`, `widgets/picker.rs:106`). They bypass the nameless-focus-stop fix and the focus-follow. Route them through `scroll::show`.
- `widgets/form.rs::labelled` spaces fields with `FIELD_GAP` after every field including the last; harmless, but sections (C26 Settings group, 24-32 pt) have no helper: each view uses `ui.add_space(SECTION_GAP)` by hand. A `form::section(ui, title, body)` helper would cover bible 2.3 section titles (17/600) in one place; today section titles are body-size text (audit-ui T3).
- Per-line spacing literals are few (7 `add_space(<number>)`), so token discipline is good; keep it that way.

## What was done well

- `form::editor` is a clean solution: body first for Tab order, bar clipped to its rect, `MIN_BODY` floor for short windows, with tests at both reference sizes and at 100 pt height (`widgets_tests.rs:335-440`).
- `scroll::show`/`pass_over` fix a real egui accessibility defect (nameless focus stops) in one place, and `widgets/picker.rs` already clamps a modal to 90 % of the window.
- The acceptance harness is real: AccessKit tree, Tab walk, 100 % and 200 % scale, Italian and English, with an unnamed-control check and bounds. It is the right base to extend; it needs a wider net, not a rewrite.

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
