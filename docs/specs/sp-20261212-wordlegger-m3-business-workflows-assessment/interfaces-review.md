# M3 pre-implementation review: interfaces (`apps/cli`, `apps/mcp`, `apps/diagnostics`)

**Baseline:** `e66066a`. Static review only; no build, lint or tests were run.

**Summary:** The three adapters are thin, typed, SQL-free and fail closed, which is a good base. They expose only the demo counter and diagnostics. The capability registry, CLI command tree, output formats and confirmation or idempotency protocol required by M3 do not exist yet. All paths below are relative to `/home/wordlegger-dev/wordlegger`.

Critical here means it blocks M3 design. These are gaps, not regressions.

## Critical

**C1. No operation registry; authorization knows only Read and Write**
- Where: `crates/domain/src/lib.rs:74-87`, `crates/application/src/ports.rs:93-96`, `crates/authorization/src/lib.rs:146-168`, `crates/backend-local/src/lib.rs:59-75`.
- `AccessGate::guarded(capability, action)` receives no operation ID, so it cannot apply an interface allowlist. The approved matrix (product spec §10.10) needs one: for example, "create/update services" and "quote accept/reject" are CLI W but MCP not exposed. With the current gate, MCP in Read & write could run them (breaks FR-ARCH-02, AR-05).
- Fix: add a closed `OperationId` enum in `wl-backend-api`, with an exhaustive `spec()` returning capability (the 8 CAP-01 classes), allowed interfaces, confirmation requirement and audit action. Change the gate to `guarded(OperationId, action)` before adding any business service. Today only `DemoService` and `check_read_access` use the Read/Write gate, so the change is cheap now.
- Field allowlists: prefer separate typed operations (contact edit and client financial-settings edit) over a generic patch with per-field filtering.

**C2. No confirmation or idempotency mechanism, and the existing confirmation type is forbidden to CLI**
- Where: `crates/backend-api/src/admin.rs:14-23`; `crates/persistence/migrations/0003_core_audit.sql` (no idempotency table).
- `UserConfirmed` is documented "never the CLI or MCP adapter", but FR-CLI-02 and CLI-03 need CLI `--confirm`.
- Fix:
  - Leave `UserConfirmed` as is. Add a distinct confirmation value carrying the dry-run's record IDs and expected revisions, re-checked inside the same write transaction.
  - Dry-run runs under a Read operation, allocates no code and writes nothing. No lock or guard is held between dry-run and confirm.
  - Idempotency: a new migration stores key, operation and payload hash plus result, committed in the business write. Reusing a key with a different payload is rejected.
- Integration gap: CLI-03 also binds bulk or sensitive plans to the profile and policy revision. `guarded` passes only `AccessMode` to the action (lines 146-168), so it must also expose the policy revision.
- Scope (my reading of the matrix): M3's confirmation-class operations are price-list, unit and ratio changes, client archive or delete, and project or job cancel or delete. M3 has no financial records, so idempotency matters mainly for creates and quote conversion.

**C3. Error set and exit codes cannot express the CLI-04 contract**
- Where: `apps/cli/src/main.rs:42-70`, `crates/backend-api/src/error.rs:91-125`.
- There is no "record not found" (4 is used only for `DatasetNotInitialized`), no business-rule error distinct from `InvalidValue` (5), and nothing maps to 10.
- Fix: add `NotFound` (4), a `RuleViolation(reason)` (5) with a `reason_code()`, and `Unsupported` (10). Keep the matches exhaustive with no wildcard. Also update `crates/application/src/audit.rs` (`of_error`), the diagnostics map, GUI messages in both languages, `docs/ARCHITECTURE.md:86` and the test table at `main.rs:89-121`.
- Decide with the owner: `Storage` exits 8 ("integrity") and `DatasetNotInitialized` exits 4 ("record not found"). Neither matches CLI-04's wording exactly.

## Important

**I1. CLI errors are unstructured and drop the reason**
- Where: `apps/cli/src/main.rs:72-80`.
- Only `error.code()` is printed. `reason_code()` is lost, while MCP (`apps/mcp/src/main.rs:119-124`) and diagnostics keep it. clap usage errors are free text.
- Fix: one error renderer on stderr, `{"error":…,"reason":…}`, with stdout left empty; use `Args::try_parse()` so exit 2 uses it too, keeping `--help` and `--version` at exit 0. `assert_error` in `cli_process.rs` compares the bare code, so change it in the same commit.

**I2. No output-format layer and no command tree**
- Where: `apps/cli/src/main.rs:12-40`.
- Only `demo show|increment` with inline JSON. FR-CLI-01 needs `entity action`, `--format json|csv|table`, `--input`, `--quiet` and `--expected-revision`.
- Fix:
  - One module per entity, each returning a typed result, plus one renderer for the three formats. `main.rs` only dispatches.
  - `--input` deserializes into `wl-backend-api` request types with `deny_unknown_fields`, so no new CLI `serde` dependency is needed.
  - A CSV crate would require changing `ALLOWED_EXTERNAL` (`tests/check_architecture.py:39`) and the container's dependency seed. CSV output also needs formula-injection handling, since notes and names are free text.
- Keep `demo`: many process and policy tests depend on it.

**I3. External adapters can reach administrator APIs**
- Where: `crates/backend-local/src/lib.rs:27-29, 99, 365`; `tests/check_architecture.py:10-36`.
- CLI and MCP depend on `wl-backend-local`, which publicly exports `GuiBackend` (policy administration, unguarded) and `DiagnosticsBackend`. Only convention stops their use; the check inspects crate edges only. AUTH-T01 forbids a direct policy API in external adapters.
- Fix: add a source rule to `check_architecture.py` rejecting `GuiBackend`, `DiagnosticsBackend`, `PolicyAdmin` and `UserConfirmed` in `apps/cli/src` and `apps/mcp/src`, with a self-test. Excluding test code keeps the current tests valid.

**I4. The authorization guard bounds how long an external operation may take**
- Where: `crates/authorization/src/lib.rs:140-168`.
- The policy SHARED lock is held for the whole action, and a restrictive change waits at most 3 s. A slow list or bulk update would make the GUI's revocation fail.
- Fix: paginate every list with a bounded page size (this also sets the query contract for NFR-01 and AR-04), bound bulk writes, and render or write output after the guard drops, as now.

**I5. Wire conventions are not settled for business DTOs**
- `DemoRecord` uses JSON numbers. Summaries and diagnostics use decimal strings (`crates/domain/src/decimal_string.rs`). `Money` already serializes as `{"currency","amount":"12.30"}` and `RecordId` as a string.
- Fix: reuse `Money`, `ExactDecimal` and `RecordId` as they are; no adapter formats or computes amounts. Revisions stay opaque numbers below 2^53 (`crates/backend-api/src/lib.rs:32-37`). Keys stay English in both locales.

**I6. MCP mode matrix for business operations**
- Where: `apps/mcp/src/main.rs:84-111, 146-186`.
- M3 adds no MCP tools (catalogue is M6), but MC-02 and C1 still need MCP allow and deny behaviour proven.
- Fix: test at backend level with an `Mcp` caller for every registered operation across the nine mode pairs, extending `independent_policies_and_revocation` (`crates/backend-local/src/lib.rs:413-448`). Table-drive it from the registry, so an operation with no expectation fails. Keep the process-level demo tests as the transport proof.
- Confirm this reading of MC-02 with the owner: "implemented operations" on MCP means backend operations for the MCP caller, not MCP tools.
- CAP-04 also wants advertised tools derived from the registry. Derive the two demo tools' names and capability text from it, or record this as M6 debt.

## Suggestions

- **S1.** `apps/mcp/src/main.rs:47-63`: `read_demo` and `increment_demo` duplicate the `spawn_blocking` and result mapping. Before M6, use one generic `call(op)` helper.
- **S2.** `apps/diagnostics/src/main.rs:274-304` has its own exit table (`Storage`, `Conflict` and `AccessDenied` give 1). It is a dev tool; do not copy it into the CLI. No change needed beyond new variants.
- **S3.** `apps/cli/src/main.rs:36-38`: a failed stdout write after a committed mutation exits 1. Document that retries must reuse the idempotency key.
- **S4.** MCP startup failure exits 1 through `anyhow` (`apps/mcp/src/main.rs:199-202`), unlike CLI's 3. Document it or align it.

## Done well

- Adapters hold no SQL, paths or caller identity. The composition root fixes the caller (`crates/backend-local/src/lib.rs:101-123`), and the write path is lock, then guard, then transaction, with the audit row in that transaction (`crates/application/src/demo.rs:39-55`).
- `BackendError` is closed and carries no content, and the exit-code matches are exhaustive.
- Process tests run the real binaries and prove bad or absent datasets are left untouched, busy behaviour, and live revocation.

**Verdict:** APPROVE WITH NOTES as a baseline. Settle C1 to C3 in the M3 spec before implementation.

## Spec Inputs

**Affected components and files**
- `apps/cli/src/main.rs` (split into modules) and `apps/cli/tests/cli_process.rs`.
- `apps/mcp/src/main.rs`: minimal changes.
- `crates/backend-api` (registry, request and response types, errors), `crates/application` (ports, services, audit actions), `crates/authorization`, `crates/backend-local`.
- `crates/persistence/migrations/0004+`, `crates/fixtures`, `tests/check_architecture.py`, `docs/ARCHITECTURE.md`, `docs/traceability/`.
- `apps/diagnostics`: new record kinds change `RecordCounts` (`crates/domain/src/summary.rs:96-111`), verbatim key tests (`apps/diagnostics/src/main.rs:374-437`) and fixture manifest hashes.

**Patterns to follow**
- Adapter: parse, make one typed backend call, render. No rules or arithmetic in adapters.
- Service: `ProfileLock`, then gate, then one transaction, with the audit row inside it.
- Closed enums with exhaustive matches; unknown MCP arguments and tools rejected.
- `expected_revision` on every mutation of an existing record.

**Integration constraints**
- MC-01: create via `GuiBackend::open_profile(name)`, verify via the real CLI binary with `WORDLEGGER_DEV_PROFILE=name`. No `--profile` or database-path option (CLI-02).
- Policy changes and workflow-mode changes are not in the CLI catalogue, so they stay GUI-only and unclassified requests are denied.
- Existing `client` and `job` tables are minimal. There are no project, quote, contact, price, unit or note tables. `CodeSeries` has no project or quote series, and `AuditAction` has no business actions. Confirm the data design with the persistence and domain reviews.
- Revisions embed the dataset epoch. The docs record an open issue: a new dataset created after damage restarts the epoch at 0, so plan confirmations should not rely on the revision alone.
- New workspace crates or dependencies require updating the architecture allowlists.

**Blocking tech debt:** C1 (registry and gate), C2 (confirmation and idempotency), C3 (error and exit contract). Do I1 and I2 before adding the first entity command.

**Test coverage baseline** (counted by `#[test]` attributes, not executed)

| Area | Unit | Process |
|---|---|---|
| CLI | 1 | 8 |
| MCP | 2 | 11 |
| Diagnostics | 5 | 11 |

- Covered: demo revision conflict, live policy, busy, bad datasets, stdout and stderr separation. The nine mode pairs are covered for demo operations in `backend-local` only.
- Missing: CSV and table output, exit codes 9 and 10, record not found, dry-run, confirmation, idempotency (FR-CLI-02 is PLANNED in the traceability matrix), registry completeness, operation and field allowlists, AUTH-T05 (PLANNED), a mock-backend conformance suite (AUTH-T07), and dependency rules for administrator types.
