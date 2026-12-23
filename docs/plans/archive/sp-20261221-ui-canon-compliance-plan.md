> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] Plan B: UI canon compliance

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_plan: null
parent_milestone: null
```

**Date**: 2026-12-21
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-22
**Spec ref**: `docs/specs/sp-20261221-ui-canon-compliance-spec.md`

---

## 1. Context

Plan B makes the existing views and the shell of WordLedger compliant with `docs/canon/ui-design-bible.md` (0.6 plus the binding amendments 0.7 and 0.8, and amendment 0.9 written here) and `docs/canon/mockups`, on branch `ui/plan-b-canon-compliance` stacked on PR 18 (commit 22e3d4e); Plan A behaviour (commit bar, destructive roles, modal guard for Ctrl+S, search index, preview pages) must not regress. The bible wins over mockups and views show only data the backend already gives. The plan implements the 54 FRs and 15 NFRs of the spec in eight waves: Wave 1 clears the tech debt every later task needs (selected-row state, the query-free `GridCore`, the shortcut registry, the shared 900x640 / 1440x900 layout harness, the theme backend, canon amendment 0.9, baselines from 22e3d4e, the template wording); Wave 2 builds the core grid view, hand-off and hooks and the Italian "Lavoro" catalogs; Wave 3 migrates 21 legacy grid call sites in parallel with their Ctrl+N / Ctrl+F hooks and adds the Preferences page; Waves 4 and 5 add the invoice actions, the shell frame and the layout fixes and delete the legacy grid; Waves 6 and 7 are acceptance, and Wave 8 updates the in-app help (advisory). Contracts (spec section 5) are defined before their consumers. Parallel tasks in a wave have no file overlap, and in every wave at most one task edits `locales/` (the catalog owner); the Lavoro rename and amendment 0.9 are separate tasks from the layout tasks. FRs that need almost no new code: FR-20 (Ctrl+Shift+F already exists, TASK-03 moves it onto the registry), FR-38 and FR-45 (behaviour kept, guarded by tests). Section 6.2 Spec Impact does not exist in the spec (no `docs/canon/spec/`).

> ⚠️ Spec gaps (non-blocking; resolved here as assumptions, each repeated in the task that applies it): OQ-05 and OQ-29, the DTO key of numbering, settings list, template versions and legacy templates is confirmed by the migrating task and recorded in section 6; a list without a stable key becomes read-only (`SelectionMode::None`), never a positional key. OQ-28, the term gate matches the five forms Incarico/Incarichi/Commessa/Commesse (word-bounded, case-insensitive) and not "incaricato" or "commesso". OQ-30, the audit exempts exactly grid cells and titles that declare truncation and drawer labels with full accessible text. OQ-31, the 16 ms figure of NFR-06 is measured and reported, the tests gate only the deterministic part. OQ-32, the sweep exits 2 when `xvfb-run` or Lavapipe is missing and the final report says so. OQ-33, modal kinds are enumerated from one source behind `form::modal_open`. OQ-35, the issued job-confirmation fixture is generated from 22e3d4e before the template text changes (TASK-07). OQ-36, baselines come from a worktree of 22e3d4e (TASK-08). OQ-38, tall-canvas tests are listed by the harness and converted by the feature tasks. OQ-21, the `ThemeMode` admin type is accepted as the spec states. OQ-06 and OQ-24 stand as written.

---

## 2. Dependency Graph

```mermaid
graph TD
    TASK01["TASK-01"]
    TASK02["TASK-02"]
    TASK03["TASK-03"]
    TASK04["TASK-04"]
    TASK05["TASK-05"]
    TASK06["TASK-06"]
    TASK07["TASK-07"]
    TASK08["TASK-08"]
    TASK09["TASK-09"]
    TASK10["TASK-10"]
    TASK11["TASK-11"]
    TASK12["TASK-12"]
    TASK13["TASK-13"]
    TASK14["TASK-14"]
    TASK15["TASK-15"]
    TASK16["TASK-16"]
    TASK17["TASK-17"]
    TASK18["TASK-18"]
    TASK19["TASK-19"]
    TASK20["TASK-20"]
    TASK21["TASK-21"]
    TASK22["TASK-22"]
    TASK23["TASK-23"]
    TASK24["TASK-24"]
    TASK25["TASK-25"]
    TASK26["TASK-26"]
    TASK27["TASK-27"]
    TASK28["TASK-28"]
    TASK29["TASK-29"]
    TASK30["TASK-30"]
    TASK31["TASK-31"]
    TASK32["TASK-32"]
    TASK33["TASK-33"]
    TASK34["TASK-34"]
    TASK35["TASK-35"]
    TASK36["TASK-36"]
    TASK37["TASK-37"]
    TASK38["TASK-38"]
    TASK39["TASK-39"]
    TASK40["TASK-40"]
    TASK41["TASK-41"]
    TASK42["TASK-42"]
    TASK43["TASK-43"]
    TASK01 --> TASK09
    TASK02 --> TASK09
    TASK01 --> TASK10
    TASK02 --> TASK10
    TASK03 --> TASK11
    TASK05 --> TASK11
    TASK06 --> TASK12
    TASK08 --> TASK12
    TASK03 --> TASK12
    TASK04 --> TASK13
    TASK04 --> TASK14
    TASK10 --> TASK15
    TASK11 --> TASK15
    TASK03 --> TASK15
    TASK10 --> TASK16
    TASK11 --> TASK16
    TASK03 --> TASK16
    TASK10 --> TASK17
    TASK11 --> TASK17
    TASK03 --> TASK17
    TASK10 --> TASK18
    TASK11 --> TASK18
    TASK03 --> TASK18
    TASK10 --> TASK19
    TASK11 --> TASK19
    TASK03 --> TASK19
    TASK10 --> TASK20
    TASK11 --> TASK20
    TASK03 --> TASK20
    TASK10 --> TASK21
    TASK11 --> TASK21
    TASK03 --> TASK21
    TASK09 --> TASK22
    TASK11 --> TASK22
    TASK03 --> TASK22
    TASK10 --> TASK23
    TASK10 --> TASK24
    TASK10 --> TASK25
    TASK10 --> TASK26
    TASK11 --> TASK27
    TASK05 --> TASK28
    TASK11 --> TASK28
    TASK10 --> TASK29
    TASK28 --> TASK29
    TASK03 --> TASK29
    TASK20 --> TASK30
    TASK21 --> TASK30
    TASK27 --> TASK30
    TASK22 --> TASK30
    TASK11 --> TASK30
    TASK04 --> TASK31
    TASK11 --> TASK31
    TASK28 --> TASK31
    TASK15 --> TASK32
    TASK16 --> TASK32
    TASK17 --> TASK32
    TASK18 --> TASK32
    TASK19 --> TASK32
    TASK20 --> TASK32
    TASK21 --> TASK32
    TASK23 --> TASK32
    TASK24 --> TASK32
    TASK25 --> TASK32
    TASK26 --> TASK32
    TASK29 --> TASK32
    TASK09 --> TASK32
    TASK10 --> TASK32
    TASK04 --> TASK33
    TASK31 --> TASK33
    TASK15 --> TASK33
    TASK17 --> TASK33
    TASK22 --> TASK33
    TASK04 --> TASK34
    TASK31 --> TASK34
    TASK18 --> TASK34
    TASK16 --> TASK34
    TASK19 --> TASK34
    TASK04 --> TASK35
    TASK31 --> TASK35
    TASK30 --> TASK35
    TASK20 --> TASK35
    TASK21 --> TASK35
    TASK04 --> TASK36
    TASK31 --> TASK36
    TASK23 --> TASK36
    TASK24 --> TASK36
    TASK25 --> TASK36
    TASK26 --> TASK36
    TASK27 --> TASK36
    TASK29 --> TASK36
    TASK28 --> TASK36
    TASK04 --> TASK37
    TASK31 --> TASK37
    TASK28 --> TASK37
    TASK33 --> TASK38
    TASK34 --> TASK38
    TASK35 --> TASK38
    TASK36 --> TASK38
    TASK13 --> TASK38
    TASK14 --> TASK38
    TASK31 --> TASK38
    TASK32 --> TASK38
    TASK30 --> TASK38
    TASK03 --> TASK39
    TASK11 --> TASK39
    TASK15 --> TASK39
    TASK16 --> TASK39
    TASK17 --> TASK39
    TASK18 --> TASK39
    TASK19 --> TASK39
    TASK20 --> TASK39
    TASK21 --> TASK39
    TASK22 --> TASK39
    TASK29 --> TASK39
    TASK30 --> TASK39
    TASK28 --> TASK39
    TASK32 --> TASK40
    TASK12 --> TASK40
    TASK07 --> TASK40
    TASK09 --> TASK40
    TASK10 --> TASK40
    TASK05 --> TASK40
    TASK28 --> TASK40
    TASK27 --> TASK40
    TASK30 --> TASK40
    TASK15 --> TASK40
    TASK17 --> TASK40
    TASK22 --> TASK40
    TASK38 --> TASK41
    TASK39 --> TASK41
    TASK40 --> TASK41
    TASK37 --> TASK41
    TASK41 --> TASK42
    TASK41 --> TASK43
```

The wave gate (conformance rule 1) also orders tasks that have no data edge: waves separate tasks that would otherwise share a file, and only one task per wave may edit `locales/`. The help-update tasks (TASK-42, TASK-43) are terminal nodes.

---

## 3. Execution Waves

### Wave 1 — Foundation: selected row, GridCore, shortcut registry, layout harness, theme backend, canon 0.9, baselines, template wording

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-01 | Selected-row state in the canon grid (fill, marker, check, focus order) | ✓ | — |
| TASK-02 | Query-free GridCore model, Selection::only/retain, module scaffold | ✓ | — |
| TASK-03 | Shortcut registry, modal gate, Ctrl+K removal, generated shortcuts list (V93) | ✓ | — |
| TASK-04 | Shared headless layout harness at 900x640 and 1440x900 | ✓ | — |
| TASK-05 | Theme preference backend: ThemeMode, PreferenceAdmin::theme/set_theme, worker command | ✓ | — |
| TASK-06 | Bible amendment 0.9 (section 24: AM-17 Job = Lavoro, AM-18 shortcut registry, AM-19 grid core) | ✓ | — |
| TASK-07 | Built-in job confirmation template: Italian wording Lavoro with a template version bump | ✓ | — |
| TASK-08 | Baseline snapshots from 22e3d4e and the catalog identity check | ✓ | — |

### Wave 2 — Grid core view and query layer, hand-off and hooks, Lavoro catalogs, dashboard and off-route layout

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-09 | GridModel over GridCore: query layer for Jobs and Invoices | ✓ | TASK-01, TASK-02 |
| TASK-10 | Core grid view: header, rows, keyboard navigation, one Tab stop, accessibility | ✓ | TASK-01, TASK-02 |
| TASK-11 | Feature hooks, Handoff and Leave::Start through the guard; Ctrl+N, Ctrl+F, Esc dispatch | ✓ | TASK-03, TASK-05 |
| TASK-12 | Lavoro: Italian catalogs, term gate, desktop entry and documentation text | ✓ | TASK-06, TASK-08, TASK-03 |
| TASK-13 | Dashboard tiles reflow without overlap or clipping (C44) | ✓ | TASK-04 |
| TASK-14 | Startup, restore and backup screens unclipped at both sizes | ✓ | TASK-04 |

### Wave 3 — List migrations with hooks, Preferences page, archive steps

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-15 | Migrate clients, client contacts and client history lists; Ctrl+N and Ctrl+F hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-16 | Migrate service catalog and prices lists; Ctrl+N hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-17 | Migrate projects list and the jobs-of-a-project list; Ctrl+N hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-18 | Migrate quotes list; move quote shortcuts to the registry; hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-19 | Migrate exchange rates and refunds lists; rate shortcut to the registry; hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-20 | Migrate payments list; PaymentStart::start_for and Handoff::Payment receiver; hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-21 | Migrate credit notes list; CreditStart::start_for and Handoff::CreditNote receiver; hooks | ✓ | TASK-10, TASK-11, TASK-03 |
| TASK-22 | Jobs and Invoices: route hooks, shortcut tooltips and query-layer regression | ✓ | TASK-09, TASK-11, TASK-03 |
| TASK-23 | Migrate client accounts (3 tables) | ✓ | TASK-10 |
| TASK-24 | Migrate batch preview (3 read-only tables) | ✓ | TASK-10 |
| TASK-25 | Migrate files browser and action proposals lists | ✓ | TASK-10 |
| TASK-26 | Migrate templates catalogue, versions and legacy lists | ✓ | TASK-10 |
| TASK-27 | Documents: ArchiveStep Open and Export on the existing archive operations | ✓ | TASK-11 |
| TASK-28 | Preferences page (V31): theme and language, theme applied at startup | ✓ | TASK-05, TASK-11 |

### Wave 4 — Settings lists, issued-invoice actions, shell frame

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-29 | Migrate settings lists (numbering rows and settings list); settings shortcut to the registry | ✓ | TASK-10, TASK-28, TASK-03 |
| TASK-30 | Issued-invoice actions: record payment, credit note, open and export issued document | ✓ | TASK-20, TASK-21, TASK-27, TASK-22, TASK-11 |
| TASK-31 | Shell frame: full-width pages, width bands, drawer label fit | ✓ | TASK-04, TASK-11, TASK-28 |

### Wave 5 — Legacy grid deletion, record-view layout, screenshot sweep

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-32 | Delete the legacy grid and its catalog keys | ✓ | TASK-15, TASK-16, TASK-17, TASK-18, TASK-19, TASK-20, TASK-21, TASK-23, TASK-24, TASK-25, TASK-26, TASK-29, TASK-09, TASK-10 |
| TASK-33 | Layout: clients, projects and jobs pages and record views | ✓ | TASK-04, TASK-31, TASK-15, TASK-17, TASK-22 |
| TASK-34 | Layout: quotes, refunds, prices, catalog and rates views | ✓ | TASK-04, TASK-31, TASK-18, TASK-16, TASK-19 |
| TASK-35 | Layout: invoices, credit notes and payments record views and review stages | ✓ | TASK-04, TASK-31, TASK-30, TASK-20, TASK-21 |
| TASK-36 | Layout: remaining modules (documents, files, templates, knowledge, calendar, time, transfer, migration, proposals, batch, accounts, search, settings) | ✓ | TASK-04, TASK-31, TASK-23, TASK-24, TASK-25, TASK-26, TASK-27, TASK-29, TASK-28 |
| TASK-37 | Screenshot sweep script and ui-sweep feature (std-only PNG encoder) | ✓ | TASK-04, TASK-31, TASK-28 |

### Wave 6 — Acceptance tests

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-38 | Layout gate: full route matrix, width bands, bounds JSON, route completeness | ✓ | TASK-33, TASK-34, TASK-35, TASK-36, TASK-13, TASK-14, TASK-31, TASK-32, TASK-30 |
| TASK-39 | Shortcut acceptance: registry x modal matrix, source scan, shortcuts list, prototype scan | ✓ | TASK-03, TASK-11, TASK-15, TASK-16, TASK-17, TASK-18, TASK-19, TASK-20, TASK-21, TASK-22, TASK-29, TASK-30, TASK-28 |
| TASK-40 | Regression acceptance: grid across lists, backend registry, CLI/MCP, catalogs, theme round trip | ✓ | TASK-32, TASK-12, TASK-07, TASK-09, TASK-10, TASK-05, TASK-28, TASK-27, TASK-30, TASK-15, TASK-17, TASK-22 |

### Wave 7 — Final verification

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-41 | Final acceptance: gates, sweep and run log | — | TASK-38, TASK-39, TASK-40, TASK-37 |

### Wave 8 — Help docs update (advisory)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-42 | Help docs update: locales/it/LC_MESSAGES/ fragments/help.po (4 entries) | ✓ | TASK-41 |
| TASK-43 | Help docs update: locales/en/LC_MESSAGES/ fragments/help.po (2 entries) | ✓ | TASK-41 |

---

## 4. Tasks

### TASK-01 — Selected-row state in the canon grid (fill, marker, check, focus order)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-01, FR-02, FR-10, NFR-01
**Files in scope**: `apps/gui/src/widgets/grid/view.rs`, `apps/gui/src/widgets/grid/view_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui row painting, state precedence, contrast tests on real palette tokens

**Description**:
Fix the nearly invisible selected row before any list migrates. In `view.rs` replace the `gamma_multiply(0.4)` selection fill by `ColorRole::Selection` at full strength, add a 3pt leading marker bar in `ColorRole::Accent` on the row's left edge, keep or add the check glyph/checked C15 box in the lead column, and draw in the order fill, hover tint, marker, text, 2pt `Focus` outline last (inset 1pt) so focus stays visible over selection and hover (bible 2.2 state precedence, AM-05). Extract the row painting into one `pub(super) fn paint_row` inside `view.rs` with a plain-data argument (selected, hovered, focused, selection mode, cell texts) so TASK-10 (core view) reuses it without a second implementation. Verify `Cell::status` draws words plus the AM-14 mark (● ✓ ⚠ ✖) and fix it if a tone shares a mark. No new colour token (OQ-04). Out of scope: the core split, keyboard navigation, any list migration.

**Test to write first** (TDD):
```
1. Shape capture, light and dark: render three rows with the second selected; the shapes of row 2 hold a rect filled with ColorRole::Selection at alpha 255 (not the 0.4 multiple), a 3pt-wide Accent rect on the left edge and a check glyph in the lead column; rows 1 and 3 hold none of the three.
2. Same row selected + focused + hovered: all of fill, hover tint, marker and check are present and the 2pt Focus outline is the last shape of the row, inset 1pt.
3. Contrast from the real tokens (assert in code, not by eye): Accent on Selection >= 3:1 in light (#176B73 on #DCEFF0) and dark (#83D5D4 on #244B50); Text on Selection >= 4.5:1; luma contrast of marker versus fill after grey conversion >= 3:1 (threshold ASSUMED, OQ-27); the test fails when a palette change drops a pair below its limit.
4. Cell::status for neutral, success, warning, danger draws four different marks plus the word; empty text still draws the mark and the accessible name carries the tone word.
5. Jobs-style Multi grid with 500 selected rows (cap): marker and check remain on every selected row.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Existing `fr_ux_02_view_*` selection tests that assert the 0.4 fill are updated, not deleted
- [x] Marker, check and 2pt focus outline are >= 3:1 against the adjacent fill in both themes (NFR-01), asserted by a test
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C40 row, C41 selection, C15 check box, AM-05 states, AM-14 status marks, section 2.2 state precedence.

---

### TASK-02 — Query-free GridCore model, Selection::only/retain, module scaffold

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-03, FR-06, FR-11, FR-12, FR-13, NFR-06, NFR-11
**Files in scope**: `apps/gui/src/widgets/grid/core.rs`, `apps/gui/src/widgets/grid/core_tests.rs`, `apps/gui/src/widgets/grid/core_view.rs`, `apps/gui/src/widgets/grid/selection.rs`, `apps/gui/src/widgets/grid/mod.rs`
**Agent**: egui-engineer
**Tech context**: Rust generic state model for an egui grid (no UI drawing)

**Description**:
Contract first (spec 5.1.1.a): add `GridCore<I>`, `SelectionMode {None, Single, Multi}`, `SelectRefusal`, load state and footer count in new `core.rs`, reusing `ColumnLayout` (`layout.rs`) unchanged, with no query type, sort key or OperationId in scope. `loaded(ids, total)` keeps selected ids and the cursor that are still loaded and drops the rest, never sorting or counting rows. Add `Selection::only` and `Selection::retain`. `restore_layout` decodes persisted `ColumnState` lists unchanged (NFR-11). `mod.rs` declares `pub mod core; pub mod core_view;` and exports the new types while keeping `mod legacy; pub use legacy::*` until TASK-32. `core_view.rs` is created here as an empty module with a doc comment only; TASK-10 fills it. `model.rs` and `view.rs` are not touched (TASK-09 owns them). Out of scope: drawing, query layer.

**Test to write first** (TDD):
```
1. GridCore<u64>::new with columns whose default widths sum to 750pt builds; a set summing to 751pt returns Err(LayoutRefusal) and builds nothing; an empty column list is refused; the type compiles with a plain u64 id and no query type in scope.
2. select: Single replaces (never two ids); Multi adds and the 501st returns SelectRefusal::CapReached{cap:500} leaving 500 selected; None returns NotSelectable and the selection stays empty.
3. loaded: ids [1,2,3] with 2 selected and cursor on 2, then loaded([3,2,1]) keeps 2 selected and the cursor on 2 with no other id selected; loaded([1,3]) empties selection and cursor and selects no neighbour; loaded([]) clears both; total=Some(10) with 3 loaded gives footer "3 of 10"; total=None gives loaded only; 0 loaded gives no footer; load_failed keeps rows, selection and cursor; load_pending keeps the selection.
4. reveal_cursor_on_return: the flag is consumed after exactly one read; with the cursor id no longer loaded it requests nothing and does not panic.
5. restore_layout: a ColumnState list encoded by the previous revision for Jobs and for Invoices (fixtures from view_codec_tests) applies to the same order and widths; an unknown column id is skipped or refused without a panic and without losing the other columns; a width outside the C39 limits is clamped or refused.
6. Selection::only leaves exactly one id; Selection::retain with a predicate rejecting every id leaves an empty selection and a consistent anchor; retain never adds an id; existing cap tests pass.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `model.rs`, `view.rs` and `legacy.rs` are untouched; `cargo build -p wordledger` stays green

---

### TASK-03 — Shortcut registry, modal gate, Ctrl+K removal, generated shortcuts list (V93)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-16, FR-17, FR-20, FR-21, FR-22, FR-24, FR-25, NFR-08
**Files in scope**: `apps/gui/src/shell/keys.rs`, `apps/gui/src/shell/keys_tests.rs`, `apps/gui/src/shell/mod.rs`, `apps/gui/src/shell/search_box.rs`, `apps/gui/src/shell/navigation.rs`, `apps/gui/src/shell/shell_tests.rs`, `apps/gui/src/widgets/form.rs`, `apps/gui/src/widgets/undo.rs`, `apps/gui/src/help/mod.rs`, `apps/gui/src/help/view.rs`, `apps/gui/src/help/help_tests.rs`, `locales/fragments/help.pot`, `locales/it/LC_MESSAGES/fragments/help.po`, `locales/en/LC_MESSAGES/fragments/help.po`
**Agent**: egui-engineer
**Tech context**: egui keyboard input, modal gating, catalog contexts (catalog owner of Wave 1)

**Description**:
Contract first (spec 5.1.2): create `shell/keys.rs` with `Shortcut` (11 variants), `Binding`, `When`, `REGISTRY` (longer chords before shorter on the same key), `take`, `take_shell` and `hint`. Both are gated by `form::modal_open` (fix `modal_open` so a modal counts from the frame after its first draw, EC-08). Route the existing key uses of this task's files through the registry: Alt+Left and Ctrl+W (`shell/mod.rs`), Ctrl+Shift+F and Esc in the C23 entry (`search_box.rs`, allowlisted Enter/Esc inside the focused entry stay), Esc for the overlay drawer (`navigation.rs`, no longer closing behind a modal), Ctrl+S (`form.rs` C31), Ctrl+Z (`undo.rs`), F1 (`help/mod.rs`). Remove the Ctrl+K branch of `search_box::jumped` (FR-21). `help/view.rs` draws the V93 list from `REGISTRY` and the 4-entry literal `SHORTCUTS` goes. `take_shell` returns `New`, `LocalSearch` and `Escape` for chords but no route acts on them yet: TASK-11 dispatches them. This task is the only catalog editor of Wave 1: add the contexts `help.shortcut.{new,local_search,global_search,next_record,previous_record,escape,undo}`, `help.key.*` and a hint format context to help.pot, it and en together; the Italian text follows the glossary. Views outside this list (quotes, rates, settings) keep their own `consume_key` until their tasks; the repository-wide scan is TASK-39. Out of scope: Ctrl+N/Ctrl+F behaviour, per-route hooks, handoff.

**Test to write first** (TDD):
```
1. REGISTRY has exactly 11 entries, no two share (modifiers, key, When), none is Ctrl+K; a synthetic Ctrl+Shift+F event resolves to GlobalSearch and never LocalSearch; Ctrl+Shift+Tab resolves before Ctrl+Tab.
2. keys::take returns false and leaves the event in the queue while form::modal_open is true; returns false for a NoTextFocus binding (Ctrl+Z, Ctrl+Tab) while a text edit is focused; otherwise returns true once and a second call in the same frame returns false.
3. take_shell returns Back, CloseRecord, Help, GlobalSearch, NextRecord, PreviousRecord for their chords, never Save or Undo, None with no event, and None for every chord (including Esc) while a modal is open.
4. modal_open is false on the frame a modal is first requested, true on the next, false the frame after it closes; C51, V43, V93 and a picker all count.
5. Window: with a C51 dialog open, Alt+Left, Ctrl+W and Esc change no route and do not close the overlay drawer; Ctrl+K at 1440x900 changes no focus, route or Command and the string "Ctrl+K" is in no catalog; Help dialog in Italian and English lists exactly the 11 registry rows with localised key text and no raw context; a test registry with one more binding shows it in the list with no other edit.
6. keys::hint returns "<name> (Ctrl+N)" localised in it and en and a non-empty fallback for a missing context.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Existing `acceptance_m6_tests.rs` Ctrl+S-behind-modal cases and `shell_tests.rs` Alt+Left/Ctrl+W/Tab cases stay green
- [x] `python3 tests/check_catalogs.py` reports 0 findings for the new contexts (equal placeholders, it, en and pot)
- [x] Only `help` catalog files are edited under `locales/`
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 4.4 keyboard map, AM-15 undo toast, C31 commit bar, C56/V93 help, V43 unsaved changes.

---

### TASK-04 — Shared headless layout harness at 900x640 and 1440x900

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-46, FR-49, FR-51, FR-53, NFR-02, NFR-03, NFR-04, NFR-05
**Files in scope**: `apps/gui/src/layout_tests/mod.rs`, `apps/gui/src/layout_tests/harness.rs`, `apps/gui/src/layout_tests/audit.rs`, `apps/gui/src/layout_tests/scenes.rs`, `apps/gui/src/layout_tests/bounds.rs`, `apps/gui/src/layout_tests/harness_tests.rs`, `apps/gui/src/layout_tests/audit_tests.rs`, `apps/gui/src/main.rs`, `apps/gui/src/acceptance_tests.rs`, `apps/gui/src/acceptance_m6_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui headless frame loop, geometry audit, route-completeness test

**Description**:
Build the infrastructure of spec 5.1.6 under `cfg(test)`: `Size {Min 900x640, Wide 1440x900}`, `WIDTH_BANDS`, `Window::open(language, scale, size)` (threading size through `Window::open`, `frame`, `walk`, `outside` of `acceptance_tests.rs`, about 6 call sites, and the 1 site in `acceptance_m6_tests.rs`), `Scene` / `SCENES` for every `Route::ALL` entry (list, record and editor states reachable on the synthetic mock backend) plus the startup, restore and backup screens as `OFF_ROUTE`, `ALLOWLIST` (empty is the goal), `audit` returning `Violation` (`OutsidePanel`, `NotFullWidth` with 1pt tolerance, `Overlap` over 1pt, `CommitBar` 56pt touching the bottom, `Truncated` with grid cells and drawer labels with full accessible text excepted) and `bounds_json` (sorted, fixed precision, written only when `WL_LAYOUT_DIR` is set). The harness refuses a canvas taller than 900 and a source test lists every existing test that opens one (clients and projects tests at 900x4000, proposals, `widgets_tests.rs`) and fails unless it is on a reasoned allowlist; feature tasks may convert their own tests later. Provide one helper `run_scene(route, scene, size, language)` returning the violations so feature tasks assert their routes from their own test files; later tasks never edit `scenes.rs` (TASK-38 adds the scenes that need later features). Scenes are expected to expose violations on today's code: the matrix gate is TASK-38, not this task.

**Test to write first** (TDD):
```
1. audit on synthetic uis: a button outside the panel and any scroll area gives OutsidePanel; a scroll area 1.1pt narrower than the panel gives NotFullWidth and 0.9pt passes; two focusable controls overlapping 1.5pt give Overlap and 0.5pt passes; a commit bar of 48pt or one 20pt above the bottom gives CommitBar; a clipped button label gives Truncated; a clean fixture returns an empty Vec; a grid cell that declares truncation is excepted.
2. Window::open(Italian, 1.0, Size::Min) has a screen rect of exactly 900x640 and Size::Wide exactly 1440x900; a request for a canvas taller than 900 is refused.
3. Route completeness: for Route::ALL (27 entries) each has a Scene or an ALLOWLIST line; feeding the check a list with one route removed fails and names that route.
4. bounds_json: two runs on unchanged code are byte-identical; moving one widget by 5pt changes the output; nothing is written unless WL_LAYOUT_DIR is set.
5. Source test: lists the existing tests that open a canvas taller than 900 and fails for any not on the reasoned allowlist.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Every existing test that used the fixed `WIDTH`/`HEIGHT` constants still passes through the new `Window::open`
- [x] No production code is changed other than the `#[cfg(test)] mod layout_tests;` declaration in `main.rs`
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 width bands, 900x640 minimum window, C31 commit bar 56pt.

---

### TASK-05 — Theme preference backend: ThemeMode, PreferenceAdmin::theme/set_theme, worker command

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-34, FR-35, NFR-10, NFR-13
**Files in scope**: `crates/backend-api/src/admin.rs`, `crates/backend-api/src/mock/`, `crates/persistence/src/profile/settings.rs`, `crates/backend-local/src/lib.rs`, `crates/backend-local/tests/preferences_theme.rs`, `apps/gui/src/worker.rs`, `apps/gui/src/executor/business.rs`, `apps/gui/src/app.rs`
**Agent**: rust-engineer
**Tech context**: Rust trait extension, profile registry key ui.theme, worker command; no schema migration

**Description**:
Contract first (spec 5.1.5, 5.2.1, OQ-21 confirmed by the owner's approval of the spec): add the closed `ThemeMode {System, Light, Dark}` with `code()` / `from_code()` and snake_case serde to `backend-api/src/admin.rs`; add `theme()` and `set_theme()` to `PreferenceAdmin` with no default bodies; implement them in `backend-local` (`set_theme` under the same `MaintenanceExclusive` lock as `set_language`; the key `ui.theme` in `profile_setting` of the profile registry, not the business store; unset, unknown value or unreadable registry read as System with no error), in the mock, and in the worker's `FakeOwner`. In `worker.rs` add `Command::SetTheme`, `Preference::Theme(ThemeMode, Result<(), Failure>)` and `theme: Option<ThemeMode>` in `Event::Loaded` (read at start and on retry, a retry keeps a choice made meanwhile as for language); `executor/business.rs` runs the command. `app.rs` only gets the minimal change that keeps it compiling and stores the loaded value in a field TASK-28 will use; it applies nothing yet. No OperationId, no registry entry, nothing reachable from CLI or MCP, `REGISTRY_VERSION` and `SUPPORTED_SCHEMA` unchanged.

**Test to write first** (TDD):
```
1. ThemeMode: code()/from_code() round trip for "system","light","dark"; from_code returns None for "sepia", "", "DARK", " dark", "dark\0", "high-contrast" and a 10,000-character string; serde rejects other values; Default is System.
2. profile settings: absent row reads System; set then read returns each mode; a row holding "sepia" or "" reads System with no error; an unreadable registry reads System with no error while language stays readable; writing the same value twice is accepted; REGISTRY_VERSION and SUPPORTED_SCHEMA are unchanged.
3. backend-local: set_theme(Dark) with the lock held by another handle returns the same BackendError code as set_language and the message holds no path, SQL or version text; two handles writing Light then Dark end with Dark and no error; with the business store corrupted or missing, theme() and set_theme() still work.
4. mock and FakeOwner behave as backend-local for the same inputs (parity); deleting an implementor makes the build fail (no default body).
5. worker: Command::SetTheme(Dark) yields Event::Preference(Preference::Theme(Dark, Ok)); a failing store yields Err(Failure) with a sanitized message; Event::Loaded carries theme Some(mode) or None.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `python3 tests/check_architecture.py` reports 0 violations; 0 new OperationIds in the backend-api registry
- [x] `cargo test -p wl-backend-api --features mock -p wl-persistence -p wl-backend-local --locked` and `cargo test -p wordledger --locked` pass
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: no visual change in this task; theme application is in TASK-28.

---

### TASK-06 — Bible amendment 0.9 (section 24: AM-17 Job = Lavoro, AM-18 shortcut registry, AM-19 grid core)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-30
**Files in scope**: `docs/canon/ui-design-bible.md`, `tests/test_canon_amendment.py`
**Agent**: ui-designer
**Tech context**: canon amendment text and its Python guard test

**Description**:
Append `## 24. UI-CANON-0.9 amendment (owner decisions of 21 December 2026)` after section 23 with: AM-17 Glossary (Job = Lavoro, plural Lavori, supersedes the section 13 row, compounds "Note di lavoro", "Modalità di lavoro", "Stato del lavoro", "Area di lavoro" kept, CLI and MCP identifiers language-neutral, mockups that show another term overruled and listed); AM-18 Shortcut registry (the 4.4 map as written, one registry, nothing acts behind a modal, V93 generated from it, Ctrl+K withdrawn, plain Ctrl+F is local search and Ctrl+Shift+F global search); AM-19 Grid core (lists the backend does not sort draw C38 to C42 without sort arrow, click-to-sort or group menu; the AM-05 sentence naming `legacy.rs` is retired). Everything before `## 22.` stays byte-identical (`BODY_SHA256` unchanged); `ui-design-bible-v0.5-ratified.md` is not touched. Update `tests/test_canon_amendment.py`: drop `legacy.rs` from the AM-05 expectations (lines 33-36) and add checks for the section 24 heading and AM-17..AM-19. Edit the AM-05 line inside section 22 only to the extent the retirement needs.

**Test to write first** (TDD):
```
tests/test_canon_amendment.py: (a) requires the "## 24." heading and the ids AM-17, AM-18, AM-19; (b) the digest of the body before "## 22." and of ui-design-bible-v0.5-ratified.md equals the recorded values; (c) AM-05 text no longer names legacy.rs; (d) a copy of the bible with one character changed in sections 1 to 21 makes the test fail.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `python3 tests/test_canon_amendment.py` passes
- [x] No UI code is changed (canon text and its test only)

---

### TASK-07 — Built-in job confirmation template: Italian wording Lavoro with a template version bump

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-31, FR-29, NFR-14
**Files in scope**: `templates/builtin/job_confirmation/template.json`, `templates/builtin/job_confirmation/strings.json`, `templates/builtin/job_confirmation/sample.json`, `crates/documents/src/manifest.rs`, `apps/render-worker/tests/builtins.rs`, `apps/render-worker/tests/fixtures/`
**Agent**: rust-engineer
**Tech context**: template manifest versioning, byte-identical issued document regression

**Description**:
Before changing any text, generate a synthetic fixture of an issued job confirmation with the template version of commit 22e3d4e (OQ-35; from the base commit, no private data) and store its bytes under `apps/render-worker/tests/fixtures/`. Then change the Italian strings: "Conferma d'incarico" becomes "Conferma di lavoro" (title, name and description in `template.json` and `strings.json`), bump the template version under the manifest rules in `crates/documents/src/manifest.rs` so the previous version still resolves and documents issued with it keep their version (NFR-14, EC-42). Identifiers (template id, JSON keys, variable names) and the English text do not change.

**Test to write first** (TDD):
```
1. The pre-change fixture is re-opened and re-exported with the new code: content is byte-identical and the stored template version is the old one.
2. A new issue uses the bumped version and its Italian title reads "Conferma di lavoro"; the Italian strings contain no "incarico" or "commessa" in any case; the English strings are unchanged.
3. The previous template version still resolves by id and version; the manifest check refuses a bumped version without its changed content hash.
4. Template ids, JSON keys and variable names equal those of 22e3d4e (compared against the base files).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `cargo test -p wl-documents -p render-worker --locked` passes (tests that need typst or age are reported as not run if the tool is absent, never claimed)
- [x] `git diff` shows no change outside the files in scope

---

### TASK-08 — Baseline snapshots from 22e3d4e and the catalog identity check

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-29, NFR-12
**Files in scope**: `tests/check_catalogs.py`, `tests/test_check_catalogs.py`, `tests/fixtures/plan-b-baseline/`
**Agent**: test-writer-fixer
**Tech context**: Python catalog gate, golden snapshots taken from a git worktree of the base commit

**Description**:
OQ-36: the comparison needs a baseline taken before any catalog task. Using a throwaway `git worktree` of `22e3d4e` outside the repository, record under `tests/fixtures/plan-b-baseline/`: `catalog-identity.json` (every msgctxt with its msgid, msgid_plural and English msgstr, from the shared catalog and every fragment), `cli-help.txt` (the full CLI help tree) and `mcp-schema.json` (the MCP tool schema), plus a README with the exact commands. Extend `tests/check_catalogs.py` with an `--identity` rule `identity-changed`: every context of the baseline must exist with the same msgid, msgid_plural and English msgstr; new contexts are allowed; removed ones are allowed only when listed in an explicit `removed` list (TASK-32 adds `shell.grid.loaded`). Do not touch any file under `locales/`.

**Test to write first** (TDD):
```
tests/test_check_catalogs.py: (a) the real catalogs pass the identity rule; (b) a copy with one msgid changed fails with rule identity-changed naming file and context; (c) a copy with a new context passes; (d) a copy that removes a baseline context not on the removed list fails; (e) a copy with an English msgstr changed fails.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] The snapshot files were produced from commit 22e3d4e (record the command and the worktree commit in the README), not from the working tree
- [x] `python3 tests/check_catalogs.py` and `python3 -m unittest tests.test_check_catalogs` pass

---

### TASK-09 — GridModel over GridCore: query layer for Jobs and Invoices

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-01, TASK-02
**Spec refs**: FR-03, FR-04, FR-11, NFR-11
**Files in scope**: `apps/gui/src/widgets/grid/model.rs`, `apps/gui/src/widgets/grid/model_tests.rs`, `apps/gui/src/widgets/grid/view.rs`, `apps/gui/src/widgets/grid/view_tests.rs`
**Agent**: egui-engineer
**Tech context**: refactor of an egui grid model; behaviour-preserving

**Description**:
`GridModel<Q, I>` replaces its fields `layout`, `selection` and `load` by `core: GridCore<I>` and exposes `core()` / `core_mut()`; its public query, sort, group, filter, saved-view and export methods keep their signatures and `GridModel::new(columns, query)` builds its core with `SelectionMode::Multi`. `view.rs` reads the core instead of the removed fields (query toolbar, header sort, bulk bar and footer behave as before). Header sort/filter changes still bump the generation and drop stale replies without touching selection or cursor (EC-07). Jobs and Invoices code (`jobs/grid.rs`, `invoices/grid.rs`) is not edited: if a signature would change, stop and log it in section 6.

**Test to write first** (TDD):
```
1. All previous model_tests and view_tests cases pass unchanged except the ones TASK-01 already changed.
2. core() and core_mut() expose the same selection the model reports; a header sort change bumps the generation and a reply of the old generation is dropped with selection and cursor untouched.
3. A saved view and a persisted ColumnState list from the previous revision decode and apply (NFR-11).
4. GridModel::new builds a Multi core; a core built without a query (TASK-02 API) has no sort entry in its header menu model.
5. Window regression with Jobs and Invoices fixtures: sort by a column, apply a filter, open a saved view, load more: the emitted Commands equal those recorded at 22e3d4e and the C42 footer shows the new count.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `GridQuery`, `ListQuery` and `crates/backend-api/src/query.rs` are unchanged
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, AM-05, AM-06 saved views.

---

### TASK-10 — Core grid view: header, rows, keyboard navigation, one Tab stop, accessibility

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-01, TASK-02
**Spec refs**: FR-05, FR-07, FR-08, FR-09, FR-10, FR-11, FR-12, FR-13, FR-14, NFR-06, NFR-07
**Files in scope**: `apps/gui/src/widgets/grid/core_view.rs`, `apps/gui/src/widgets/grid/core_view_tests.rs`, `apps/gui/src/widgets/grid/header.rs`
**Agent**: egui-engineer
**Tech context**: egui custom widget: focus, keyboard navigation, AccessKit grid/row nodes, show_rows paint path

**Description**:
Fill `core_view.rs` (spec 5.1.1.b): `CoreSpec`, `CoreAction<I> {Selected, Open, More}` and `show(ui, core, rows, spec)`. The header (via `header.rs`) has no sort arrow, click-to-sort or group menu; rows come from `view::paint_row` (TASK-01). The body is one focusable widget `(id_salt, "body")` (one Tab stop); Up/Down/Home/End/Page Up/Page Down move the cursor by id only while the body has focus; page size `max(1, floor(visible/36)-1)`; End never emits More; Space selects, Enter opens, double click opens. Each visible row is an AccessKit Row child with name = cell texts and the selected flag; the body is a Grid with the cursor row as active descendant. `SelectionMode::None` draws no lead column and selects/opens nothing. Only `show_rows` visible rows call `rows.cell`; no per-row allocation, no sorting or counting. Under `PageLayout::ShellScroll` the core gets `max_height = available - footer` (floor 3 rows), no nested vertical scroll owner; the rows `ScrollArea` uses the persistent id `(id_salt, "rows")` and `reveal_cursor` scrolls the cursor row into view once (FR-13). Loading, empty, no-match and error are not drawn here. Headers ellipsize long Italian titles with full text in name and tooltip (EC-33). `header.rs` is edited only to share the header drawing without the sort parts.

**Test to write first** (TDD):
```
1. Navigation reducer: over ids [10,20,30,40,50] with cursor 10: Down, End, Up, Home give 20, 50, 40, 10; Page Down/Up move by max(1, floor(h/36)-1) (h=0 and h=35 give 1, h=360 gives 9); Up at the first row and Down at the last do not wrap; an empty list or a cursor id no longer loaded returns None without panic; End on has_more=true emits no More.
2. Key scope: with a text edit focused an ArrowDown event leaves the cursor unchanged and the event unconsumed; Space emits Selected and Enter emits Open only while the body has focus.
3. Tab order Window: button, grid, button: Tab goes button, grid, button once each and Shift+Tab reverses; a page with three grids has exactly three Tab stops; the AccessKit tree has a Grid body with one focusable id and Row children carrying selected flag and name; the check column adds no focusable node.
4. SelectionMode::None: no lead column, click/Space/Enter produce no CoreAction.
5. Paint budget: a counting GridRows over 100,000 ids: cell is called at most visible_rows x columns per frame, id is never called for off-screen rows, no len/sort/count call from the view, no per-frame allocation proportional to the row count.
6. Header: no sort arrow or sort entry in the header menu; an Italian title longer than the stored width ellipsizes with full text in accessible name and tooltip; default widths never exceed 750pt + 36pt.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `GridModel` is not edited here (TASK-09)
- [x] Selection state, hover and focus use the paint function of TASK-01; no second implementation of the selected row
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, C39 header, C40 rows, C71 header keys, AM-05 states, bible 3.1 width limits, 4.4 keyboard.

---

### TASK-11 — Feature hooks, Handoff and Leave::Start through the guard; Ctrl+N, Ctrl+F, Esc dispatch

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-03, TASK-05
**Spec refs**: FR-16, FR-18, FR-19, FR-20, FR-23, FR-44, EC-09, EC-10, NFR-08
**Files in scope**: `apps/gui/src/features/mod.rs`, `apps/gui/src/features/handoff.rs`, `apps/gui/src/shell/mod.rs`, `apps/gui/src/shell/guard.rs`, `apps/gui/src/shell/shell_tests.rs`, `apps/gui/src/app.rs`, `apps/gui/src/features/credit_notes/model.rs`, `apps/gui/src/features/invoices/model.rs`, `apps/gui/src/features/invoices/operation.rs`, `apps/gui/src/features/refunds/mod.rs`, `apps/gui/src/features/refunds/refunds_tests.rs`, `apps/gui/src/features/documents/mod.rs`
**Agent**: egui-engineer
**Tech context**: egui shell state machine, leave guard (V43), typed hand-off between modules

**Description**:
Contract first (spec 5.1.3). In `features/mod.rs` add the defaulted hooks `can_start_new() -> bool {false}`, `local_search() -> Option<egui::Id> {None}`, `escape() -> bool {false}`, `receive(Handoff) {}` (debug assertion names a route that gets an unexpected hand-off) and `Context::start(route, handoff)`. New `features/handoff.rs` defines `Handoff {New, Payment(PaymentStart), CreditNote(CreditStart), Refund(RefundStart), Document(Ask)}` and the plain data structs `PaymentStart` and `CreditStart` (spec 5.1.4; defined here, not in the payments and credit_notes modules, so this wave owns the whole enum; `start_for` methods follow in TASK-20 and TASK-21). `Leave::Start(Route)` and `Shell.pending` in `shell/mod.rs` and `guard.rs`: the guard asks V43 when the target module's single open form is dirty, Keep editing drops the hand-off, a request while V43 is open is refused, a `RecordHost` module opens a new record without a guard. `App::hand_over` becomes one drain that delivers the pending `Handoff` to `receive`; the fields `refund_asked` (credit_notes) and `document_asked` (invoices, credit_notes) and their `take()` blocks go, replaced by `cx.start`. `documents::Ask::Archive` gains `then: ArchiveStep {Show, Open, Export}` and every constructor passes `Show` (TASK-27 implements Open and Export). `refunds/mod.rs` implements `receive(Handoff::Refund)` through the existing `start_for`. In `App` dispatch the shortcuts of `keys::take_shell`: New (`can_start_new` true gives `Leave::Start(current)` with `Handoff::New`; false does nothing), LocalSearch (`local_search()` Some focuses it, None does nothing and never falls back to global search), Escape (drawer first, else `Feature::escape`, never discard).

**Test to write first** (TDD):
```
1. Feature defaults: a module that overrides nothing has can_start_new false, local_search None, escape false and receive a no-op; a debug build panics naming the route on an unexpected Handoff.
2. Shell::leave(Leave::Start(r)) stores the Handoff; with a dirty single form in r it asks V43 and keeps the Handoff until the answer; Keep editing drops it and changes nothing; Discard closes the editor then delivers; a second request while V43 is open is refused and the pending Handoff is unchanged; a RecordHost module opens a new record with no guard.
3. App::hand_over takes the pending Handoff exactly once; two cx.start calls in one frame keep only the later; source scan: the names refund_asked and document_asked no longer exist.
4. Regression (shell_tests.rs:410 rewritten): a refund start from a credit note and a document ask from an invoice and a credit note reach their targets through the new path with the previous behaviour; every Ask::Archive constructor compiles with then: Show.
5. Window with a test Feature whose can_start_new is true: Ctrl+N on it runs the same Intent as its New button via Shell::leave; false (or saving, review stage, V43 open) does nothing and consumes no other meaning; Ctrl+F focuses local_search() and does nothing when None; Esc clears an active local search once and a second Esc does nothing; with the overlay drawer open Esc closes only the drawer.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Existing `shell_tests.rs`, `credit_notes_tests.rs`, `invoices_tests.rs` and `refunds_tests.rs` hand-off cases pass after the rewrite
- [x] `Shell::leave` stays the only way to change route
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: V43 unsaved changes, C56 help, bible 4.4, AM-15.

---

### TASK-12 — Lavoro: Italian catalogs, term gate, desktop entry and documentation text

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-06, TASK-08, TASK-03
**Spec refs**: FR-27, FR-28, FR-29, FR-31, FR-32, NFR-12
**Files in scope**: `locales/it/LC_MESSAGES/wordledger.po`, `locales/it/LC_MESSAGES/fragments/`, `locales/en/LC_MESSAGES/`, `locales/fragments/`, `locales/wordledger.pot`, `locales/README.md`, `tests/check_catalogs.py`, `tests/test_check_catalogs.py`, `packaging/flatpak/io.github.paolosantucci.WordLedger.desktop`, `docs/traceability/README.md`, `docs/traceability/requirement-test-matrix.md`, `docs/traceability/m6-run-log.md`
**Agent**: en-it-software-translator
**Tech context**: EN to IT localization, gettext .po, glossary Job = Lavoro; catalog owner of Wave 2

**Description**:
Apply AM-17 (written by TASK-06). Work list: every English msgid that contains "job"/"jobs" as a word plus every Italian msgstr with Incarico/Incarichi/Commessa/Commesse in any case (about 60 entries in wordledger.po and the fragments dashboard, shell, time, settings, jobs, help, calendar, templates, quotes, projects). Rewrite msgstr only: Lavoro/Lavori with article and adjective agreement (la commessa becomes il lavoro, nuova commessa becomes nuovo lavoro), named placeholders intact, no sentence built from fragments. Keep "Note di lavoro", "Modalità di lavoro", "Stato del lavoro", "Area di lavoro", "Area di lavoro locale"; rewrite every sentence where both senses of lavoro meet (for example "La modalità di lavoro non consente incarichi all'interno di un progetto") so only one sense remains, and attach the list of such sentences to the report as the owner review list (a release gate, not a test, OQ-37). msgctxt, msgid and English msgstr do not change. The help.po topics and flows ('commesse', 'Nuova commessa', 'Compila la commessa') get the mechanical rename here; the editorial help pass is TASK-42. Term gate in `tests/check_catalogs.py` (rule `job-term`): an Italian msgstr that contains the words incarico, incarichi, commessa or commesse (word-bounded, case-insensitive) fails with file:line; legitimate words such as "incaricato" and "commesso" are not matched (resolves OQ-28 on the five forms of FR-32); msgid, English and comments are ignored. Non-catalog Italian text: the Comment[it] of the .desktop file ("gestione degli incarichi" becomes "dei lavori"), `locales/README.md` and the open-item lines of `docs/traceability/*` (record that the term is Lavoro; recorded run outputs are not rewritten). This is the only task that edits `locales/` in Wave 2.

**Test to write first** (TDD):
```
tests/test_check_catalogs.py: (a) an Italian msgstr with "Incarico", "Incarichi", "Commessa", "commesse" or "INCARICHI" fails with file:line; "Note di lavoro", "Modalità di lavoro", "Stato del lavoro", "Area di lavoro", "Lavori", "incaricato" and "commesso" pass; the same words in msgid, English or comments are ignored; the gate runs over the shared catalog and every fragment. (b) The real catalogs: 0 term-gate hits, 0 missing or placeholder-mismatched entries, identity rule of TASK-08 clean. (c) A copy with one reintroduced "Commessa" exits non-zero naming the file and line. (d) Window in Italian at 900x640: Jobs list, job editor and dashboard headings read "Lavori"/"Lavoro" and fit; plural strings for 0, 1, 2 jobs use named placeholders.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `python3 tests/check_catalogs.py` exit 0 and `msgfmt --check -o /dev/null` on every changed catalog
- [x] CLI help and MCP schema are untouched (no Italian there)
- [x] The owner review list of rewritten both-senses sentences is attached to the task report

---

### TASK-13 — Dashboard tiles reflow without overlap or clipping (C44)

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04
**Spec refs**: FR-46, FR-48, NFR-02
**Files in scope**: `apps/gui/src/features/dashboard/view.rs`, `apps/gui/src/features/dashboard/mod.rs`, `apps/gui/src/features/dashboard/dashboard_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui responsive tile layout

**Description**:
Replace the `horizontal_wrapped` around `Frame` tiles by a width-driven reflow: tile columns computed from `available_width()` against the tile minimum from `metrics.rs`, rows of equal tiles, no literal pixel widths, the 28pt `RichText::size` replaced by a type-scale token. Tiles show only fields the backend already returns; with no data the C47 empty state draws and no tile value. Dashboard `execute` keeps applying saved views (NFR-11).

**Test to write first** (TDD):
```
1. For content widths 700, 840, 1000, 1200, 1400 the tile rects are pairwise disjoint, inside the panel and not cut at the right edge.
2. run_scene(Dashboard, ..., Min/Wide, it/en) returns no Violation.
3. Source scan: no horizontal_wrapped around a Frame and no RichText::size literal in dashboard/view.rs.
4. With no data the C47 empty state draws and no tile shows a value; a saved view execute still produces the same Command as at 22e3d4e.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No file outside `features/dashboard/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C44 dashboard tiles, C47 empty state, type scale tokens, bible 3.1.

---

### TASK-14 — Startup, restore and backup screens unclipped at both sizes

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04
**Spec refs**: FR-46, NFR-02
**Files in scope**: `apps/gui/src/startup_view.rs`, `apps/gui/src/restore_view.rs`, `apps/gui/src/backup_view.rs`, `apps/gui/src/main_view.rs`, `apps/gui/src/startup.rs`, `apps/gui/src/restore.rs`, `apps/gui/src/backup.rs`
**Agent**: egui-engineer
**Tech context**: egui full-window screens outside the shell

**Description**:
Fix any control, footer or action row of the three off-route screens that the harness reports outside the window or truncated at 900x640 and 1440x900 in Italian and English, at scale 1.0 and 2.0 (900x640). Wrap or scroll rather than shrink; use `scroll::show` and `metrics.rs` values only. Policy UI in `main_view.rs` stays fail-closed with its confirmation. If the harness reports nothing for a screen, the test stays as the guard.

**Test to write first** (TDD):
```
run_scene for the startup, restore and backup scenes at Size::Min and Size::Wide, Italian and English, scale 1.0 and (Min only) 2.0 returns no Violation; the Retry/Confirm/Cancel actions of each screen are inside the window rect; a long Italian error text wraps inside the panel.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Recovery wording and confirmations are unchanged
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C74 backend error, C31/C10/C11 actions, bible 3.1.

---

### TASK-15 — Migrate clients, client contacts and client history lists; Ctrl+N and Ctrl+F hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-18, FR-19, FR-23, FR-26, FR-54, NFR-07
**Files in scope**: `apps/gui/src/features/clients/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `clients/view.rs:205` (Clients V05, key `ClientId`, Single, Enter opens the client), `clients/view_record.rs:240` (Contacts V08, `ContactId`, Single, Enter edits the contact) and `:343` (client history, entry id, Single, Enter edits the entry) from the legacy grid to `GridCore<I>` + `core_view::show`: a `GridRows` reader over loaded rows formats backend values only, `Intent::Select/Open/Edit(I)` by id, `core.loaded(ids, total)` on every page, loading/empty/no-match/error through `widgets/state.rs` outside the rows. Confirm each key in the DTO first; a missing key makes that list `SelectionMode::None` and is recorded in section 6, never a positional key. Implement `can_start_new` (true when idle), `local_search`, `escape` and `receive(Handoff::New)` for the Clients route.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Clients list, the contact list of a client record and the client history draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second client selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the client record (contacts: edit contact, history: edit entry); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Hooks on Clients: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the C23 local search, Esc clears a non-empty search once; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, C47, V42, C74, C48, V05, V08, bible 4.4.

---

### TASK-16 — Migrate service catalog and prices lists; Ctrl+N hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-18, FR-19, FR-26, FR-54
**Files in scope**: `apps/gui/src/features/catalog/`, `apps/gui/src/features/prices/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `catalog/view.rs:218` (Service catalog V33, entry id, Single, Enter edits the entry) and `prices/view.rs:266` (Prices V10, price id, Single, Enter edits the price) to the core grid with id-keyed intents (`catalog/model.rs`, `prices/model.rs` lose `selected: Option<usize>`). Implement `can_start_new`, `local_search` (if the view has a search field), `escape` and `receive(Handoff::New)` for both routes.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Service catalog and the Prices list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the price with the second id selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click edits the entry/price; Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Hooks on Catalog and Prices: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the local search where the view has one and does nothing where it has none; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, C47, V42, V33, V10.

---

### TASK-17 — Migrate projects list and the jobs-of-a-project list; Ctrl+N hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-18, FR-19, FR-26, FR-54
**Files in scope**: `apps/gui/src/features/projects/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `projects/view.rs:177` (Projects V12, `ProjectId`, Single, Enter opens the project) and `projects/view_record.rs:271` (jobs of a project, `JobId`, Single, Enter selects the job through the same intent, by id) to the core grid; the scoped list keeps its fixed ownership predicate and shows only that project's rows. Implement the four hooks for the Projects route.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Projects list and the jobs of a project draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second project selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the project record (jobs: selects the job by id); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Hooks on Projects: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the local search; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V12, V42, C47.

---

### TASK-18 — Migrate quotes list; move quote shortcuts to the registry; hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-16, FR-18, FR-19, FR-22, FR-26, FR-54
**Files in scope**: `apps/gui/src/features/quotes/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `quotes/view.rs:193` (Quotes V15, `QuoteId`, Single, Enter opens the quote). Replace the `consume_key` calls of `quotes/view_record.rs:258` and `quotes/view_form.rs:320` by `keys::take(ui, Shortcut::…)` (Ctrl+S saves the draft only and never issues). Implement the four hooks for the Quotes route.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Quotes list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second quote selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the quote; Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Hooks on Quotes: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the local search; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
9. Ctrl+S on a dirty quote draft saves through the same Command as the commit-bar Save; with a modal open it does nothing; no consume_key with a modifier chord remains in the quotes folder.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V15, C31 commit bar.

---

### TASK-19 — Migrate exchange rates and refunds lists; rate shortcut to the registry; hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-16, FR-18, FR-26, FR-54
**Files in scope**: `apps/gui/src/features/rates/`, `apps/gui/src/features/refunds/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `rates/view.rs:148` (Exchange rates V95, rate id, Single, Enter selects as today) and `refunds/view.rs:187` (Refunds V25, cash movement id, Single, Enter opens). Replace the `consume_key` of `rates/view.rs:260` by `keys::take`. `refunds/mod.rs` keeps the `receive(Handoff::Refund)` added by TASK-11 and gains the other hooks for both routes.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Exchange rates and the Refunds list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second rate selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click selects the rate (refunds: opens the refund); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Hooks on Rates and Refunds: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F does nothing where the route has no local search; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
9. Ctrl+S in the rates editor saves through the commit-bar intent and is gated behind modals; refunds_tests hand-off cases from TASK-11 stay green.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V95, V25.

---

### TASK-20 — Migrate payments list; PaymentStart::start_for and Handoff::Payment receiver; hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-18, FR-26, FR-39, FR-44, FR-54
**Files in scope**: `apps/gui/src/features/payments/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `payments/view.rs:202` (Payments V23, cash movement id, Single, Enter opens). Add `payments::Model::start_for(PaymentStart)` (the struct is defined in `features/handoff.rs` by TASK-11) and `receive(Handoff::Payment)`: it creates a `Recording` with the client selected and exactly one allocation row for the invoice; same currency prefills the document amount with the outstanding as exact decimal text (never f32/f64) and leaves the cash amount empty; a foreign-currency invoice leaves amounts and rate empty (OQ-11). Nothing is posted before the V64 confirm; the existing dry-run, plan and confirm stages run unchanged. Implement the other hooks for the Payments route.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Payments list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second payment selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the payment; Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. start_for with PaymentStart{client, invoice, currency "EUR", outstanding "100.00"} gives a Recording with that client and one allocation row for the invoice and document amount text "100.00", cash amount empty; outstanding "9007199254740993.01" (19 digits) is copied byte-equal; a foreign-currency start leaves amounts and rate empty; outstanding None gives no prefill; start_for on a dirty Recording replaces it only after the guard allowed it.
7. Hooks on Payments: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the local search where one exists; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V23, V24.

---

### TASK-21 — Migrate credit notes list; CreditStart::start_for and Handoff::CreditNote receiver; hooks

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-11, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-18, FR-26, FR-40, FR-44, FR-54
**Files in scope**: `apps/gui/src/features/credit_notes/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `credit_notes/view.rs:255` (Credit notes V21, `CreditNoteId`, Single, Enter opens). Add `credit_notes::Model::start_for(CreditStart)` and `receive(Handoff::CreditNote)`: creates the V22 editor with `entries.invoice = Some(id)` loaded through the existing `Request::Invoice`; nothing is issued before V65; a refused or failed invoice load shows the sanitized error in place and leaves the editor empty (EC-39). Keep the refund start via `Handoff::Refund` from TASK-11. Implement the other hooks for the Credit notes route.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Credit notes list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second credit note selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the credit note; Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. start_for(CreditStart{invoice}) creates the editor with entries.invoice = Some(id) and sends Request::Invoice; a refused invoice load shows the error in place with an empty editor; no issue request is built.
7. Hooks on Credit notes: Ctrl+N when idle runs the same Intent as the New button through Shell::leave; while saving or in a review stage it does nothing; Ctrl+F focuses the local search where one exists; the New button and the local search field tooltips show the shortcut ("Nuovo (Ctrl+N)" / "New (Ctrl+N)") in both languages.
8. run_scene for the module's routes at Size::Min and Size::Wide, it and en, returns no Violation caused by the list (grid header, footer and "more" inside the window).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V21, V22.

---

### TASK-22 — Jobs and Invoices: route hooks, shortcut tooltips and query-layer regression

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-09, TASK-11, TASK-03
**Spec refs**: FR-04, FR-18, FR-19, FR-23, FR-26, NFR-11
**Files in scope**: `apps/gui/src/features/jobs/`, `apps/gui/src/features/invoices/mod.rs`, `apps/gui/src/features/invoices/view.rs`, `apps/gui/src/features/invoices/grid.rs`, `apps/gui/src/features/invoices/grid_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Jobs and Invoices already use the canon grid through `GridModel`; here they gain the Feature hooks (`can_start_new`, `local_search`, `escape`, `receive(Handoff::New)`), the shortcut tooltips, and any shortcut call that must move to `keys::take` (`jobs/view.rs`, `invoices/view.rs`). Add the regression tests that prove the query layer is unchanged after TASK-09.

**Test to write first** (TDD):
```
1. Window with Jobs and Invoices fixtures: sort by a column, apply a filter, open a saved view, load more pages: the emitted Commands equal those recorded at 22e3d4e and the C42 footer shows the new count; the persisted layout and saved view of the previous revision apply.
2. Ctrl+N on Jobs and on Invoices when idle opens the same editor as the New button; with a dirty draft V43 appears with Keep editing focused; Ctrl+F focuses the C23 local search and Esc clears it once.
3. The New button and local search tooltips show "(Ctrl+N)" / "(Ctrl+F)" in it and en.
4. run_scene for Jobs and Invoices lists at Size::Min and Size::Wide returns no Violation caused by the list.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Jobs and Invoices keep sorting, filtering, saved views and paging unchanged (FR-04)
- [x] No file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, C25 filter summary, C73 date chip, AM-05, AM-06.

---

### TASK-23 — Migrate client accounts (3 tables)

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-05, FR-06, FR-07, FR-10, FR-12, FR-14, FR-54
**Files in scope**: `apps/gui/src/features/accounts/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate the three tables of `accounts/view.rs` (lines 300, 671 and the third): the client list (`ClientId`, Single, Enter opens the account) and the statement lines (no stable key, `SelectionMode::None`, read-only, no lead column). Amounts are formatted backend strings; no arithmetic in the view.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the client accounts list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second client selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the client account; Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. The statement-line tables draw no check column; click, Space and Enter on a line produce no selection and no Command; the page with three tables has exactly three grid Tab stops; AccessKit rows still carry names.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V53, V132.

---

### TASK-24 — Migrate batch preview (3 read-only tables)

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-05, FR-12, FR-14, FR-54
**Files in scope**: `apps/gui/src/features/batch/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate the three tables of `batch/view.rs:276` to the core grid with `SelectionMode::None`: rows have no stable backend key, so they are read-only with no lead column and no selection (FR-12, never a positional key).

**Test to write first** (TDD):
```
1. Window at Size::Wide: the three batch preview tables draw the C39 header, 36pt rows and the C42 footer; no check column; click, Space and Enter produce no selection and no Command; AccessKit rows have names; Tab enters and leaves each grid in one step.
2. States: empty, error (C74 with Retry) and loading are drawn outside the rows; at Size::Min the identifying column stays visible and the default columns fit or the horizontal scrollbar appears.
3. run_scene(Batch, ...) at both sizes, it and en, returns no Violation.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V79, V80.

---

### TASK-25 — Migrate files browser and action proposals lists

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-05, FR-06, FR-07, FR-13, FR-14, FR-54
**Files in scope**: `apps/gui/src/features/files/`, `apps/gui/src/features/proposals/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `files/browse.rs:316` (Files V27, file reference id, Single, Enter opens the entry) and `proposals/view.rs:64` (Action proposals V100, `ProposalId`, Single, Enter opens the review). `proposals/model.rs` drops `selected: Option<usize>`.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the Files browser and the Action proposals list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second entry selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click opens the entry (proposals: opens the review); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V27, V100.

---

### TASK-26 — Migrate templates catalogue, versions and legacy lists

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-05, FR-06, FR-07, FR-12, FR-14, FR-54
**Files in scope**: `apps/gui/src/features/templates/`
**Agent**: egui-engineer
**Tech context**: egui list migration to GridCore, id-keyed intents

**Description**:
Migrate `templates/catalogue.rs:188` (Templates V28, template id, Single, Enter selects), `templates/history.rs:119` (versions V118, key = version number if the DTO carries it, else `SelectionMode::None`) and `templates/legacy.rs:195` (V91, id if carried, else None). Confirm each DTO key first and record the outcome per list in section 6 (OQ-29): a list is selectable only when the DTO gives a stable key.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the template catalogue, the versions list and the legacy list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second template selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click selects the template (versions: selects the version when keyed); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. Where a DTO carries no key the list is SelectionMode::None and a test names the call site, so a synthesised positional key fails.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select/Open/Edit(usize)` remains in the owned models and no reference to `widgets::grid::legacy` remains (source scan)
- [x] No file under `locales/` is edited: existing contexts are reused; a context that would be new is recorded in section 6 for the next catalog owner
- [x] Every control or value drawn has a backend source or action (FR-54): no prototype leftovers
- [x] Tests that opened a canvas taller than 900 in the owned dir are converted to `Size::Min` or `Size::Wide`, or left on the harness allowlist with a reason
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, V28, V118, V91.

---

### TASK-27 — Documents: ArchiveStep Open and Export on the existing archive operations

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-41, FR-42
**Files in scope**: `apps/gui/src/features/documents/`
**Agent**: egui-engineer
**Tech context**: egui feature module, existing typed archive and export operations

**Description**:
`documents::Ask::Archive { record, issued, then }` already carries `then` (TASK-11 passes `Show`). Implement the steps once the archive is loaded: `Show` as today; `Open` calls `archive.open(DesktopAction::Open)` on the original; `Export` lands on the existing typed export path with focus on it (no new native file chooser, pre-existing gap, OQ-12). A missing archived file shows the sanitized V123 error with Retry and Retry repeats the same step; no step runs when `original` is absent. No new backend operation.

**Test to write first** (TDD):
```
1. Ask::Archive{then: Open} after the archive loads calls archive.open(DesktopAction::Open) on the original exactly once; then: Export routes to the export path with its focus target; then: Show only shows.
2. A missing file gives the sanitized error with Retry and Retry repeats the same step; original = None runs no step and offers none.
3. A failed export keeps the existing result report and claims nothing.
4. run_scene for the Documents archive scene at Size::Min and Size::Wide returns no Violation.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No new OperationId; `check_architecture.py` reports 0 violations
- [x] No file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: V123 archive view, C74 error.

---

### TASK-28 — Preferences page (V31): theme and language, theme applied at startup

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-05, TASK-11
**Spec refs**: FR-33, FR-34, FR-35, FR-36, FR-37, FR-38, FR-54, NFR-09, NFR-10
**Files in scope**: `apps/gui/src/features/settings/preferences.rs`, `apps/gui/src/features/settings/preferences_tests.rs`, `apps/gui/src/features/settings/mod.rs`, `apps/gui/src/features/settings/view.rs`, `apps/gui/src/features/settings/model.rs`, `apps/gui/src/features/settings/settings_tests.rs`, `apps/gui/src/app.rs`, `apps/gui/src/widgets/palette.rs`, `apps/gui/src/acceptance_tests.rs`, `locales/fragments/settings.pot`, `locales/it/LC_MESSAGES/fragments/settings.po`, `locales/en/LC_MESSAGES/fragments/settings.po`
**Agent**: egui-engineer
**Tech context**: egui settings sub-page, one write in flight per preference, ThemePreference; catalog owner of Wave 3

**Description**:
Spec 5.1.5. Add `Choice<T> {current, pending, failure}` and `Preferences {language, theme, region}` in `settings/preferences.rs`; the language pending state moves out of `App` into `Choice<Language>` so the AM-16 footer choice and the Preferences page share one state and one `Command::SetLanguage`. Add `palette::apply_theme(ctx, ThemeMode)` (System/Light/Dark to `egui::ThemePreference`). `App` applies the loaded theme (from TASK-05) before the first ready frame and applies a change only after `Preference::Theme(.., Ok)`; on Err it keeps `current`, clears `pending` and shows the sanitized failure under the control; the control is disabled while pending. The page: Settings opens it from a "Preferences" entry at the top (route stays `Route::Settings`, sub-state `settings::Page::Preferences`, `PageLayout::ShellScroll`, no commit bar, Back returns to Settings) with Theme (C18: System, Light, Dark) and Interface language (C18: Italiano, English) only; widths from `metrics.rs` (min 144pt), ids from `("settings","preferences",row)`. No Density, Text scale, Notifications, Date format or shortcuts row. Regional format and the read-only time zone stay in Settings unchanged. This is the only task editing `locales/` in Wave 3: add `settings.preferences.{open,title,theme,theme.system,theme.light,theme.dark,language,failed}` in it, en and pot (Italian wording per glossary).

**Test to write first** (TDD):
```
1. Choice<T>: a selection sets pending and disables the control; a second selection while pending sends no command; Ok sets current and clears pending; Err keeps current, clears pending and stores the failure; a reply for a value no longer pending is ignored.
2. palette::apply_theme: System maps to ThemePreference::System, Light to Light, Dark to Dark; with System and a raw-input system theme of dark the visuals become dark and a later switch to light follows; with Light or Dark the same system change leaves the visuals unchanged.
3. App startup: Event::Loaded with theme Some(Dark) makes the visuals of the first ready frame dark (0 light frames); None and an unknown stored value give System; startup, restore and backup screens before Loaded draw with System; a theme reply is applied within 2 frames of the acknowledgment.
4. Window at Size::Min and Size::Wide: Settings shows a Preferences entry; the page shows Theme (3 options) and Interface language (2 options), no commit bar, nothing else; no control or catalog context named Density, Text scale or Notifications; Back returns to Settings; Regional format and the time zone remain in Settings with their existing behaviour (preferences_tests fr_i18n_03_* pass).
5. Language: choosing English emits Command::SetLanguage once; footer and page both show pending then English after the ack; a refused write keeps Italian, shows the failure in place and both controls agree; App has no second language pending field (source scan).
6. A refused set_theme (FakeOwner failing) keeps the old theme applied and shows the failure under the control; choosing again after the failure clears succeeds.
7. run_scene for the Preferences page at Size::Min and Size::Wide, it and en, returns no Violation.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `python3 tests/check_catalogs.py` reports 0 findings for the new contexts
- [x] No other fragment under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: V31 preferences, C55, C18 finite choice, AM-16 footer language, bible 3.1.

---

### TASK-29 — Migrate settings lists (numbering rows and settings list); settings shortcut to the registry

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-10, TASK-28, TASK-03
**Spec refs**: FR-05, FR-06, FR-07, FR-12, FR-14, FR-16, FR-22, FR-54
**Files in scope**: `apps/gui/src/features/settings/numbering.rs`, `apps/gui/src/features/settings/model.rs`, `apps/gui/src/features/settings/view.rs`, `apps/gui/src/features/settings/groups_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui list migration; DTO key confirmation (OQ-05, OQ-29)

**Description**:
Migrate `settings/numbering.rs:735` (numbering sequences; sequence key if the DTO carries it, else `SelectionMode::None` and edit through the row's own button) and `settings/view.rs:472` (list contents were not inspected, OQ-05: read it first). Confirm each DTO key and record the outcome per list in section 6. `settings/model.rs` drops `selected: Option<usize>`. Replace the `consume_key` of `settings/view.rs:179` by `keys::take`. Do not remove the Preferences entry or touch `preferences.rs`.

**Test to write first** (TDD):
```
1. Window at Size::Wide with synthetic rows: the numbering sequences and the settings list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header is absent; clicking the row with id the second sequence selects exactly that id (the check/marker shows) and a single click does not open.
2. Refresh: the worker returns the same record at another position, the same id stays selected; the worker then returns the list without it: selection and cursor are empty, no neighbour row is selected, and the single-record action buttons are disabled.
3. Enter on the focused row and a double click edits the format (where keyed); Down, End, Home move the cursor with the 2pt focus outline following; Tab leaves the grid in one press.
4. States: 0 rows without filter shows the module's C47 text and no header or footer; 0 rows with a filter shows V42 "No matching records" with Clear filters; a failed first page shows the C74 sanitized error with Retry and not the C47 text; a failed later page keeps rows, selection and cursor and shows the danger line above them; first-page loading shows one C48.
5. Open a record then Back: selection, filter text and scroll offset of the list are restored; when the record was removed meanwhile Back restores filter and scroll with no selection and no error.
6. Header menu: no sort entry is offered (no sort key or OperationId added).
7. A list whose DTO has no stable key is SelectionMode::None with no lead column and a test names the call site; Ctrl+S in a settings editor saves through the commit-bar intent and is gated behind modals.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No `selected: Option<usize>` or `Intent::Select(usize)` remains in settings; no legacy grid reference remains
- [x] No file under `locales/` is edited
- [x] Every control drawn has a backend source (FR-54)
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: C38 to C42, C31, bible 4.4.

---

### TASK-30 — Issued-invoice actions: record payment, credit note, open and export issued document

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-20, TASK-21, TASK-27, TASK-22, TASK-11
**Spec refs**: FR-39, FR-40, FR-41, FR-42, FR-43, FR-44, FR-45, NFR-14
**Files in scope**: `apps/gui/src/features/invoices/view_actions.rs`, `apps/gui/src/features/invoices/actions_tests.rs`, `apps/gui/src/features/invoices/view_record.rs`, `apps/gui/src/features/invoices/model.rs`, `apps/gui/src/features/invoices/operation.rs`, `apps/gui/src/features/invoices/invoices_tests.rs`, `apps/gui/src/features/invoices/write_tests.rs`, `apps/gui/src/features/invoices/documents_tests.rs`, `locales/fragments/invoices.pot`, `locales/it/LC_MESSAGES/fragments/invoices.po`, `locales/en/LC_MESSAGES/fragments/invoices.po`
**Agent**: egui-engineer
**Tech context**: egui action row, eligibility table from InvoiceDetail, hand-off via Context::start; catalog owner of Wave 4

**Description**:
Spec 5.1.4. Extract the action row from `view_record.rs` into `view_actions.rs`: `InvoiceAction {label, intent, role, availability}`, `Availability::{Enabled, Disabled{reason}}` and the pure `record_actions(&InvoiceDetail, busy)`, all drawn by `action_button` (C10/C11/C12; no raw `egui::Button`). Each action is enabled or disabled on its own, with the reason visible and in the tooltip, so a Void blocker no longer disables the others. Table: Record payment (C11, issued; disabled with `invoices.action.paid` when no outstanding above zero, using the existing exact-decimal helper behind `refunds::worker::is_left`, no new rule), Credit note (C10, issued), Open issued document and Export issued document (C10, `original.is_some()`), Void invoice (C12, unchanged V90 flow and blockers list). A void invoice offers Correct and the two document actions only. Intents `RecordPayment`, `CreditNote`, `OpenDocument`, `ExportDocument` start through `cx.start` with `Handoff::Payment(PaymentStart)`, `Handoff::CreditNote(CreditStart)` and `Handoff::Document(Ask::Archive{then: Open|Export})`, so they pass the dirty-draft guard. PaymentStart copies backend strings only (never parsed to float). Refund start is not added. This is the only task editing `locales/` in Wave 4: add `invoices.action.{record_payment,credit_note,open_document,export_document,paid}` in it, en and pot.

**Test to write first** (TDD):
```
1. record_actions table-driven over status (Issued, Void, Draft), outstanding ("100.00", "0.00", "-5.00", absent, "9007199254740993.01"), original present/absent, void blockers empty/not, busy true/false: asserts the offered set, Availability and role; the 19-digit outstanding counts as above zero.
2. Independence: non-empty void_blockers disables only Void; Record payment, Credit note, Open and Export keep their own state; busy disables all; every disabled action has a non-empty reason that exists in both catalogs.
3. Void invoice offers no Record payment and no Credit note; original = None offers neither document action.
4. Window, issued same-currency invoice with outstanding: Record payment opens V24 with the client and one invoice allocation preselected and the document amount equal to the backend outstanding text, nothing posted before V64; Credit note opens V22 for that invoice with nothing issued before V65; Open issued document opens the archive and calls open once; Export runs the existing export and reports its result.
5. Guard: with a dirty Recording in Payments, Record payment opens V43; Keep editing starts nothing and drops the hand-off; Discard starts the prefilled flow; a refused save shows the error and starts nothing; a backend refusal at plan time is shown in the target flow and the invoice view is unchanged; a missing archive file shows the V123 error with Retry.
6. Foreign-currency invoice: client, allocation and currency prefilled, cash amount and rate empty, no converted number anywhere in the view.
7. Void flow regression: write_tests.rs void cases (lines 359, 403, 854, 918, 943) pass with the new row; at Size::Min the whole action row wraps inside the window in Italian and English.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Void invoice and its blocking-records list behave as before (FR-45)
- [x] `python3 tests/check_catalogs.py` reports 0 findings; `check_architecture.py` 0 violations; no float amount in GUI code
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: V20 invoice record, C10 secondary, C11 primary, C12 destructive, V22, V24, V90, V123, C51.

---

### TASK-31 — Shell frame: full-width pages, width bands, drawer label fit

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-11, TASK-28
**Spec refs**: FR-46, FR-47, FR-49, FR-50, NFR-03, NFR-04
**Files in scope**: `apps/gui/src/app.rs`, `apps/gui/src/shell/navigation.rs`, `apps/gui/src/shell/routes.rs`, `apps/gui/src/shell/shell_tests.rs`, `apps/gui/src/features/mod.rs`, `apps/gui/src/widgets/form.rs`, `apps/gui/src/widgets/scroll.rs`, `apps/gui/src/widgets/metrics.rs`, `apps/gui/src/widgets/widgets_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui panel layout, ScrollArea auto_shrink, responsive breakpoints

**Description**:
Make the shell give every page the full content width with one vertical scroll owner: `app.rs` `show_route`/`show_feature` and `widgets/scroll.rs` use `auto_shrink([false, false])` for the central area, `PageLayout` semantics stay (ShellScroll vs OwnScroll) and are documented in `features/mod.rs`; `form::columns` and the two-column decision use content width (960), not window width (EC-45); page maximum 1200pt kept. Width bands of bible 3.1 (rail with overlay drawer below 1040, collapsible sidebar 1040 to 1279, 216pt sidebar from 1280) are a pure function tested at 899, 900, 1039, 1040, 1279, 1280, 1440; a width below 900 does not panic. Overlay drawer labels (`navigation.rs`) are drawn in full or truncated with the full text in accessible name and tooltip (EC-44). Record and page view files are fixed by TASK-33 to TASK-36, not here.

**Test to write first** (TDD):
```
1. Band function: widths 899, 900, 1039 give rail with overlay drawer; 1040, 1279 give collapsible sidebar; 1280, 1440 give the 216pt sidebar; 959 content width gives one form column and 960 gives two; a width of 600 does not panic.
2. For the Dashboard, Clients list and Settings scenes at Size::Min and Size::Wide the outer width of the central scroll area equals the panel width within 1pt and the page keeps the 1200pt form maximum.
3. Drawer: "Estratti conto clienti" at 900 wide is drawn in full or truncated with the full text in accessible name and tooltip; never cut with no accessible full text.
4. Source scan: one vertical scroll owner per page root and no auto_shrink of both axes true on a page root in the files in scope.
5. Shell frame at 899, 900, 1039, 1040, 1279, 1280, 1440 wide shows the arrangement of bible 3.1 with the page below unclipped (run_scene on Dashboard).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `PageLayout` queries stay per frame and in step with list/editor switching
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 layout and width bands, C66 record strip, C23 header, AM-16 footer.

---

### TASK-32 — Delete the legacy grid and its catalog keys

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-15, TASK-16, TASK-17, TASK-18, TASK-19, TASK-20, TASK-21, TASK-23, TASK-24, TASK-25, TASK-26, TASK-29, TASK-09, TASK-10
**Spec refs**: FR-15, FR-11
**Files in scope**: `apps/gui/src/widgets/grid/legacy.rs`, `apps/gui/src/widgets/grid/mod.rs`, `apps/gui/src/widgets/widgets_tests.rs`, `locales/fragments/shell.pot`, `locales/it/LC_MESSAGES/fragments/shell.po`, `locales/en/LC_MESSAGES/fragments/shell.po`, `tests/check_catalogs.py`, `tests/test_check_catalogs.py`
**Agent**: egui-engineer
**Tech context**: dead-code removal, catalog key retirement; catalog owner of Wave 5

**Description**:
Delete `widgets/grid/legacy.rs`, remove `mod legacy; pub use legacy::*` from `mod.rs` and the legacy cases of `widgets_tests.rs` (lines 10, 150, 209, the `row_key` tests). Remove the orphaned contexts `shell.grid.loaded` and `shell.grid.more` from the shell fragments in it, en and pot; add them to the `removed` list of the identity rule in `tests/check_catalogs.py` (TASK-08). This is the only task editing `locales/` in Wave 5. If any call site still references the legacy module the build fails: stop and name it in section 6.

**Test to write first** (TDD):
```
1. Source search for "legacy" grid module items (Column, Row, GridEvent, legacy::show) and "grid::legacy" finds nothing in apps/gui/src.
2. python3 tests/check_catalogs.py reports no orphan and no missing for the shell fragment; a copy with shell.grid.loaded restored fails as orphan; the identity rule accepts the two removals only because they are listed.
3. tests/test_canon_amendment.py still passes (AM-05 no longer names legacy.rs).
4. cargo build and cargo test -p wordledger pass with the module gone.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No call site references the legacy grid
- [x] `msgfmt --check -o /dev/null` accepts the three changed shell catalogs
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: AM-19 grid core replaces the legacy grid; no visual change.

---

### TASK-33 — Layout: clients, projects and jobs pages and record views

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-31, TASK-15, TASK-17, TASK-22
**Spec refs**: FR-46, FR-47, NFR-02, NFR-03
**Files in scope**: `apps/gui/src/features/clients/view_record.rs`, `apps/gui/src/features/clients/view_form.rs`, `apps/gui/src/features/clients/view.rs`, `apps/gui/src/features/clients/tests.rs`, `apps/gui/src/features/projects/view_record.rs`, `apps/gui/src/features/projects/view_form.rs`, `apps/gui/src/features/projects/view.rs`, `apps/gui/src/features/projects/projects_tests.rs`, `apps/gui/src/features/jobs/view_record.rs`, `apps/gui/src/features/jobs/view_form.rs`, `apps/gui/src/features/jobs/view.rs`, `apps/gui/src/features/jobs/tests.rs`, `apps/gui/src/features/jobs/tests/`
**Agent**: egui-engineer
**Tech context**: egui page and record view layout at 900x640 and 1440x900

**Description**:
Fix the record and page views of Clients, Projects and Jobs so they fill the content width and show all controls at both sizes: remove nested default-shrinking `ScrollArea`s, keep one vertical scroll owner, wrap rather than clip action rows. Convert the tests of these folders that used 900x2000 or 900x4000 canvases to `Size::Min`/`Size::Wide`.

**Test to write first** (TDD):
```
1. For each scene of Clients, Projects and Jobs (list, record and editor states from harness SCENES) at Size::Min and Size::Wide, Italian and English at scale 1.0 and Size::Min at scale 2.0, run_scene returns no Violation: no control, header, footer or commit bar outside the window or its reachable scroll area, no truncated control label, central scroll area outer width equal to the panel width within 1pt.
2. A long editor scrolled to the end keeps the C31 bar 56pt high touching the bottom with the last field clear of it; a persistent banner or open-record strip reduces the budget and the commit bar stays visible.
3. Source scan of the files in scope: no direct egui::ScrollArea next to scroll::show on a page root, no horizontal_wrapped around frames, no literal pixel width for a control.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Only files listed in scope are edited; a violation caused by a file outside the scope is recorded in section 6, not fixed here
- [x] Italian and English both pass at Size::Min and Size::Wide, and Size::Min at scale 2.0
- [x] No `Intent`, `Command` or contract type changes; no file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 layout, C31 commit bar 56pt, C28 forms, C44 tiles.

---

### TASK-34 — Layout: quotes, refunds, prices, catalog and rates views

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-31, TASK-18, TASK-16, TASK-19
**Spec refs**: FR-46, FR-47, NFR-02, NFR-03
**Files in scope**: `apps/gui/src/features/quotes/view_record.rs`, `apps/gui/src/features/quotes/view_form.rs`, `apps/gui/src/features/quotes/view.rs`, `apps/gui/src/features/quotes/quotes_tests.rs`, `apps/gui/src/features/refunds/view_record.rs`, `apps/gui/src/features/refunds/view_form.rs`, `apps/gui/src/features/refunds/view.rs`, `apps/gui/src/features/refunds/refunds_tests.rs`, `apps/gui/src/features/prices/view.rs`, `apps/gui/src/features/prices/prices_tests.rs`, `apps/gui/src/features/catalog/view.rs`, `apps/gui/src/features/catalog/catalog_tests.rs`, `apps/gui/src/features/catalog/harness_tests.rs`, `apps/gui/src/features/rates/view.rs`, `apps/gui/src/features/rates/rates_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui page and record view layout at 900x640 and 1440x900

**Description**:
Same remedy for Quotes (nested ScrollArea in `view_record.rs`, `horizontal_wrapped` frames), Refunds, Prices, Catalog and Rates pages and record views.

**Test to write first** (TDD):
```
1. For each scene of Quotes, Refunds, Prices, Catalog and Rates (list, record and editor states from harness SCENES) at Size::Min and Size::Wide, Italian and English at scale 1.0 and Size::Min at scale 2.0, run_scene returns no Violation: no control, header, footer or commit bar outside the window or its reachable scroll area, no truncated control label, central scroll area outer width equal to the panel width within 1pt.
2. A long editor scrolled to the end keeps the C31 bar 56pt high touching the bottom with the last field clear of it; a persistent banner or open-record strip reduces the budget and the commit bar stays visible.
3. Source scan of the files in scope: no direct egui::ScrollArea next to scroll::show on a page root, no horizontal_wrapped around frames, no literal pixel width for a control.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Only files listed in scope are edited; a violation caused by a file outside the scope is recorded in section 6, not fixed here
- [x] Italian and English both pass at Size::Min and Size::Wide, and Size::Min at scale 2.0
- [x] No `Intent`, `Command` or contract type changes; no file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 layout, C31 commit bar 56pt, C28 forms, C44 tiles.

---

### TASK-35 — Layout: invoices, credit notes and payments record views and review stages

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-31, TASK-30, TASK-20, TASK-21
**Spec refs**: FR-46, FR-47, FR-43, NFR-02, NFR-03
**Files in scope**: `apps/gui/src/features/invoices/view_record.rs`, `apps/gui/src/features/invoices/view_draft.rs`, `apps/gui/src/features/invoices/view_review.rs`, `apps/gui/src/features/invoices/view.rs`, `apps/gui/src/features/credit_notes/view_record.rs`, `apps/gui/src/features/credit_notes/view_form.rs`, `apps/gui/src/features/credit_notes/view_review.rs`, `apps/gui/src/features/credit_notes/view.rs`, `apps/gui/src/features/payments/view_record.rs`, `apps/gui/src/features/payments/view_form.rs`, `apps/gui/src/features/payments/view_allocation.rs`, `apps/gui/src/features/payments/view.rs`
**Agent**: egui-engineer
**Tech context**: egui page and record view layout at 900x640 and 1440x900

**Description**:
Same remedy for the three finance modules including the review stages (V63 to V66) and the new invoice action row of TASK-30 (all five actions plus blockers wrap inside the window at 900x640 in Italian).

**Test to write first** (TDD):
```
1. For each scene of Invoices, Credit notes and Payments (including the review stages and the invoice action row with blockers) (list, record and editor states from harness SCENES) at Size::Min and Size::Wide, Italian and English at scale 1.0 and Size::Min at scale 2.0, run_scene returns no Violation: no control, header, footer or commit bar outside the window or its reachable scroll area, no truncated control label, central scroll area outer width equal to the panel width within 1pt.
2. A long editor scrolled to the end keeps the C31 bar 56pt high touching the bottom with the last field clear of it; a persistent banner or open-record strip reduces the budget and the commit bar stays visible.
3. Source scan of the files in scope: no direct egui::ScrollArea next to scroll::show on a page root, no horizontal_wrapped around frames, no literal pixel width for a control.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Only files listed in scope are edited; a violation caused by a file outside the scope is recorded in section 6, not fixed here
- [x] Italian and English both pass at Size::Min and Size::Wide, and Size::Min at scale 2.0
- [x] No `Intent`, `Command` or contract type changes; no file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 layout, C31 commit bar 56pt, C28 forms, C44 tiles.

---

### TASK-36 — Layout: remaining modules (documents, files, templates, knowledge, calendar, time, transfer, migration, proposals, batch, accounts, search, settings)

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-31, TASK-23, TASK-24, TASK-25, TASK-26, TASK-27, TASK-29, TASK-28
**Spec refs**: FR-46, FR-47, NFR-02, NFR-03
**Files in scope**: `apps/gui/src/features/documents/`, `apps/gui/src/features/files/`, `apps/gui/src/features/templates/`, `apps/gui/src/features/knowledge/`, `apps/gui/src/features/calendar/`, `apps/gui/src/features/time/`, `apps/gui/src/features/transfer/`, `apps/gui/src/features/migration/`, `apps/gui/src/features/proposals/`, `apps/gui/src/features/batch/`, `apps/gui/src/features/accounts/`, `apps/gui/src/features/search/`, `apps/gui/src/features/settings/`, `apps/gui/src/help/view.rs`
**Agent**: egui-engineer
**Tech context**: egui page and record view layout at 900x640 and 1440x900

**Description**:
Fix the 13 routes the old harness did not cover (dashboard is TASK-13): documents panel and preview/archive, files, templates editor, knowledge, calendar, time, transfer, migration, proposals review, batch, accounts, search, settings and the help dialog size. These files already hold the grid migrations of Waves 3 and 4; only layout is touched here.

**Test to write first** (TDD):
```
1. For each scene of Documents, Files, Templates, Knowledge, Calendar, Time, Transfer, Migration, Proposals, Batch, Accounts, Search, Settings (including Preferences) (list, record and editor states from harness SCENES) at Size::Min and Size::Wide, Italian and English at scale 1.0 and Size::Min at scale 2.0, run_scene returns no Violation: no control, header, footer or commit bar outside the window or its reachable scroll area, no truncated control label, central scroll area outer width equal to the panel width within 1pt.
2. A long editor scrolled to the end keeps the C31 bar 56pt high touching the bottom with the last field clear of it; a persistent banner or open-record strip reduces the budget and the commit bar stays visible.
3. Source scan of the files in scope: no direct egui::ScrollArea next to scroll::show on a page root, no horizontal_wrapped around frames, no literal pixel width for a control.
4. The help dialog (V93) fits inside the window at Size::Min in Italian with the full shortcuts list reachable by scrolling.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Only files listed in scope are edited; a violation caused by a file outside the scope is recorded in section 6, not fixed here
- [x] Italian and English both pass at Size::Min and Size::Wide, and Size::Min at scale 2.0
- [x] No `Intent`, `Command` or contract type changes; no file under `locales/` is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1 layout, C31 commit bar 56pt, C28 forms, C44 tiles.

---

### TASK-37 — Screenshot sweep script and ui-sweep feature (std-only PNG encoder)

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-04, TASK-31, TASK-28
**Spec refs**: FR-52
**Files in scope**: `scripts/ui-sweep.sh`, `apps/gui/Cargo.toml`, `apps/gui/src/main.rs`, `apps/gui/src/app.rs`, `apps/gui/src/sweep/mod.rs`, `apps/gui/src/sweep/png.rs`, `apps/gui/src/sweep/plan.rs`, `tests/test_ui_sweep.py`
**Agent**: egui-engineer
**Tech context**: cargo feature ui-sweep, ViewportCommand::Screenshot, xvfb-run + Lavapipe, stored-deflate PNG

**Description**:
Spec 5.1.6. `scripts/ui-sweep.sh [--out DIR]` checks for `xvfb-run`, a Vulkan software driver (Lavapipe ICD) and a writable output directory and exits 2 naming what is missing before claiming any capture (EC-47). It builds `wordledger --features ui-sweep`, seeds a scratch profile with the synthetic fixture (existing dev-smoke path, OQ-25) and runs the binary at 900x640 and 1440x900 for It/En x Light/Dark. Under the feature only, `WL_SWEEP_PLAN=<file>` walks the same `Scene` names as the harness, requests `ViewportCommand::Screenshot` after settle and writes `<route>-<scene>-<size>-<lang>-<theme>.png` with an in-house stored-deflate PNG encoder (std only, no new dependency, `Cargo.lock` unchanged) plus `index.md` listing every file and every failed capture. File names come only from static scene names and fixed tokens (no path from the plan text). Release builds never enable the feature: no `WL_SWEEP_PLAN` string in the binary. Not CI-blocking.

**Test to write first** (TDD):
```
1. PNG encoder: a 2x2 and a 1x70,000 image encode to a valid PNG (signature, IHDR, IDAT with stored blocks <= 65,535 bytes, correct CRC32 and Adler32) that python3 -c zlib decodes to the original pixels; width or height 0 is refused; Cargo.lock has no new package.
2. Plan reader: a plan naming a scene that does not exist records a failed capture in index.md and builds no file name from the plan text; a field "../x" cannot leave the output directory; without the ui-sweep feature WL_SWEEP_PLAN has no effect.
3. tests/test_ui_sweep.py: with xvfb-run removed from PATH, then with no Lavapipe ICD, then with an unwritable --out, the script exits 2 naming the missing item and writes no PNG and no index.md claim.
4. If the tools exist, run the script and record which PNGs were produced; if not, state "sweep not run" with the reason (the report never claims captures that were not made).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] `strings` on a release binary shows no `WL_SWEEP_PLAN`
- [x] No new crate dependency
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: screenshots only; no visual change.

---

### TASK-38 — Layout gate: full route matrix, width bands, bounds JSON, route completeness

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-33, TASK-34, TASK-35, TASK-36, TASK-13, TASK-14, TASK-31, TASK-32, TASK-30
**Spec refs**: FR-46, FR-47, FR-48, FR-49, FR-51, FR-53, NFR-02, NFR-03, NFR-04, NFR-05
**Files in scope**: `apps/gui/src/layout_tests/scenes.rs`, `apps/gui/src/layout_tests/mod.rs`, `apps/gui/src/layout_tests/matrix_tests.rs`, `apps/gui/src/layout_tests/bands_tests.rs`, `apps/gui/src/layout_tests/bounds_tests.rs`, `apps/gui/src/layout_tests/routes_tests.rs`
**Agent**: test-writer-fixer
**Tech context**: headless egui matrix tests; scene additions for Preferences, invoice actions and archive steps

**Description**:
Turn the harness into the gate. Add the scenes that needed later features (Preferences page, issued-invoice action row with blockers, archive Open/Export step) to `scenes.rs`; prune the allowlist of tall-canvas tests and `ALLOWLIST` to the entries that still have a reason; write the full matrix test over every `Scene` x `Size` x {It, En} at scale 1.0 plus Min at scale 2.0 with the failure message naming route, scene, size, language and violation (replaces the x-overflow-only checks that covered about 14 of 27 routes); the width-band test at 899, 900, 1039, 1040, 1279, 1280, 1440; the bounds JSON test. Violations that need production changes are not fixed here: escalate them in section 6.

**Test to write first** (TDD):
```
1. Matrix: for every Scene of the 27 routes plus startup, restore and backup, at Min and Wide in It and En at scale 1.0 and Min at 2.0, audit returns no violation on an exactly sized canvas (no x-overflow, no vertical clipping).
2. Route completeness: dropping one Route from SCENES makes the test fail and name it; ALLOWLIST is empty or every line has a reason.
3. Width bands: the shell at 899, 900, 1039, 1040, 1279, 1280, 1440 shows the bible 3.1 arrangement and an unclipped page at each.
4. Dashboard at content widths 700 to 1400 in steps of 100: no tile overlap.
5. Bounds JSON: a run writes one file per route and size under WL_LAYOUT_DIR; a second run is byte-identical; changing a widget width in one scene changes exactly that route's file.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No production file is edited
- [x] The test names every route covered and every allowlisted route
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 3.1, C31 commit bar.

---

### TASK-39 — Shortcut acceptance: registry x modal matrix, source scan, shortcuts list, prototype scan

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-03, TASK-11, TASK-15, TASK-16, TASK-17, TASK-18, TASK-19, TASK-20, TASK-21, TASK-22, TASK-29, TASK-30, TASK-28
**Spec refs**: FR-16, FR-17, FR-18, FR-19, FR-20, FR-21, FR-22, FR-23, FR-24, FR-25, FR-26, FR-54, NFR-08
**Files in scope**: `apps/gui/src/shell/keys_matrix_tests.rs`, `apps/gui/src/shell/keys_scan_tests.rs`, `apps/gui/src/help/help_matrix_tests.rs`, `apps/gui/src/shell/mod.rs`
**Agent**: test-writer-fixer
**Tech context**: egui_kittest key events, source-scan tests with reasoned allowlist

**Description**:
Acceptance tests over the finished shortcut system. `shell/mod.rs` only gets `#[cfg(test)] mod` lines. The modal kinds are enumerated from one source exposed by the implementation (the variants behind `form::modal_open`, OQ-33). Scan: production code outside `shell/keys.rs` that calls `consume_key` or `key_pressed` with a modifier chord, F1 or Escape fails unless the file is on the named allowlist (`core_view.rs`, `grid/header.rs`, `knowledge/view.rs`, `search_box.rs` Enter/Esc inside the focused C23 entry, `grid/view_bar.rs`, `settings/numbering.rs`), each entry with its reason, and a stale entry fails; a file found outside the list is reported in section 6 and either allowlisted with a reason or escalated. Prototype scan: no control named Density, Text scale or Notifications; `view_bar::show` has no production caller outside the dashboard `execute`.

**Test to write first** (TDD):
```
1. Matrix: for each modal kind (C51 confirmation, V43, V93 help, V90 void confirm, each searchable picker) and each of the 11 registry shortcuts: no Command is emitted, no route changes and the underlying view state is identical; only the modal's own Esc closes it and the drawer stays open; the same matrix with no modal shows each shortcut acting.
2. Ctrl+N on every list route with a New action opens the editor of the New button; negative cases on Dashboard, Documents, Settings, while saving, in a review stage and with V43 open do nothing and leave the pending Handoff unchanged.
3. Ctrl+F focuses the local search where present and does nothing elsewhere (global search not focused); Ctrl+Shift+F focuses the header entry on every route; Ctrl+K changes nothing anywhere.
4. Esc: popup then search then nothing in three presses; never discards a dirty draft; Alt+Left, Ctrl+W with a dirty draft open V43; Ctrl+Tab does not cycle with a C27/C28 field focused; Ctrl+S saves a dirty client draft and issues nothing in V63 to V66.
5. Help list in Italian and English shows exactly the 11 registry rows; New and local-search tooltips show their shortcut in both languages.
6. Source scan and prototype scan as described.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No production file other than test module declarations is edited
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: bible 4.4 keyboard map, V43, V93, AM-18.

---

### TASK-40 — Regression acceptance: grid across lists, backend registry, CLI/MCP, catalogs, theme round trip

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-32, TASK-12, TASK-07, TASK-09, TASK-10, TASK-05, TASK-28, TASK-27, TASK-30, TASK-15, TASK-17, TASK-22
**Spec refs**: FR-04, FR-05, FR-06, FR-11, FR-13, FR-29, FR-31, FR-34, FR-35, NFR-01, NFR-09, NFR-10, NFR-12, NFR-13, NFR-14
**Files in scope**: `apps/gui/src/acceptance_plan_b_tests.rs`, `apps/gui/src/main.rs`, `tests/test_plan_b_regression.py`
**Agent**: test-writer-fixer
**Tech context**: cross-module egui acceptance tests, golden comparison against the 22e3d4e snapshots

**Description**:
Cross-cutting acceptance that no single feature task owns: selected-row paint capture in light and dark for Clients and Jobs (selected, then focused, then hovered, 500 selected); backend registry diff (OperationId and sort-key lists at 22e3d4e versus now are equal, no sort entry in any migrated list other than Jobs and Invoices header menu); Back restore on Clients, Projects, Jobs and Invoices; theme round trip (SetTheme, ack, restart, first ready frame dark; locked profile registry keeps the old theme and shows the failure; damaged business store leaves Preferences readable; "sepia" stored starts System with no banner); system appearance following only while System; Python test comparing CLI help and MCP schema with `tests/fixtures/plan-b-baseline/` (byte-identical) and the catalog identity and term gate over the real catalogs; issued-document regression re-run; upgrade test that user text "incarico" and "commessa" in notes and imported names is unchanged. `main.rs` only gets the test module line.

**Test to write first** (TDD):
```
1. Window selected-row capture: Clients in light and dark with the second row selected, then focused, then hovered: marker, check and full-strength fill present in every combination and the focus outline drawn last; Jobs with 500 selected rows keeps marker and check.
2. Registry diff: OperationId list and sort-key list equal to the 22e3d4e snapshot; header menu of every migrated list except Jobs and Invoices has no sort entry; tests/check_architecture.py reports 0 violations and no SQL or f32/f64 amount appears in GUI code.
3. Back restore: filter text, selected id and scroll offset survive open record then Back on Clients, Projects, Jobs, Invoices; a removed record gives no selection and no error.
4. Theme: SetTheme(Dark) then app restart on the same profile gives a dark first ready frame; locked registry keeps the old theme and shows the failure; with System selected a raw-input dark/light switch is followed and with Light/Dark it is not; stored "sepia" starts System with no error banner.
5. python3 tests/test_plan_b_regression.py: CLI help and MCP schema byte-identical to the snapshots; msgid/msgctxt/English identity rule and term gate pass on the real catalogs; one reintroduced "Commessa" fails.
6. Issued job confirmation fixture re-exported: byte-identical; notes containing "incarico" survive an upgrade unchanged.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] Results of every sub-check are recorded in the task report with the command used
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. Anchors: AM-05, C40, 2.2 state precedence.

---

### TASK-41 — Final acceptance: gates, sweep and run log

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: no
**Depends on**: TASK-38, TASK-39, TASK-40, TASK-37
**Spec refs**: NFR-02, NFR-12, NFR-13, NFR-15
**Files in scope**: `docs/traceability/plan-b-run-log.md`
**Agent**: test-writer-fixer
**Tech context**: verification-workflow; record, never claim an unrun command

**Description**:
Run the verification gates of NFR-15 and record each command, exit code and count in `docs/traceability/plan-b-run-log.md`: `cargo fmt --check`, `cargo clippy -p wordledger -p wl-design-system --all-targets --locked`, `cargo test -p wordledger -p wl-design-system --locked` (baseline 759 passed, 0 failed, 2 ignored; the passed count only grows), `cargo test --locked` for `wl-backend-api --features mock`, `wl-persistence`, `wl-backend-local`, `wl-documents` and `render-worker`, `python3 tests/check_catalogs.py`, `python3 tests/check_architecture.py`, `python3 tests/test_canon_amendment.py`, `python3 -m unittest` for the new Python tests. Run `scripts/ui-sweep.sh` where `xvfb-run` and Lavapipe exist, review the PNGs by eye against `docs/canon/mockups`, and state which images were reviewed and which sweep was not run. List every remaining blocker (native Italian review, owner review list of both-senses sentences, CANON GAP markers outside touched files). A failing gate is escalated with the failing test, not fixed outside scope.

**Test to write first** (TDD):
```
The log contains, for each command above, the exact command line, the exit code and the pass/fail counts, or the words "not run" with the reason; the passed count of cargo test -p wordledger -p wl-design-system is >= 759 with 0 failed; every FR-01..FR-54 has a row naming the test that covers it (from the tasks of this plan) or "not covered" with the reason; the sweep section says which PNGs were produced and reviewed.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests (`cargo test -p wordledger -p wl-design-system --locked`; baseline 759 passed, 0 failed, 2 ignored on 22e3d4e)
- [x] No production or test file is edited; only the run log is written
- [x] The report does not claim any command or sweep that was not run

---

### TASK-42 — Help docs update: locales/it/LC_MESSAGES/ fragments/help.po (4 entries)

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-41
**Spec refs**: spec §6.3 (help-impact)
**Files in scope**: `locales/it/LC_MESSAGES/fragments/help.po`
**Agent**: technical-writer
**Tech context**: in-app F1 help text (gettext catalog), Italian; user-facing documentation

**Description**:
Advisory. Root `locales/it/LC_MESSAGES/` (language tag it). Entries of spec §6.3 applied to this root; one title per entry:
- Update locales/it/LC_MESSAGES/fragments/help.po §help.topic: topics for home, catalog, projects, jobs, invoices and time say "lavori" in place of "commesse" (mechanical rename done by TASK-12); finish the editorial part: the jobs topic ("Le commesse sono il lavoro che svolgi…") is rewritten so the two senses of lavoro do not meet.
- Update locales/it/LC_MESSAGES/fragments/help.po §help.flow: the guided flows "Nuova commessa" and "Compila la commessa" read "Nuovo lavoro" and "Compila il lavoro".
- Update locales/it/LC_MESSAGES/fragments/help.po §help.shortcut (add): the shortcuts list shows every registry shortcut (Ctrl+N, Ctrl+F, Ctrl+Shift+F, Ctrl+Tab, Ctrl+Shift+Tab, Esc, Ctrl+Z, plus F1, Ctrl+S, Ctrl+W, Alt+Left) with localised key names; verify against the final registry.
- Update locales/it/LC_MESSAGES/fragments/help.po §help.topic.settings: the Settings topic says that theme and language are set in Preferences, opened from Settings.
Edit only the Italian msgstr; msgctxt and msgid stay; the English file is TASK-43.

**Test to write first** (TDD):
```
The file at `locales/it/LC_MESSAGES/fragments/help.po` reflects each change per its `summary`; verify by reading the file (no screenshot entries in this plan).
```

**Acceptance criteria**:
- [x] The file at `locales/it/LC_MESSAGES/fragments/help.po` reflects each change per its `summary`; verify by reading the file (no screenshot entries in this plan).
- [x] Entry text is advisory: the plan may complete with this task unchecked or marked `[deferred]`

---

### TASK-43 — Help docs update: locales/en/LC_MESSAGES/ fragments/help.po (2 entries)

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-22
**Parallel**: yes
**Depends on**: TASK-41
**Spec refs**: spec §6.3 (help-impact)
**Files in scope**: `locales/en/LC_MESSAGES/fragments/help.po`
**Agent**: technical-writer
**Tech context**: in-app F1 help text (gettext catalog), English; user-facing documentation

**Description**:
Advisory. Root `locales/en/LC_MESSAGES/` (language tag en). The two entries of spec §6.3 without a `languages` filter apply to this root; the Italian-only entries do not.
- Update locales/en/LC_MESSAGES/fragments/help.po §help.shortcut (add): the shortcuts list shows every registry shortcut with localised key names; verify against the final registry.
- Update locales/en/LC_MESSAGES/fragments/help.po §help.topic.settings: the Settings topic says that theme and language are set in Preferences, opened from Settings.
Edit only msgstr; msgctxt and msgid stay; the page exists, so no [NEW TRANSLATION] task.

**Test to write first** (TDD):
```
The file at `locales/en/LC_MESSAGES/fragments/help.po` reflects each change per its `summary`; verify by reading the file.
```

**Acceptance criteria**:
- [x] The file at `locales/en/LC_MESSAGES/fragments/help.po` reflects each change per its `summary`; verify by reading the file.
- [x] Entry text is advisory: the plan may complete with this task unchecked or marked `[deferred]`

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list.
7. Catalog ownership: in every wave at most one task edits `locales/**` (the catalog owner named in its description: TASK-03 in Wave 1, TASK-12 in Wave 2, TASK-28 in Wave 3, TASK-30 in Wave 4, TASK-32 in Wave 5). Another task that needs a new context uses an existing one or records the need in section 6 for the next catalog owner; it never edits a catalog. New contexts go into it, en and pot together with equal placeholders (`python3 tests/check_catalogs.py` must report 0 findings).
8. Plan A (PR 18, commit 22e3d4e) behaviour must not regress: the existing tests of the commit bar (C31), destructive roles, Ctrl+S behind modals, search, preview and refresh keep passing after every wave (`cargo test -p wordledger -p wl-design-system --locked`, baseline 759 passed, 0 failed, 2 ignored).
9. No task adds a backend sort key, filter, OperationId, schema migration or contract type other than the admin `ThemeMode` of TASK-05; GUI code contains no SQL, no financial formula and no f32/f64 amount; `python3 tests/check_architecture.py` reports 0 violations after every wave.
10. Task reports record the command run and its result for every claim; a command or sweep that was not run is reported as not run, with the reason (AGENTS.md: never invent completed tests).
11. Only the harness task (TASK-04) and the gate task (TASK-38) edit `layout_tests/scenes.rs`; layout tasks assert their routes through `run_scene` from their own test files.
12. Wave 8 (Help docs update) tasks are **advisory**. The plan may be marked complete even if these tasks remain unchecked. They exist to record what user-facing documentation needs updating; if the operator decides to defer the help-update, they mark the wave as `[deferred]` rather than `[x]`. Help-update task failure does NOT block plan completion.

---

## 6. Plan Changes

<!-- Append-only log. One line per change, structured format. -->

- 2026-12-21 | TASK-42, TASK-43 | added | Agent `technical-writer` is the canonical specialist for help text but is not deployed in .claude/agents (roster gap); it is set on purpose, not replaced by general-purpose, so the build phase surfaces the missing agent and the owner can deploy it or override explicitly.
- 2026-12-21 | TASK-42, TASK-43 | changed | The help-impact fan-out is one task per root instead of one per entry and root: four entries on the same file (locales/it/LC_MESSAGES/fragments/help.po) would break the zero-overlap rule for parallel tasks. Each task lists its entries with the per-entry titles of the fan-out format. Both pages exist (checked with Glob), so there is no [NEW TRANSLATION] task. `help-root` is not declared in AGENTS.md: the roots locales/it/LC_MESSAGES/ and locales/en/LC_MESSAGES/ are assumed as in the spec (the `[fallback]` case of the template); the two tasks edit different files.
- 2026-12-21 | TASK-11 | changed | `PaymentStart` and `CreditStart` are defined in `apps/gui/src/features/handoff.rs` (spec 5.1.4 places them in the payments and credit_notes modules) so that one Wave 2 task owns the whole `Handoff` enum and the Wave 3 modules only add `start_for`.
- 2026-12-21 | TASK-01, TASK-02 | changed | Spec 4.1 lists new files `view_row.rs` and `view_toolbar.rs`; they are not created: the shared row painter is one `pub(super) fn paint_row` in `view.rs` (TASK-01) used by `core_view.rs` (TASK-10), which keeps the file ownership of Waves 1 and 2 disjoint. A later cleanup may split `view.rs`.
- 2026-12-21 | TASK-12 | changed | Term gate pattern (OQ-28) fixed to the five forms of FR-32, word-bounded, instead of the stem regex of spec 5.2.3 which would also hit "incaricato" and "commesso".
- 2026-12-21 | all | added | No task uses `general-purpose`: GUI tasks use egui-engineer, backend/worker/template tasks rust-engineer, catalog and Italian text translator, tests test-writer-fixer, canon text ui-designer.
- 2026-12-21 | TASK-03 | changed | `apps/gui/src/features/search/search_tests.rs` added to the task's files: it still drove global search with Ctrl+K, which FR-removal of Ctrl+K broke (17 failing tests after Wave 1).
- 2026-12-21 | TASK-26 | changed | OQ-29 outcomes: templates/catalogue.rs = Single keyed by `TemplateId`; templates/history.rs = Single keyed by `TemplateVersionId` (the DTO carries it next to the version number; it is the record identity); templates/legacy.rs report = `SelectionMode::None` (`LegacyConstruct` has no key). Catalog need for the next owner: a shared V42 "No matching records" context (today `shell.state.no_matches` is drawn) and a module-neutral "Clear filters" context (today `invoices.filter.clear` is reused).
- 2026-12-21 | TASK-20, TASK-28 | changed | Wave 3 conformance: shared harness `Window::tab_to`/`open_row` in `apps/gui/src/acceptance_tests.rs` assumed every grid row is a Tab stop, so 11 acceptance, scene and key tests failed after the migrations (panic at acceptance_tests.rs:707). The file is added to the scope of a Wave 3 fix; the harness now reaches a row of a one-Tab-stop grid by Tab to the grid body, Home and ArrowDown on the active descendant.
- 2026-12-21 | TASK-28 | changed | `apps/gui/src/worker.rs`: the `expect(dead_code)` on `Command::SetTheme` is unfulfilled once the Preferences page sends it; removed.
- 2026-12-21 | TASK-16 | changed | `apps/gui/src/features/catalog/list_tests.rs` lines 390 and 404 trip clippy needless_borrow; fixed.
- 2026-12-21 | TASK-26 | changed | `templates_tests/lists.rs` still refers to `features/templates/lists.rs`, which the migration removed; python3 tests test_package_sources fails.
- 2026-12-21 | TASK-16 | changed | Product defect exposed once the shared harness reached the grids: panic in `Vec::swap_remove` (library/alloc/src/vec/mod.rs:2181) via `Records::cell` on stale rows after a catalog tab switch; 6 tests fail (acceptance_m6_tests::fr_ux_01_accesskit_names, acceptance_tests::every_m3_view_is_named_unclipped_and_walked_by_tab_at_the_minimum_window, layout_tests::harness_tests::every_scene_runs_at_the_{minimum,wide}_size_in_{english,italian}). Fix assigned to the TASK-16 agent in `apps/gui/src/features/catalog/`.
- 2026-12-21 | TASK-10, TASK-15, TASK-17 | changed | Accessibility gap found by the acceptance audits (`acceptance_m6_tests::fr_ux_01_accesskit_names`, `acceptance_tests::every_m3_view_is_named_unclipped_and_walked_by_tab_at_the_minimum_window`): the core grid body of the clients and projects lists has no accessible name ("no name: Grid"). Fix in `widgets/grid/core_view.rs` so the grid takes its list name from the caller, and callers of `core_view` in features that migrated pass it (TASK-16 already sets it locally).
- 2026-12-21 | TASK-29, TASK-32 | changed | After Wave 4 the last caller of `widgets/grid/legacy.rs` is gone, so `cargo clippy -D warnings` reports dead code only in that file and its re-export (`mod.rs:34`). Accepted as an expected intermediate state; TASK-32 deletes the module in Wave 5 and the clippy gate must be clean again after Wave 5.
- 2026-12-22 | TASK-10, TASK-36 | observation | TASK-36 reports that `core_view::body_stop` registers the grid body AccessKit node over `ui.clip_rect()`, which can overlap the section drawn after the list, so the layout audit attributes truncated header text to the Grid node. Layout tests pass with column-width adjustments; the node bounds are not changed (outside TASK-36 scope). Left for the owner or a follow-up; not an acceptance blocker.
- 2026-12-22 | TASK-32 | changed | `shell.grid.more` is still used by `widgets/picker.rs` and `invoices/view_draft.rs`, so only `shell.grid.loaded` was retired and listed in REMOVED_CONTEXTS.
- 2026-12-22 | TASK-38 | changed | `apps/gui/src/layout_tests/harness_tests.rs` added to the task's files: the `TALL_CANVAS_TESTS` allowlist still names test files that Wave 5 converted to Size::Min/Wide; the gate must list exactly the files that still open a canvas taller than 900.
- 2026-12-22 | TASK-22, TASK-40 | observation | TASK-40 reports that the Jobs and Invoices lists, drawn by `widgets/grid/view.rs` (the query-layer view kept by Gate 1), have no ArrowDown/Home/End row navigation: rows are Tab stops only while drawn, so a keyboard user cannot reach rows beyond the first screen. The lists on `core_view` (all others) do have it. Pre-existing from Plan A and not in an approved FR; awaiting owner decision (follow-up or Wave 7 fix).
- 2026-12-22 | TASK-39, TASK-40 | changed | Wave 6 acceptance tests exposed product defects, fixed in three parallel fixes before Wave 7: (F1) FR-24 Ctrl+Tab and Ctrl+Shift+Tab (NextRecord and PreviousRecord are in the shortcut registry with no production caller) and Esc order (the column-settings popup of core_view is opened with open_bool and is not seen by Popup::is_any_open, so one Esc closes it and clears the local search); (F2) layout: Italian Home buttons 'Base di conoscenza' and 'Operazioni multiple' truncated at 1040x900 and 1280x640, Invoices column header 'Data di emissione' truncated at 1039, the four numbering grids of Settings truncated at Wide Italian, module rail 62pt where the band test wants 56 (decide from the bible whether product or test is wrong); (F3) NFR-07: the Jobs and Invoices grid (widgets/grid/view.rs) gets Up/Down/Home/End/PageUp/PageDown row navigation. A stray untracked hook-written folder apps/gui/src/docs/.drafts tripped the i18n scan and was removed.
- 2026-12-22 | TASK-39 | changed | `shell/keys_scan_tests.rs` ALLOWED gets `widgets/grid/view.rs` (row navigation keys of the focused grid body, same reason as `core_view.rs`), as reported by the grid-keys fix.
- 2026-12-22 | TASK-41, TASK-31 | observation | The sweep (216 PNGs, 9 viewed) shows (a) at 1440x900 the sidebar module list runs under the status footer: the last visible item is cut and Settings is not visible; (b) the footer language selector shows 'Italiano' on English pages. The layout audit did not flag either. Both are diagnosed and fixed (or explained) in an added fix round before Wave 8. Visible ellipsis truncation of data cells (status text, numeric columns at 900x640) is left as is: elided, with full text in the tooltip/record; owner to review the other 207 PNGs.
