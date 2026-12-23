# Review: capability registry, backend-api, authorization, backend-local wiring (M6 pre-implementation)

Reviewer: code-reviewer (static, read-only). Branch claude/m6-ux-interfaces-package, HEAD f8f29d5. Scope: crates/backend-api, crates/authorization, registry/policy wiring in crates/backend-local, plus apps/mcp and apps/cli where they consume the registry. No tests were run; the evidence below is from reading code and the traceability files.

## Summary

The registry is a solid base: one macro table of 185 operations (68 Read, 56 Write, 11 Draft, 21 Financial, 14 Admin, 5 Destructive, 6 Export, 4 Maintenance), no duplicate codes. It drives the runtime gate (`CallerGate::guarded` in crates/backend-local/src/lib.rs:74-96) and field allowlists, and the mode-matrix test samples every operation. The M6 gaps are on the advertising side and the proposal side. The MCP server advertises 2 hand-written demo tools while the registry offers 69 operations to MCP. There is no `ActionProposal` type, table or error code anywhere. The mock backend covers only the demo, clients and jobs. FR-CAP-01, FR-PROP-01/02 and FR-ARCH-06 are therefore PARTIAL or PLANNED, as the matrix says.

**Premise correction.** The "57 missing conformance samples" are not missing in code. TASK-25 fix B added them (archived M5 plan, 2026-12-15 entry). `samples.rs` has an exhaustive wildcard-free `match`, `m5_pending!` is gone, and only 4 typed exemptions remain: DocumentOpen, DocumentPrint, FileOpen, DocumentCaptureFacts. The stale text is docs/traceability/README.md:53, which still says they are missing. What is missing is conformance of the other backend (see F-03). The same README section is stale for the CLI hidden operations (F-06).

## Findings

### Critical (must settle in the spec before building)

**F-01. Advertised capabilities are not derived from the registry (FR-CAP-01 not met).**
apps/mcp/src/main.rs:90-118 and :171-186. `implemented_tools()` is a hand-written `vec!` of 2 tools. `call_tool` is a string `match` with `_ => UNKNOWN_TOOL`. `list_tools` ignores the caller's mode (comment at :149-154 admits it). The registry already marks 69 operations as MCP-visible (45 Read, 24 Write). FR-CAP-01 says the registry is the single source of authorization and of advertised capabilities. Today there are two sources: the registry for enforcement and a literal list for advertisement.
Fix: add a typed, closed catalogue next to `OperationSpec`: tool name, description, input-schema builder and request decoder per MCP-exposed `OperationId`. Generate `list_tools` from `OperationId::ALL` filtered by `spec().mcp != Hidden`, and by the live mode via a new backend accessor (`Exposure::permits`). Add a test that the advertised set equals the registry's MCP-visible set. Do this before adding tools one by one; the same applies to the CLI (see F-06).

**F-02. No ActionProposal exists (FR-PROP-01/02).**
`rg ActionProposal` finds nothing in crates/ or apps/. The only confirm mechanism is `Execution` plus `PlanToken` (crates/backend-api/src/plan.rs:49-57), a synchronous, non-persisted, per-call scheme. Registry `Exposure::Confirm` gives the CLI 31 operations that confirm with a plan token, and gives MCP none. Migrations stop at 0006_documents.sql; no proposals table.
Required design decisions for the spec:
- A persisted typed payload per `OperationId`, not a free-form blob (AGENTS.md: typed requests, no arbitrary SQL).
- States: prepared, approved, rejected, executed, stale, expired, revoked.
- Revalidation at execution of payload hash, entity revisions, expiry, profile and source-interface authorization (policy revision, which `Grant.policy_revision` already carries).
- Idempotent execution through the same use-case path the GUI uses, keyed by proposal id (reuse `IdempotencyKey` and the `idempotency` repo).
- Preparation must be a registry-visible operation with Write exposure but no business effect. A new `CapabilityClass` or an `Exposure::Propose` is likely needed: today `Exposure::permits` only knows read and write modes.
- Approve, reject and execute are GUI-only (Hidden for both external interfaces, with a test that asserts it).
- A schema migration (0007) plus a persistence repository.

**F-03. FR-ARCH-06: one conformance suite over both backends does not exist.**
crates/backend-local/tests/conformance.rs has 6 cases (demo, empty lists, unknown records, revisions, keyed replay, paging), all typed as `&dyn BusinessBackend`. crates/backend-api/src/mock.rs (920 lines) implements demo, clients and jobs; finance, document, template and file traits are scripted queues returning `Unsupported` when nothing is queued (mock.rs:7-10, :829-920). Quotes, prices, finance rules and documents are not conformance-tested against the mock at all. The mode-matrix samples (support/samples.rs, 3,278 lines) run only against `LocalBackend`/`GuiBackend`.
Fix: decide the contract-conformance scope explicitly (what the mock must do, and what is scripted by design) and record it. Extract the `Sample` success/refusal pairs into a backend-parametrised suite that runs the `External` subset against the mock where the mock claims support, with a typed `Unsupported` allowlist. Do not silently grow the mock into a second business implementation: mock.rs says business rules are proven against the local backend only.

### Important

**F-04. `internal_runner` bypasses the external gate.** crates/backend-local/src/business/mod.rs:67-80 builds a `CallerGate` with `Caller::Gui` inside a caller that may be CLI/MCP; used only at documents.rs:119 (`folders:`). It is documented as a step inside an admitted operation, but it is a private escalation path with no registry entry. An executor or proposal path will want more such steps. Fix: have it take the admitted `OperationId` and assert, in a test, that every use is reachable only from an operation whose registry exposure was checked; or model the folder step as a registry-listed internal operation.

**F-05. Field allowlists are only partly generative.** `FieldId` is a closed enum, and the writable lists in `mod writable` (registry.rs:238-500) are hand-kept constants; the `CLIENT_*_MCP` variants are narrowed manually. Aliases and indirect paths named in FR-CAP-01 have no representation (`rg alias` in registry code and tests finds nothing). The tests (crates/backend-api/tests/registry.rs, 11 tests, e.g. `each_mutation_lists_the_writable_fields_of_its_request`) compare the lists with a second hand-written table, so they catch drift but not omissions in both. The gate trusts the use case to pass the right `fields` (lib.rs:80-84) and fails closed if one is outside the list. Fix: for M6 add per-operation request-field coverage for the newly exposed operations, and a negative test per interface for unknown JSON members (MCP schemas must use `additionalProperties: false`, as the demo tools do). Specify what "alias" means (alternate tool or flag names? legacy codes?) or drop it from the acceptance text.

**F-06. CLI hidden operations and a stale doc.** The four M5 carry-overs (document.preview, issuer.get, template.get, template.resolve) are `cli = Hidden` in registry.rs (commit 1912fb8 hid them), but docs/traceability/README.md:51 still says they are offered without a command. Adding CLI commands means flipping them to `Read`; apps/cli/src/commands/mod.rs:210-258 (`the_declared_operations_are_those_the_registry_offers_the_cli`) will then force them into a `subcommands!` table, which is the right ratchet. Note spec 5.1.6 names none, so the spec must name them. 17 CLI-hidden Reads exist in total (also files.list, file.get, folders.get, folder_template.list, file_incident.list, validator.status, template.highlight/check/draft_file_get, settings.get_base_currency, and the three desktop actions). Keep the desktop-action ones Hidden and say so.

**F-07. Mode-matrix refusals asserted by a hand list.** crates/backend-local/tests/mode_matrix.rs:~128-141 allows `Refusal::AccessOnly` only for a hard-coded 16-operation `matches!`. Each new operation with no invalid request needs another edit there. Fix: move the set to a typed list in samples.rs (like `EXEMPT`) so the architecture check can see it.

**F-08. Policy store is shared and global.** crates/authorization/src/lib.rs:206-224: every guarded call opens the policy DB read-only, validates, and holds a SHARED lock for the whole action. Long-running M6 operations (async executor, large grid pages, TO3000 import) will block GUI policy writes (`set_policy` takes Exclusive; busy timeout 3 s, :8). The doc says the action "must stay bounded". Decide whether the executor holds the lock for its duration or re-checks at checkpoints, and state the cancellation behaviour on revocation.

### Suggestion

**F-09.** apps/mcp/src/main.rs has two `spawn_blocking` wrappers that are copy-pasted per tool (:44-62). A generic `run_blocking(op)` helper becomes necessary at 69 tools; build it with the catalogue.
**F-10.** `registry.rs` is 763 lines, with the table at ~560-757 and `rustfmt::skip`. Adding M6 rows is fine; split `writable` constants into their own module if proposals add more.
**F-11.** `Exposure::Confirm` has no MCP rows (all MCP rows are Read, Write or Hidden). Confirm that MCP should reach confirmation-class operations only through proposals, and write that rule into the spec and a registry test.

## What was done well

- The registry macro makes a new `OperationId` a compile error in the sample `match` (no wildcard), so conformance coverage cannot silently lag. The `check_conformance_samples` architecture check also rejects placeholders and untyped exemptions.
- Authorization fails closed at three layers: `precheck` before the profile is touched, field allowlist at the gate, and the shared-lock re-read at call time. Tests cover tampered, missing and extra policy rows, WAL stores and concurrent initialization (crates/authorization/src: 20 tests).
- Tests assert denial by actually attempting each external operation in the nine mode pairs (`attempt()` in mode_matrix.rs), and assert the registry-wide invariants (nothing offered when Disabled, no write when ReadOnly).

## Verdict

APPROVE WITH NOTES for starting M6 design. The base is sound. F-01, F-02 and F-03 must be resolved in the SP-spec before implementation, and the "57 missing samples" item should be removed from the scope as already done.

## Spec Inputs

**Components and files affected**
- crates/backend-api/src/registry.rs (new rows, a propose/approve capability, a catalogue next to `OperationSpec`); crates/backend-api/src/plan.rs and error.rs (proposal states and error codes, with serialisation tests as in tests/errors.rs); a new typed `proposal` module in backend-api; the mock (mock.rs).
- crates/authorization (policy revision exposure for proposal revalidation; lock-duration decision, F-08).
- crates/backend-local: src/lib.rs (`CallerGate`, `offer`, a mode accessor for `list_tools`), src/business/mod.rs (`runner`, `internal_runner`), tests/support/samples.rs, tests/mode_matrix.rs, tests/conformance.rs.
- crates/application (use-case paths shared by the GUI and the proposal executor, e.g. runner.rs:804-841 for `Execution::Owner`), crates/persistence (migration 0007 and repo), apps/mcp/src/main.rs (replace the static tool list and match), apps/cli/src/commands/* (4 new commands, flip exposures), tests/check_architecture.py, docs/traceability/README.md (stale lines 51 and 53) and requirement-test-matrix.md rows FR-CAP-01 (PARTIAL), FR-PROP-01/02 (PLANNED), FR-ARCH-05/06 (PLANNED), AUTH-T07 (PARTIAL).

**Patterns to follow**
- Closed enums plus a macro table: add a row, and the compiler forces a sample, an audit code and a CLI declaration (`subcommands!` + `OPERATIONS`).
- Call sites name an `OperationId`, never a capability; the caller composition (`LocalBackend::cli()/mcp()`) selects the gate, never the request.
- Exhaustive, wildcard-free matches for conformance. Typed exemptions with a stated reason. Fail closed on any unreadable policy.
- `Execution` / `PlanToken` for dry-run then confirm; `IdempotencyKey` for keyed creates; code-only MCP errors (`failure_payload`).
Anti-patterns to avoid: hand-written advertise lists (apps/mcp), a hard-coded `matches!` of refusal exceptions (mode_matrix.rs), a private `Caller::Gui` gate inside an external caller (F-04), a mock that grows its own business rules.

**Integration constraints**
- `OperationSpec` fields: code, capability, cli/mcp `Exposure`, cli/mcp field lists, `RevisionRule`, `keyed`, `audited`. `audited` is derived from the class (Read and Export are not audited); a proposal prepare is a write with no business effect, so decide its audit rule explicitly.
- `Exposure::permits(mode)` knows only ReadOnly and ReadWrite; a propose exposure needs a defined mode rule (suggest ReadWrite only).
- The gate error for every denial is `BackendError::AccessDenied`; only that code ends an MCP session (`ends_session`).
- Policy lives in access.sqlite (`SCHEMA_VERSION` 1, history table); proposals belong in the business dataset (migration 0007), not the policy store.
- `ProgressSink` and `CancelToken` already exist in backend-api for the async executor; mock and contract traits must gain matching methods, which makes the trait-completeness test in tests/mock.rs (`other_operations_are_unsupported`) the first thing to update.
- Spec 5.1.6 CLI list must be extended for the 4 operations (decision 2); desktop-action operations stay Hidden and exempt.

**Tech debt that blocks or complicates**
- F-01 (two sources of advertised tools) and F-03 (no cross-backend conformance beyond 6 cases) block FR-CAP-01 and FR-ARCH-06.
- F-04 internal escalation path; F-07 hand list in the mode matrix.
- Stale docs: README.md lines 51 and 53 (and the matrix preamble) describe M5 items already fixed; fix them in the same wave so the traceability check does not mislead.
- tests/test_package_sources.py:25 reports `<computed include path>` for the `concat!` include in crates/backend-local/src/document_ports.rs (see the comment at :264); decision 2 already schedules this fix. No change to registry code is needed, but the packaging wave depends on it.

**Test coverage baseline** (counts of `#[test]`, from `rg -c`)
- backend-api/tests: registry 11, mock 14, errors 10, values 11, finance 10, crm_pricing 11, work_quotes 12, m5_contract 8. authorization: 11 unit + 9 hardening. backend-local: mode_matrix 9, conformance 6, access_m4 6.
- apps/mcp: 2 unit + 12 protocol tests, all on the 2 demo tools. apps/cli: 26 in commands/mod.rs plus about 60 in tests/.
- Covered: every operation has a success and a refusal sample (4 exempt); registry shape and field lists; the mode matrix for all operations and the nine mode pairs; mock only for demo, clients and jobs; MCP unknown tool and unknown argument for the 2 demo tools.
- Not covered: any proposal behaviour; MCP tools other than the demo; advertise-equals-registry; mock conformance for quotes, pricing, finance, documents, templates and files; unknown-alias and indirect-path denial (FR-CAP-01 "not proven" per the matrix); lock duration under long operations.
- Per the matrix, nothing here was executed in this review; the recorded commit for FR-CAP-01 is 7162af9 (cargo test --workspace --locked).
