# egui technical verification of the WordLedger GUI (main @ 97633ff = origin/main as given)

Date: 2026-12-20. Canon: docs/canon/ui-design-bible.md (UI-CANON-0.8; its sections 22-23 are still marked PROPOSED, ratification OQ-03 open). No repository source was edited; cargo wrote to target/ only.

Verdict: the theme, fonts, shell frame and status marks now follow the canon. The UI does not yet comply: two features do not work at all (global search, document preview), and several form, record, accessibility and responsive rules are not met.

Paths: code paths are relative to /home/wordlegger-dev/wordlegger/ ; screenshot names are files in /tmp/claude-1000/s/957874704021/scratchpad/audit2/screens/ ; "bible Lnnn" is a line of docs/canon/ui-design-bible.md.

## 1. Captures
- /tmp/claude-1000/s/957874704021/scratchpad/audit2/screens/ (585 PNG), index /tmp/claude-1000/s/957874704021/scratchpad/audit2/screens/INDEX.md, marker /tmp/claude-1000/s/957874704021/scratchpad/audit2/screens/DONE.
- dark = unmodified target/debug/wordledger; light = scratchpad copy (/tmp/claude-1000/s/957874704021/scratchpad/audit2/srccopy) with only set_theme(Light) added. Private Xvfb, lavapipe, throwaway HOME, synthetic diagnostics seed (size small).
- Not captured: listed at the end of INDEX.md. The IT variants of some modal and compact views are missing.
- Images were checked in contact sheets; not every one of the 585 was inspected.
- A side-by-side pixel comparison with docs/canon/mockups/ is not part of this report.

## 2. Defects in what is implemented

### P0
1. NEW. Global search can never return a result. The header search answers "The search index is being rebuilt. Try again in a moment." on a seeded and on a fresh store, and "Try again" repeats it. Cause (code): a missing index returns SearchIndexRebuilding (crates/application/src/search/service.rs, ready()); only rebuild() creates it; its sole production route is SearchAdmin::rebuild_search_index (crates/backend-local/src/business/mod.rs:831), and apps/gui never calls it (apps/gui/src/features/search/worker.rs:31 ignores the SearchAdmin argument). Bible L231, C23 L644. V39-find-records-dark-en.png, V39-search-fresh-store-dark-en.png. Owner: egui-engineer with rust-engineer (who triggers the rebuild job).
2. STILL OPEN. All document previews fail with "Invalid value": draft invoice (V29-document-preview-*), template customization (V117-*), advanced editor (V30-edit-template-preview-*). Bible C36 L775.
   - Cause: the GUI counts pages from 0, the protocol from 1 (crates/documents/src/protocol.rs PageHeader "Page number, from 1"). Request apps/gui/src/features/documents/preview.rs:94-95; rejected at crates/application/src/documents/preview.rs:40; lookups preview.rs:151, view_preview.rs:158, label view_preview.rs:180; templates/preview.rs:169 is the same pattern.
   - Proven for the draft-invoice path: with page+1 in the request and both lookups (scratchpad copy only, then reverted) the page renders: /tmp/claude-1000/s/957874704021/scratchpad/audit2/proof-preview-with-page-fix.png. The two template paths were not patched in this run.
   - documents_tests.rs:400 asserts the request is (0, 0), so the test pins the defect.

### P1
3. NEW. Client form radio buttons are all announced by the group name only: "Client language" x3, "Invoicing period" x4, "Minimum fee applies to" x2, "Type" x2. The option text is lost to assistive technology. Cause: labelled_by(group) on each radio, apps/gui/src/features/clients/view_form.rs:408. Evidence: /tmp/claude-1000/s/957874704021/scratchpad/audit2/a11y/new_client_en.json, client_edit_en.json. Bible C16 L574, L413.
4. STILL OPEN. Commit bar is not fixed: it is drawn inside the form's scroll area (apps/gui/src/features/jobs/view_form.rs:116-131), so Save/Cancel are off screen until scrolled. Same visible behaviour in new client, project, quote. Bible L165-167 (fixed commit bar), C31 L725, C26 L674. V04-edit-job-light-en.png, V04-edit-job-compact-900x640-dark-en.png.
5. STILL OPEN. Record and review views shrink to content width: scrollbar in mid-window, action buttons clipped ("Cancel job..." with the record strip; "Fit the page" in preview once rendered). No auto_shrink on the scroll areas (features/jobs/view_form.rs:116, features/invoices/view_record.rs:90, view_review.rs:138). Bible L165-176. V42-record-strip-job-dark-en.png.
6. STILL OPEN. Payment-settled invoice 2025-0012 shows an empty list under "Blocking records". named() keeps only records with a number or code (apps/gui/src/features/invoices/view_record.rs:339-344, used at :175); payments have neither. Credit-note blockers do list. V20-invoice-paid-void-blocked-*, compare V90-void-invoice-blocked-payment-* (that file actually shows the credit-note case). Needs a backend label for payment records (backend-engineer) and a fallback in the view.
7. STILL OPEN. Settings keeps the old next number after an issue: INVOICE_ISSUE does not invalidate Settings (apps/gui/src/executor/invalidation.rs:55-60). Observed before restart 2026-0001, after restart 2026-0002. V32-business-settings-numbering-*, V32-business-settings-after-restart-*.
8. NEW. After the Business folder is set, Files and Knowledgebase keep saying it is not set / cannot be reached until restart. Likely cause (code, not proven by a patch): BusinessRootSet invalidates only Settings (executor/invalidation.rs, SETTINGS at :53).
9. STILL OPEN. An issued invoice offers Back and Void only when it has no stored original; the issue result says "Open the document archive." with no control beside it; no record-payment or credit-note action on the record (view_record.rs:136-170). The archive button appears only if detail.original is set. V105-document-generation-result-*, V20-invoice-details-*.
10. NEW. Compact window (bible L165-176, minimum 900x640):
    - At 900x640 the Jobs list shows 2 to 3 rows: banner, filters and toolbar use the height. V01-jobs-compact-900x640-*.
    - Dashboard tiles run off the right edge and amounts wrap. V44-overview-compact-*, also at 1440 wide.
    - The focus outline of a scrolled-out field is painted over the status footer. V04-edit-job-compact-960x720-dark-en.png. Cause not investigated.
    - Invoice grid truncates dates and amounts instead of keeping widths with horizontal scroll. V18-invoices-compact-900x640-*.
    The rail-plus-drawer itself works (V36-nav-drawer-compact-*).

### P2
11. STILL OPEN. Keyboard (bible 4.4, L217-234). Present: F1, Ctrl+S, Ctrl+W (new), Alt+Left, Ctrl+K and Ctrl+Shift+F (new, but see 1), Ctrl+Z. Missing (grep of Key:: in apps/gui/src): Ctrl+N, Ctrl+F (local), Ctrl+Tab. The help dialog omits Ctrl+K/Ctrl+Shift+F and Ctrl+Z (V93-help-and-shortcuts-*). The 2 pt accent focus outline is now present (focus-tab3-*, focus-tab6-*).
12. CHANGED. Grids. Jobs and Invoices now have sort mark, column menu, group, export, checkboxes and full-row selection. Lists on grid::show (widgets/grid/legacy.rs:131-153: clients, projects, payments, refunds, credit notes, templates and others) still make only the first cell a control and centre its text; no sort or resize. Bible C38-C40 L795-825.
13. STILL OPEN. Unsaved-changes dialog is narrower than 480 pt and Discard is not styled as destructive; Keep editing has initial focus, which complies. Bible C51 L927, AM-13 (L13082). V43-unsaved-changes-*. The job-cancel dialog does use the danger style (V02-cancel-job-panel-*-en).
14. Italian and layout:
    - STILL OPEN: one concept is "commessa", "incarico" and "lavoro" (locales/it: commessa/e 36, incarico/hi 31, lavoro/i 52 occurrences). Needs an owner decision (bible 22.4).
    - NEW: rail labels truncated ("Estratti conto cli...", "Operazioni multi...", "Base di conosce...", "Importa ed espor..."); Refunds grid headers overlap in IT; "Data di emissio" clipped. Bible C03/C04 L444-462.
    - NEW: two modules are both titled "Overview"/"Panoramica" (Home and Dashboard). AM-12 names them Home and Dashboard.
    - NEW: settings.preferences.language_note says the selector is "at the top of the window"; it is in the status footer (AM-16), and the note says it applies in full after restart.
15. NEW. Font coverage: CJK and other scripts render as empty boxes; only Inter and the Lucide subset are bundled (widgets/palette.rs:115-150). Bible L133 asks for Noto Sans fallbacks. V01-jobs-*.
16. Smaller, observed: startup buttons' labels not vertically centred (V55-first-run-*); Currency field of the client form clipped at the right (V57-new-client-*); legacy status value truncated in the Jobs grid, against the C40 amendment "label never truncated" (L815-824); "Open ..." button appears above the primary "New ..." on selection and shifts the list down; empty Jobs list has two "New job" buttons; Restore places Cancel/Verify above the two inputs (V85-restore-*); Time job picker is a long unsearchable button list (C19 L604; V83-time-tracking-*).
17. CHANGED, not a finding any more: invoice review due date is still an empty field, now with a helper line saying what the default is (features/invoices/view_review.rs:150-157).
18. NOT RE-VERIFIED: the old "errors sit far from the Show what will change button" item.

## 3. Old egui report items (checklist)
| Old | Status on 97633ff |
|---|---|
| 1 preview failure | Still open (item 2) |
| 2 design system not applied | Fixed (canon palette, Inter, primary and destructive buttons) |
| 3 contrast | Fixed by token values: crates/design-system/src/lib.rs colour table equals bible 2.2 (L87-118). Not re-measured from pixels |
| 4 status mark as empty box | Fixed (AM-14 marks render) |
| 5 commit bar | Still open (4) |
| 6 record width | Still open (5) |
| 7 stale numbering | Still open (7) |
| 8 light theme unreachable on X11 | Still open: no set_theme or preference anywhere in apps/gui; V31 (bible L2780-2796) asks for Theme, Density, Text scale |
| 9 grid | Changed (12) |
| 10 dialog | Still open (13) |
| 11 keyboard | Changed (11) |
| 12 errors far from button | Not re-verified |
| 13 label/value split full width | Still open in issue result and account views (V105-*, V89-fixed-summaries-figures-*) |
| 14 due date empty | Changed (17) |
| 15 Italian "Job" | Still open (14) |
| Blocking records empty (UI designer item) | Still open (6) |
| Second preview failure on a fresh store (template checks) | Not re-verified |

## 4. Not built (distinct from defects)
- Built since the old report: grouped icon navigation, header with global search, status footer, Dashboard, Calendar, Time, Knowledgebase, Files, Templates, Proposals, Import/export, Help.
- Not built against the canon: breadcrumb (C09 L504) and header contextual action (L165-167); Preferences beyond the language note (theme, density, text scale, regional and date format; V31); a heading for the open record or form (header stays on the module name); Home/Dashboard merge (AM-12 says later work).
- apps/gui/src carries 112 lines marked CANON GAP; they were not reviewed one by one.

## 5. States, accessibility, parity
- Seen: empty (all lists), no-match (V42), blocked action with reason (V20, V104), unsaved guard, confirmations, search-index error. Not induced: loading, backend load error, save conflict.
- AccessKit dumps (headless): 94 files, 1218 interactive nodes, 0 without a name. Defect 3 is a wrong name, which that check cannot catch. The dumps do not cover dashboard, calendar, time, knowledge, transfer, proposals, templates or files.
- IT/EN catalogs: 2788 entries each, none missing or empty, placeholders match; 9 identical multi-word strings, all format-only or technical names.

## 6. Commands and results (on 97633ff, unpatched tree)
| Command | Result |
|---|---|
| cargo build -p wordledger -p wordledger-render-worker --locked | success |
| cargo build -p wordledger-diagnostics --locked | success |
| cargo test -p wordledger -p wl-design-system --locked | GUI: 759 passed, 0 failed, 2 ignored; other targets 1 passed; design-system 3 passed |
| WL_A11Y_DIR=... cargo test -p wordledger --locked mc_02_a11y_dump -- --include-ignored | 3 passed |
| cargo clippy -p wordledger -p wl-design-system --all-targets --locked | finished; output tail showed no warnings |
| cargo fmt --check -p wordledger -p wl-design-system | exit 0 |
No wasm target was built. Processes I started (app instances, Xvfb :93 :94 :95) are stopped.

## 7. Not verified
Screen reader or AT-SPI (none available); Wayland, Windows, Flatpak, real GPU; 125-200% scaling; 1040-1279 widths; arrow-key navigation in grids and the sidebar; reduced motion; restore steps 2-5, migration and batch commit flows.

## 8. Handoff
- egui-engineer: 1 (trigger and progress), 2, 3, 4, 5, 7, 8, 10, 11, 12, 13, 14 (layout and strings).
- rust-engineer / backend-engineer: index rebuild trigger and job (1); a display label for payment blockers (6).
- Owner: Italian term for "job"; whether theme preferences are in scope; ratification of canon 0.8.
- ui-designer: mockup comparison from screens/INDEX.md.
