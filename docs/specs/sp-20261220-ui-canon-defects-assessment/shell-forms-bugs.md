# Shell and forms defects: items 4, 7, 8, 9 (main @ 97633ff)

Date: 2026-12-20. Static analysis only; nothing built or run, no source modified. Paths are relative to apps/gui/src/ unless they start with locales/, docs/ or tests/. "Audit" = audit-egui.md and audit-ui-designer.md in this folder. No scanners run (UI layout, naming and styling defects).

## BUG-004 [HIGH] Save and Cancel are off screen: the commit bar scrolls with the form
Status: root cause confirmed from code and audit capture V04-edit-job.
- app.rs:764 show_feature() wraps every module in one vertical ScrollArea (strip and feature together).
- widgets/form.rs:194 commit_bar() is plain content at the cursor, so it is wherever the fields end.
- features/jobs/view_form.rs:116-131 adds a second, nested area "job-form" and draws footer() inside it (:158).
- features/clients/view_form.rs:11-12 already records it as a CANON GAP against C31. Bible L167, L184: fixed commit bar.
Trigger: open a job or a new client at 900x640 or 1440x900; Save and Cancel are not visible until scrolled.

Affected editors, group A (form::commit_bar): jobs/view_form.rs:158; clients/view_form.rs:463 (client, contact, history); projects/view_form.rs:60; invoices/view_draft.rs:291; credit_notes/view_form.rs:169; catalog/editing.rs:299 (footer used by catalog, prices, quote header and others); templates/defaults.rs:259; settings/issuer.rs:323; settings/documents.rs:210; calendar/view.rs:523 (inline reminder card, not a page editor).
Group B (own button rows, same defect, easy to miss): quotes/view_form.rs item() ~:345; payments/view_form.rs record and allocate (commit_buttons at the bottom, Cancel at the TOP); refunds/view_form.rs the same; rates/view.rs ~:237; settings/numbering.rs ~:860; settings/view.rs mode_bar ~:305; settings/folders.rs ~:705; files/associate.rs bar(); payment and refund reversal forms in view_record.rs; invoice and credit-note issue reviews (features/*/view_review.rs).

Fix design notes (hypothesized, prove with a headless test):
- The bar has to sit outside the scrolling body. Inner areas need their height reduced by the bar, else they take all of it and push the bar below.
- Do NOT add TopBottomPanel::bottom before the body: it would put Save/Cancel first in Tab and AccessKit order (C31/AM-13 want reading order). Follow app.rs:675 show_ready(): split the rect, draw body first, bar second. backup_view.rs:99 uses a panel and is not a safe template for this.
- Keep failure text and the C53 conflict comparison in the scrolling body (jobs footer() and editing.rs footer() mix them with the bar); at 900x640 they could fill the window.
- One shared helper in widgets/, not per-form copies.

## BUG-007 [MEDIUM] Two navigation entries are both "Overview" / "Panoramica"
Status: confirmed.
- shell/routes.rs:99 Home => "app.page.home"; :117 Dashboard => "dashboard.title".
- locales: app.page.home (wordlegger.po:456) and dashboard.title (fragments/dashboard.po:16) have equal msgid and msgstr in en and it.
- Trigger: any page. Two nav buttons with one accessible name; the header heading (shell/mod.rs:121) is also the same on both pages.
- AM-12 names them Home and Dashboard (bible L13079). Change one or both msgid/msgstr in .pot, en and it together (tests/check_catalogs.py).
- Open point: the glossary (bible section 13) has "Overview = Panoramica" and the V44 mockup titles the dashboard "Overview". The Italian words for Home and Dashboard need an owner decision.
- Gap: no test asserts route titles are unique. Add one over every route and both languages.

## BUG-008 [MEDIUM] Client form radios are announced by the group name only
Status: confirmed (audit AccessKit dump new_client_en.json: 3 nodes "Client language", 4 "Invoicing period").
- features/clients/view_form.rs:408: ui.radio(..).labelled_by(label.id). labelled_by replaces the control's own name (acceptance_m6_tests.rs:136-137 models the same precedence).
- Affects radios() callers: client language (LOCALES), client kind ("Type"), invoicing period (PERIODS), minimum-fee scope (SCOPES, :210).
- Trigger: screen reader user tabs through "Invoicing period" and hears the same name four times; cannot pick monthly or yearly.
- Fix options: drop labelled_by (name = option, group context only from reading order), or set widget_info to "Group: Option" (keeps context and contains the visible label). Visible text must not change. A shared helper is preferable.
- Same function, latent [LOW]: focus goes to option 0, not the selected one; an empty or unknown stored code shows option 0 selected for SCOPES/KINDS and none for an unknown code elsewhere (by design for blank, unverified for unknown).
- Related, not this item: other radio rows (jobs, quotes, invoices, prices filters) have a visible caption that is not associated at all; names are correct there, context is missing.
- Gap: name checks only require a non-empty name (acceptance_tests.rs:770, acceptance_m6_tests.rs). Assert that radio names are distinct within a form.

## BUG-009 [MEDIUM] Destructive actions are drawn neutral or primary (C12, AM-13)
Status: confirmed. widgets/button.rs already has ActionRole::Destructive; callers do not use it.
Already correct: dialogs for job cancel, project cancel, invoice draft discard, credit-note draft discard, knowledge delete, files remove/trash/permanent delete.

Neutral record or toolbar buttons (ui.button / egui::Button):
| Action | Location |
|---|---|
| Invoice void, discard draft | features/invoices/view_record.rs ~:141-145 (shared loop with non-destructive actions) |
| Void confirm (dialog) | invoices/view_review.rs:106; credit-note void dialog, credit_notes/view_review.rs:68 (shared commit_buttons) |
| Credit note void, draft discard | credit_notes/view_record.rs:100; credit_notes/view_form.rs ~:178 |
| Reverse payment / allocation | payments/view_record.rs:102, ~:216, and the confirm in forms/flow.rs:316 |
| Reverse refund / allocation | refunds/view_record.rs:110, ~:150, same forms/flow.rs confirm |
| Cancel job, cancel project | jobs/view_record.rs action row; projects/view_record.rs:128 |
| Archive client, archive contact | clients/view_record.rs:80-90, :276 |
| Archive catalog, price, numbering, status | catalog/view.rs:165; prices/view.rs:212; settings/numbering.rs:656; settings/view.rs:359 |
| Unsaved-changes Discard | shell/guard.rs:174 |
| Knowledge delete, discard | knowledge/view.rs:347-355 |
| Files delete, remove reference, replace on conflict | files/browse.rs:444-450; files/associate.rs:267 |
| Remove backup destination, validator | backup_view.rs:210; settings/documents.rs:190 |

Dialogs that pass ActionRole::Primary for an ending or overwriting action: catalog/editing.rs:319 (one role for save, archive and unarchive: must depend on the write); settings/numbering.rs:580 (archive); widgets/grid/view_bar.rs:498 (delete view, dead code today); templates/editor.rs:623 (discard draft, and checkout-again overwrites disk text); files/associate.rs:355 (replace; move is arguable); knowledge/view.rs:291 (app copy overwrites the file, arguable).
Owner call: AM-15 makes client/contact archive undoable; AM-13 says "end or remove" is danger, and the audit lists Archive client as such.

Unsaved dialog also breaks AM-13 order and roles (shell/guard.rs:169-188): Keep, Discard, Save left to right, no primary, no danger. widgets/dialog.rs:36 is the model (right_to_left, safe button added first so it stays first in Tab order and rightmost): Save primary, Discard destructive. Keep the Enter guard: Enter must never discard.

Hazard (hypothesized): button::add wraps the button in ui.scope (button.rs:22). Inside horizontal_wrapped rows this may stop wrapping and it changes the widget Id, which can move focus. Check at 900x640.

## Related latent bugs
- [MEDIUM] Ctrl+S acts behind a modal: commit_bar consumes it (form.rs:200) before show_guard/show_confirmation run (app.rs draw). Trigger: dirty form, navigate away, press Ctrl+S with the unsaved dialog open; the draft is saved and the guard then leaves. The same shortcut works under other modals. Hypothesized from draw order; needs a test. A fixed bar drawn after the body keeps this behavior.
- [LOW] Two commit bars in one frame (settings overview: documents inline editor plus another bar or editor) share Ctrl+S; the first drawn wins. Unverified that two can be open together.
- [LOW] Forms of group B put Cancel above the fields (payments, refunds) or before the primary action (mode_bar), against AM-13 order.
- [LOW] invoices/view_review.rs commit_buttons always shows "plan" and accept; forms/flow.rs hides "plan" after planning. Two behaviors for one pattern.
- [LOW] Audit egui item 10: focus outline of a scrolled-out field painted over the footer (widgets/palette.rs:257). A fixed bar makes this more visible; test it.

## Constraints
- AGENTS.md: no SQL or financial formulas in the GUI; Italian and English strings equivalent; do not claim untested results; do not expand scope (layout and compliance work is Plan B).
- tests/check_architecture.py: crate edges and dependency allowlist. Items 4, 7, 8, 9 need no new crate, dependency or backend change.
- tests/check_catalogs.py: every context in en, it and template, used by GUI sources, equal placeholders.
- Canon 0.8 binding: AM-12 (names, 32pt rows), AM-13 (order, roles, Enter never accepts, Cancel focused and first in Tab order), C31 (dirty text, Ctrl+S, save disabled while saving), C51.
- Keep behavior of scroll.rs: scroll bars are not focus stops; focus scrolls into view (new areas go through widgets::scroll::show, unlike calendar/view.rs:70 which calls ScrollArea::show directly).

## Test coverage gaps
- No test asserts that Save/Cancel lie inside the viewport. widgets_tests.rs:146 only draws the bar. Needed: headless frame at 900x640 and 1440x900 with a long form, bar rect inside the window, Tab order fields then Save then Cancel.
- Existing tests press "shell.commit.save"/"cancel" by name in many features; they should keep passing unchanged.
- No test for button role (color) on destructive actions, nor for unsaved-dialog button order; acceptance_tests.rs:1149 and acceptance_m6_tests.rs:383 cover only the Keep focus.
- No test for unique route titles or distinct radio names (see above).

## Spec Inputs
Root cause
- 4: one shell ScrollArea (app.rs:764) holds every editor, and commit rows are ordinary content inside it (plus nested areas). Confirmed.
- 7: two catalog contexts with the same text behind two routes. Confirmed.
- 8: labelled_by(group) on each radio overrides its name. Confirmed.
- 9: no rule routes destructive actions through widgets/button.rs; dialog role chosen per call site, catalog editing hard-codes Primary; guard.rs builds its own dialog. Confirmed.
Affected files
- 4: app.rs, widgets/form.rs, widgets/scroll.rs, group A and group B view files listed under BUG-004.
- 7: locales/{wordlegger.pot,en,it} shared catalog and dashboard fragment; shell/routes.rs only if contexts change.
- 8: features/clients/view_form.rs.
- 9: table and dialog list under BUG-009; widgets/button.rs; shell/guard.rs.
Related latent bugs
- Ctrl+S behind modals; duplicate Ctrl+S consumers; group B order; focus outline over the footer; button::add wrap/Id hazard.
Constraints
- As above: AGENTS.md, check_architecture.py, check_catalogs.py, AM-12/13, C31, C51, Tab/AccessKit order. Owner decisions: Italian names for Home and Dashboard; whether archive counts as destructive; whether group B and calendar card are in item 4 scope (recommended: group B yes, calendar card no).
