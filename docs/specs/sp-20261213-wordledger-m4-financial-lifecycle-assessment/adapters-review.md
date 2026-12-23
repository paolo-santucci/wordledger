

**Summary of key findings.** I did not write the report file, because this agent is read-only. The full text is below for the caller to save to `/home/wordlegger-dev/wordlegger/docs/specs/sp-20261213-wordledger-m4-financial-lifecycle-assessment/adapters-review.md`.
1. GUI `Execution::Owner` skips the plan token, so a financial confirmation is not bound to what the owner saw.
2. `Plan` carries no amounts and there is no per-item batch outcome, so CLI-03, CLI-04 and FR-FIN-13 cannot be met as built.
3. Dry-run on a `Confirm` operation needs Read & write, but the product spec allows it in Read-only mode.
4. The CLI, GUI and backend gate patterns are sound and extensible. MCP exposes only two demo tools, so keep its catalogue for M6.
5. GUI creates use no idempotency key, and job and client edits have no billed-record guards.

---

# M4 adapter assessment: apps/cli, apps/gui, apps/mcp

Static review on 2026-12-13. No tests, lint or type-check were run. Severity here means risk to M4, not a merge verdict.

## Critical (resolve in the spec before implementation)

**C1. Owner confirmation is not bound to the shown plan**
- Where: `crates/application/src/runner.rs:199-232`; `apps/gui/src/features/jobs/worker.rs:266`.
- Issue: `Execution::Owner` sets `token = None`. It re-runs `plan` only as validation, then applies.
- Why: for issue, void, allocate or batch, data can change between review and commit (rates, open balances, eligibility). A revision on one record does not cover the others.
- Fix: for financial operations, the GUI sends `DryRun`, shows the returned `Plan`, then sends `Execution::Confirm(plan.token)`. Alternatively, reject `Owner` for `CapabilityClass::Financial`.

**C2. The plan cannot express financial consequences**
- Where: `crates/backend-api/src/plan.rs:65-135`; `runner.rs` `planned`.
- Issue: `Plan` holds only kind, id, code, revision and `{code, count}`. `RecordKind` has no financial kinds. CLI-03 requires exact amounts, and FR-FIN-13 and CLI-04 require eligible/excluded items with reasons and per-item outcomes.
- Fix: add typed financial lines to `Plan` (amounts as `Amount`, rate snapshots, excluded ids with reason codes) and include them in the token tuple. Add a typed batch result. Decide whether a batch is all-or-nothing (today: one transaction) or per item.

**C3. Dry-run and simulation are refused in Read-only mode**
- Where: `crates/backend-api/src/registry.rs:31-36`.
- Issue: `Exposure::Confirm` permits only `ReadWrite`, and the gate runs before `Execution` is inspected. Product spec §10.3 allows pure validation and dry-run in Read-only, and §10.10 marks "simulate settlement and bulk billing eligibility" as R/R. M3 confirmed operations already behave this way.
- Fix: register separate `Read` operations for simulation (totals, settlement, eligibility, FX valuation), and have the owner decide whether `--dry-run` on a confirmed operation must also pass in Read-only.

## Important

**I1. Retries can duplicate money records**
- Where: the comment "one save in flight, so no idempotency key is needed" at `apps/gui/src/features/jobs/worker.rs:259`, `clients/worker.rs:56` and `projects/worker.rs:82`; `features/mod.rs:65-67`.
- Issue: `invalidate` counts an in-flight save as failed, so a user retry can create a second payment. In `apps/cli/src/args.rs`, `ConfirmedRevised` has no `--idempotency-key`.
- Fix: keep an `IdempotencyKey` in each financial draft and reuse it on retry. Accept a key on issue, void, allocate, refund and batch commands.

**I2. Registry contract assumes single-record mutations**
- Where: `crates/backend-api/tests/registry.rs:35-155`; `runner.rs` `Audited::subject`.
- Issue: every non-create mutation must be `RevisionRule::Expected`. Allocation and batch touch several records, and the audit row names one subject. FR-DATA-08 asks for corrections and numbering by identifier.
- Fix: define the revision rule for multi-record operations (plan token) and the audit rows written per affected record.

**I3. Existing edit paths have no billing locks**
- Where: `crates/application/src/work.rs:95,138,185`; `crates/application/src/crm.rs:900-910`; GUI job actions in `features/jobs/view_record.rs:83`.
- Issue: I found no billed state in the adapters or contract. Job update, reopen, cancel and reassign, and client currency change, will reach billed records.
- Fix: add `RuleViolation` variants (billed job, issued document immutable, over-allocation, cross-client), a billing state on `JobRow`/`JobView`, and hide or disable the affected GUI actions. FR-FIN-01 and FR-FIN-02 depend on this.

**I4. Row enrichment in the GUI is N+1**
- Where: `apps/gui/src/features/jobs/worker.rs:155-173`, `quotes/worker.rs:139-155`.
- Issue: one `backend.client()` call, with its own lock, gate and transaction, per distinct client on a page. CLI output of the same rows has no name.
- Fix: return `client_name`, derived payment status and open balance from the backend row. Do not compute status or balances in the GUI or CLI.

**I5. Duplicated, feature-local amount formatting**
- Where: `apps/gui/src/forms/pricing_editor.rs:98`, `features/clients/form.rs:502`, `features/quotes/view.rs:108`.
- Fix: before adding finance views, move one `amount(amount, currency, language, texts)` helper to `widgets`. Keep the "unavailable is not zero" behaviour (FR-FIN-11).

**I6. Owner-only settings need their own path**
- Numbering sequences, prefixes, resets and tax or payment-method settings are configuration.
- Fix: follow `BusinessSettingsAdmin` (`crates/backend-local/src/business/mod.rs`, GUI only) with `Admin Hidden Hidden` rows.

## Suggestions
- `business/mod.rs` (757 lines) repeats each signature in the `compose_business!` macro. Add a separate `FinanceBackend` trait in its own composition file.
- The UI canon marks the V21 and V23 mockups as stale with an amendment outstanding. Settle this before building those views (`docs/canon/ui-design-bible.md:1494-1496`).
- Export of financial reports (CLI "R, external output") needs an explicit decision on whether it is M4 or M6.

## What was done well
- The closed registry plus `subcommands!` and the test `the_declared_operations_are_those_the_registry_offers_the_cli` keep the CLI and registry aligned.
- `CallerGate` enforces per-interface exposure and field allowlists in the backend. `mode_matrix` requires a success and refusal sample for every `OperationId`.
- The i18n parity test covers IT, EN and `.pot` equivalence, placeholders and unused-context gaps. `messages.rs` matches are exhaustive over errors.

## Spec Inputs

### Affected components and files
- `crates/backend-api/src/`: `registry.rs`, `plan.rs`, `error.rs`, `query.rs`, `values.rs`, `lib.rs`, `mock.rs`, a new finance module, and `tests/registry.rs`.
- `crates/application/src/runner.rs` and new finance use cases; `crates/backend-local/src/business/`.
- `apps/cli/src/`: `args.rs` (command enum), `commands/mod.rs` (dispatch and operation list), new `commands/*.rs`, `exit.rs`.
- `apps/gui/src/`: `shell/routes.rs` (`Route` and `ALL: [_; 9]`), `features/mod.rs`, new `features/<name>/`, `worker.rs` (`Command`, `Event`, dispatch), `messages.rs`, `i18n/mod.rs` (`FEATURES: [_; 8]`, `ITALIAN`, `ENGLISH`).
- `locales/`: per new feature, `fragments/<f>.pot` plus `it` and `en` `.po`; `field.<code>` entries for each new `FieldId`.
- `apps/mcp/src/main.rs`: no change expected.

### Patterns to follow
- One `OperationId` per action. Definitive financial operations are `Financial`, CLI `Confirm`, MCP `Hidden`. Drafts are `Draft`, `Write`, `Write`. Finance reads and FX valuation are `Read`, `Read`.
- CLI only maps arguments to typed requests; use `Confirmation`, `Key`, `--expected-revision` and `--input`.
- Money crosses the boundary as `Amount` strings. Sequence: `sensitive_keyed`, plan, token, then one transaction.
- GUI: `Feature` trait, tagged `Remote`/`PagedList`, `dialog::Confirmation`, the conflict widget.
- Arithmetic reuses `wl_domain::rounding` (`cumulative_share`, `convert`).

### Anti-patterns to avoid
- Totals, FX, status derivation or SQL in adapters.
- `Execution::Owner` for financial commits without a reviewed plan.
- Dotted lower-case literals in GUI source that are not catalog keys (the parity test treats them as contexts).
- Advertising MCP tools that are not implemented.

### Integration constraints
- Exit codes: new rule violations map to 5, stale plan to 6, confirmation to 9.
- Contract changes reach `MockBackend`, `LocalBackend` and `GuiBackend` together. `BusinessBackend` is a supertrait used by the CLI and GUI worker.
- MCP never gets definitive financial operations, even in Read & write (FR-MCP-02).
- `invoice`, `payment` and `allocation` tables and `IV`/`PM` code series already exist (`crates/persistence/migrations/0003_core_audit.sql`), with fixture rows. There are no credit, refund or FX-snapshot tables there. Persistence design must account for this.

### Blocking tech debt
- C1, C2 and C3. Also I1 and I3 before the first financial write ships.

### Test coverage baseline
- `#[test]` attributes counted: CLI 54, MCP 13, GUI 263. Not executed.
- Present: CLI process tests per M3 area, registry and mode-matrix tests, M3 concurrency and revocation tests, GUI acceptance tests, IT/EN parity, rounding property tests (10,000 cases).
- Gaps for M4:
  - No end-to-end finance run (MC-01), and no FIN-T or FIN-FX-T adapter tests found.
  - No allocation, numbering or finance concurrency property suites (MC-02).
  - No catalogue-rate immutability test (MC-03).
  - No test that a GUI confirmation rejects a stale plan.
  - No dry-run-in-Read-only test.
  - No MCP refusal test for financial operations beyond the backend mode matrix.