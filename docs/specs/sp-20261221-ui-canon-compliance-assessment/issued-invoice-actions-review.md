# Issued-invoice actions beyond Void: pre-implementation review

Branch ui/plan-b-canon-compliance. Static review only (no tests run). Scope: apps/gui/src/features/{invoices,credit_notes,payments,documents}, crates/backend-api/src/finance.rs and registry.rs.

## Summary

The invoice record view offers exactly one action on an issued invoice: Void (`invoices/view_record.rs`, `actions()`, `DocumentStatus::Issued => &[("invoices.void", Intent::Void)]`). "Open/export issued document" already exists in a different form (the `Archive` button, shown when `detail.original.is_some()`, handled by `operation.rs::ask_document`, `Route::Documents`). The two missing actions are record payment and create credit note. The backend supports both, but the GUI has no way to start either one pre-bound to an invoice. Cross-module handoff has a working precedent (`credit_notes.refund_asked` -> `RefundStart` -> `app.rs:787`), so the work is bounded and does not need backend changes.

## Critical

None found in existing code. The risks below are for the implementation to avoid.

## Important

### I1. Void is the only action and it is gated by `blocked` for everything in the row
`invoices/view_record.rs` `actions()`: `enabled = !busy && !blocked` is applied to every button in the `offered` loop. `blocked` is `status == Issued && !void_blockers.is_empty()`. Today that is harmless because Void is the only issued action. Once Payment and Credit are added to the same slice, an invoice that has a settlement (the commonest case, and exactly when void is blocked) would have Payment and Credit disabled too. Fix: make the per-action enabled flag part of the tuple, for example `(&str, Intent, Option<ActionRole>, bool)`, and compute `blocked` only for Void. Add a test: issued invoice with a blocker keeps Record payment and Credit note enabled.

### I2. No parameterised cross-module start for Payment and Credit note
- `Context::navigate(route)` (features/mod.rs:64) carries no payload. The existing pattern is a public `Option<Start>` field on the source model that `app.rs` takes after navigation (`refund_asked`, app.rs:787; test shell_tests.rs:410).
- `payments::Intent::New` (model.rs:421) builds `Recording` with an empty picker and `client_name`; `credit_notes::Intent::New` (model.rs:553) builds `Editor::new()` with no invoice. Neither has a `start_for`.
- Follow the precedent: add `payments::PaymentStart { client, client_name, invoice }` and `credit_notes::CreditStart { invoice }`, with `start_for()` on each model, and drain them in app.rs next to the refund handoff. Anti-pattern to avoid: a third ad hoc field and a third copy of the `take()` block in app.rs. With three consumers, one small `Handoff` enum or a single helper in app.rs is justified (Rule of Three).
- Credit note: `Editor::of()` (model.rs:~135) shows the invoice is held as `entries.invoice: Option<InvoiceId>`, and the model already loads the invoice via `Request::Invoice` when `editor.invoice.needs_load()` (model.rs:~498). So pre-selecting the invoice needs only `Editor::new()` with `entries.invoice = Some(id)`; the load path exists.
- Payment: `NewCashMovement` requires `client` and `currency` and takes `allocations: Vec<AllocationInput { document: DocumentTarget::Invoice(id), document_amount, ... }>`. `InvoiceDetail` has `client: ClientId`, `currency` and `balance.outstanding`, which is enough to prefill client, currency and one allocation. Amounts must be taken from `balance.outstanding` as an exact decimal string, never parsed to a float (AGENTS.md; bible section on exact decimals).

### I3. Eligibility: no capability flag from the backend, only status and balance
`InvoiceDetail` has no "can_credit" or "can_pay" field. Only `void_blockers` is a precomputed eligibility signal. Offer the new actions from data the backend already returns: Payment when `status == Issued` and `balance.outstanding` is above zero (compare as decimal, not float; see `refunds::worker::is_left`, used at credit_notes/view_record.rs:~120, as the existing pattern); Credit note when `status == Issued`. Credit capacity per line is exposed (`InvoiceLineView.credited`, `balance.credited_reduction`), but there is no single "remaining creditable" figure, so do not invent one in the view. If the backend refuses, the existing review/plan flow reports it; the view must not duplicate eligibility rules (AGENTS.md: adapters carry no financial formulas). Open question for the owner: should Credit be hidden or shown disabled when nothing remains to credit? The bible (C29 text) says "no fake disabled field"; for actions, the existing code uses a disabled button plus a reason label (void.blocked), which is the pattern to follow.

### I4. "Open/export issued document" is already there but not named per the bible
The bible V20 names "Preview document" as primary action and sends the archived original to V123. The code uses `documents.record.archive`. The archive view (documents/view_archive.rs) already offers open/print through the system and export of PDF/bundle with a typed path (CANON GAP noted in the file: no native file chooser). So no new backend work is needed; the Plan B task is to check label wording (EN/IT parity) and that the button is visible and enabled for `Issued` and `Void` invoices (it is gated only on `original.is_some()`, which is correct). Note `let button = egui::Button::new(...); if *offered && ui.add_enabled(!busy, button)` swallows the not-offered case by not drawing it; fine, but it reads awkwardly and can be a plain filter.

### I5. `actions()` and the intent table are growing a second axis
`actions()` mixes three tables: status actions, destructive role decided by `matches!`, document actions drawn through a different widget (`egui::Button` rather than `action_button`). The document buttons bypass `ActionRole` styling and the shared `action_button` (focus ring, role contrast). Move all of them to one table of `Action { label, intent, role, enabled }` rendered by `action_button`. This also gives the screenshot sweep and the 900x640 wrap test one place to check (`horizontal_wrapped` is already used, good).

### I6. Test baseline asserts the current actions exactly
`invoices_tests.rs:389 reading_writes_nothing_and_offers_only_the_actions_of_the_record` pins the control set of the record view to `["invoices.back", "invoices.void"]` (plus archive when an original exists). Adding two buttons breaks it by design; update the expected set deliberately rather than loosening it. `write_tests.rs:918` (destructive roles) must also assert Payment and Credit are not destructive.

## Suggestion

- S1. `invoices/view_record.rs` is 466 lines and mixes the record page, settlement rendering and blocker naming (`blocker_labels`, `settlement_label`, used by view_review.rs via `pub(super)`). Plan B will add to this file; extract `actions` into `view_actions.rs` first to avoid a 500+ line file and merge conflicts with the grid and shortcut work.
- S2. Related records (`credit_notes`, `corrects`, `corrected_by`) render as text (CANON GAP at the top of the file). Bible section on navigation (line 1464) says V20 has "existing related-record links". Out of scope for this item unless the owner asks, but the new credit-note action gives the first natural link target.
- S3. Keyboard: bible shortcut table (lines ~219-232) defines Ctrl+N as "New record for current list". It should not be bound to Record payment from the invoice view. Do not add shortcuts for the new actions beyond what the bible defines.
- S4. Italian wording: "Registra pagamento" is fixed by the bible (line ~2486); credit note is "Nota di credito" (line ~2693). Use those strings; do not coin new ones. "Lavoro" replaces "Job" only in job-related strings; none of the new actions touch it.

## What was done well

- Clean intent/model/view separation: views push `Intent`s, the model decides, and no SQL or arithmetic is in view code. The void blockers are named, not hidden.
- The documents handoff (`Ask`, `document_asked`, `Route::Documents`) and the refund handoff are good reuse targets with tests.
- Idempotency keys are created at flow start and retained for retries (`Recording.key`, `Kind::Issue(key)`), so the new entry points inherit duplicate-protection.

## Verdict (for this area)

APPROVE WITH NOTES for starting implementation: backend support exists; fix I1 and I2 in the design.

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
