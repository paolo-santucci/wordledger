# Pre-implementation review: apps/cli and apps/mcp (M6)

Branch claude/m6-ux-interfaces-package. Static review only; no tests, lint or build were run. Scope: apps/cli (about 2.2k lines of source, 2.9k of tests), apps/mcp (260 lines of source, 686 of tests), plus the registry, authorization and test-support files they are bound to.

## Summary

The CLI is a clean, registry-checked adapter. Its command tree is verified against `OperationId::spec().cli` by a unit test, and it holds no SQL or finance formulas. The MCP adapter is still a bootstrap skeleton. It advertises two demo tools (`read_demo`, `increment_demo`), has no catalogue, no pagination, no field allowlist wiring and no Action Proposals. The `ActionProposal` entity exists nowhere in code; it appears only in the product spec and canon text. The registry already declares MCP exposure for about 70 operations, so the wave "capability catalogue + MCP/Action Proposals" is mostly generation and wiring work, not a redesign. One M5 carry-over conflicts with a recorded owner decision (finding C1).

## Findings

### Critical (blocks or reshapes the wave)

**C1. The four M5 CLI carry-overs contradict an explicit "GUI only" registry decision and are pinned by tests in four places.**
- `crates/backend-api/src/registry.rs:643-648` marks `document.preview`, `issuer.get`, `template.get` and `template.resolve` as `Read Hidden Hidden`.
- Tests assert this on purpose:
  - `crates/backend-api/tests/registry.rs:44-45` ("the owner kept them GUI only")
  - `crates/backend-api/tests/m5_contract.rs:22`
  - `crates/backend-local/tests/m5_templates.rs:269-271` (asserts that `cli.template_resolve` is refused)
  - `crates/backend-local/tests/support/samples.rs:2774-2873` (sampled with `external(...)`)
- The CLI unit test `the_declared_operations_are_those_the_registry_offers_the_cli` (`apps/cli/src/commands/mod.rs:203-250`) fails if a command is added without flipping the registry (and the reverse).
- Fix: the order matters. (1) Record the reversal as an owner decision in the spec; the LP decision list item (2) is the source. (2) Change the four registry rows to `Read Read Hidden`. (3) Update all four test sites, including the `TABLE` literal in `registry.rs`. (4) Add the commands to `templates.rs` and `documents.rs`, and an `issuer` noun in `args.rs`.
- Do not widen MCP exposure for these.

**C2. `document.preview` returns raw RGBA rasters, so a naive CLI command is unusable and unsafe.**
- `RasterPage.rgba: Vec<u8>` (`crates/backend-api/src/documents.rs:336-342`) is serialized by `Reply::of`. The JSON would be a number array of several MB per page, and the table form is meaningless.
- The existing precedent is `Answer::File`, which refuses a terminal and writes bytes to stdout only (AD-18, no host path option).
- Fix: add an `Answer::Pages` variant that emits metadata (`page_count`, `draft`, `warnings`, dimensions) as JSON by default. Emit pixel data only through a binary form (for example PNG to stdout when stdout is not a terminal). Cap pages with the backend's 8-page limit, and take a `CancelToken`. Never accept a path option.
- FR-MCP-02 ("never returns attached-file content") is the reason the registry keeps preview off MCP.

**C3. `apps/mcp` depends only on the demo `Backend` trait and has no routing from tool to operation.**
- `apps/mcp/src/main.rs:112-118` calls `LocalBackend::{read_demo, increment_demo}` directly. `implemented_tools()` (L83-110) is a hand-written `vec!`, and `call_tool` (L178-200) is a string `match`.
- This is not a single source: FR-CAP-01 requires the registry to drive both runtime authorization and the advertised capabilities. Today the tool list, the schema and the dispatch are three independent hand-maintained structures.
- Fix: introduce a tool table keyed by `OperationId` (code, description, JSON schema, handler fn). Build `tools/list` from `OperationId::ALL.filter(|op| op.spec().mcp != Hidden)` intersected with the table. Add a test that the two sets are equal, mirroring the CLI test. The macro approach at `apps/cli/src/commands/mod.rs:6-22` is the local precedent.
- Because `BusinessBackend` is already the "whole external contract", the handlers take `&impl BusinessBackend`, not `LocalBackend`.

**C4. Action Proposals (FR-PROP-01/02) have no code anywhere.**
- There is no domain type, table, migration, backend trait or registry operation (`rg ActionProposal` finds only docs).
- Proposal creation is a managed write that must have no business effect, so it needs its own `OperationId`(s) with class `Write` and exposure `Write` for CLI and MCP. It must not reuse the `Financial`/`Confirm` rows (`invoice.issue` and the like stay `Hidden` for MCP).
- Review, approve, reject and execute must be registry rows with `Hidden` for both CLI and MCP, so the "only the GUI" rule is enforced by the same table and not by convention.
- This crosses the persistence, application, backend-api and backend-local crates and a migration. It is outside this module, but it gates the adapter work, so sequence it first inside the wave.

### Important

**I1. `tools/list` ignores the access mode and pagination.**
- `apps/mcp/src/main.rs:164-174` returns `with_all_items` and ignores `PaginatedRequestParams`. The comment admits per-mode filtering "needs a backend access-mode accessor".
- FR-MCP-01 requires bounded pagination; the tool catalogue itself will be about 70 entries, so it needs cursor support (or a documented bound).
- Fix: add a read-only `access_mode()` accessor on the MCP-facing backend (it is policy metadata, not a grant) and filter `Write`/`Confirm` tools out in ReadOnly. Keep the per-call guard as the enforcement point.

**I2. Two error channels with inconsistent shapes.**
- Argument problems are protocol errors: `ErrorData::invalid_params("MISSING_ARGUMENT" | "UNKNOWN_ARGUMENT" | "INVALID_ARGUMENT" | "UNKNOWN_TOOL", None)` (L146-154, 196). Backend failures are in-band `CallToolResult::structured_error({"error", "reason"})` (L125-135).
- Clients must parse both shapes, and the CLI shape differs again: `{"error":{"code","reason","field","omitted"}}` in `apps/cli/src/commands/mod.rs:85-93`.
- Fix: one `ToolFailure` mapping used by every handler. Make argument errors structured tool errors with `field`, so a model can self-correct. Reuse `BackendError::code()` and `reason_code()`. Align the field set with the CLI so the two adapters share one error vocabulary.

**I3. Hand-written JSON schemas and manual argument parsing will not scale.**
- `revision_argument` (L137-155) re-implements parse, unknown-field rejection and type checks per tool. At about 70 tools this becomes a drift risk.
- `rmcp` is built with the `macros` feature already (`Cargo.toml:29`), but it is unused.
- Fix: typed argument structs with `#[serde(deny_unknown_fields)]`, and schemas derived from them (schemars via rmcp, or the existing request types). The backend-api request types are already `Deserialize` for the CLI `--input` path (`args.rs`, 1 MiB cap), so reuse them. Keep `additionalProperties:false` and the allowlist from `spec().mcp_fields`.

**I4. Never-definitive-operations is only tested by absence on the demo surface.**
- The test `no_finance_tool_is_listed_and_a_definitive_call_changes_nothing` (`apps/mcp/tests/stdio_protocol.rs:646-686`) asserts a fixed list of 7 names are UNKNOWN_TOOL. That protects nothing once 70 tools exist.
- Fix: replace it with a property test over `OperationId::ALL`. For every op whose class is in `{Financial, Destructive, Maintenance, Admin}` or whose `mcp` is `Hidden`, assert it is absent from `tools/list`, that a call by its code and by any alias (dotted, snake case, mixed case) returns `UNKNOWN_TOOL`, and that the dataset is byte-identical afterwards (`data_files` already exists).
- Also assert that no tool result contains a file path or blob content (FR-MCP-02).

**I5. Two backend handles and a 500 ms poll in `main`.**
- `LocalBackend::mcp()` is created twice (`main.rs:222,229`) to run the revocation monitor. The loop (L231-243) uses `std::process::exit(0)` with a pending stdin read.
- This is acceptable today. With proposals and longer tool calls, the exit can cut off an in-flight write.
- Fix: before adding write tools, document and test that an in-flight `spawn_blocking` write completes or rolls back atomically (the backend is transactional, so this is a test gap, not a code defect).

**I6. CLI command-group sprawl in `commands/mod.rs` (1008 lines).**
- About 800 lines are tests plus the `run` dispatcher. `run` is a 27-arm match, and `the_declared_operations_are_those...` lists 32 groups by hand.
- Adding `issuer`, `proposal`, `import` and similar groups means editing three places each: `args.rs`, the `mod.rs` match and the test list.
- Fix: move the tests to `commands/tests.rs`. Make the `subcommands!` macro register itself, or add a compile-time array. Do not abstract further (Rule of Three is already met, but a plain list is enough).

**I7. `args.rs` imports concrete command modules (`args.rs:13-16`) and the `Command` enum doubles as the command registry.**
- That is acceptable for a CLI. It becomes an issue only if `proposal` subcommands are added on top of the `demo` placeholder. Retire `demo.rs` and `read_demo/increment_demo` from the product surface (or label them as test-only) so the catalogue is not polluted. Check `session.check`/`demo.*` rows in the registry first.

### Suggestions

- S1. `archive_format` and `document_type` duplicate the serde-from-string pattern in `args.rs` (`document_status`, `archived_filter`, `language`), `documents.rs` and `templates.rs`. A generic `fn parse_enum<T: DeserializeOwned>` would remove the copies. This is optional; it is a Rule-of-Three hit.
- S2. `Answer::Reply` has `Debug` implemented by hand (`mod.rs:113-123`). A derive on the variants without the trait objects would be simpler once `Answer::Pages` is added.
- S3. `ServerConfig::with_instructions` text ("Synthetic development records only") must be replaced when real tools ship. Localize it with the rest of the interface text, or keep it English by decision and record that.
- S4. `tests/support/bad_dataset.rs` is only used by CLI tests. Keep it shared with the MCP tests, which re-implement dataset hold/damage helpers (`stdio_protocol.rs:288-345,544-556`).

## What was done well

- The CLI is registry-driven and fail-closed. The `subcommands!` macro ties each variant to an `OperationId`, so a command without a registry row (or a row without a command) breaks the build or the unit test. The session pre-flight (`check_read_access`) runs before any input is read.
- The adapters carry no business rules. There is no host-path option anywhere, output is stdout only, and the `Answer::File` refusal on a terminal, the 1 MiB `--input` cap, `--limit 1..=500` (tested) and `--dry-run`/`--confirm` exclusion are all enforced at the boundary.
- The MCP tests exercise the real stdio protocol against isolated profiles: startup rejection, runtime revocation, a busy or damaged dataset keeping the session alive, and "an absent store is never created". Error payloads are code-only, with no paths or policy state.

## Verdict

APPROVE WITH NOTES for the current code as a base. The notes above are pre-conditions for M6, and C1 needs an owner confirmation recorded before implementation starts.

## Spec Inputs

### Components and files that will be affected
- **Registry:** `crates/backend-api/src/registry.rs` (4 CLI exposure flips; new proposal operations and fields). Tests: `crates/backend-api/tests/registry.rs`, `m5_contract.rs`; `crates/backend-local/tests/mode_matrix.rs`, `m5_templates.rs`, `support/samples.rs`.
- **CLI:** `apps/cli/src/args.rs` (new `Issuer`, `Proposal` nouns), `commands/documents.rs` (preview), `commands/templates.rs` (get, resolve), new `commands/issuer.rs`, new `commands/proposals.rs`, `commands/mod.rs` (dispatch, `Answer::Pages`, test list), `output.rs` (binary page form).
- **MCP:** `apps/mcp/src/main.rs` (split into `tools.rs`, `schema.rs`, `errors.rs`, `server.rs`; at about 260 lines it is already about to hold the 70-tool table), `apps/mcp/Cargo.toml` (schemars/serde derive, `BusinessBackend`), `apps/mcp/tests/stdio_protocol.rs`.
- **Outside the module but gating:** `ActionProposal` in `crates/domain`, `application`, `persistence` (migration), `backend-api` (new trait plus mock), `backend-local`; an access-mode accessor in `backend-local`.

### Patterns to follow (and anti-patterns to avoid)
- Follow: `OperationId`-keyed tables; the `subcommands!` macro plus a "declared equals offered" test; typed request structs shared by CLI `--input` and MCP arguments (`deny_unknown_fields`); `BackendError::code()`/`reason_code()` as the one error vocabulary; `spawn_blocking` around the sync backend; `Page<T>` plus `Cursor` with `MAX_PAGE_SIZE`/`DEFAULT_PAGE_SIZE`.
- Avoid: a second hand-maintained tool list (C3); string matching on tool names; an in-band versus protocol error split (I2); adding any tool whose registry `mcp` is `Hidden`; reusing `Financial`/`Confirm` rows for proposals; any path or blob in a tool result; raw pixel arrays in JSON (C2).

### Integration constraints
- `OperationSpec` fields `cli`, `mcp`, `cli_fields`, `mcp_fields`, `revision`, `keyed` and `audited` are the contract. `offer()` in `crates/backend-local/src/lib.rs:98` is the single lookup the guard uses. `Exposure::permits(mode)`: Write and Confirm need ReadWrite; Hidden never.
- Writes need an `expected_revision` (opaque i64, below 2^53) and keyed creates need an idempotency key. The MCP schema must surface both.
- `LocalBackend::mcp()`/`cli()` carry the caller identity; the guard re-reads policy on every call. Revocation (`ACCESS_DENIED`) alone ends the session.
- `rmcp = "=3.12.1"` pinned, features `server, macros, transport-io`. Stdio only. `ListToolsResult` and `PaginatedRequestParams` are the pagination hooks.
- MCP must never expose: Financial, Destructive, Maintenance, Admin or Export-with-content operations, or file bytes and paths (FR-MCP-02). PROP-01 says the GUI alone reviews, approves, rejects and executes; read-only mode can simulate only.
- AD-18: binary output to stdout only; no host path option on the CLI.

### Tech debt that blocks or complicates the feature
1. C1 (owner reversal of "GUI only") must be recorded before registry edits, or the traceability matrix will contradict the code.
2. No proposal entity or persistence exists (C4); the MCP and CLI proposal tools wait on it.
3. No access-mode accessor, so `tools/list` cannot filter by mode (I1).
4. `commands/mod.rs` test and dispatch coupling (I6); `demo` surface still advertised (I7).
5. The 57 missing conformance samples (`support/samples.rs`, `is_exempt`) mean the MC-02 mode matrix does not cover every operation; new MCP-exposed operations will be exempt until sampled. Check `samples::is_exempt` before relying on `mode_matrix.rs` as evidence.

### Test coverage baseline
- CLI: 9 integration files (about 2.9k lines) plus unit tests (`args.rs` L216 onward, `mod.rs` L199 onward, `output.rs`, `exit.rs`). They cover the registry-versus-tree equality, the paging bounds, the input file limits, revision flags and dry-run/confirm. There are no tests for `document.preview`, `issuer.get`, `template.get` or `template.resolve`, and none for proposals.
- MCP: 14 stdio tests, all against the two demo tools. Covered: startup and runtime revocation, argument narrowness, a busy or damaged dataset, absent-store immutability, and a finance-absent check. Not covered: catalogue, schemas, field allowlists, pagination, structured-error shape across tools, never-definitive property over the registry, and file content or paths.
- Matrix rows (`docs/traceability/requirement-test-matrix.md:163-167`): FR-MCP-01 PARTIAL, FR-CAP-01 PARTIAL, FR-MCP-02, FR-PROP-01 and FR-PROP-02 PLANNED. Do not mark PASS without a run. This review ran nothing; the cited tests have not been re-run by this reviewer.
- Proposed new gates: (a) "mcp list equals registry-offered set" and "cli declared equals offered", (b) a property test over `OperationId::ALL` for MCP refusal of hidden or definitive operations including aliases, (c) a pagination test with `MAX_PAGE_SIZE+1`, (d) a proposal test showing no balance, number or ledger change, GUI-only approval, stale on revision change or revocation, and idempotent execute.

## Open items for the caller

- Owner confirmation of C1 (the reversal of "GUI only") is needed before the registry rows change.
- The evolving-agent REFLECT step could not be persisted by this read-only agent. Proposed lesson for acknowledged persistence: "When a task asks for CLI commands for registry operations, check that the registry exposure is not Hidden by an owner decision pinned in tests (registry.rs TABLE, m5_contract.rs) before sizing the work, because the change touches four test sites and the CLI declared-equals-offered test."
