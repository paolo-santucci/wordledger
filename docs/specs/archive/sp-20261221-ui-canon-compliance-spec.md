> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] Plan B: UI canon compliance

```yaml
# metadata
project: wordlegger
version: 1.0.0
context-priority: high
parent_spec: null  # path to LP-spec if this SP derives from a long-plan phase
milestone: null    # milestone number from LP-plan, if applicable
```

**Date**: 2026-12-21
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: <name, YYYY-MM-DD> · <name, YYYY-MM-DD>
**Status**: archived
**Archived-date**: 2026-12-22
**Plan ref**: `${docs-root}/plans/sp-20261221-ui-canon-compliance-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. No other agent modifies this section.
     Why does this work exist? What user or system problem does it solve?
     Be specific: who is affected, how often, what breaks or is missing.
     If parent_spec is set, ground this section in the parent's §1 and the
     relevant milestone's FRs — do not reinvent context. -->

**Who is affected.** The WordLegger desktop user (a freelance translator working in the GUI), in Italian and in English, at the minimum window of 900x640 and at 1440x900. Plan A (PR 18, commit 22e3d4e) fixed nine defects in everyday paths. A static assessment of this branch against UI design bible 0.6 plus amendments 0.7 and 0.8 (both binding) and the mockups in docs/canon/mockups found the remaining gaps below. They occur on every use of the affected view, not intermittently. Where the bible and a mockup disagree, the bible wins; where a mockup shows data the backend does not give, the view shows nothing for it.

**What is wrong or missing.**

1. Two grids. Only Jobs and Invoices use the canon grid; 21 call sites in 20 files still use the legacy index-based grid, with positional selection, no arrow-key navigation and two Tab stops per grid. The canon grid is bound to a query type whose sort keys exist only for Jobs and Invoices, so other lists cannot move onto it as built.
2. The selected row is nearly invisible: the canon grid draws the selection fill at 40% strength, about 1.2:1 against the row surface, and the check mark is not a reliable cue.
3. Keyboard handling is scattered over six files. Ctrl+N does not exist, plain Ctrl+F (local search) does not exist, Ctrl+K opens a search that the bible does not define, and Alt+Left, Ctrl+W and Esc act behind open modals.
4. Preferences exist only as the last group of Settings. Theme has no model, no storage and no control.
5. Italian "Job" is rendered three ways across the catalogs (Incarico, Commessa, Lavoro); the bible glossary (section 13) says Incarico. The owner has chosen "Lavoro".
6. An issued invoice offers only Void. A single blocker flag disables the whole action row, and payment and credit note cannot be started from the invoice although the backend supports both.
7. Pages and record views shrink to content width, the dashboard wraps tiles badly, and the existing acceptance harness checks about 14 of 27 routes at 900x640 only, on canvases that cannot show vertical clipping. No shared harness or screenshot sweep covers both sizes.
8. Prototype material remains: dead controls in the preferences mockup (Density, Text scale, Notifications), a saved-view bar with no saved views, and similar items that present nothing the backend gives.

**In scope.** Every item above: splitting the grid into a query-free core and a query layer used only by Jobs and Invoices; migrating the listed lists and deleting the legacy grid; a visible selected-row state; one central shortcut registry gated by modal state, with Ctrl+N, plain Ctrl+F, Ctrl+Shift+F kept, Ctrl+K removed and a shortcuts list; amendment 0.9 of the bible (Job = Lavoro) and the Italian rename across catalogs and non-catalog Italian text; a minimal Preferences page (theme System/Light/Dark and language) on the existing settings storage; issued-invoice actions for record payment, credit note and open/export of the issued document; layout fixes and a shared headless layout harness at 900x640 and 1440x900; a screenshot sweep script.

**Out of scope.**

- Plan A defects (fixed in PR 18).
- New backend sort keys, filters, OperationIds, schema migrations or backend features of any kind; the work uses what the backend already gives.
- Merging Home and Dashboard into "Today" (AM-12 later work), density, text-scale and notification settings, high-contrast mode, and any other Preferences control.
- Shortcuts that the bible keyboard map (4.4) does not define, and user-configurable shortcuts.
- Italian renames of CLI and MCP identifiers (they contain no Italian); editing the frozen v0.5 bible file or the mockup images.
- Refund start, and invoice actions beyond record payment, credit note, open and export of the issued document, and the existing Void.
- Resolving the 110 CANON GAP markers outside the files this plan touches.
- Plan A scope: CJK in generated PDFs, right-to-left and complex scripts.

**Assessment.** docs/specs/sp-20261221-ui-canon-compliance-assessment/ (consolidated-inputs.md and five module reports) grounds this section; it was a static review and nothing was run.

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Each requirement: one sentence, uniquely identified, testable (pass/fail).
     Priority column is the single authority — do not use RFC 2119 verbs
     (SHALL/SHOULD/MAY) in the requirement text. -->

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-01 | [Grid] A selected row in every grid is drawn with the selection fill at full strength, a leading selection marker and a check mark, in both themes. | Must |
| FR-02 | [Grid] The 2pt focus outline stays visible on a focused row that is also selected or hovered. | Must |
| FR-03 | [Grid] The canon grid core provides layout, selection, row navigation and footer for any list without requiring a query type, sort key or backend operation. | Must |
| FR-04 | [Grid] Jobs and Invoices keep sorting, filtering, saved views and paging through a query layer on top of the core, with unchanged behaviour. | Must |
| FR-05 | [Grid] Every list view listed in section 7.3 draws its rows with the canon grid core (header, 36pt one-line rows, footer with loaded count) in place of the legacy grid. | Must |
| FR-06 | [Grid] Row selection in every migrated list is keyed by record id and survives a refresh while the record still exists. | Must |
| FR-07 | [Grid] Double click or Enter on a focused row opens that record in every migrated list that has a record view. | Must |
| FR-08 | [Grid] Up, Down, Home, End, Page Up and Page Down move the focused row of a grid without moving a text-edit cursor. | Must |
| FR-09 | [Grid] Each grid is one Tab stop, so Tab leaves the grid after one press and Shift+Tab re-enters it. | Must |
| FR-10 | [Grid] A status cell shows its state as words plus the tone mark of AM-14, never colour alone. | Must |
| FR-11 | [Grid] A migrated list other than Jobs and Invoices shows no sort control and adds no sort key or OperationId to the backend contract. | Must |
| FR-12 | [Grid] A list whose rows have no stable backend key (batch preview, numbering rows, history rows) draws read-only rows with no check column and no selection. | Should |
| FR-13 | [Grid] Back from a record restores the selected row, filters and scroll position of the migrated list it came from. | Should |
| FR-14 | [Grid] Each migrated list shows loading, empty, no-match and error as distinct states outside the rows, and an error never looks like an empty list. | Must |
| FR-15 | [Grid] The legacy index-based grid module and its exports no longer exist in the code base and no call site references them. | Must |
| FR-16 | [Shortcuts] All keyboard shortcuts are defined and handled in one central registry; no view consumes a shortcut key on its own. | Must |
| FR-17 | [Shortcuts] While any modal dialog or layer is open, no registry shortcut acts on the view behind it. | Must |
| FR-18 | [Shortcuts] Ctrl+N starts a new record on the current list route when that route has an eligible New action, through the dirty-draft leave guard, and does nothing otherwise. | Must |
| FR-19 | [Shortcuts] Plain Ctrl+F moves focus to the local search of the current route and does nothing when the route has none. | Must |
| FR-20 | [Shortcuts] Ctrl+Shift+F moves focus to the global search from every route. | Must |
| FR-21 | [Shortcuts] Ctrl+K does nothing and appears nowhere in the application. | Must |
| FR-22 | [Shortcuts] Ctrl+S saves the current editable draft only and never issues a document. | Must |
| FR-23 | [Shortcuts] Esc closes the topmost popup or modal, otherwise clears an active search, and never discards a dirty draft. | Must |
| FR-24 | [Shortcuts] Alt+Left and Ctrl+W go through the dirty-draft leave guard, and Ctrl+Tab cycles open records only when focus is not inside a control with its own Tab semantics. | Must |
| FR-25 | [Shortcuts] The Help dialog lists exactly the shortcuts of the registry, in Italian and English, generated from the registry. | Must |
| FR-26 | [Shortcuts] The New button and the local search field show their shortcut in the tooltip. | Could |
| FR-27 | [Lavoro] Italian catalog strings use "Lavoro" (plural "Lavori") for Job in every fragment, in place of Incarico and Commessa. | Must |
| FR-28 | [Lavoro] "Note di lavoro", "Modalità di lavoro" and "Stato del lavoro" stay unchanged, and every sentence where the two senses of lavoro meet is rewritten to read unambiguously. | Must |
| FR-29 | [Lavoro] English strings keep "Job", and catalog msgids, msgctxt, CLI and MCP identifiers, JSON keys and exit codes are unchanged. | Must |
| FR-30 | [Lavoro] The bible records Job = Lavoro in an amendment 0.9 section, and the frozen v0.5 file and sections 1 to 21 are not edited. | Must |
| FR-31 | [Lavoro] Italian text outside the catalogs (built-in template text, dictionary data, desktop entry, locale README) uses "Lavoro", and already issued documents are unchanged. | Must |
| FR-32 | [Lavoro] The catalog check fails when an Italian entry for Job uses Incarico or Commessa. | Should |
| FR-33 | [Preferences] A Preferences page offers only a Theme choice and a Language choice, with no Density, Text scale or Notifications control. | Must |
| FR-34 | [Preferences] Choosing System, Light or Dark stores the choice in the existing settings storage and applies it only after the store acknowledges, keeping the old value and showing the failure in place when the write fails. | Must |
| FR-35 | [Preferences] The stored theme is applied before the first ready frame at startup, and an unknown stored value falls back to System without an error. | Must |
| FR-36 | [Preferences] The application follows the operating-system appearance only while System is selected. | Must |
| FR-37 | [Preferences] Choosing a language in Preferences uses the existing language command, and the status footer language choice shows the same state. | Must |
| FR-38 | [Preferences] The regional format control and the read-only time zone stay reachable in Settings with unchanged behaviour. | Should |
| FR-39 | [Invoice actions] An issued invoice with an outstanding balance offers Record payment, which opens the payment record flow with the client and the invoice allocation preselected. | Must |
| FR-40 | [Invoice actions] An issued, non-void invoice offers Credit note, which opens the credit note draft flow for that invoice. | Must |
| FR-41 | [Invoice actions] An issued invoice offers Open issued document, which opens its archived document. | Must |
| FR-42 | [Invoice actions] An issued invoice offers Export issued document, which exports its archived document through the existing document export operation. | Should |
| FR-43 | [Invoice actions] Each issued-invoice action is enabled or disabled on its own, and a disabled action shows its reason, so a Void blocker no longer disables the other actions. | Must |
| FR-44 | [Invoice actions] Starting a payment or credit note from an invoice passes through the dirty-draft leave guard. | Must |
| FR-45 | [Invoice actions] Void invoice and its blocking-records list keep their current behaviour. | Must |
| FR-46 | [Layout] Every route view shows all its controls, header, footer and commit bar inside the window, or reachable by scrolling, at 900x640 and 1440x900 in Italian and English. | Must |
| FR-47 | [Layout] Page and record views fill the full content width of the central panel instead of shrinking to their content. | Must |
| FR-48 | [Layout] Dashboard tiles reflow without overlap or clipping at 900x640 and 1440x900. | Must |
| FR-49 | [Layout] The navigation and column arrangement follow the width bands of bible 3.1 at the widths 899, 900, 1039, 1040, 1279, 1280 and 1440. | Must |
| FR-50 | [Layout] Navigation labels in the overlay drawer are fully readable in Italian, or truncated only with the full text in the accessible name and tooltip. | Should |
| FR-51 | [Layout] A shared headless layout harness runs every route of Route::ALL at 900x640 and 1440x900 in both languages and fails when a route is not covered. | Must |
| FR-52 | [Layout] A sweep script captures the real application at both sizes, both languages and both themes into PNG files with an index. | Should |
| FR-53 | [Layout] The harness writes a bounds JSON per route and size so that layout regressions show as a diff. | Could |
| FR-54 | [Prototype] No view draws a control or value that has no backend source or action, including the dead Density, Text scale and Notifications controls and the saved-view bar on lists without saved views. | Must |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Omit rows that do not apply — do not fill placeholder rows. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Accessibility | The selected-row marker, check and focus outline are distinguishable without colour and meet non-text contrast. | Marker, check and 2pt focus outline at least 3:1 against the adjacent fill in light and dark; text on the selection fill at least 4.5:1; greyscale rendering still shows the selected row [ASSUMED] |
| NFR-02 | Layout | No clipped controls on any route. | 0 clipped or out-of-panel controls, commit actions or truncated control labels across 27 routes x 2 sizes (900x640, 1440x900) x 2 languages, at scale 1.0, and at scale 2.0 for 900x640 [ASSUMED] |
| NFR-03 | Layout | Pages fill the content width. | Central scroll area outer width equals panel width within 1pt on 100% of routes at both sizes |
| NFR-04 | Layout | Width bands behave as in bible 3.1. | 7 widths tested (899, 900, 1039, 1040, 1279, 1280, 1440) with 0 failures |
| NFR-05 | Layout | Every route is covered by the harness. | 27 of 27 Route::ALL variants covered or on an explicit allowlist; a missing route fails the test |
| NFR-06 | Performance | The grid paint path stays cheap for large lists. | Frame time with 100,000 loaded rows at most 16 ms p95 headless on the development container, with 0 per-row allocations and 0 sorting or counting of loaded rows in the view [ASSUMED] |
| NFR-07 | Accessibility | Keyboard use of grids. | Exactly 1 Tab stop per grid; 100% of rows reachable with arrow, Home, End, Page Up and Page Down; row accessible name includes the selected state |
| NFR-08 | Keyboard | Shortcuts never act behind modals. | 0 registry shortcuts act on the underlying view across every modal kind (C51, V43, Help, pickers) in a registry x modal test |
| NFR-09 | Responsiveness | Theme change is applied promptly. | Theme applied at most 2 frames after the store acknowledgment; startup theme set before the first ready frame (0 light flashes with stored Dark) [ASSUMED] |
| NFR-10 | Reliability | Preferences survive bad data and a damaged business store. | Unknown stored theme value gives System with 0 errors; Preferences readable with the business store damaged; 0 new schema migrations |
| NFR-11 | Compatibility | Existing grid layouts and saved views keep working. | 100% of persisted Jobs and Invoices layouts and saved views from the previous revision decode and apply |
| NFR-12 | Localization | Italian and English are equivalent and the glossary is applied. | 0 missing or placeholder-mismatched entries from tests/check_catalogs.py; 0 Italian entries or non-catalog Italian texts for Job using Incarico or Commessa; 0 changes to msgid, msgctxt, CLI or MCP identifiers |
| NFR-13 | Architecture | Adapter boundaries and exact arithmetic are preserved. | 0 violations from tests/check_architecture.py; 0 SQL or financial formulas in GUI code; 0 f32 or f64 amounts; 0 new OperationIds, sort keys or backend contract types |
| NFR-14 | Data integrity | Issued documents are never altered. | Byte-identical content of 100% of issued fixtures after the rename and template text changes |
| NFR-15 | Verification | Results are reported, not assumed. | cargo fmt --check, cargo clippy -p wordlegger -p wl-design-system --all-targets --locked, cargo test -p wordlegger -p wl-design-system --locked (baseline 759 passed, 0 failed), tests/check_catalogs.py, tests/check_architecture.py and tests/test_canon_amendment.py all run with 0 failures; the report names which sweep was run and which was not |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

Canon in force: `docs/canon/ui-design-bible.md` 0.6 plus amendments 0.7 (section 22) and 0.8 (section 23), and amendment 0.9 (section 24) written by this plan. Component names below are canon IDs (C04, C23, C31, C38 to C43, C47, C48, C51, C55, C56, C66, C74) and view IDs (V20, V22, V24, V31, V43, V93, V123). Code names (`GridCore`, `Shortcut`, `Handoff`) are implementation names for those canon components, not new components. All work is in the GUI adapter except one additive change to `PreferenceAdmin` (section 5.1.5) and the bible amendment. There is no schema migration, no new OperationId, no sort key, and nothing reaches the CLI or MCP.

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| C38 to C42 grid core, `apps/gui/src/widgets/grid/core.rs` + `core_view.rs` + `view_row.rs` | New (split out of `model.rs` and `view.rs`) | Query-free `GridCore<I>`: column layout, selection by id, cursor (focused row), load state and footer count (C42); its view draws the C39 header (no sort arrow), C40 rows with the selected state of AM-05, one Tab stop with arrow/Home/End/Page navigation, and the footer. Used by every list. |
| C38 query layer, `widgets/grid/model.rs` (`GridModel<Q, I>`) + `view.rs` + `view_toolbar.rs` | Existing, reduced | Wraps a `GridCore<I>` and adds `GridQuery`, sort (single key, AM-05), group, filters, date chip (C73), export and bulk bar (C41). Used only by Jobs and Invoices (FR-04, FR-11). |
| `widgets/grid/selection.rs` | Existing | Gains `only(id)` (single selection) and `retain(ids)` (drop ids that left after a refresh, FR-06). |
| `widgets/grid/legacy.rs` and `pub use legacy::*` | Existing, **deleted** | Index-based grid with positional selection (FR-15). The catalog key `shell.grid.loaded` goes with it. |
| `widgets/grid/view_bar.rs` (AM-06 saved-view bar) | Existing | Unchanged and still drawn by no list; core lists can never draw it (FR-54). Dashboard `execute` keeps applying saved views (NFR-11). |
| 21 legacy call sites in 20 files under `features/` (table 5.1.1.c) | Existing | Each gets a `GridRows<I>` reader over its loaded rows, a `GridCore<I>` in its model and id-keyed intents in place of `Intent::Select(usize)` / `Open(usize)`. Loading, empty (C47), no-match (V42) and error (C74) stay outside the rows through `widgets/state.rs` (FR-14). |
| Shortcut registry, `apps/gui/src/shell/keys.rs` | New | The only table of application shortcuts (bible 4.4, AM-15 Ctrl+Z) and the only production caller of `consume_key` for them. Gated by `form::modal_open`. Feeds the V93 shortcuts list (FR-16 to FR-25). |
| `shell/mod.rs`, `shell/search_box.rs`, `shell/navigation.rs`, `shell/records.rs` | Existing | Read shell shortcuts from the registry (Alt+Left, Ctrl+W, Ctrl+Tab, Ctrl+Shift+F, Esc for the drawer); Ctrl+K removed; `Leave::Start` added to the guard; pending `Handoff` delivered on arrival. |
| `features/mod.rs` (`Feature`, `Context`) | Existing | `Feature` gains defaulted hooks: `can_start_new`, `local_search`, `escape`, `receive`. `Context` gains `start(route, handoff)`. Existing modules compile unchanged. |
| `widgets/form.rs` (C31 commit bar), `widgets/undo.rs` (AM-15 toast), `help/mod.rs` (F1), `features/quotes/view_record.rs`, `view_form.rs`, `features/rates/view.rs`, `features/settings/view.rs` | Existing | Replace their own `consume_key` calls with `keys::take(ui, Shortcut::…)`. |
| `help/view.rs` (V93, C56) | Existing | Draws the shortcuts list from `keys::REGISTRY` in place of the 4-entry literal table (FR-25). |
| `app.rs` `hand_over` | Existing | One drain for `Handoff` (refund, document, payment, credit note, new record) in place of per-field `take()` blocks. |
| V20 invoice actions, `features/invoices/view_actions.rs` | New (extracted from `view_record.rs`) | One `InvoiceAction` table with per-action eligibility and reason, all drawn by `action_button` (C10/C11/C12). Adds Record payment, Credit note, Open issued document, Export issued document (FR-39 to FR-45). |
| `features/payments/model.rs`, `features/credit_notes/model.rs` | Existing | `start_for(PaymentStart)` and `start_for(CreditStart)`, following `refunds::Model::start_for`. |
| `features/documents/mod.rs` (V123), `documents/archive.rs` | Existing | `Ask::Archive` gains `then: ArchiveStep` (show, open, export) so the invoice actions land on the existing archive operations. |
| V31 Preferences page, `features/settings/preferences.rs` (C55) | Existing, reworked | A Settings sub-page with Theme (C18, System/Light/Dark) and Language (C18). One `Choice<T>` state per preference, also read by the AM-16 footer language choice (FR-33 to FR-37). Regional format and time zone stay in the Settings page (FR-38). |
| `widgets/palette.rs` | Existing | `apply_theme(ctx, ThemeMode)` maps to `egui::ThemePreference`; `install` unchanged. |
| `apps/gui/src/worker.rs` | Existing | `Command::SetTheme`, `Preference::Theme`, `Event::Loaded.theme`. |
| `crates/backend-api/src/admin.rs` (`PreferenceAdmin`, `ThemeMode`) | Existing, additive | `theme()` / `set_theme()` and the closed `ThemeMode` enum (bible 8.2 line 385 names it). Not an OperationId, not in the registry, not reachable from CLI or MCP. |
| `crates/persistence/src/profile/settings.rs`, `crates/backend-local/src/lib.rs` | Existing | Store the theme as the `profile_setting` key `ui.theme` in the profile registry (not the business store); damaged or unknown value reads as System. |
| `locales/{it,en}/LC_MESSAGES/**`, `locales/**.pot`, `tests/check_catalogs.py` | Existing | Italian Job = Lavoro; new keys for shortcuts, Preferences, invoice actions; term gate (FR-27 to FR-32). |
| Non-catalog Italian: `templates/builtin/job_confirmation/{template,strings}.json`, `packaging/flatpak/*.desktop`, `locales/README.md`, `crates/persistence/src/dictionary/`, `docs/traceability/*` | Existing | Rename per FR-31; the built-in template gets a new template version so issued documents keep theirs (NFR-14). |
| Bible `docs/canon/ui-design-bible.md` section 24, `tests/test_canon_amendment.py` | Existing, appended | Amendment 0.9 (AM-17 glossary Job = Lavoro, AM-18 shortcut registry and Ctrl+K, AM-19 grid core). Test drops `legacy.rs` from AM-05 and checks section 24 (FR-30). |
| Layout harness, `apps/gui/src/layout_tests/` (`harness.rs`, `audit.rs`, `scenes.rs`, `routes_tests.rs`) | New | Every `Route::ALL` entry plus startup, restore and backup screens at 900x640 and 1440x900, IT and EN, scale 1.0 (and 2.0 at 900x640); geometry audit; route-completeness test; bounds JSON (FR-46 to FR-53). Reuses `acceptance_tests.rs` `Window`, parameterised by size. |
| Screenshot sweep, `scripts/ui-sweep.sh` + cargo feature `ui-sweep` in `apps/gui` | New | Runs the real binary under `xvfb-run` with Lavapipe, walks a fixed plan and writes PNG plus `index.md` (FR-52). Not CI-blocking; release builds do not enable the feature. |
| Shell frame and pages, `app.rs` `show_route`/`show_feature`, `features/*/view_record.rs`, `features/dashboard/view.rs`, `shell/navigation.rs` | Existing | Full-width pages (one vertical scroll owner, `auto_shrink([false,false])`), dashboard tile reflow (C44) without `horizontal_wrapped` around frames, drawer label truncation with accessible full text (FR-47 to FR-50). |

### 4.2 Component interactions

Shortcut dispatch, with the modal gate and the guard (FR-16 to FR-24):

```mermaid
sequenceDiagram
    participant U as User
    participant A as App (show_ready)
    participant K as shell::keys
    participant S as Shell
    participant G as V43 guard
    participant F as Feature (current route)
    U->>A: key event (Ctrl+N)
    A->>F: draw page (views call keys::take for Save, Undo)
    A->>K: take_shell(ui) after the page
    alt form::modal_open(ui) is true
        K-->>A: None (event left unconsumed)
    else no modal
        K-->>A: Some(Shortcut::New)
        A->>F: can_start_new()?
        alt not eligible
            A-->>U: nothing happens
        else eligible
            A->>S: leave(Leave::Start(route)) + pending Handoff::New
            S->>G: target module has a dirty single form?
            alt dirty
                G-->>U: V43 (Keep editing focused)
                U->>G: Discard / Save / Keep editing
                G-->>S: Leave::Start(route) or nothing (Keep editing drops the Handoff)
            end
            S->>F: arrive: close_editor, then receive(Handoff::New)
        end
    end
```

Issued-invoice action hand-off to another module (FR-39, FR-40, FR-44); the same path carries Ctrl+N, refunds and document asks:

```mermaid
sequenceDiagram
    participant V as invoices::view_actions (V20)
    participant M as invoices::Model
    participant C as Context
    participant S as Shell / V43 guard
    participant A as App::hand_over
    participant P as payments::Model (V24)
    participant W as records worker
    V->>M: Intent::RecordPayment
    M->>C: start(Route::Payments, Handoff::Payment(PaymentStart))
    C-->>S: requested = Leave::Start(Payments), handoff kept by Shell
    S->>S: guard: payments has a dirty Recording?
    S-->>A: arrive(Leave::Start(Payments))
    A->>P: receive(Handoff::Payment), then start_for(start)
    P->>W: on Review, dry-run then plan then confirm (V64), keyed
    W-->>P: plan / refusal shown in place
```

Theme preference round trip (FR-34, FR-35):

```mermaid
sequenceDiagram
    participant P as Preferences page (V31)
    participant W as worker
    participant B as PreferenceAdmin (backend-local)
    participant R as profile registry (profile_setting)
    participant A as App / palette
    P->>W: Command::SetTheme(Dark) (Choice.pending = Dark)
    W->>B: set_theme(Dark) under MaintenanceExclusive
    B->>R: upsert ui.theme = "dark"
    R-->>B: ok / error
    B-->>W: Result
    W-->>A: Event::Preference(Theme(Dark, Ok))
    A->>A: palette::apply_theme(ctx, Dark), Choice.current = Dark
    Note over P,A: On Err: current kept, failure shown under the control, nothing applied
```

### 4.3 Data flow

**Lists.** The worker returns a page of typed rows (unchanged requests). The feature model stores them and owns a `GridCore<I>`. Each frame the view wraps the rows in a `GridRows<I>` reader that formats backend values only (no arithmetic, no sorting, no counting), calls `core_view::show` and maps the returned `CoreAction<I>` to its own intents (`Select(I)`, `Open(I)`, `More`). On a refresh the model calls `core.loaded(ids)`: ids that are gone drop out of the selection and the cursor, the others stay (FR-06). Jobs and Invoices go through `GridModel<Q, I>`, which owns the core and turns header and filter changes into a new query and generation as today.

**Back restore (FR-13, answers OQ-18).** Selection, cursor and filters live in the feature model, which outlives the route change. The rows `ScrollArea` uses the persistent id `(id_salt, "rows")`, so egui keeps its offset across routes; on return the core asks once to scroll the cursor row into view if that id is still loaded. No positional id is needed.

**Shortcuts.** One pass per frame: the page is drawn first; views that own a contextual shortcut (Ctrl+S in the C31 bar, Ctrl+Z in the AM-15 toast) call `keys::take`, which consumes the event only when not gated and only when the caller will act. After the page, `App` calls `keys::take_shell` for the shell shortcuts and dispatches them to the shell or to the current `Feature` hook. Anything that changes route or closes a form becomes a `Leave` through `Shell::leave`, never a direct state change.

**Hand-off.** A view asks `cx.start(route, handoff)`. The shell keeps the `Handoff` with the pending `Leave::Start(route)`; on arrival `App::hand_over` delivers it to the target feature's `receive`. If the guard ends with Keep editing, the hand-off is dropped and nothing changes. The target builds its own draft from the hand-off (exact decimal strings copied from `InvoiceDetail`, never parsed to floats) and runs its existing dry-run, plan and confirm stages.

**Theme.** At start the worker reads `language`, `format_region` and `theme` and sends them in `Event::Loaded`; `App` applies the theme before it draws the first ready frame. A change goes Preferences, `Command::SetTheme`, worker, `PreferenceAdmin::set_theme`, profile registry; only the acknowledgment applies it. System sets `ThemePreference::System`, so egui follows the operating system; Light and Dark pin it (FR-36).

**Italian rename.** The work list is built from English msgids that contain "job" or "jobs" as a word (case-insensitive) plus every Italian msgstr that contains Incarico/Commessa forms; each entry is rewritten by hand with gender and article agreement. msgctxt and msgid do not change. The term gate in `tests/check_catalogs.py` fails on the forbidden stems in Italian msgstr; the compounds of the other sense of lavoro are allowed (5.2.3).

**Layout harness.** `Window::open(language, scale, size)` renders the real `App` headless with the synthetic mock backend; each scene drives a route into a state; the audit reads the egui `Context` (widget rects, scroll area rects, galleys) after settle and returns violations; the bounds JSON is the sorted list of rects per route and size.

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

The GUI has no HTTP surface; its contracts are Rust types between the shell, the widgets and the feature modules, plus one additive backend trait change. They are written here before any implementation (contract-first). Signatures are binding; bodies are not. Every fallible path names its outcome.

### 5.1 New or changed API endpoints

#### 5.1.1 Grid core (`apps/gui/src/widgets/grid/`)

**a. Core model (`core.rs`, new).**

```rust
/// How a list selects (FR-12). Chosen by the list, fixed for its lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// Rows without a stable backend key: read-only, no lead column, no selection.
    None,
    /// One record at a time; the lead column shows a check glyph on the selected row.
    Single,
    /// C41 multi-select with the C15 check box, capped at MAX_SELECTED (500).
    Multi,
}

pub struct GridCore<I> {
    layout: ColumnLayout,          // existing layout.rs, unchanged rules (AM-05 750pt + 36pt)
    mode: SelectionMode,
    selection: Selection<I>,
    cursor: Option<I>,             // the focused row, by id (FR-08)
    load: Load,                    // Pending | Loaded { count, total } | Failed
    reveal_cursor: bool,           // one-shot scroll-into-view after Back (FR-13)
}

impl<I: Ord + Clone> GridCore<I> {
    pub fn new(columns: Vec<ColumnDef>, mode: SelectionMode) -> Result<Self, LayoutRefusal>;
    pub fn mode(&self) -> SelectionMode;
    pub fn layout(&self) -> &ColumnLayout;
    pub fn apply_column(&mut self, column: &ColumnId, intent: ColumnIntent) -> Result<(), LayoutRefusal>;
    pub fn resize_column(&mut self, column: &ColumnId, width: u16) -> Result<u16, LayoutRefusal>;
    pub fn restore_layout(&mut self, stored: &[ColumnState]) -> Result<(), LayoutRefusal>; // NFR-11
    pub fn selection(&self) -> &Selection<I>;
    /// Single: replaces; Multi: as Selection::select; None: Err(SelectRefusal::NotSelectable).
    pub fn select(&mut self, id: I) -> Result<(), SelectRefusal>;
    pub fn clear_selection(&mut self);
    pub fn cursor(&self) -> Option<&I>;
    pub fn set_cursor(&mut self, id: Option<I>);
    /// A page arrived: keep selected ids and the cursor that are still loaded, drop the rest (FR-06).
    /// Called with the ids of every loaded row, in backend order; never sorts or counts them.
    pub fn loaded(&mut self, ids: &[I], total: Option<u64>);
    pub fn load_failed(&mut self);         // rows stay readable (AM-05 Error)
    pub fn load_pending(&mut self);
    pub fn footer(&self) -> Option<FooterCount>;
    pub fn reveal_cursor_on_return(&mut self); // set by the feature when its route is shown again
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectRefusal {
    NotSelectable,                     // SelectionMode::None
    CapReached { cap: usize },         // Multi only, from SelectionRefusal
}
```

`Selection<I>` gains `pub fn only(&mut self, id: I)` (clear then insert) and `pub fn retain(&mut self, keep: impl Fn(&I) -> bool)`. `GridModel<Q, I>` (query layer) replaces its fields `layout`, `selection`, `load` by `core: GridCore<I>` and exposes `core()` / `core_mut()`; its public query, sort, group, filter and export methods keep their signatures (FR-04). `GridModel::new(columns, query)` builds its core with `SelectionMode::Multi`, as today.

**b. Core view (`core_view.rs` + `view_row.rs`, new; `view.rs` keeps the query toolbar and calls the core).**

```rust
pub struct CoreSpec<'a> {
    pub id_salt: &'a str,               // stable per route and list (bible 8, stable IDs)
    pub columns: &'a [ColumnInfo],      // titles and numeric flag, as today
    pub has_more: bool,
    pub loading: bool,
    pub texts: &'static Catalog,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreAction<I> {
    Selected(I),   // click or Space on a row (Single/Multi)
    Open(I),       // double click or Enter (FR-07)
    More,          // C42 "load more"
}

/// Draws header (no sort arrow, no group menu), rows and footer. Returns actions in order.
/// Never draws loading, empty, no-match or error as rows: the caller shows them with
/// widgets/state.rs outside the grid (FR-14).
pub fn show<I: Ord + Clone + Hash>(
    ui: &mut egui::Ui,
    core: &mut GridCore<I>,
    rows: &dyn GridRows<I>,
    spec: &CoreSpec,
) -> Vec<CoreAction<I>>;
```

Rules the view enforces (all asserted in tests, none left to callers):

- **Selected state (FR-01, FR-02, NFR-01).** Fill `ColorRole::Selection` at full strength (the `gamma_multiply(0.4)` goes). A 3pt leading marker bar in `ColorRole::Accent` on the row's left edge, and in the 36pt lead column a ✓ glyph (Single) or a checked C15 box (Multi), both in `Accent`. Light: accent #176B73 on selection #DCEFF0; dark: #83D5D4 on #244B50; both above 3:1. Text stays `Text` on `Selection` (above 4.5:1). Hover on a selected row follows the 2.1 precedence for the fill but never removes marker or check. Focus is the 2pt `Focus` outline drawn last, inset 1pt, over selection and hover. No new colour token (confirms OQ-04).
- **One Tab stop (FR-09, NFR-07).** The row area is one focusable widget with id `(id_salt, "body")`; rows are not focusable widgets. Each visible row registers an AccessKit child node (role Row, name = cell texts joined, `selected` flag) under the body node (role Grid), and the body reports the cursor row as its active descendant. Header resizers keep their C71 keys (Alt+Arrows on a focused header) and are reached through the header menu, not through the body's Tab stop.
- **Navigation (FR-08).** With the body focused: Up/Down move the cursor by one loaded row; Home/End to the first/last loaded row; Page Up/Down by `max(1, floor(visible_height / ROW_HEIGHT) - 1)` rows; the cursor scrolls into view; End on a list with `has_more` does not load more (More stays explicit). Space selects the cursor row, Enter opens it. These keys are read only while the body has focus, so they never move a text-edit cursor; they are widget semantics, not registry shortcuts.
- **Status cells (FR-10).** `Cell::status(tone, text)` draws the AM-14 mark (● ✓ ⚠ ✖) plus words; colour never alone.
- **Paint path (NFR-06).** Only rows in the visible range of `show_rows` call `rows.cell`; no `Vec` allocated per row, no sort, no count of loaded rows in the view.
- **Bounded height.** Under `PageLayout::ShellScroll` the core gets `max_height = available_height - footer` with a floor of 3 rows; it never nests a second vertical scroll owner around the page.
- **No sort UI (FR-11).** The core header has no sort arrow and no click-to-sort; sort keys exist only in the query layer's `ColumnSpec<K>`.

**c. Migrated lists (FR-05).** Each call site keeps its route and request; it changes from index to id. Key and mode come from the row DTO the backend already returns; where a row carries no stable id the mode is `None` (FR-12). The implementer confirms each key in the DTO before the task; a missing key turns the row into `None` and is recorded in the plan, never synthesised from position.

| Call site | List | Row key (from DTO) | Mode | Enter / double click |
|---|---|---|---|---|
| clients/view.rs:205 | Clients (V05) | `ClientId` | Single | open client |
| clients/view_record.rs:240 | Contacts of a client (V08) | `ContactId` | Single | edit contact |
| clients/view_record.rs:343 | Client history | history entry id | Single | edit entry |
| catalog/view.rs:218 | Service catalog (V33) | entry id | Single | edit entry |
| prices/view.rs:266 | Prices (V10) | price id | Single | edit price |
| projects/view.rs:177 | Projects (V12) | `ProjectId` | Single | open project |
| projects/view_record.rs:271 | Jobs of a project | `JobId` | Single | select job (same intent, by id) |
| quotes/view.rs:193 | Quotes (V15) | `QuoteId` | Single | open quote |
| credit_notes/view.rs:255 | Credit notes (V21) | `CreditNoteId` | Single | open |
| payments/view.rs:202 | Payments (V23) | cash movement id | Single | open |
| refunds/view.rs:187 | Refunds (V25) | cash movement id | Single | open |
| rates/view.rs:148 | Exchange rates (V95) | rate id | Single | select (unchanged) |
| proposals/view.rs:64 | Action proposals (V100) | `ProposalId` | Single | open review |
| files/browse.rs:316 | Files (V27) | file reference id | Single | open entry |
| templates/catalogue.rs:188 | Templates (V28) | template id | Single | select |
| templates/history.rs:119 | Template versions (V118) | version number if the DTO carries it | Single, else None | select |
| templates/legacy.rs:195 | Legacy templates (V91) | id if carried | Single, else None | none |
| settings/numbering.rs:735 | Numbering sequences | sequence key if carried (else edit through the row's own button) | Single, else None | edit format |
| settings/view.rs:472 | Settings list (contents unverified, OQ-05) | id if carried | Single, else None | edit |
| accounts/view.rs (3 tables) | Client accounts (V53, V132) | client id for the client list; statement lines none | Single / None | open account |
| batch/view.rs:276 (3 tables) | Batch preview (V79, V80) | none | None | none |

Each list model owns its `GridCore<I>`. `selected: Option<usize>` and `Intent::Select(usize)` / `Open(usize)` / `Edit(usize)` become the core selection and `Intent::Select(I)` / `Open(I)` / `Edit(I)`. Single-record actions read the selection by id, never an index (FR-06).

#### 5.1.2 Shortcut registry (`apps/gui/src/shell/keys.rs`, new)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortcut {
    New,            // Ctrl+N
    Save,           // Ctrl+S
    LocalSearch,    // Ctrl+F
    GlobalSearch,   // Ctrl+Shift+F
    CloseRecord,    // Ctrl+W
    NextRecord,     // Ctrl+Tab
    PreviousRecord, // Ctrl+Shift+Tab
    Back,           // Alt+Left
    Help,           // F1
    Escape,         // Esc at shell level: drawer, local search
    Undo,           // Ctrl+Z (AM-15 archive toast)
}

pub struct Binding {
    pub shortcut: Shortcut,
    pub modifiers: egui::Modifiers,   // COMMAND = Ctrl on Linux and Windows
    pub key: egui::Key,
    /// Catalog context of the key display, e.g. "help.key.ctrl_n" (bible 4.4: localise key display).
    pub keys_text: &'static str,
    /// Catalog context of what it does, e.g. "help.shortcut.new".
    pub action_text: &'static str,
    pub when: When,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,         // still gated by modals
    NoTextFocus,    // Undo (AM-15); Next/PreviousRecord (control with own Tab semantics, FR-24)
}

/// The only list of application shortcuts; its order is the order of the V93 list (FR-25).
/// Longer chords precede shorter ones on the same key (Ctrl+Shift+F before Ctrl+F,
/// Ctrl+Shift+Tab before Ctrl+Tab) so logical modifier matching cannot take the wrong one.
pub const REGISTRY: [Binding; 11];

/// For a view that acts on a contextual shortcut (Save in C31, Undo in AM-15).
/// Consumes the event and returns true only when form::modal_open(ui) is false, the
/// binding's When holds and the key was pressed this frame; otherwise touches nothing.
pub fn take(ui: &egui::Ui, shortcut: Shortcut) -> bool;

/// Called by App once per frame after the page: the first shell shortcut pressed
/// (New, LocalSearch, GlobalSearch, CloseRecord, Next/PreviousRecord, Back, Help, Escape),
/// under the same gate. Save and Undo are never returned here.
pub fn take_shell(ui: &egui::Ui) -> Option<Shortcut>;

/// Tooltip text of a shortcut, from the catalog (FR-26).
pub fn hint(shortcut: Shortcut, texts: &'static Catalog) -> String;
```

Dispatch of `take_shell` in `App`: **New** → `Feature::can_start_new()` true gives `Leave::Start(current)` with `Handoff::New`, false does nothing (FR-18). **LocalSearch** → `Feature::local_search()` `Some(id)` requests focus on it, `None` does nothing (FR-19). **GlobalSearch** → focus the C23 header entry on every route (FR-20). **CloseRecord** → `Shell::active_record()` through `leave`. **Next/PreviousRecord** → C66 strip order with `strip::Action::Show` semantics; nothing with fewer than two open records. **Back** → `Leave::Back`. **Help** → V93. **Escape** → close the overlay drawer if open; else `Feature::escape()` (clears an active local search); else nothing. Esc never calls `discard` (FR-23). Modals and popups handle their own Esc: the gate is closed while they are open, so the shell never sees it.

Removed: the Ctrl+K branch of `search_box::jumped` (FR-21) and every production `consume_key` / `key_pressed` of a chord, F1 or Escape outside `keys.rs` (shell/mod.rs:113-114, search_box.rs:105-106, form.rs:282, undo.rs:51, help/mod.rs:125, quotes/view_record.rs:258, quotes/view_form.rs:320, rates/view.rs:260, settings/view.rs:179, navigation.rs:72). A source test fails when production code outside `shell/keys.rs` calls either with a modifier chord, F1 or Escape, except a named allowlist of focused-widget semantics: grid body navigation (`core_view.rs`), C71 header keys (`grid/header.rs`), knowledge tree arrows (`knowledge/view.rs`), Enter/Esc inside the focused C23 entry (`search_box.rs`), and popups that read Esc while they hold focus (`grid/view_bar.rs`, `settings/numbering.rs`). Each allowlist entry carries its reason in the test.

#### 5.1.3 Feature hooks, guard and hand-off (`features/mod.rs`, `shell/guard.rs`, `app.rs`)

```rust
pub trait Feature {
    // ... existing methods unchanged ...
    /// Ctrl+N eligibility: the route shows a list whose New action is enabled now.
    fn can_start_new(&self) -> bool { false }
    /// Ctrl+F target: the widget id of the route's local search field, if any.
    fn local_search(&self) -> Option<egui::Id> { None }
    /// Esc after drawer handling: clear an active local search; true if it acted. Never discards.
    fn escape(&mut self) -> bool { false }
    /// A start asked by the shell or another module, after the guard allowed it.
    /// The default ignores it; a debug assertion names the route that got an unexpected hand-off.
    fn receive(&mut self, _handoff: Handoff) {}
}

/// What one module asks another to start (replaces refund_asked and document_asked).
pub enum Handoff {
    New,                          // Ctrl+N on the current route
    Payment(PaymentStart),        // invoices -> payments (FR-39)
    CreditNote(CreditStart),      // invoices -> credit_notes (FR-40)
    Refund(RefundStart),          // credit_notes -> refunds (existing)
    Document(documents::Ask),     // invoices, credit_notes -> documents (existing, plus ArchiveStep)
}

impl Context<'_> {
    /// Asks to start something in a route, through the guard (FR-44).
    /// Replaces an earlier request of the same frame.
    pub fn start(&mut self, route: Route, handoff: Handoff);
}

pub enum Leave {
    // ... existing variants unchanged ...
    /// Open the route (or stay on it) and deliver the pending Handoff there. The guard asks
    /// first when the target module's single open form is dirty; a module that keeps several
    /// records (RecordHost) opens a new record and guards nothing.
    Start(Route),
}
```

`Shell` holds `pending: Option<Handoff>`. `leave(Leave::Start(r))` stores it with the request; `arrive(Leave::Start(r))` goes to `r`, calls `close_editor` on a guarded single-form target, then `receive(handoff)`. Keep editing clears `pending`. A second request while the V43 dialog is open is refused, as `guard.request` does for every leave. `App::hand_over` shrinks to delivering `pending` on arrival; the fields `refund_asked` and `document_asked` and their `take()` blocks go (shell_tests.rs:410 rewritten to the new path).

`can_start_new` is implemented by every list route whose view has a New action (clients, catalog, prices, projects, jobs, quotes, invoices, credit notes, payments, refunds, rates, and the other routes whose list view already shows New). It returns false while the module is saving or a review stage is open. Routes without New keep the default. `receive(Handoff::New)` runs the same `Intent::New` as the button.

#### 5.1.4 Issued-invoice actions (`features/invoices/view_actions.rs`, payments, credit notes, documents)

```rust
pub struct InvoiceAction {
    pub label: &'static str,          // catalog context
    pub intent: Intent,
    pub role: Option<ActionRole>,     // None = C10 secondary; Primary = C11; Destructive = C12
    pub availability: Availability,
}

pub enum Availability {
    Enabled,
    /// Drawn disabled, with the reason as a visible label and in the tooltip.
    Disabled { reason: &'static str },
}

/// Pure: reads only InvoiceDetail fields and the busy flag; computes no amount.
pub fn record_actions(detail: &InvoiceDetail, busy: bool) -> Vec<InvoiceAction>;

// invoices::Intent additions
Intent::RecordPayment, Intent::CreditNote, Intent::OpenDocument, Intent::ExportDocument

// payments (new); only backend values
pub struct PaymentStart {
    pub client: ClientId,
    pub client_name: String,
    pub invoice: InvoiceId,
    pub invoice_name: String,         // number, else code
    pub currency: String,             // invoice currency as given
    pub outstanding: Option<Amount>,  // balance.outstanding, exact decimal, never f32/f64
}
impl payments::Model { pub fn start_for(&mut self, start: PaymentStart); }

// credit_notes (new)
pub struct CreditStart { pub invoice: InvoiceId }
impl credit_notes::Model { pub fn start_for(&mut self, start: CreditStart); }

// documents: the step to take once the archive is loaded
pub enum ArchiveStep { Show, Open, Export }
Ask::Archive { record: RecordRef, issued: Option<IssuedDocument>, then: ArchiveStep }
```

Eligibility (status from `InvoiceDetail.status`; outstanding from `balance.outstanding` compared with the existing exact-decimal helper used by `refunds::worker::is_left`; no new rule in the view):

| Action | Role | Offered when | Disabled when (reason) | Starts |
|---|---|---|---|---|
| Record payment | C11 Primary | status Issued | no balance, or outstanding not above zero (`invoices.action.paid`); busy | `Handoff::Payment` → V24 `Recording` with client, currency and one allocation row for the invoice; same currency: document amount prefilled with outstanding as text, cash amount left to the user; foreign currency: amounts and rate empty (OQ-11) |
| Credit note | C10 | status Issued | busy | `Handoff::CreditNote` → V22 editor with `entries.invoice = Some(id)`, loaded by the existing `Request::Invoice`; nothing issued before V65 |
| Open issued document | C10 | `original.is_some()` (Issued or Void) | busy | `Handoff::Document(Ask::Archive { then: Open })` → V123, then `archive.open(DesktopAction::Open)` on the original |
| Export issued document | C10 | `original.is_some()` | busy | `Ask::Archive { then: Export }` → V123 with focus on the existing typed export path |
| Void invoice | C12 Destructive | status Issued | `void_blockers` not empty (`invoices.void.blocked` plus the blocker list, as today); busy | existing V90 flow (FR-45) |

A void invoice offers Correct and the two document actions only. Errors: a refusal of the payment or credit-note operation is shown by the target flow in place (`BackendError` codes unchanged); a missing archived file is the existing V123 sanitized error with Retry; a failed export keeps the existing result report and claims nothing.

#### 5.1.5 Theme preference (backend-api, persistence, worker, GUI)

```rust
// crates/backend-api/src/admin.rs (additive)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode { #[default] System, Light, Dark }
impl ThemeMode {
    pub const fn code(self) -> &'static str;          // "system" | "light" | "dark"
    pub fn from_code(code: &str) -> Option<Self>;      // closed set; anything else None
}

pub trait PreferenceAdmin {
    // ... existing four methods unchanged ...
    /// Unset, unknown value or damaged registry: Ok(ThemeMode::System) (FR-35, NFR-10).
    fn theme(&self) -> Result<ThemeMode>;
    /// Under the same MaintenanceExclusive lock as set_language.
    fn set_theme(&self, theme: ThemeMode) -> Result<()>;
}

// apps/gui/src/worker.rs
Command::SetTheme(ThemeMode)
Preference::Theme(ThemeMode, Result<(), Failure>)
Event::Loaded { generation, language, format_region, theme: Option<ThemeMode>, status }

// apps/gui/src/features/settings/preferences.rs
pub struct Choice<T> { pub current: T, pub pending: Option<T>, pub failure: Option<Failure> }
pub struct Preferences { pub language: Choice<Language>, pub theme: Choice<ThemeMode>, pub region: Choice<FormatRegion> }

// apps/gui/src/widgets/palette.rs
pub fn apply_theme(ctx: &egui::Context, theme: ThemeMode); // -> egui::ThemePreference::{System, Light, Dark}
```

Errors: `set_theme` returns the same `BackendError` codes as `set_language` (lock busy, I/O, damaged registry); the GUI keeps `current`, clears `pending`, shows the sanitized failure under the Theme control and applies nothing (FR-34). One write in flight per preference: the control is disabled while `pending` is set. Implementors: `GuiBackend` (backend-local), `FakeOwner` (worker tests) and any mock the compiler finds; no default bodies, so a missing one fails to compile (fail-closed). Language keeps one writer: the AM-16 footer and the Preferences page both emit `Command::SetLanguage` through `Preferences.language`, and the language pending state moves from `App` into `Choice<Language>`.

Preferences page (V31, C55): a "Preferences" entry at the top of Settings opens it; the route stays `Route::Settings` (OQ-06) with sub-state `settings::Page::Preferences`, `PageLayout::ShellScroll`, no commit bar (choices apply on acknowledgment); Back returns to Settings. Rows: Theme (C18: System, Light, Dark) and Interface language (C18: Italiano, English). Widths come from `metrics.rs` (minimum 144pt, no literal 260); ids derive from `("settings", "preferences", row)`. No Density, Text scale, Notifications, Date format or Keyboard shortcuts row (FR-33, FR-54); shortcuts stay in V93.

#### 5.1.6 Layout harness and sweep (tests and scripts only)

```rust
// apps/gui/src/layout_tests/harness.rs (cfg(test))
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size { Min /* 900x640 */, Wide /* 1440x900 */ }
pub const SIZES: [Size; 2];
pub const WIDTH_BANDS: [f32; 7] = [899.0, 900.0, 1039.0, 1040.0, 1279.0, 1280.0, 1440.0]; // FR-49
impl Window { pub fn open(language: Language, scale: f32, size: Size) -> Self; } // replaces fixed WIDTH/HEIGHT

pub struct Scene { pub route: Route, pub name: &'static str, pub drive: fn(&mut Window) }
pub const SCENES: &[Scene];               // every Route::ALL entry: list, record and editor states
pub const OFF_ROUTE: &[&str];             // "startup", "restore", "backup"
pub const ALLOWLIST: &[(Route, &str)];    // route not covered, with reason; empty is the goal

// apps/gui/src/layout_tests/audit.rs
pub enum Violation {
    OutsidePanel { widget: String, rect: egui::Rect },   // not inside a scroll area that reaches it
    NotFullWidth { outer: f32, panel: f32 },              // NFR-03, 1pt tolerance
    Overlap { a: String, b: String, by: f32 },            // focusable controls, more than 1pt
    CommitBar { height: f32, gap_to_bottom: f32 },        // C31: 56pt, touches the bottom
    Truncated { widget: String },                         // control text cut; grid cells that declare truncation excepted
}
pub fn audit(window: &Window) -> Vec<Violation>;
pub fn bounds_json(window: &Window) -> String;   // sorted and stable; written when WL_LAYOUT_DIR is set (FR-53)
```

Route completeness: every `Route::ALL` variant has a `Scene` or an `ALLOWLIST` line, else the test fails and names the route (FR-51, NFR-05). Matrix: SCENES × SIZES × {It, En} at scale 1.0, plus Min at scale 2.0 (OQ-14).

Sweep: `scripts/ui-sweep.sh [--out DIR]` checks for `xvfb-run`, a Vulkan software driver (Lavapipe ICD) and a writable output directory, and stops with exit 2 naming what is missing, before claiming any capture (FR-52). It builds `wordlegger` with `--features ui-sweep`, points the profile at a scratch directory seeded with the synthetic fixture, and runs the binary at 900x640 and 1440x900 for It/En × Light/Dark. Under the feature, `WL_SWEEP_PLAN=<file>` makes the app walk the plan's scenes (same `Scene` names), request `ViewportCommand::Screenshot` after settle and write `<route>-<scene>-<size>-<lang>-<theme>.png` with an in-house stored-deflate PNG encoder (std only, no new dependency), plus `index.md` listing every file and every failed capture. Without the feature the code is not compiled and the variable means nothing.

### 5.2 Data model changes

#### 5.2.1 Profile registry

```
Table: profile_setting (profile registry, existing; created lazily by the first write)
+ row key = 'ui.theme', value TEXT in ('system','light','dark')   (added; no column, no DDL change)

Migration: reversible (delete the row; absent means System)
Backfill:  no (absent row reads as System)
Downtime:  none
REGISTRY_VERSION and SUPPORTED_SCHEMA: unchanged; business dataset untouched (NFR-10, NFR-13)
```

#### 5.2.2 Rust contract types

```
crates/backend-api  PreferenceAdmin
+ fn theme(&self) -> Result<ThemeMode>                       (added; every implementor updated in the same commit)
+ fn set_theme(&self, ThemeMode) -> Result<()>               (added)
+ enum ThemeMode { System, Light, Dark }                     (added; admin type, no OperationId, not exposed to CLI/MCP)

apps/gui widgets::grid
- legacy::{Column, Row, GridEvent, show}                     (removed; breaking for the 21 call sites, all migrated here)
~ GridModel<Q, I> fields -> core: GridCore<I>                (modified; public query methods unchanged)
+ GridCore<I>, SelectionMode, SelectRefusal, CoreSpec, CoreAction<I>
+ Selection::only, Selection::retain

apps/gui features and shell
+ Feature::{can_start_new, local_search, escape, receive}    (added, defaulted)
+ Leave::Start(Route), Handoff, Context::start               (added)
- credit_notes::Model.refund_asked, invoices and credit_notes Model.document_asked   (removed; replaced by Handoff)
~ documents::Ask::Archive { .., then: ArchiveStep }          (modified; every constructor updated)
~ worker Event::Loaded { .., theme }                         (modified)
+ worker Command::SetTheme, Preference::Theme                (added)
- help/view.rs SHORTCUTS literal                             (removed; generated from keys::REGISTRY)
- search_box::jumped Ctrl+K branch                           (removed, FR-21)
```

The breaking changes are internal to the GUI crate, except `PreferenceAdmin`: additive for callers, breaking for implementors (two in the workspace plus test fakes, all changed in the same commit; nothing outside the workspace implements it). Persisted grid layouts and saved views (`view_codec.rs`, `ColumnState`) keep their encoding (NFR-11).

#### 5.2.3 Catalogs, Italian text and canon (FR-27 to FR-32)

```
locales/it/LC_MESSAGES/wordlegger.po and fragments/*.po (msgstr only)
~ Incarico/Incarichi/Commessa/Commesse (any case) -> Lavoro/Lavori, with article and adjective agreement
  (la commessa -> il lavoro, nuova commessa -> nuovo lavoro)
~ sentences where both senses meet are rewritten, e.g. "La modalità di lavoro non consente incarichi
  all'interno di un progetto" gets a wording with one "lavoro" only; owner review (OQ-08)
= kept: "Note di lavoro", "Modalità di lavoro", "Stato del lavoro", "Area di lavoro", "Area di lavoro locale"
= msgctxt, msgid and English msgstr unchanged (FR-29)
+ new contexts, in it, en and pot together:
  help.shortcut.{new,local_search,global_search,next_record,previous_record,escape,undo}, help.key.*,
  settings.preferences.{open,title,theme,theme.system,theme.light,theme.dark,language,failed},
  invoices.action.{record_payment,credit_note,open_document,export_document,paid}
- shell.grid.loaded (orphaned by legacy.rs); users of shell.grid.more move to grid.footer.more

tests/check_catalogs.py
+ term gate: an Italian msgstr matching (?i)\b(incaric|commess)\w* fails with file:line (FR-32)

docs/canon/ui-design-bible.md
+ "## 24. UI-CANON-0.9 amendment (owner decisions of 21 December 2026)" after section 23:
  AM-17 Glossary: Job = Lavoro, plural Lavori (supersedes the section 13 row; compounds kept;
        mockups that show another term are overruled and listed)
  AM-18 Shortcut registry: the 4.4 map as written, one registry, nothing acts behind a modal,
        V93 generated from it; Ctrl+K withdrawn
  AM-19 Grid core: lists the backend does not sort use C38 to C42 without sort; the AM-05
        "legacy grid" sentence is retired
= the body before "## 22." stays byte-identical (BODY_SHA256 unchanged); ui-design-bible-v0.5-ratified.md untouched
tests/test_canon_amendment.py: drop legacy.rs from AM-05; add a check for the section 24 heading and AM-17..19

templates/builtin/job_confirmation/{template.json,strings.json}
~ "Conferma di incarico" -> "Conferma di lavoro"; template version bumped under the manifest rules so issued
  documents keep the version they were issued with (NFR-14)
packaging/flatpak/*.desktop, locales/README.md, crates/persistence/src/dictionary/*, docs/traceability/*.md,
test fixtures that use "Commesse": Italian text only, identifiers unchanged
```

### 5.3 Events / Messages (if applicable)

```
Event: Event::Preference(Preference::Theme(ThemeMode, Result<(), Failure>))
Payload: { theme: ThemeMode, result: Ok | Failure (sanitized code and message) }
Producer: worker, on Command::SetTheme
Consumers: App -> settings::Preferences.theme, palette::apply_theme

Ordering: one write in flight per preference (control disabled while pending), so replies come in
          request order; a reply for a value that is no longer pending is ignored.
Idempotency: not required (same value twice is harmless; upsert by key).
```

```
Event: Event::Loaded { .., theme: Option<ThemeMode> }
Producer: worker, at start and on retry
Consumers: App: applies the theme for generation 0 before the first ready frame; a retry keeps a choice
           made meanwhile (same rule as language)
Ordering: generation-tagged, as today.
Idempotency: not required.
```

```
Message: Handoff (in-process, owned by Shell, at most one pending)
Producer: Context::start (invoice actions, credit notes, document asks, Ctrl+N)
Consumers: the target Feature::receive after Shell::arrive(Leave::Start(route))
Ordering: a new start replaces an unanswered one only while no V43 dialog is open; while it is open
          the request is refused (existing guard rule).
Idempotency: delivered once (taken); the target flow carries its own idempotency key for any write.
```

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

UI states use canon IDs: C38 grid (AM-05 states Default, Hover/selected, Focus, Loading, Error, Empty), C47 empty state, V42 no matching records, C48 loading, C74 backend error, C31 commit bar, C51 confirmation, V43 unsaved changes, C18 finite choice, C56/V93 help.

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | Empty: a migrated list whose first page returns 0 rows without filters | C47 empty state with the module's own text, drawn by `state::show` outside the grid; no header-only table, no footer count, no lead column (FR-14). |
| EC-02 | Empty: 0 rows with a filter or search active | V42 "No matching records" with Clear filters; distinct from EC-01 (FR-14). |
| EC-03 | Error: the first page fails | C74 sanitized error with Retry in place of the rows; never the EC-01 text (FR-14). |
| EC-04 | Error: a later page fails (load more) | AM-05 Error: a `danger` line above the rows with Retry; loaded rows, selection and cursor stay. |
| EC-05 | Loading: first page pending; then next page pending | C48 single "Loading" state outside the rows; for next pages the footer says "Loading more" and rows stay (AM-05 Loading). |
| EC-06 | Concurrency: a refresh arrives while a selected record was deleted or archived elsewhere | `GridCore::loaded` drops that id from selection and cursor; single-record actions that needed it become unavailable; no other row becomes selected by position (FR-06). |
| EC-07 | Concurrency: a page reply arrives after the user changed filters (Jobs, Invoices) | Generation check drops the stale reply, as today; selection is not touched by the stale reply. |
| EC-08 | Concurrency: a shortcut is pressed on the frame a C51 or V93 modal opens | `form::modal_open` counts an egui modal from the frame after its first draw; the key that opened it was consumed by its opener; the next frame is gated. Registry × modal test covers C51, V43, V93 and pickers (NFR-08). |
| EC-09 | Concurrency: Ctrl+N or an invoice action while the V43 dialog is already open | Refused by `guard.request`; the pending hand-off is unchanged; nothing starts. |
| EC-10 | Concurrency: Record payment while the payments module has a dirty Recording | `Leave::Start(Payments)` opens V43 (Keep editing focused). Keep editing: nothing changes, hand-off dropped. Discard: the old recording is discarded, then the prefilled one starts. Save: the hand-off waits for the acknowledged save; a refused save keeps the dialog's error and starts nothing (FR-44). |
| EC-11 | Concurrency: a theme write is pending and the user picks another theme | The C18 control is disabled while pending; no second write is sent. A reply for a value no longer pending is ignored. |
| EC-12 | Concurrency: two app instances on the same profile change the theme | Last write wins in `profile_setting`; each instance applies only its own acknowledged choice; the other sees the new value at next start. No error. |
| EC-13 | Theme: stored value unknown (e.g. "sepia"), row absent, or registry damaged | `theme()` returns System with no error and nothing is shown to the user; the next valid choice overwrites the row (FR-35, NFR-10). |
| EC-14 | Theme: the theme write fails (lock busy, I/O) | Old theme kept and still applied; failure shown under the Theme control (sanitized, Retry by choosing again); nothing applied before acknowledgment (FR-34). |
| EC-15 | Theme: System selected and the OS switches appearance while running | egui follows the OS (`ThemePreference::System`); with Light or Dark selected the OS change has no effect (FR-36). |
| EC-16 | Theme: startup and recovery screens before `Event::Loaded` | Drawn with System, as today; the stored theme is applied before the first ready frame (NFR-09 counts from the ready frame). [ASSUMED] |
| EC-17 | Language: changed in the footer while the Preferences page is open, or the reverse | One `Choice<Language>`; both controls show the same current and pending state; one write in flight (FR-37). |
| EC-18 | Ctrl+N on a route with no New action, or while saving or in a review stage | Nothing happens; the key is not consumed for another meaning (FR-18). |
| EC-19 | Ctrl+N on the current list with a clean open editor in the same module | No V43; the editor closes and a new record starts. With a module that keeps several records (RecordHost), a new record opens beside the others without a guard. |
| EC-20 | Ctrl+F on a route without local search (dashboard, documents, settings) | Nothing; focus does not move to the global search (FR-19). Ctrl+Shift+F still focuses the C23 header entry (FR-20). |
| EC-21 | Ctrl+K pressed anywhere | Nothing; not listed in V93; no handler exists (FR-21). |
| EC-22 | Esc in a focused local search with text, then Esc again | First Esc clears the text (search becomes inactive and the list reloads unfiltered); second Esc does nothing. Esc never closes a dirty editor or discards a draft (FR-23). |
| EC-23 | Esc while the overlay drawer is open below 1040pt | Closes the drawer only; the page behind sees nothing. Behind a modal the drawer does not close (fixes navigation.rs:72). |
| EC-24 | Ctrl+Tab while a text field or multiline editor (C28, C37) has focus | Not consumed by the registry; the field keeps its semantics (FR-24). [ASSUMED: any focused text edit counts as "own semantics".] |
| EC-25 | Ctrl+S on a route with no commit bar, or on a review stage (V63 to V66) | Not consumed; never issues a document (FR-22). |
| EC-26 | Ctrl+Z with a text field focused while the AM-15 toast is shown | Goes to the text field; the toast does not undo (AM-15). |
| EC-27 | Grid keys: arrows pressed while a filter text field has focus | The field gets them; the grid body only reacts while focused (FR-08). |
| EC-28 | Grid keys: Page Down past the last loaded row with more pages available | Cursor stops at the last loaded row; More stays an explicit action. |
| EC-29 | Grid: SelectionMode::None list (batch preview, statement lines) | No lead column, click and Space select nothing, Enter opens nothing; rows still have AccessKit names; Tab enters and leaves in one step (FR-12). |
| EC-30 | Grid: Multi list (Jobs, Invoices) reaches the 500 cap | Existing cap notice; marker and check stay on the 500 selected rows. |
| EC-31 | Grid: Back to a list whose selected record no longer exists | Selection empty, cursor on no row, scroll offset restored by the persistent ScrollArea id; no error (FR-13). |
| EC-32 | Grid: greyscale or Windows high-contrast rendering | Selected row still identified by the leading bar and check; focus by the 2pt outline (NFR-01). |
| EC-33 | Grid: Italian column titles longer than the stored width | Title ellipsizes with full text in the accessible name and tooltip; the 750pt + 36pt default sum is not exceeded (AM-05). |
| EC-34 | Invoice: issued, outstanding zero (settled) | Record payment drawn disabled with `invoices.action.paid`; Credit note and document actions enabled; Void follows its blockers (FR-43). |
| EC-35 | Invoice: issued with settlements (Void blocked) | Void disabled with blockers listed; Record payment (if outstanding), Credit note, Open and Export keep their own state (FR-43). |
| EC-36 | Invoice: void | No Record payment, no Credit note; Correct and the document actions remain (FR-45). |
| EC-37 | Invoice: issued but `original` is `None` (archive missing) | Open and Export are not offered; if the archive file disappears after the view loaded, V123 shows the sanitized error with Retry (FR-41). |
| EC-38 | Invoice: foreign-currency invoice to Record payment | Client, invoice allocation and currency prefilled; cash amount and rate empty for the user; nothing converted in the view (OQ-11). |
| EC-39 | Invoice: the backend refuses the payment or credit note at plan time (balance changed elsewhere) | The target flow shows the refusal in place with its code; the invoice view is unchanged; the user can go back. |
| EC-40 | Lavoro: an Italian sentence where both senses meet ("La modalità di lavoro non consente lavori…") | Rewritten by hand so only one "lavoro" sense remains; the term gate does not police this, the catalog review does (FR-28, OQ-08). |
| EC-41 | Lavoro: a previously "commessa" (feminine) string | Article and agreement changed (la/una/nuova → il/un/nuovo); placeholders unchanged; the catalog check passes (NFR-12). |
| EC-42 | Lavoro: already issued job-confirmation documents | Unchanged bytes; only new issues use the bumped template version (NFR-14). |
| EC-43 | Lavoro: user-authored data containing "commessa" (notes, imported names) | Unchanged (bible 13: user text stays as typed); the gate reads catalogs only. |
| EC-44 | Layout: a long Italian label in the drawer at 900x640 ("Estratti conto clienti") | Shown in full when it fits; else truncated with the full text in accessible name and tooltip (FR-50). |
| EC-45 | Layout: content width below 960 on a window wider than 960 (sidebar open at 1040 to 1279) | Forms stay one column; the condition uses content width (FR-49). |
| EC-46 | Layout: a new Route variant without a scene | Route-completeness test fails naming it (FR-51). |
| EC-47 | Sweep: xvfb-run or Lavapipe missing in the container | Script exits 2 naming the missing tool; no PNG and no index claim (FR-52). |
| EC-48 | Shortcut list: a binding with no Italian or English text | Catalog check fails; V93 never shows a raw context or a literal key string (FR-25). |

<!-- CANON GAP: C38 and C39 describe sortable columns for every grid; AM-05 makes sorting backend-side and lists the backend does not sort have no sort key. Proposed AM-19 (section 24) records that such lists draw C38 to C42 without sort. Listed in section 8 (OQ-20). -->
<!-- CANON GAP: bible 4.4 does not say which focused controls have "own semantics" for Ctrl+Tab; EC-24 assumes every focused text edit. Listed in section 8 (OQ-22). -->

### 6.3 Help Impact (conditional)

The in-app F1 help (V93 topics, guided flows and the shortcuts list) is the user-facing help of this product; it lives in the catalogs `locales/{it,en}/LC_MESSAGES/fragments/help.po` (contexts `help.topic.*`, `help.flow.*`, `help.shortcut.*`). AGENTS.md declares no `help-root` and `docs/help/` does not exist, so the assumed help roots are `locales/it/LC_MESSAGES/` (tag it) and `locales/en/LC_MESSAGES/` (tag en); the planner fans entries without `languages` out to both. `docs/recovery/recovery.{en,it}.md` and README describe none of the changed behaviour and are not affected. No `related-deltas`: section 6.2 is omitted (no spec canon).

```yaml
help-impact:
  - page: fragments/help.po
    section: help.topic
    change-type: update
    summary: "Topics for home, catalog, projects, jobs, invoices and time call jobs 'commesse'; they now say 'lavori', and the jobs topic ('Le commesse sono il lavoro che svolgi…') is rewritten so the two senses of lavoro do not meet."
    languages: [it]
  - page: fragments/help.po
    section: help.flow
    change-type: update
    summary: "The guided flows 'Nuova commessa' and 'Compila la commessa' become 'Nuovo lavoro' and 'Compila il lavoro'."
    languages: [it]
  - page: fragments/help.po
    section: help.shortcut
    change-type: add
    summary: "The shortcuts list shows only F1, Ctrl+S, Ctrl+W and Alt+Left; it now lists every registry shortcut (Ctrl+N, Ctrl+F, Ctrl+Shift+F, Ctrl+Tab, Ctrl+Shift+Tab, Esc, Ctrl+Z) with localised key names."
  - page: fragments/help.po
    section: help.topic.settings
    change-type: update
    summary: "The Settings topic lists language and regional formats; it now says that theme and language are set in Preferences, opened from Settings."
```

Section 6.2 Spec Impact is omitted: the repository has no `docs/canon/spec/`, so there is no slice to anchor a delta to (gap recorded as OQ-19).

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

- [ ] `GridCore::new` — columns whose default widths sum to 750pt plus the 36pt lead column build; a column set that sums to 751pt or more returns `Err(LayoutRefusal)` and builds nothing; an empty column list is refused; `GridCore<I>` compiles with a plain `u64` id and no query type, sort key or OperationId in scope (FR-03).
- [ ] `GridCore::select` — Single replaces the previous selection (never two ids); Multi adds ids and the 501st returns `SelectRefusal::CapReached { cap: 500 }` leaving the 500 unchanged (EC-30); None returns `SelectRefusal::NotSelectable` and the selection stays empty (FR-12).
- [ ] `GridCore::loaded` — after a refresh that reorders rows, the selected id and the cursor id are kept and no other row is selected; when the selected id is absent from the new ids, selection and cursor are both empty and no row at the old position becomes selected (EC-06, FR-06); an empty id slice clears both; the function receives ids only and is never given row data to sort or count (FR-03).
- [ ] `GridCore::loaded` / `footer` — `total = Some(n)` gives a footer count of loaded and n; `total = None` gives loaded only; zero loaded rows gives no footer (EC-01); `load_failed` keeps rows, selection and cursor and does not change the count (EC-04); `load_pending` keeps the selection.
- [ ] `GridCore::reveal_cursor_on_return` — the flag is consumed after exactly one frame; when the cursor id is no longer loaded it requests nothing and does not panic (EC-31, FR-13).
- [ ] `GridCore::restore_layout` — a `ColumnState` list stored by the previous revision for Jobs and for Invoices decodes and applies byte-for-byte to the same order and widths (NFR-11); a stored column id that no longer exists is skipped or refused as `LayoutRefusal` without a panic and without losing the other columns; a stored width above or below the C39 limits is clamped or refused, never drawn off-grid.
- [ ] `GridCore::apply_column` / `resize_column` — hide, show, move and resize keep the 750pt plus 36pt rule; resizing below the minimum returns the clamped width; hiding the identifying column is refused (bible 3.1, AM-05).
- [ ] `Selection::only` / `Selection::retain` — `only(id)` leaves exactly one id; `retain` with a predicate that rejects every id leaves an empty selection and keeps the anchor consistent; `retain` never adds an id; the existing cap tests still pass.
- [ ] `GridModel<Q, I>` (query layer) — public query, sort, group, filter and export methods keep their signatures (the previous `model_tests.rs` cases pass unchanged); `core()` and `core_mut()` expose the same selection the model reports; a header sort or filter change bumps the generation and a reply of the old generation is dropped without touching selection or cursor (EC-07, FR-04); a saved view from the previous revision still decodes (NFR-11).
- [ ] `GridModel::new` — builds its core with `SelectionMode::Multi` and a query, so Jobs and Invoices keep the C41 check column; a core list built without a query has no sort entry in its header menu model (FR-11).
- [ ] `core_view` page size — page rows = `max(1, floor(visible_height / 36) - 1)`: height 0 and height 35 give 1, height 360 gives 9; Page Down at the last loaded row, Down at the last row and Up at the first row do not wrap (EC-28).
- [ ] `core_view` navigation reducer — Up, Down, Home, End, Page Up and Page Down map cursor id to cursor id over the loaded ids; with an empty list or a cursor id no longer loaded they return `None` and do not panic; End on a list with `has_more` does not emit `CoreAction::More` (EC-28); Space emits `Selected` and Enter emits `Open` only while the body has focus (EC-27).
- [ ] `core_view` key scope — with a text edit focused, an arrow key event leaves the cursor unchanged and the event unconsumed (FR-08, EC-27).
- [ ] `core_view` row paint (shape level, light and dark) — for a selected row the captured shapes hold a background fill equal to `ColorRole::Selection` at alpha 255 (not the 0.4 multiple), a 3pt-wide `Accent` rect on the left edge and a check glyph in the lead column; an unselected row holds none of the three; selection, hover and focus draw in the order fill, hover tint, marker, text, 2pt `Focus` outline last, inset 1pt (FR-01, FR-02).
- [ ] `core_view` row paint — a Multi row draws a checked C15 box and a Single row a check glyph; a `SelectionMode::None` list draws no lead column at all (FR-12, EC-29); the marker and check remain on all 500 rows at the cap (EC-30).
- [ ] Selection contrast (design-system palette) — computed from the real tokens: marker and check against the selection fill at least 3:1 in light (#176B73 on #DCEFF0) and dark (#83D5D4 on #244B50); `Text` on `Selection` at least 4.5:1; luma of marker versus fill at least 3:1 after grey conversion (NFR-01, EC-32) [ASSUMED threshold for the grey test, see OQ-27]; the test fails if a palette change drops any pair below its limit.
- [ ] `Cell::status` — each of the four tones draws its own mark (● ✓ ⚠ ✖) plus the word; two tones never share a mark; an empty text still draws the mark and the accessible name carries the tone word; a status text longer than the cell ellipsizes the text and keeps the mark (FR-10).
- [ ] `GridRows` paint-path budget — a counting reader over 100,000 ids: `cell` is called at most visible rows times columns per frame, `id` is never called for off-screen rows, and no `len`, sort or count call occurs in the view; the test fails on any per-frame allocation proportional to the row count (NFR-06, deterministic stand-in for the 16 ms figure).
- [ ] `core_view` AccessKit tree — the body node has role Grid and one focusable id `(id_salt, "body")`; each visible row is a Row child with the selected flag and a name that includes the selected state; rows and the check column add no focusable node (FR-09, NFR-07).
- [ ] `Intent` mapping of each migrated model (21 call sites) — `Select(id)` and `Open(id)` of a record that is not in the loaded rows is ignored without a panic; a model has no `selected: Option<usize>` or `Intent::Select(usize)` left (source scan); single-record actions read the selection by id and are disabled when the selected id has gone (EC-06).
- [ ] Row key per call site — for each DTO of the table in 5.1.1.c the key extractor returns the documented id; where the DTO carries no key the list is built with `SelectionMode::None` and a test names the call site, so a synthesised positional key fails (FR-12, OQ-05).
- [ ] `keys::REGISTRY` — exactly 11 entries; no two entries share (modifiers, key) with the same `When`; no entry for Ctrl+K; Ctrl+Shift+F precedes Ctrl+F and Ctrl+Shift+Tab precedes Ctrl+Tab, and a synthetic Ctrl+Shift+F event resolves to `GlobalSearch` and never to `LocalSearch` (FR-21, FR-19, FR-20).
- [ ] `keys::REGISTRY` text — every `keys_text` and `action_text` context exists in `it`, `en` and the pot; none resolves to the raw context string or to a hard-coded key literal; the key display of the Italian and English catalogs is the localised form (FR-25, EC-48).
- [ ] `keys::take` — returns false and leaves the event in the input queue when `form::modal_open` is true (NFR-08); returns false for a `NoTextFocus` binding while a text edit is focused (Ctrl+Z, EC-26; Ctrl+Tab, EC-24); returns true and consumes the event exactly once otherwise; a second call in the same frame returns false.
- [ ] `keys::take_shell` — returns `New`, `LocalSearch`, `GlobalSearch`, `CloseRecord`, `NextRecord`, `PreviousRecord`, `Back`, `Help` or `Escape` for their chords and never `Save` or `Undo`; with no event it returns `None`; with a modal open it returns `None` for every chord including Esc (EC-08, EC-23).
- [ ] `form::modal_open` — false on the frame a modal is first requested and true from the next frame (EC-08); false again the frame after it closes; counts C51, V43, V93 and a picker as modal.
- [ ] `keys::hint` — returns the localised text "name (Ctrl+N)" in Italian and English for New and LocalSearch; a binding with a missing catalog entry returns a non-empty fallback that is flagged by the catalog test, never an empty string (FR-26).
- [ ] Shortcut source scan — production code outside `shell/keys.rs` that calls `consume_key` or `key_pressed` with a modifier chord, F1 or Escape fails the test unless the file is on the named allowlist (`core_view.rs`, `grid/header.rs`, `knowledge/view.rs`, `search_box.rs` Enter and Esc in the focused C23 entry, `grid/view_bar.rs`, `settings/numbering.rs`); each allowlist entry carries a reason and the test fails when an allowlisted file no longer contains the call (stale entry) (FR-16).
- [ ] `Feature` defaults — `can_start_new` is false, `local_search` is `None`, `escape` is false and `receive` is a no-op for a module that overrides nothing; in a debug build an unexpected `Handoff` to such a module panics with the route name.
- [ ] `Feature::can_start_new` per list route — true for clients, catalog, prices, projects, jobs, quotes, invoices, credit notes, payments, refunds and rates when idle; false while saving or while a review stage (V63 to V66) is open (EC-18); false for dashboard, documents and settings.
- [ ] `Feature::escape` — with an active local search it clears the text, returns true and requests a reload without the filter; with no active search it returns false; it never calls a discard (FR-23, EC-22).
- [ ] `Shell::leave(Leave::Start(route))` — stores the `Handoff`; with a dirty single form in the target module it asks V43 and keeps the handoff until the answer; Keep editing drops the handoff and changes nothing (EC-10); Discard closes the editor then delivers; a second request while V43 is open is refused and the pending handoff is unchanged (EC-09); a RecordHost module opens a new record with no guard (EC-19).
- [ ] `Shell::arrive` / `App::hand_over` — a pending handoff is taken exactly once; delivering to a route that overrides `receive` calls it once; two starts in one frame keep only the later one (`Context::start` replaces); the removed fields `refund_asked` and `document_asked` no longer exist (source scan).
- [ ] `Handoff::Refund` and `Handoff::Document` — the refund start from a credit note and the document asks from invoices and credit notes reach their targets through the new path with the same behaviour as before (regression of shell_tests.rs:410 after rewrite).
- [ ] `invoices::view_actions::record_actions` — table-driven over status (Issued, Void, Draft), outstanding ("100.00", "0.00", "-5.00", absent, "9007199254740993.01"), `original` present or absent, void blockers empty or not, busy true or false; asserts which actions are offered, their `Availability` and role; the 19-digit outstanding is "above zero" and proves no float is used (FR-39, FR-43, EC-34 to EC-37).
- [ ] `record_actions` independence — a non-empty `void_blockers` disables only Void; Record payment, Credit note, Open and Export keep their own state; busy disables all and each disabled action carries a non-empty `reason` that exists in both catalogs (FR-43, EC-35).
- [ ] `record_actions` void invoice — offers no Record payment and no Credit note; offers Correct and, when `original` exists, the two document actions; `original = None` offers neither document action (FR-45, EC-36, EC-37).
- [ ] `PaymentStart` builder — copies client id, client name, invoice id, invoice name (number, else code), currency and outstanding as the backend gave them, never parsed to `f32` or `f64`; a foreign-currency invoice gives a start whose prefill fields are empty; `outstanding = None` gives no prefill (EC-38).
- [ ] `payments::Model::start_for` — creates a `Recording` with the client selected and exactly one allocation row for the invoice; same currency prefills the document amount with the outstanding text and leaves the cash amount empty; calling it while a dirty `Recording` exists replaces it only after the guard allowed it (EC-10); nothing is posted before the V64 confirm.
- [ ] `credit_notes::Model::start_for` — creates the V22 editor with `entries.invoice = Some(id)` and requests `Request::Invoice`; a refused or failed invoice load shows the sanitized error in place and leaves the editor empty (EC-39); no issue request is built.
- [ ] `documents::Ask::Archive { then }` — `Show`, `Open` and `Export` each take only their own step after the archive loads; `Open` calls `archive.open(DesktopAction::Open)` on the original; a missing file gives the sanitized error with Retry and Retry repeats the same step; no step runs when `original` is absent (FR-41, FR-42, EC-37).
- [ ] `ThemeMode` — `code()` and `from_code()` round trip for "system", "light", "dark"; `from_code` returns `None` for "sepia", "", "DARK", " dark", "dark\0", "high-contrast" and a 10,000-character string; serde uses snake_case and rejects other values; `Default` is System (FR-35, EC-13).
- [ ] `profile/settings.rs` theme — absent row reads System; set then read returns the value for each mode; a row holding "sepia" or an empty string reads System with no error; a registry that cannot be read reads System with no error and the other preferences stay readable (NFR-10); a second write with the same value is accepted; `REGISTRY_VERSION` and `SUPPORTED_SCHEMA` are unchanged (NFR-10).
- [ ] `backend-local` `theme` / `set_theme` — `set_theme` takes the `MaintenanceExclusive` lock; with the lock held by another handle it returns the same `BackendError` code as `set_language` and the message holds no path, SQL or version text (EC-14, security-baseline rule 4); two writes from two handles end with the last value and no error (EC-12).
- [ ] `backend-api::mock` and `FakeOwner` — `theme()` and `set_theme()` behave as the local backend for the same inputs (parity), including the unknown stored value case; a missing implementor fails to compile (no default body).
- [ ] `worker` — `Command::SetTheme(Dark)` yields `Event::Preference(Preference::Theme(Dark, Ok))`; a failing store yields `Err(Failure)` with a sanitized message; `Event::Loaded` carries `theme: Some(mode)` or `None`; a retry of the load after the user chose a theme keeps the choice made meanwhile (same rule as language).
- [ ] `settings::Choice<T>` — a selection sets `pending` and disables the control; a second selection while pending sends no command (EC-11); `Ok` sets `current` and clears `pending`; `Err` keeps `current`, clears `pending` and stores the failure; a reply for a value that is no longer pending is ignored; choosing the current value sends nothing or an idempotent write with no error.
- [ ] `Preferences.language` — the footer (AM-16) and the Preferences page read the same `Choice<Language>`; a pending write shows pending in both and a failure shows in both (EC-17, FR-37); `App` no longer holds a second language pending field (source scan).
- [ ] `palette::apply_theme` — System maps to `ThemePreference::System`, Light to Light and Dark to Dark; with System and a raw input system theme of dark the visuals become dark and a later switch to light follows; with Light or Dark the same system change leaves the visuals unchanged (FR-36, EC-15).
- [ ] `App` startup theme — a loaded `Some(Dark)` is applied before the first ready frame, so the visuals of that frame are dark (0 light frames, NFR-09); `None` and an unknown value give System; the startup, restore and backup screens before `Event::Loaded` draw with System (EC-16); a theme reply applies within 2 frames of the acknowledgment.
- [ ] `tests/check_catalogs.py` term gate (python) — an Italian msgstr with "Incarico", "Incarichi", "Commessa", "commesse" or "INCARICHI" fails and prints file:line; "Note di lavoro", "Modalità di lavoro", "Stato del lavoro", "Area di lavoro" and "Lavori" pass; the same words in msgid, in the English catalog or in a comment are ignored; the gate is applied to every fragment file and to the main catalog (FR-32, EC-43) [see OQ-28 for words such as "incaricato"].
- [ ] `tests/check_catalogs.py` structure — every new context (help.shortcut.*, help.key.*, settings.preferences.*, invoices.action.*) exists in it, en and pot with equal placeholders; `shell.grid.loaded` is gone and no source still references it; msgid, msgctxt and English msgstr of every pre-existing entry equal those of the base commit 22e3d4e (FR-29, NFR-12).
- [ ] `tests/test_canon_amendment.py` — requires the section 24 heading, AM-17, AM-18 and AM-19; the digest of the body before section 22 is unchanged; `ui-design-bible-v0.5-ratified.md` digest is unchanged; AM-05 no longer names `legacy.rs`; a bible edited inside sections 1 to 21 fails (FR-30).
- [ ] `templates/builtin/job_confirmation` — the Italian strings read "Conferma di lavoro" with no Incarico or Commessa; the template version is bumped under the manifest rules; the previous version still resolves for a document issued with it; a fixture issued before the change renders byte-identically (NFR-14, EC-42).
- [ ] Non-catalog Italian scan — `crates/persistence/src/dictionary/`, `packaging/flatpak/*.desktop`, `locales/README.md` and `docs/traceability/*` contain no Incarico or Commessa for Job; identifiers (msgctxt, JSON keys, CLI and MCP names, exit codes) in those files are unchanged against the base commit (FR-31, FR-29).
- [ ] `layout_tests::audit` — on synthetic uis, each `Violation` fires: a button outside the panel and outside any scroll area (`OutsidePanel`), a scroll area 1.1pt narrower than the panel (`NotFullWidth`, 0.9pt passes), two focusable controls overlapping by 1.5pt (`Overlap`, 0.5pt passes), a commit bar of 48pt or one 20pt above the bottom (`CommitBar`), a clipped button label (`Truncated`); a clean fixture returns an empty list; a grid cell that declares truncation is excepted (FR-46, FR-47).
- [ ] `layout_tests::bounds_json` — output is sorted, stable and uses fixed-precision numbers: two runs on unchanged code are byte-identical (FR-53); moving one widget by 5pt changes the output; the file is written only when `WL_LAYOUT_DIR` is set and nowhere else (security-baseline rule 1, no stray writes).
- [ ] `layout_tests::harness` — `Window::open(language, scale, Size::Min)` has a screen rect of exactly 900x640 and `Size::Wide` 1440x900; the harness refuses a canvas taller than 900 so a 900x2000 to 4000 canvas cannot hide vertical clipping; a source test lists every existing test that opens a canvas taller than 900 (clients and projects tests at 900x4000) and fails unless it is on a reasoned allowlist or converted (gap from the assessment).
- [ ] `layout_tests` route completeness — for `Route::ALL` (27 entries) every route has a `Scene` or an `ALLOWLIST` line; feeding the check a list with one route removed fails and names that route (FR-51, NFR-05, EC-46); the allowlist is empty or each line carries a reason; the scenes include the startup, restore and backup screens.
- [ ] Shell band function — widths 899, 900, 1039, 1040, 1279, 1280 and 1440 map to rail with overlay drawer, rail with overlay drawer, rail with overlay drawer, collapsible sidebar, collapsible sidebar, 216pt sidebar and 216pt sidebar; the two-column form decision uses content width: 959 gives one column, 960 gives two (FR-49, EC-45); a width below 900 does not panic.
- [ ] `shell::navigation` label fit — a label that fits the drawer is drawn in full; "Estratti conto clienti" at 900 wide is drawn in full or truncated with the full text in the accessible name and tooltip, never cut with no accessible full text (FR-50, EC-44); Esc closes the drawer only when no modal is open (EC-23).
- [ ] `dashboard::view` tile layout (C44) — for content widths 840 and 1200 the tile rects are pairwise disjoint, inside the panel and not cut at the right edge; the source has no `horizontal_wrapped` around frames (FR-48); with no data it draws C47 and no tile value.
- [ ] Page fill — for each page and record view the outer width of the shell scroll area equals the panel width within 1pt at both sizes and the page keeps the 1200pt form maximum (FR-47, NFR-03); a source scan finds one vertical scroll owner per page and no `auto_shrink` of both axes on a page root.
- [ ] Prototype scan — the Settings and Preferences trees expose no control named Density, Text scale or Notifications (accessible names and catalog contexts); no list draws the AM-06 saved-view bar (`view_bar::show` has no production caller outside the dashboard `execute`) (FR-33, FR-54, OQ-24).
- [ ] `ui-sweep` PNG encoder (std only) — a 2x2 and a 1x70,000 image encode to a valid PNG: signature, IHDR, IDAT with stored deflate blocks of at most 65,535 bytes, correct CRC32 and Adler32, decoded by `python3 -c "zlib"` to the original pixels; width or height 0 is refused; no new dependency in `Cargo.lock` (FR-52).
- [ ] `ui-sweep` plan reader — a plan naming a scene that does not exist records a failed capture in `index.md` and builds no file name from the plan text; output names come only from static scene names and fixed size, language and theme tokens (path traversal "../x" in a plan field cannot leave the output directory); `WL_SWEEP_PLAN` has no effect in a build without the `ui-sweep` feature (security-baseline rule 2).
- [ ] `core_view` header titles — an Italian column title longer than the stored width ellipsizes with the full text in the accessible name and tooltip, and the sum of default widths never exceeds 750pt plus the 36pt lead column (EC-33, AM-05).

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

- [ ] `Window` + core grid, each of the 21 migrated call sites (success) — with synthetic rows at 1440x900 the list draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count; the legacy header text is absent; clicking a row selects that id, double click and Enter open it, and Enter on a list with no record view does nothing and shows no error (FR-05, FR-07, FR-12).
- [ ] `Window` + core grid, each migrated list (error and state paths) — first page failing shows the C74 sanitized error with Retry and not the C47 text (EC-03); a later page failing shows the danger line above the rows with rows, selection and cursor kept (EC-04); zero rows unfiltered shows C47 with no header and no footer (EC-01); zero rows with a filter shows V42 with Clear filters (EC-02); first-page loading shows one C48 and no C47 (EC-05).
- [ ] `Window` + worker + migrated list (refresh) — the worker returns the same record at another position: the same id stays selected; the worker then returns the list without that record: selection and cursor are empty, no neighbour is selected and the single-record action buttons are disabled (EC-06, FR-06).
- [ ] `Window` + client and project records (Back restore) — filter text, selected row and scroll offset of Clients and Projects survive open record then Back; when the record was removed meanwhile Back returns with filter and scroll kept and no selection, no error (EC-31, FR-13); same for Jobs and Invoices through the query layer.
- [ ] `Window` + keyboard on a page with two buttons around a grid — Tab goes button, grid, button and Shift+Tab reverses; the accounts view with three tables has exactly three grid stops; Home, End, Page Up and Page Down reach every loaded row of a 200-row list and the focus outline follows (FR-08, FR-09, NFR-07); arrows inside a filter text field leave the grid cursor unchanged (EC-27).
- [ ] `Window` + Jobs and Invoices (query layer, regression) — sort by a column, apply a filter, open a saved view, load more pages: the same Commands are emitted as at the base commit 22e3d4e and the C42 footer shows the new count; the persisted layout and saved view of the previous revision apply (FR-04, NFR-11).
- [ ] `Window` + read-only lists (batch preview, statement lines) — no check column; click, Space and Enter produce no selection and no Command; AccessKit rows still have names; Tab enters and leaves in one step (FR-12, EC-29).
- [ ] `Window` + selected-row capture (gap: no paint assertions today) — render the Clients list in light and dark with the second row selected, then focused, then hovered, and read the painted shapes from `FullOutput`: marker, check and full-strength fill present in every combination and the focus outline drawn last; the same capture for Jobs with 500 rows selected (FR-01, FR-02, EC-30, NFR-01).
- [ ] `Window` + backend registry diff — the OperationId and sort-key lists of `backend-api` registry at the base commit and after the change are equal; the header menu of every migrated list other than Jobs and Invoices has no sort entry; `tests/check_architecture.py` reports 0 violations and no SQL or float amount appears in GUI code (FR-11, NFR-13).
- [ ] `Window` + shortcut x modal matrix — for each modal kind (C51 confirmation, V43, V93 help, V90 void confirm, each searchable picker) and for each registry shortcut (11 entries): no Command is emitted, no route changes and the underlying view state is identical; only the modal's own Esc closes it and the drawer stays open (NFR-08, FR-17, EC-08, EC-23); the same matrix with no modal shows each shortcut acting, so the gate is not a blanket block.
- [ ] `Window` + Ctrl+N on the current list (success) — on each list route with a New action Ctrl+N opens the same editor as the New button through `Shell::leave`; with a clean open editor in the same module no V43 appears (EC-19); with a dirty draft V43 appears with Keep editing focused, and Keep editing changes nothing (FR-18).
- [ ] `Window` + Ctrl+N (negative) — on Dashboard, Documents and Settings, while a module is saving, in a review stage (V63 to V66) and while V43 is already open, Ctrl+N does nothing, consumes no other meaning and leaves the pending handoff unchanged (EC-09, EC-18).
- [ ] `Window` + Ctrl+F and Ctrl+Shift+F — on a route with local search Ctrl+F focuses the C23 field with a visible focus outline and Ctrl+Shift+F focuses the header entry; on a route without local search Ctrl+F does nothing and does not focus the global search, and Ctrl+Shift+F still works (FR-19, FR-20, EC-20); Ctrl+K changes no focus, route or Command on any route and the string "Ctrl+K" is in no catalog and no V93 row (FR-21, EC-21).
- [ ] `Window` + Esc — with a popup menu open over an active search the first Esc closes the popup and the second clears the search and reloads unfiltered, a third does nothing (EC-22, FR-23); with a dirty draft Esc never discards it; with the overlay drawer open below 1040pt Esc closes only the drawer; behind a modal the drawer stays open (EC-23).
- [ ] `Window` + Ctrl+S — on a dirty client draft it saves through the same Command as the C31 Save; on the invoice issue review (V63 to V66) and on a route with no commit bar it is not consumed and issues nothing (FR-22, EC-25); behind modals it does nothing (existing `acceptance_m6_tests.rs` cases stay green).
- [ ] `Window` + Alt+Left, Ctrl+W, Ctrl+Tab — with a dirty draft Alt+Left and Ctrl+W open V43 and navigation waits for the answer; with a focused C27 or C28 field Ctrl+Tab does not cycle records (EC-24); with fewer than two open records Ctrl+Tab does nothing; Ctrl+Shift+Tab cycles backwards with two or more (FR-24).
- [ ] `Window` + Help dialog (V93) — in Italian and English the shortcuts list shows exactly the 11 registry rows with localised key text and descriptions, includes Ctrl+N and plain Ctrl+F, excludes Ctrl+K and shows no raw context; adding a binding to a test registry makes it appear with no other edit (FR-25, EC-48); the tooltips of New and of the local search show their shortcut in both languages (FR-26).
- [ ] `Window` + invoice actions (V20, success) — for an issued same-currency invoice with outstanding balance: Record payment opens V24 with client and one invoice allocation preselected and the document amount equal to the backend outstanding text, nothing posted before V64; Credit note opens V22 for that invoice with nothing issued before V65; Open issued document opens the archive in V123 and Export runs the existing export and reports its result (FR-39 to FR-42).
- [ ] `Window` + invoice actions (state matrix, EC-34 to EC-37) — issued and settled, issued with settlements (Void blocked), void, and issued with `original = None`: the offered set, enabled or disabled state and visible reason match the table of 5.1.4 in each case and at 900x640 the whole action row wraps inside the window (FR-43, FR-45).
- [ ] `Window` + invoice actions (guard and refusal) — with a dirty Recording in Payments, Record payment opens V43; Keep editing starts nothing and drops the handoff; Discard starts the prefilled flow after discarding; Save with an acknowledged save starts it and with a refused save shows the error and starts nothing (EC-10, FR-44); a backend refusal at plan time shows the refusal and its code in the target flow and leaves the invoice view unchanged (EC-39); a missing archive file shows the V123 sanitized error with Retry (FR-41).
- [ ] `Window` + invoice actions foreign currency — client, invoice allocation and currency are prefilled, cash amount and rate are empty and no converted number appears anywhere in the view (EC-38); a 19-digit outstanding copied into the Recording is byte-equal to the backend text.
- [ ] `Window` + void flow (V90, regression) — a voidable invoice and an invoice with payment blockers behave as in `write_tests.rs` at lines 359, 403, 854, 918, 943 with the new action row; a void invoice offers no payment or credit action (FR-45).
- [ ] `worker` + `backend-local` + profile registry (theme success) — `Command::SetTheme(Dark)` writes `ui.theme = "dark"`; the app applies Dark only after the acknowledgment; after a restart of the backend handle `theme()` returns Dark and the first ready frame is dark; the same for Light and System (FR-34, FR-35, NFR-09).
- [ ] `worker` + `backend-local` (theme failure) — with the profile registry locked or read-only the write returns the sanitized failure, the old theme stays applied, the control shows the failure in place and is enabled again; a repeated choice after the lock clears succeeds (EC-14); the failure text contains no path or SQL.
- [ ] `backend-local` + damaged business store (NFR-10) — with the business store corrupted or missing, `theme()`, `language()` and the Preferences page stay readable and a theme write still succeeds; with `ui.theme = "sepia"` the app starts in System with no error banner and the next valid choice overwrites the row (EC-13); no migration runs (the registry version is unchanged).
- [ ] `backend-local` two handles (EC-12) — two instances on one profile change the theme: last write wins in `profile_setting`, each applies only its own acknowledged choice, neither shows an error.
- [ ] `Window` + Preferences page (V31, C55) — Settings has a Preferences entry; the page shows a Theme C18 (System, Light, Dark) and an Interface language C18 (Italiano, English), no commit bar, nothing else; Back returns to Settings; the Regional format control and the read-only time zone remain in Settings with unchanged behaviour (FR-33, FR-38, `preferences_tests.rs` `fr_i18n_03_*`).
- [ ] `Window` + language command through Preferences — choosing English in Preferences emits `Command::SetLanguage`, the footer choice and the page show pending then English after the acknowledgment; a refused write keeps Italian, shows the failure in place and both controls agree (FR-37, EC-17, `preferences_tests.rs` `fr_i18n_01_*`).
- [ ] `Window` + system appearance — with System selected a raw-input system-theme change to dark and back is followed; with Light or Dark selected the same change leaves the visuals unchanged (FR-36, EC-15).
- [ ] `python3 tests/check_catalogs.py` + `tests/test_check_catalogs.py` over the real catalogs (it, en, pot, fragments) — 0 failures, 0 term-gate hits, 0 missing or placeholder-mismatched entries after the rename; run against a copy with one reintroduced "Commessa" it exits non-zero naming the file and line (FR-32, NFR-12).
- [ ] `Window` + Italian Jobs list, job editor and dashboard at 900x640 — headings and columns read "Lavori" and "Lavoro" and fit; plural and count strings (0, 1, 2 jobs) use named placeholders and no sentence is assembled from fragments (FR-27, bible section 13); "Note di lavoro", "Modalità di lavoro" and "Stato del lavoro" are unchanged.
- [ ] CLI help and MCP schema snapshot at base commit versus now — byte-identical, no Italian text, same exit codes (FR-29, NFR-12); an upgrade test with user text "incarico" and "commessa" in notes and imported names leaves it unchanged (EC-43).
- [ ] Issued-document regression (NFR-14, EC-42) — a fixture of issued job confirmations created with the previous template version is re-opened and re-exported: content is byte-identical and the stored template version unchanged; a new issue uses the bumped version and the "Conferma di lavoro" title.
- [ ] `layout_tests` full matrix — for every `Scene` of the 27 routes plus startup, restore and backup, at Min and Wide in It and En at scale 1.0, and Min at scale 2.0: `audit` returns no violation, no x-overflow and no vertical clipping on an exactly sized canvas; the failure message names route, scene, size, language and violation (FR-46, FR-47, NFR-02, NFR-03); this replaces the x-overflow-only checks that cover about 14 of 27 routes at 900x640.
- [ ] `layout_tests` editors and commit bar — a long editor scrolled to the end keeps the C31 bar 56pt high touching the bottom with the last field clear of it, at both sizes and in Italian (FR-46); a persistent banner or open-record strip present reduces the budget and still leaves the commit bar visible.
- [ ] `layout_tests` previously uncovered routes — dashboard, calendar, time, knowledge, files, templates, search, transfer, migration, protection and the startup screens each pass the matrix; the dashboard also at content widths between 700 and 1400 in steps of 100 with no tile overlap (FR-48).
- [ ] `layout_tests` width bands — the shell drawn at 899, 900, 1039, 1040, 1279, 1280 and 1440 shows the arrangement of bible 3.1 and the page below it is still unclipped at each width (FR-49, NFR-04).
- [ ] `layout_tests` bounds JSON — a run at both sizes writes one file per route and size under `WL_LAYOUT_DIR`; a second run is byte-identical; changing a widget width in a scene changes exactly that route's file (FR-53).
- [ ] `scripts/ui-sweep.sh` (environment error) — with `xvfb-run` removed from PATH, then with no Lavapipe ICD, then with an unwritable `--out`: each run exits 2 naming the missing item and writes no PNG and no `index.md` claim (FR-52, EC-47).
- [ ] `scripts/ui-sweep.sh` (success, run where the tools exist) — builds with `--features ui-sweep`, captures 900x640 and 1440x900 for It and En, Light and Dark, writes PNG files named `<route>-<scene>-<size>-<lang>-<theme>.png` and an `index.md` listing every file and every failed capture; the report states which images were reviewed by eye against `docs/canon/mockups` and which sweep was not run (FR-52, NFR-15); the release build without the feature has no `WL_SWEEP_PLAN` string in the binary.
- [ ] Verification gate (NFR-15) — `cargo fmt --check`, `cargo clippy -p wordlegger -p wl-design-system --all-targets --locked`, `cargo test -p wordlegger -p wl-design-system --locked` (baseline 759 passed, 0 failed, 2 ignored; passed count only grows by the new tests), `python3 tests/check_catalogs.py`, `python3 tests/check_architecture.py` and `python3 tests/test_canon_amendment.py`: all 0 failures; the report records each command and result and never claims a command that was not run.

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

**Listed lists** for FR-05, FR-06, FR-07 and FR-11: accounts (3 tables), batch (3 read-only tables), service catalog, clients, client-scoped lists (2), credit notes, files browse, payments, prices, projects, project-scoped list, proposals, quotes, exchange rates, refunds, settings numbering, settings view list, templates catalogue, templates history and the legacy templates list (21 call sites in 20 files). Jobs and Invoices are already on the canon grid and are covered by FR-04.

**Canon-vocabulary note.** Rows below cite the UI design bible 0.6 with amendments 0.7 and 0.8 (components C-numbers, views V-numbers, AM-numbers, section 2.2 roles). The bible file exists, so no canon-absent notice applies.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | A canon grid with three rows in the light theme | the user selects the second row | row 2 shows the selection fill at full strength, the leading marker and the check of AM-05 and C40; rows 1 and 3 show none of them | view_tests.rs (selection tests use gamma_multiply(0.4)) |
| FR-01 | The same grid in the dark theme | a row is selected | the marker and check differ from the row fill by at least 3:1 and the row stays distinguishable in a greyscale rendering, per canon 2.2 (no state by colour alone) |  |
| FR-01 | A selected row | the selection is cleared | fill, marker and check disappear and no other row changes |  |
| FR-02 | A selected row | keyboard focus moves onto it | the 2pt focus outline is drawn over the selection fill and the selected marker stays visible (2.2 state precedence) |  |
| FR-02 | A focused row that is pointer-hovered and selected | the frame is drawn | focus outline, selection and hover tint all show, with focus on top; no state hides another |  |
| FR-03 | The grid core built with no query type | rows are supplied by a GridRows reader | layout, selection and the C42 footer work, and no GridQuery, ListQuery, sort key or OperationId is referenced in the call | model_tests.rs (GridModel bound to GridQuery) |
| FR-03 | A list built on the core | the user clicks a column header | no sort menu or sort arrow appears (nothing to sort on the backend) |  |
| FR-04 | The Jobs list with a saved view, a filter and a sort on a column | the list is opened after the split | sorting, filter summary (C25), saved view and paging behave as before and the same persisted layout decodes | view_codec_tests.rs; model_tests.rs; jobs and invoices grid tests |
| FR-04 | The Invoices list with more rows than one page | the user scrolls to the end and asks for more | the next page loads through the existing paging action and the C42 footer shows the new loaded count |  |
| FR-05 | Each list of the listed lists, with synthetic rows, at 1440x900 | the list is opened | it draws the C39 header, one-line 36pt C40 rows and the C42 footer with the loaded count, and the legacy header is absent | widgets_tests.rs (legacy row_key tests); per-feature tests that press row labels |
| FR-05 | The same lists at 900x640 | the list is opened | the default columns fit the width (sum at most 750pt plus the 36pt check column) or the horizontal scrollbar appears, and the identifying column stays visible (bible 3.1, AM-05) |  |
| FR-05 | A scoped list inside a client or project record | it is drawn | it uses the same core with the fixed ownership predicate and shows only that record's rows |  |
| FR-06 | A migrated list with a record selected by id | a refresh returns the list with the record at a different position | the same record id stays selected |  |
| FR-06 | A selected record that the refresh no longer returns | the refresh completes | the selection is dropped and no other row becomes selected |  |
| FR-07 | A migrated list with a record view | the user double-clicks a row | that record opens; a single click only selects |  |
| FR-07 | A focused row | the user presses Enter | the record opens and no dangerous default action runs (bible 4.4) |  |
| FR-07 | A migrated read-only list that has no record view | Enter is pressed on a row | nothing opens and no error appears |  |
| FR-08 | A grid with five rows and the first row focused | the user presses Down, End, Up, Home | focus moves to row 2, row 5, row 4, row 1 in turn, with the 2pt focus outline following; Page Down and Page Up move by one visible page |  |
| FR-08 | A text field with the caret inside it, next to a grid | the user presses an arrow key | the caret moves and the grid focus does not change |  |
| FR-09 | A page with a grid between two buttons | the user presses Tab from the first button | focus goes to the grid once, then to the next button; Shift+Tab goes back the same way |  |
| FR-09 | A grid with a check column | the accessibility tree is read | the check column adds no extra Tab stop and each row exposes its selected state in its accessible name |  |
| FR-10 | A list with a status column in each state (neutral, success, warning, danger) | the cell is drawn | it shows the state word and the tone mark of AM-14 (neutral ●, success ✓, warning ⚠, danger ✖) and the greyscale rendering still tells the tones apart (C43) |  |
| FR-10 | A status cell | the theme changes to dark | the same word and mark remain with the dark role pair |  |
| FR-11 | Every migrated list except Jobs and Invoices | the header menu is opened | no sort entry is offered; the C39 menu offers only the column actions the core supports |  |
| FR-11 | The backend registry before and after the change | the two registries are compared | they differ by no new OperationId and no new sort key |  |
| FR-12 | The batch preview and the numbering rows | they are drawn | rows are read-only: no check column, no selection and no row activation |  |
| FR-12 | A list row that the backend gives with a stable id | it is drawn | it is selectable and keyed by that id |  |
| FR-13 | A migrated list with a filter, scroll position and selected row | the user opens a record and presses Back | the list returns with the same selected row, filter and scroll position |  |
| FR-13 | The same list after the selected record was removed meanwhile | Back is pressed | the list returns with filter and scroll kept and no selection |  |
| FR-14 | A migrated list while its first page loads | it is drawn | a C48 loading state shows outside the rows and the C47 empty state does not |  |
| FR-14 | A list that has no records and a list filtered to nothing | each is drawn | the first shows its own C47 empty text; the second shows "No matching records" (V42) |  |
| FR-14 | A list whose load fails | it is drawn | a sanitized C74 error with Retry shows above the rows, and the list does not read as empty (bible 4.3) |  |
| FR-15 | The repository after the change | a source search runs for the legacy grid module and its exports | nothing is found and the crate builds without a legacy grid file | widgets_tests.rs lines 10, 150, 209 |
| FR-15 | The i18n catalogs | the catalog check runs | no legacy-only key remains and tests/test_canon_amendment.py passes with updated references |  |
| FR-16 | The GUI source | an architecture check searches for shortcut key handling outside the registry | no view calls consume_key or reads a shortcut key directly; the registry is the single place | quotes/view_record.rs consume_key; scattered key handling in six files |
| FR-16 | Every shortcut of bible 4.4 that the application supports | the shortcut is pressed | it emits the same typed intent as its button |  |
| FR-17 | A C51 confirmation or the V43 unsaved-changes dialog is open | each registry shortcut is pressed in turn | no Command is emitted and no route changes behind the dialog; only Esc (close) and modal-internal keys act | acceptance_m6_tests.rs (Ctrl+S behind modals); shell_tests.rs |
| FR-17 | The Help dialog is open | Ctrl+N and Alt+Left are pressed | nothing happens behind the dialog |  |
| FR-17 | No modal is open | Ctrl+N is pressed on a list | the shortcut acts, so the gate is not a blanket block |  |
| FR-18 | The Clients list | Ctrl+N is pressed | the new client editor opens through Shell::leave |  |
| FR-18 | A route with no New action (for example Dashboard) | Ctrl+N is pressed | nothing happens and no message is shown |  |
| FR-18 | An open dirty draft in another route | Ctrl+N is pressed on a list | the leave guard of V43 appears before any navigation (Keep editing is first and focused) |  |
| FR-19 | The Jobs list | Ctrl+F is pressed | focus moves to the C23 local search with a visible focus outline |  |
| FR-19 | A route with no local search | Ctrl+F is pressed | nothing happens and the global search does not open |  |
| FR-20 | Any route | Ctrl+Shift+F is pressed | focus moves to the global search in the header |  |
| FR-20 | A route with local search | plain Ctrl+F is pressed | the local search takes focus and the global search does not |  |
| FR-21 | Any route | Ctrl+K is pressed | no focus change, no navigation and no Command |  |
| FR-21 | The Help shortcuts list and the catalogs | they are read | no Ctrl+K entry or string remains |  |
| FR-22 | A dirty client draft | Ctrl+S is pressed | the draft is saved through the same intent as Save (C31) |  |
| FR-22 | An invoice issue review with the Issue action not focused | Ctrl+S is pressed | nothing is issued |  |
| FR-23 | A popup menu is open over a page with an active search | Esc is pressed twice | the first closes the popup, the second clears the search |  |
| FR-23 | A dirty draft is open | Esc is pressed | the draft is not discarded and no data is lost |  |
| FR-24 | A dirty draft | Alt+Left or Ctrl+W is pressed | the V43 guard appears and navigation or closing waits for its answer |  |
| FR-24 | Several open records and focus in a text field with its own Tab semantics | Ctrl+Tab is pressed | records do not cycle |  |
| FR-25 | The Help dialog (V93) in Italian and English | the shortcuts list is opened | it lists exactly the registry shortcuts (including Ctrl+N and plain Ctrl+F, excluding Ctrl+K) with localized descriptions and no hard-coded key text | help/view.rs SHORTCUTS; help_tests.rs |
| FR-25 | A shortcut added to the registry in a test | the Help list is read | the new shortcut appears without another edit |  |
| FR-26 | The Clients list | the pointer rests on New and on the search field | the tooltips show Ctrl+N and Ctrl+F in the localized key form |  |
| FR-27 | The Italian catalog fragments | a search for Job strings runs | every Job label, heading, button, message and column title reads Lavoro or Lavori with correct gender and plural agreement, and none reads Incarico or Commessa | fixtures that still use "Commesse"; i18n::tests |
| FR-27 | The Jobs list, the job editor and the dashboard in Italian | they are drawn | headings and columns read "Lavori" and "Lavoro" and the layout still fits at 900x640 (Italian text is the longer case) |  |
| FR-27 | The Italian catalog | plural and count strings for jobs are formatted | named placeholders are intact and no sentence is built from fragments (bible section 13) |  |
| FR-28 | The Italian catalog | the entries for Work notes, Work mode and job state are read | they read "Note di lavoro", "Modalità di lavoro" and "Stato del lavoro", unchanged |  |
| FR-28 | A sentence that holds both senses (for example a job whose work notes are empty) | it is read in Italian | it is rewritten so that "lavoro" for a job and "lavoro" for work are not adjacent or ambiguous; an owner list of such sentences is attached to the review |  |
| FR-29 | The English catalog, msgctxt values, CLI help, MCP schema and exit codes | they are compared with the previous revision | no msgid, msgctxt, identifier, JSON key or exit code differs | tests/check_catalogs.py; test_check_catalogs.py |
| FR-29 | User-authored text that contains "incarico" | the application is upgraded | the stored text is not changed |  |
| FR-30 | The bible after the change | sections 1 to 21 and the v0.5 file are hashed | their digests are unchanged and tests/test_canon_amendment.py passes | tests/test_canon_amendment.py:33-36 |
| FR-30 | The new amendment section | it is read | it records Job = Lavoro, keeps the three compounds, and says CLI and MCP identifiers stay language-neutral |  |
| FR-31 | The built-in job confirmation template, the dictionary data, the desktop entry and the locale README | they are read in Italian | each uses "Lavoro" in place of Incarico or Commessa | templates/builtin/job_confirmation; dictionary/*.rs; packaging/flatpak/*.desktop |
| FR-31 | A document issued before the change | it is opened or re-exported | its content is byte-identical and its stored template version is unchanged |  |
| FR-32 | An Italian catalog entry for Job that uses "Incarico" | tests/check_catalogs.py runs | the check fails and names the entry; an entry for "Note di lavoro" passes | tests/test_check_catalogs.py |
| FR-33 | The Settings area | the user opens Preferences | a C55 group page shows a Theme choice and a Language choice (C18) and nothing else: no Density, Text scale or Notifications row (V31 as built; the bible wins over the mockup) | preferences_tests.rs |
| FR-33 | Preferences at 900x640 and 1440x900 in both languages | the page is drawn | all controls and helper text are inside the window and no commit bar is shown, because the choices apply immediately (V31) |  |
| FR-34 | The Light theme and a working store | the user chooses Dark | the Dark roles of 2.2 apply after the store acknowledges, and the choice is stored in the existing settings storage | preferences_tests.rs; worker.rs preference tests |
| FR-34 | The store refuses the write | the user chooses Dark | the old theme stays, a sanitized error shows in place with Retry, and no restart is needed |  |
| FR-34 | Light, Dark and System in turn | each is chosen | a restart shows the same choice; the mock backend and local backend return identical values |  |
| FR-35 | A profile with stored theme Dark | the application starts | the first ready frame is drawn in Dark with no light flash |  |
| FR-35 | A profile with an unknown stored theme value, and a profile with a damaged business store | the application starts | the theme is System, no error shows, and Preferences stay readable | profile/settings.rs; admin.rs PreferenceAdmin |
| FR-36 | System is selected and the OS appearance changes | the change arrives | the application follows it |  |
| FR-36 | Light is selected and the OS appearance changes to dark | the change arrives | the application stays Light |  |
| FR-37 | The Italian UI | the user chooses English in Preferences | the interface switches to English after the store answers, and the footer language choice shows English | preferences_tests.rs fr_i18n_01_* |
| FR-37 | The language write is refused | English is chosen | Italian stays, the failure shows in place, and the footer and Preferences agree |  |
| FR-38 | The Settings area | the regional format control is used and the time zone is read | both behave as before and the time zone stays read-only | preferences_tests.rs fr_i18n_03_* |
| FR-39 | A same-currency issued invoice with an outstanding balance | the user activates Record payment | the payment flow opens with the client and the invoice allocation preselected and the amounts taken from the backend balance, in the V24 layout, nothing posted before review (V64) | invoices_tests.rs action set (line 389) |
| FR-39 | A foreign-currency invoice | Record payment is activated | the payment flow opens with the client and invoice selected and the cash amount and rate left empty for the user |  |
| FR-39 | An invoice with zero outstanding balance, and a void invoice | the actions are drawn | Record payment is disabled with its reason shown |  |
| FR-40 | An issued non-void invoice | the user activates Credit note | the credit note draft flow opens for that invoice (V22) and nothing is issued until the review stage (V65) | credit_notes tests |
| FR-40 | A void invoice | the actions are drawn | Credit note is disabled with its reason shown |  |
| FR-41 | An issued invoice with an archived document | the user activates Open issued document | the document opens through the existing document operation (V123) |  |
| FR-41 | An issued invoice whose document is missing | the action is activated | a sanitized error with Retry shows and the invoice view stays usable |  |
| FR-42 | An issued invoice with an archived document | the user activates Export | the existing export operation runs and its result is reported |  |
| FR-42 | The export fails | it is reported | a sanitized error shows with the reason and nothing is claimed as exported |  |
| FR-43 | An issued invoice with a Void blocker | the actions are drawn | Void is disabled with its blockers listed while Record payment, Credit note and the document actions keep their own state |  |
| FR-43 | An invoice with no blockers | the actions are drawn | destructive Void uses the C12 role and the others use C10/C11, all drawn through the shared action button and wrapped inside the window at 900x640 and 1440x900 | invoices_tests.rs assert_actions_inside (890, 992) |
| FR-44 | A dirty draft is open in another record | Record payment or Credit note is activated | the V43 guard appears first, and Keep editing leaves everything unchanged |  |
| FR-44 | The guard is answered with Discard | the answer is given | the flow starts only after the discard and the shell test for the hand-off passes | shell_tests.rs:410 |
| FR-45 | A voidable invoice and an invoice with payment blockers | the Void flow (V90) is run | behaviour, blockers list and confirmation match the Plan A result | write_tests.rs (359, 403, 854, 918, 943) |
| FR-45 | A void invoice | the view is read | it offers no payment or credit action |  |
| FR-46 | Every route view at 900x640, scale 1.0 and 2.0, in Italian and English | the layout harness walks the view | no focusable control, label or commit action lies outside the central panel unless inside a scroll area that reaches it, and no text in a control is cut | acceptance_tests.rs (14 of 27 routes covered; 900x4000 canvases hide vertical clipping) |
| FR-46 | Every route view at 1440x900, scale 1.0, in both languages | the harness walks the view | the same conditions hold, the header and footer stay visible and the commit bar is 56pt high and touches the bottom edge (C31) | perf_m6.rs |
| FR-46 | A long editor | the page is scrolled to the end | the commit bar stays visible and the last field is clear of it |  |
| FR-47 | Any page and record view at 900x640 and 1440x900 | the central scroll area is measured | its outer width equals the central panel width within 1pt | features/*/view_record.rs; nested auto_shrink ScrollAreas |
| FR-47 | A record view with little content | it is drawn | it still fills the panel width and keeps the form maximum of 1200pt |  |
| FR-48 | The dashboard with every tile at 900x640 and 1440x900 in Italian | it is drawn | tiles reflow into rows without overlap or clipping (C44) and no tile is cut at the right edge | dashboard/view.rs horizontal_wrapped |
| FR-48 | The dashboard with no data | it is drawn | the C47 empty state shows and no tile shows a made-up value |  |
| FR-49 | Windows 899, 900, 1039, 1040, 1279, 1280 and 1440 wide | the shell is drawn at each | 899 and 900 to 1039 show the rail with the overlay drawer, 1040 to 1279 the collapsible sidebar, 1280 and up the 216pt sidebar, and two-column forms start at content width 960 (3.1) | shell_tests.rs:510-653 |
| FR-49 | The content width is below 960 although the window is wider | a form is drawn | the form is one column (conditions use content width, not window width) |  |
| FR-50 | The Italian overlay drawer at 900x640 | the labels are drawn | "Estratti conto clienti" and the other long labels are readable in full, or are cut with the full text in the accessible name and tooltip |  |
| FR-51 | Route::ALL (27 entries) and the harness list | the harness runs | every route is exercised at both sizes in both languages, plus the startup, restore and backup screens | acceptance_tests.rs Window::frame fixed WIDTH and HEIGHT |
| FR-51 | A Route variant added without a harness entry or allowlist line | the harness test runs | the test fails and names the route |  |
| FR-52 | The sweep script is run in the development container | it finishes | PNGs exist for each route, size, language and theme with an index, and the report states which images were reviewed and which were not run |  |
| FR-52 | A required tool (virtual display or software renderer) is missing | the script is run | it stops with a clear message and claims no capture |  |
| FR-53 | The harness at both sizes | it runs | a bounds JSON per route and size is written and a second run on unchanged code produces an identical file |  |
| FR-54 | Each route view | the harness lists its controls | every control and value maps to a backend request, a backend value or a local display preference, and the listed dead controls and the dead saved-view bar are absent | widgets/grid/view_bar.rs; V31 rows |
| FR-54 | A migrated list without saved views | it is drawn | no saved-view bar appears |  |

**QA enrichment (sp-qa).** Rows below add to the PM rows above; none replaces one. They target the baseline gaps in the assessment: no paint assertion for the selected row (shapes read from `FullOutput`, not only AccessKit), tall canvases (900x2000 to 4000) that hide vertical clipping, and an x-overflow-only walk that covers about 14 of 27 routes. Layout rows run on canvases of exactly 900x640 and 1440x900. Canon vocabulary is the bible 0.6 with amendments 0.7 and 0.8; amendment 0.9 (section 24) is created by this plan and is checked by FR-30.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | A grid of three rows, light theme, shapes read from the painted output | row 2 is selected | row 2 holds a background fill equal to the `selection` role at alpha 255, a 3pt `accent` marker at its left edge and a check glyph; rows 1 and 3 hold none of the three (C40, AM-05) | grid/view_tests.rs |
| FR-01 | The same grid in the dark theme, then Jobs with 500 rows selected | the frames are drawn | marker and check show on every selected row at the cap, and marker against fill is at least 3:1 and text against fill at least 4.5:1 in both themes (NFR-01, C41 cap) |  |
| FR-01 | A selected row and an unselected row converted to grey | the contrast of the marker against the fill is measured | at least 3:1, so the selected row is identifiable without colour (canon 2.2, no state by colour alone) [ASSUMED threshold] |  |
| FR-02 | A focused row that is not selected | the frame is drawn | only the 2pt `focus` outline shows, with no marker and no check (AM-05 state precedence) |  |
| FR-02 | A row that is selected, hovered and focused | the shapes are listed in paint order | fill, hover tint, marker, text, then the focus outline last, inset 1pt |  |
| FR-03 | A list built on the core with 100,000 ids and a counting reader | one frame is drawn | the reader is asked for cells of the visible rows only and the view sorts and counts nothing (NFR-06) |  |
| FR-04 | A Jobs layout and a saved view written by the previous revision | they are loaded after the split | both decode and apply with the same column order, widths, filters and sort (NFR-11) | view_codec_tests.rs |
| FR-05 | Each of the 21 call sites at 900x640 on an exactly sized canvas | the list is drawn with 200 rows | the grid body is bounded to the free height with at least 3 rows, no second vertical scroll owner wraps it, and the C42 footer is inside the window | clients/tests.rs and projects tests at 900x4000 |
| FR-05 | The accounts view with its three tables | it is drawn | all three use the canon core and the statement-lines table has no check column |  |
| FR-06 | Jobs with several rows selected (C41) | a refresh drops one selected id | the other selected ids stay and the count in C41 updates |  |
| FR-06 | A list with `SelectionMode::None` | a click or Space is sent to a row | nothing is selected and no Command is emitted |  |
| FR-07 | A focused filter text field next to a migrated list | Enter is pressed | the filter applies and no record opens |  |
| FR-08 | A list with 200 rows loaded and more pages available | Page Down is pressed repeatedly past the last loaded row | the cursor stops on the last loaded row and no load-more Command is sent until the C42 action is activated (EC-28) |  |
| FR-09 | A page with three grids (accounts) | Tab is pressed from the first control | focus visits each grid once and leaves it on the next Tab |  |
| FR-12 | The batch preview in Italian | a row is clicked, Space and Enter are pressed | nothing selects or opens, the rows keep accessible names and no lead column is drawn (C40 read-only) |  |
| FR-12 | The numbering sequences list and a history list | they are drawn | each is Single with its backend key, or read-only if the DTO has none, as 5.1.1.c states for that call site (see OQ-29) |  |
| FR-13 | Jobs with a sort, a filter and a selected row | a record is opened and Back is pressed | the query, the selected id and the scroll offset return through the query layer |  |
| FR-14 | A list whose second page fails | the failure arrives | the AM-05 danger line with Retry shows above the rows and the loaded rows and selection stay (EC-04) |  |
| FR-14 | A Jobs list with a reply of an older generation arriving after a filter change | the reply arrives | it is dropped and the selection is untouched (EC-07) |  |
| FR-15 | The built workspace | `rg` searches for `legacy::`, `GridEvent`, `shell.grid.loaded` and the `mod legacy` line | none is found in production code, tests or catalogs |  |
| FR-16 | A new allowlist line in the source-scan test whose file has no matching call | the test runs | the stale entry fails the test |  |
| FR-17 | Each modal kind (C51, V43, V93, V90, a picker) in turn | all 11 registry shortcuts are pressed | no Command, route change or view state change occurs behind it (NFR-08) |  |
| FR-17 | A modal that opened on the previous frame | its opening key is still held | the key is not repeated into the page behind (EC-08) |  |
| FR-18 | A list route while it is saving, or in a review stage | Ctrl+N is pressed | nothing happens and the key is not consumed for another meaning (EC-18) |  |
| FR-18 | The V43 dialog is already open | Ctrl+N is pressed | nothing starts and the pending handoff is unchanged (EC-09) |  |
| FR-18 | The Clients list with a clean editor open | Ctrl+N is pressed | the editor closes without V43 and a new empty client form opens in the C26 layout with the first field focused (EC-19) |  |
| FR-19 | A local search with text | Esc is pressed twice | the first clears the text and reloads unfiltered, the second does nothing (EC-22) |  |
| FR-21 | The Italian and English catalogs and the V93 list | they are searched for "Ctrl+K" | no occurrence remains |  |
| FR-22 | A review stage of an invoice issue | Ctrl+S is pressed | the key is not consumed and no issue request is built (EC-25) |  |
| FR-23 | The overlay drawer open at 900 wide, then a modal opened over it | Esc is pressed | with no modal the drawer closes and the page sees nothing; behind a modal the drawer stays open (EC-23) |  |
| FR-24 | Fewer than two open records, then a focused text field with records open | Ctrl+Tab is pressed | nothing cycles in either case (EC-24) |  |
| FR-25 | The Help dialog (V93, C56) in each language | the shortcuts list is read | no raw context string and no literal key text appears; each row has localised key text and a description (EC-48) |  |
| FR-26 | The Clients list in Italian | the pointer rests on New and on the local search | the tooltips read "(Ctrl+N)" and "(Ctrl+F)" in the localised form; a route without New shows no shortcut hint |  |
| FR-27 | The Italian catalog at the base commit and after the change | the entries containing Incarico or Commessa are counted | the count after the change is 0 and every changed entry keeps its placeholders and has correct gender, article and plural agreement (EC-41) |  |
| FR-27 | A job count of 0, 1 and 2 in the Italian dashboard | the count text is drawn | the singular and plural forms read "lavoro" and "lavori" with a named placeholder |  |
| FR-28 | An owner review list of sentences where both senses of lavoro meet | the review is held | each sentence has a written wording with one sense only; the list is attached to the report and the test only checks the three compounds (EC-40) |  |
| FR-31 | A job confirmation issued before the change | it is re-exported | its bytes and stored template version are unchanged (EC-42) |  |
| FR-32 | The gate run on the full catalogs after the rename | it finishes | 0 failures, and a reintroduced "Commessa" in any fragment makes it fail with file and line |  |
| FR-33 | The Preferences page (V31, C55) in Italian at 900x640 | its accessibility tree is listed | exactly two C18 choices with names "Tema" and "Lingua dell'interfaccia" (or the catalog text) and no control named Density, Text scale or Notifications |  |
| FR-34 | A theme write is pending | the user activates another theme choice | the C18 control is disabled and no second write is sent; a reply for a value no longer pending is ignored (EC-11) |  |
| FR-34 | Dark is already the current theme | Dark is chosen again | no error appears and the page is unchanged |  |
| FR-35 | The startup, restore and backup screens before the profile has loaded | they are drawn | they use System, and the first ready frame then uses the stored theme (EC-16) |  |
| FR-35 | A profile whose stored theme is "sepia" | the application starts and the user then chooses Light | System is used with no error banner and the row is overwritten with "light" (EC-13) |  |
| FR-37 | The language choice in the footer (AM-16) and in Preferences, a write pending | both are drawn | both show the same pending and current state through one C18 state (EC-17) |  |
| FR-37 | Preferences language control at 900x640 | it is drawn in Italian and in English | the C18 shows the current language and its label is not clipped (canon 4.2, one-column form) |  |
| FR-39 | A same-currency issued invoice with outstanding "1234567.89" | Record payment is activated | the V24 Recording shows "1234567.89" unchanged in the document amount and the cash amount is empty |  |
| FR-39 | The backend refuses the payment plan because the balance changed | the plan stage runs | the refusal and its code show in place in the V64 stage and the invoice view is unchanged (EC-39) |  |
| FR-39 | A Record payment button at 900x640 | the action row is drawn | it uses the C11 role through the shared action button, and the disabled reason is visible text beside it, not only a tooltip |  |
| FR-40 | An issued invoice | Credit note is activated and the invoice load fails | the V22 editor shows the sanitized C74 error with Retry and nothing is issued |  |
| FR-41 | An issued invoice whose `original` is absent | the actions are drawn | Open and Export are not offered (EC-37) |  |
| FR-41 | A void invoice with an archived original | the actions are drawn | Open issued document and Export are offered as C10 and Record payment and Credit note are not (EC-36) |  |
| FR-42 | An export that is cancelled or fails midway | the result is shown | the V123 result report says it did not export and no file is claimed |  |
| FR-43 | An issued invoice that is settled | the actions are drawn | Record payment is disabled with "paid" text, the others follow their own state (EC-34) |  |
| FR-44 | A dirty Payments Recording and Record payment from an invoice, answered with Save that the backend refuses | the save is refused | V43 shows the error, nothing starts and the invoice view is unchanged (EC-10) |  |
| FR-46 | The 13 routes that the previous walk did not cover (dashboard, calendar, time, knowledge, files, templates, search, transfer, migration, protection, startup, restore, backup) at 900x640 and 1440x900 in both languages | the layout harness runs | none shows a clipped control, an out-of-panel control or a cut label on an exactly sized canvas |  |
| FR-46 | A harness window | it is created | its canvas height is at most 900, so no test can hide clipping behind a 2000 to 4000 tall canvas |  |
| FR-46 | A route at scale 2.0 and 900x640 in Italian | the harness runs | every control is reachable by scrolling and the commit bar stays visible |  |
| FR-47 | Every route at both sizes | the outer width of the shell scroll area is read | it equals the panel width within 1pt on 27 of 27 routes, not only the 14 routes of the old walk (NFR-03) |  |
| FR-47 | A record view drawn at 1440x900 and at 900x640 | it is drawn in the C01 central panel | it fills the panel width, keeps the 1200pt form maximum and has one vertical scroll owner |  |
| FR-48 | The Italian dashboard at content widths 840 and 1200 | the tiles are drawn | tiles (C44) are disjoint, inside the panel and not cut, and no `horizontal_wrapped` frame wraps them |  |
| FR-49 | A window 1100 wide with the sidebar open (content width below 960) | a two-column form is drawn | it is one column (EC-45) |  |
| FR-50 | The Italian module navigation (C04) in the overlay drawer | "Estratti conto clienti" is drawn at 900x640 | it is fully readable or truncated with the full text in the accessible name and tooltip (EC-44) |  |
| FR-51 | The harness on a copy of `Route::ALL` with one route missing | the completeness test runs | it fails and names the missing route (EC-46) |  |
| FR-52 | A sweep plan with a scene name that does not exist | the sweep runs | the failed capture is listed in `index.md` and no file is named from the plan text |  |
| FR-52 | The sweep run for the report | it ends | the report names which images were reviewed against `docs/canon/mockups`, flags the selected-row, status-mark and dark-theme contrast checks that only a capture proves, and states any sweep not run (NFR-15) |  |
| FR-53 | A scene whose widget width is changed by 5pt | the bounds JSON is regenerated | the diff of that route and size shows the change and no other file changes |  |
| FR-54 | The accessibility tree of every route | it is compared with a list of controls and their backend source | no control or value without a backend request, backend value or local display preference remains; the saved-view bar is not drawn on any list |  |

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [ ] **OQ-01** — Vision gap: docs/canon/product-vision.md does not exist, so alignment with strategic bets and non-goals could not be checked. Not blocking for a compliance plan whose scope is bounded by the bible.
- [ ] **OQ-02** — Assessment: docs/specs/sp-20261221-ui-canon-compliance-assessment/ (consolidated-inputs.md, grid-lists-review.md, shell-shortcuts-review.md, preferences-i18n-lavoro-review.md, issued-invoice-actions-review.md, layout-900x640-review.md). Static review; nothing was run. Spec canon (docs/canon/spec/) was not read.
- [x] **OQ-03** — [RESOLVED, owner, Gate 1] Grid: query-free core plus a query layer for Jobs and Invoices only (FR-03, FR-04, FR-11). Lavoro: amendment 0.9, compounds kept, CLI and MCP identifiers language-neutral (FR-27 to FR-32). Shortcuts: one registry gated by form::modal_open, Ctrl+K removed, plain Ctrl+F and Ctrl+N added (FR-16 to FR-25).
- [ ] **OQ-04** — [ASSUMED] The selected-row fix needs no new colour token: the `selection` role at full strength plus the leading marker and check of AM-05 carry the state, and the 3:1 contrast of NFR-01 applies to marker and check, since the fill alone cannot reach 3:1 against `surface` (about 1.2:1 light). If the architect finds this impossible without a new on-selection role, that is a design-system change and an owner decision.
- [ ] **OQ-05** — [ASSUMED] The listed lists are the 21 call sites named in the assessment; the contents of settings/view.rs:472 and templates/legacy.rs:195 were not inspected beyond their call sites. Lists keyed by row position (batch preview, numbering rows, history rows) become read-only with no selection unless the backend row gives a stable key (FR-12).
- [ ] **OQ-06** — [ASSUMED] Preferences is a page inside Settings, not a new navigation entry (AM-12 module list unchanged). It has Theme and Language only and no commit bar, as choices apply immediately (V31). The existing Regional format control and read-only time zone stay in Settings unchanged (FR-38), which departs from a strict reading of "language and theme only". Owner to confirm.
- [ ] **OQ-07** — [ASSUMED] The footer language choice of AM-16 stays and both controls show one state through the existing language command. Theme is stored as a profile setting through PreferenceAdmin (no new column, no migration), default System.
- [ ] **OQ-08** — [ASSUMED] "Stato del lavoro" (already in the catalogs, meaning job state) is kept with "Note di lavoro" and "Modalità di lavoro". Gender and plural: "il lavoro, i lavori", "nuovo lavoro". The built-in job confirmation template title "Conferma di incarico" becomes "Conferma di lavoro"; changed template text may need a template version, and issued documents stay unchanged. Native Italian review by the owner is still needed (open since M6).
- [ ] **OQ-09** — [ASSUMED] FR-31 covers non-catalog Italian text: dictionary data, built-in template text, desktop entry, locale README, traceability logs and test fixtures that use "Commesse". CLI and MCP contain no Italian, so FR-29 and FR-32 act as a guard against regressions there.
- [ ] **OQ-10** — [ASSUMED] Bible amendment 0.9 is added as a new section 24 after section 23 (0.8), with tests/test_canon_amendment.py extended. Mockup images are not edited; a mockup that shows "Incarico" or other conflicting text is overruled by the bible and listed in the amendment.
- [ ] **OQ-11** — [ASSUMED] Record payment from an invoice preselects client and invoice allocation and uses backend balance values only; for a foreign-currency invoice the cash amount and rate stay empty for the user. Eligibility is read from InvoiceDetail only (status, outstanding balance, void blockers); the backend remains the arbiter and refusals are shown in place. Credit note is offered for every issued non-void invoice.
- [ ] **OQ-12** — [ASSUMED] Open issued document and Export use the existing archive and document operations. Export has no native file chooser (a pre-existing gap) and keeps the current destination behaviour. Refund start is not added to invoices.
- [ ] **OQ-13** — [ASSUMED] Ctrl+N is eligible only on routes with a New action; Ctrl+F only on routes with local search; both are silent no-ops otherwise. Esc clears search only when search is the active context. Shortcut hints in tooltips are Could (FR-26).
- [ ] **OQ-14** — [ASSUMED] Layout tests run at scale 1.0 for both sizes and at scale 2.0 at 900x640 only, to bound run time. The screenshot sweep script is not CI-blocking and the container may lack Xvfb or a software renderer (unverified); the report must say which sweep was run (FR-52, NFR-15).
- [ ] **OQ-15** — [ASSUMED] NFR thresholds for grid frame time (NFR-06), theme application (NFR-09) and scale 2.0 coverage (NFR-02) are proposed values with no existing budget.
- [ ] **OQ-16** — [ASSUMED] The prototype-material inventory of FR-54 is limited to the dead V31 controls, the saved-view bar without saved views and what the architect finds while migrating; the 110 CANON GAP markers are resolved or re-cited only in files this plan touches.
- [ ] **OQ-17** — [ASSUMED] This plan is stacked on PR 18; Plan A behaviour (commit bar, destructive roles, modal guard for Ctrl+S) must not regress. If PR 18 changes before merge, the stack is rebased with no scope change.
- [ ] **OQ-18** — Open item from the assessment for the architect: confirm there is a safe way for Ctrl+N from another route to open an editor through Shell::leave, and that Back restore (FR-13) is feasible without positional ids. Not blocking.
- [ ] **OQ-19** — [sp-architect] Spec canon gap: docs/canon/spec/ does not exist, so section 6.2 Spec Impact is omitted although this plan changes user-visible behaviour (Lavoro wording, shortcuts, Preferences, invoice actions). Owner to decide whether a spec canon slice for the GUI should be started; until then nothing records these behaviours outside this spec and the bible.
- [ ] **OQ-20** — [sp-architect, ASSUMED] C38/C39 describe sortable columns for every grid. Amendment 0.9 adds AM-19: lists the backend does not sort draw C38 to C42 without sort (no arrow, no click-to-sort, no group menu). It also adds AM-18 (shortcut registry, Ctrl+K withdrawn) beside AM-17 (Job = Lavoro). Owner to confirm that section 24 carries all three.
- [ ] **OQ-21** — [sp-architect] NFR-13 asks for 0 new backend contract types, but storing the theme needs ThemeMode and two methods on PreferenceAdmin (section 5.1.5). They are admin preference types: no OperationId, no registry entry, nothing reachable from CLI or MCP, no schema or registry migration (profile_setting key ui.theme). Owner to confirm this reading of NFR-13; the alternative (a GUI-side file) would be a second settings store, against FR-34.
- [ ] **OQ-22** — [sp-architect, ASSUMED] Bible 4.4 does not define which focused controls have their own Tab semantics for Ctrl+Tab; the design treats every focused text edit as such (EC-24).
- [ ] **OQ-23** — [sp-architect, ASSUMED] "Area di lavoro" and "Area di lavoro locale" (Workspace, AM-16 and AM-12) are a third sense of lavoro already in the catalogs; they are kept with the compounds of FR-28. Native review by the owner (OQ-08) should cover them.
- [ ] **OQ-24** — [sp-architect, ASSUMED] The AM-06 saved-view bar is drawn by no list today (view_bar.rs is dead code apart from the dashboard's execute). Plan B leaves it unwired; FR-04 "saved views unchanged" therefore means the stored views still decode and the dashboard still applies them (NFR-11). Wiring the bar for Jobs and Invoices would be new scope.
- [ ] **OQ-25** — [sp-architect, ASSUMED] The sweep seeds a scratch profile with the existing synthetic fixture and walks scenes through a cargo feature ui-sweep that release builds never enable. How the fixture is seeded (existing dev-smoke path or the CLI) and whether the container has a Lavapipe ICD were not verified.
- [ ] **OQ-26** — [sp-architect] Answer to OQ-18: Ctrl+N never opens an editor in another route; it acts on the current route through Leave::Start(current), which goes through Shell::leave and the V43 guard. Invoice actions reach Payments and Credit notes through the same Leave::Start with a Handoff. Back restore needs no positional ids: selection and cursor are ids in the feature model, the scroll offset is kept by the persistent ScrollArea id (section 4.3).
- [ ] **OQ-27** — [sp-qa, ASSUMED] The grey-conversion test of NFR-01 uses a luma contrast of at least 3:1 between marker and fill. The spec names no number for "greyscale rendering still shows the selected row"; owner or architect to confirm. Final look (glyph coverage, contrast on real pixels) is proven only by the sweep captures (OQ-32).
- [ ] **OQ-28** — [sp-qa] The term gate of 5.2.3, `(?i)\b(incaric|commess)\w*`, also matches legitimate Italian words such as "incaricato" (assigned) and "commesso" (clerk), so FR-32 as written ("uses Incarico or Commessa") and the regex disagree. Tests in 7.1 pin the five forms of FR-32; the architect or owner must decide the exact pattern or an exceptions list before the gate task. Not blocking.
- [ ] **OQ-29** — [sp-qa] Inconsistency: 7.3 FR-12 (PM) says the numbering rows and history rows are read-only, while 5.1.1.c says Single with the DTO key and read-only only when the DTO has none (`settings/numbering.rs`, `templates/history.rs`, `templates/legacy.rs`, `settings/view.rs:472`). The tests assert the 5.1.1.c rule per call site after the implementer confirms each DTO key; if a DTO has a key, the PM row for that list must read selectable. Testability-blocking for those four lists until the keys are confirmed.
- [ ] **OQ-30** — [sp-qa] NFR-02 asks for 0 truncated control labels, but FR-50 allows drawer labels to be cut when the full text is in the accessible name and tooltip, and EC-33 allows ellipsized grid titles. The audit exempts exactly those two cases (grid cells and titles that declare truncation, drawer labels with full accessible text); owner to confirm the exemption.
- [ ] **OQ-31** — [sp-qa, ASSUMED] NFR-06 (16 ms p95 with 100,000 rows) depends on the machine and is flaky in CI. The tests assert the deterministic part (cells requested only for visible rows, no sort or count, no per-row allocation); the 16 ms figure is measured and reported, not gated. Owner to confirm.
- [ ] **OQ-32** — [sp-qa] FR-52 and the visual claims of NFR-01 cannot be checked without `xvfb-run` and a Lavapipe ICD, which were not verified in the container (OQ-25). If either is missing the sweep exits 2 and the report must say that no capture was reviewed; the headless paint-shape tests still run. Testability-blocking only for FR-52.
- [ ] **OQ-33** — [sp-qa] NFR-08 counts "every modal kind (C51, V43, Help, pickers)", but no list of modal kinds exists. The registry x modal test enumerates the kinds from one source that the implementation must expose (the variants behind `form::modal_open`); a modal kind added later fails the test until it is listed.
- [ ] **OQ-34** — [sp-qa, ASSUMED] "0 light flashes with stored Dark" (NFR-09, FR-35) is tested by reading the egui visuals of the first frame in the Ready state in the headless frame loop. A real GPU flash before that frame is out of reach of headless tests and appears only in the sweep.
- [ ] **OQ-35** — [sp-qa] NFR-14 and FR-31 need an issued job-confirmation fixture made with the previous template version. Not verified to exist; if absent it must be generated synthetically from the base commit before the template text changes.
- [ ] **OQ-36** — [sp-qa] FR-29 compares msgid, msgctxt, CLI help and MCP schema with "the previous revision". The baseline snapshot must be taken from commit 22e3d4e before the catalog task starts, or the comparison has nothing to compare with. Sequencing item for the plan.
- [ ] **OQ-37** — [sp-qa] FR-28 (sentences where both senses of lavoro meet) is not machine-testable; the tests check only the three compounds and the term gate. The owner review list is a release gate, not a test (see OQ-08, OQ-23).
- [ ] **OQ-38** — [sp-qa] Existing tests that open 900x2000 to 4000 canvases (clients and projects tests, `acceptance_tests.rs` walks) hide vertical clipping. The harness refuses canvases above 900 high; those tests need conversion or a reasoned allowlist entry, which is plan work.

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
