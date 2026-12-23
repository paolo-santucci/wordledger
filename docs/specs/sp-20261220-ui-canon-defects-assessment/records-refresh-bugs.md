# Records and refresh defects (Plan A items 5 and 6)

Static analysis of main 97633ff, 2026-12-20. No source files changed, no tests run, no scanners run.
Paths are relative to the repository root.

## Findings

### [Medium] BUG-001: "Blocking records" is empty when a settlement blocks voiding (item 5, confirmed)
- File: `apps/gui/src/features/invoices/view_record.rs:339-344` (`named`), used at :175
- Category: logic-error. CWE-393 (approximate)
- Evidence: `filter_map(|record| record.number.as_deref().or(record.code.as_deref()))`
- Analysis: `links()` in `crates/application/src/finance/views.rs:861-868` emits settlement blockers as `record_ref(RecordKind::Settlement, leg.settlement.0)`, with no code or number. `named` drops them all. Credit-note blockers carry both and do show.
- Trigger: issue an invoice, record and allocate a payment, open the invoice. Void is disabled and the field is blank. Same for write-off, rounding and legacy phantom settlements.
- Impact: the user cannot tell what to reverse. With mixed blockers the list is partial and misleading.
- Fix direction (GUI only, no contract change): `Invoice.settlements` (`invoices/worker.rs:95-111`) already holds a `SettlementView` for every settlement. For a `Settlement` blocker, match `SettlementView.id` and describe it with `kind_word`, the date, and the code of the leg whose `record.id != detail.id.0` (payment or refund code, set by `finance/cash.rs:58-64`). Adjustments have no other leg, so kind and date must be enough. Never drop a blocker.
- Do not change the ids or kind in `void_blockers`: `credit_notes/worker.rs:215-219` passes each id to `backend.settlement()`.

### [High] BUG-002: Settings numbering stays stale after issue (item 6a, confirmed, two causes)
- File: `apps/gui/src/executor/invalidation.rs:55-60` and `executor/stale.rs:94`
- Category: state-corruption (stale cache). CWE-672 (approximate)
- Analysis: (a) `INVOICE_ISSUE` omits `Module::Settings`. (b) Adding it is NOT enough: `drop_cache(Module::Settings)` reloads only `settings.base_currency`. `settings.numbering` reads only while `list.needs_load()` (`settings/numbering.rs:386-391`), so it keeps the old rows. `Module::Accounts` is already listed and also reloads only base currency.
- Trigger: open Settings, issue an invoice, return to Settings: the next number is unchanged until restart.
- Impact: wrong next legal number on screen. A later "set next" decision starts from a stale value (the backend still refuses a used number, `finance/numbering.rs:275`).
- Fix direction: add Settings to `INVOICE_ISSUE` and `CREDIT_ISSUE` (credit notes consume numbers too), and make the Settings arm also call `features.settings.numbering.reload()`. Do not call `invalidate_all`: it fails pending saves. `BATCH` needs nothing: batch invoice commit creates drafts only (`finance/batch.rs:76-101`).

### [High] BUG-003: Files, Knowledgebase and related views stay stale after the business folder is set (item 6b, confirmed, three causes)
- File: `apps/gui/src/executor/stale.rs:15-77,105-114`, `executor/invalidation.rs:53`
- Category: state-corruption (stale cache). CWE-672 (approximate)
- Analysis: the cause in the prior audit (table lists only Settings) is incomplete.
  1. `written()` has no arm for `Event::Folders(_, Ok(Reply::RootSet))`, so `mark` never runs for this write.
  2. `BusinessRootSet => SETTINGS` omits Files and Knowledge.
  3. `drop_cache` is a no-op for `Files` and `Knowledge`. The comment "read again on every visit" is false: `files.root`/`shown` load only on `needs_load()` (`files/mod.rs:135-141`), and `knowledge.levels` keeps `Loaded` and `Failed` entries (`knowledge/model.rs:452-471`). Route changes invalidate nothing (`shell/routes.rs:245-250`).
- Trigger: visit Files (no root) or Knowledgebase, set the folder in Settings, return. Old state persists. Knowledge "Try again" should recover it (`ReloadTree` clears levels); Files with no root offers no retry.
- Fix direction: add the `written()` arm with `(BusinessRootSet, Module::Settings)`; extend the table entry to Files and Knowledge (give it its own constant, `SETTINGS` is shared by IssuerSave, ValidatorSet, FolderTemplateSave); implement narrow drops. Files: `root.invalidate()` and `browse` reload, keeping the association form. Not `Feature::invalidate`, which marks pending writes as failed (`files/mod.rs:226-236`, `relocate.rs:133-140`). Knowledge: `levels.clear()` only, keeping the open draft.

## Related latent bugs (same root cause, static only)

- **R1 (Medium).** Relocation changes the root but `written()` has no arm for any `Event::Files` reply. `files/mod.rs:81-88` refreshes only Files' own root, so Settings > Folders shows the old path, and Knowledgebase keeps the old tree. `FILES_DOCS` also omits Settings and Knowledge.
- **R2 (Medium).** `written()` maps only invoices, credit notes, payments, refunds, batch, rates and base currency. Writes from Clients, Catalog, Prices, Projects, Jobs, Quotes, Files, Templates, Settings folders and numbering, Time, Knowledge and Import never reach the table. Most table entries are therefore dead for direct writes (`drop_cache` is also a no-op for many modules). Trigger candidate: import clients, then open an already visited Clients list. Verify per module before fixing; a full repair exceeds Plan A.
- **R3 (Medium, unverified).** Executed proposals bypass the table: `Features::mark_stale` (`features/mod.rs`) covers only Clients, Jobs and finance routes. If a proposal can issue a document, Settings numbering stays stale by this path too.
- **R4 (Low).** `drop_cache(Module::Settings)` will reload numbering, and `numbering.reload()` clears the selected row (`numbering.rs:358-361`). Acceptable, but an open editor must survive: `editor.follow` rebases it (`numbering.rs:294-298`); test it.
- **R5 (Low).** `named()` also feeds credit-note, "corrects" and "corrected by" fields (`view_record.rs:179-187`). Those refs carry codes today; a ref without one would vanish silently.

## Constraints

- AGENTS.md: no SQL or financial formulas in UI code; typed backend requests only; EN and IT strings equivalent (BUG-001 can reuse `invoices.settlement_kind.*`); synthetic fixtures; record real test commands and results.
- `tests/check_architecture.py`: the GUI may depend only on `wl-backend-api`, `wl-backend-local`, `wl-design-system` internally. It also polices user-facing sentences outside the GUI, so a backend-built blocker label (the prior audit's suggestion) is not allowed as prose and is not needed.
- `invalidation.rs`: exhaustive match, no wildcard arm, `TABLE-START`/`TABLE-END` markers (pinned by test).
- `invalidation_tests.rs` pins the exact `InvoiceIssue` set; it must gain `Module::Settings`. No module may appear twice; reads invalidate nothing.
- `mark()` skips the writer's own module, so Settings writers must keep refreshing themselves (`folders.rs:398-403`).

## Test coverage gaps

- `invoices/write_tests.rs:403-419` covers only a credit-note blocker, with `settlements: Vec::new()`. Add: payment blocker (code shown), write-off blocker (kind and date), mixed list.
- No test ties `void_blockers` to a displayed label for `RecordKind::Settlement`.
- The table is tested, but no test found for `stale::written`/`stale::mark`, which is why both halves of item 6 passed. Add tests that apply an `Issued` and a `RootSet` event and assert that the numbering list, Files root and Knowledge tree are requested again, while drafts survive.

## Spec Inputs

**Root cause**
- Item 5: `named()` discards references without code or number; settlement blockers never have one.
- Item 6: refresh needs three links (event mapped in `written`, module in the table, a real arm in `drop_cache`). Numbering lacks the last two; business root lacks all three.

**Affected files**
- `apps/gui/src/features/invoices/view_record.rs`, `write_tests.rs`
- `apps/gui/src/executor/stale.rs`, `invalidation.rs`, `invalidation_tests.rs`
- `apps/gui/src/features/files/mod.rs` (narrow reload method), `features/knowledge/model.rs` (narrow reload method)
- Read only, no change expected: `crates/application/src/finance/views.rs`, `crates/backend-api/src/finance.rs`, `features/settings/numbering.rs`

**Related latent bugs**
- R1 relocation staleness (suggest including: same files and mechanism); R2 unmapped writers and R3 proposal path (suggest separate tickets); R4, R5 minor.

**Constraints**
- No `void_blockers` contract change; no wildcard arm; update the pinned test; narrow cache drops that keep drafts and pending writes; EN/IT parity; architecture check must pass.

**Open questions**
- Can `ProposalExecute` issue invoices or credit notes (R3)?
- Should R1 be in Plan A?
