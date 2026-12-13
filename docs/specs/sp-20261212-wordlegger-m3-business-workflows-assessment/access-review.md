# M3 pre-implementation assessment: authorization, composition root, platform

## Summary
The guard is sound for the two demo operations. It re-reads policy on every call, fails closed, holds a SHARED lock across the business commit, and only the GUI type implements policy administration. There is no capability registry. Capabilities are just `Read` and `Write`, chosen by hand at each call site, so FR-ARCH-02 and most of CAP-01 to CAP-04 are new work.

This was a static review. No tests, lint or build were run.

## Critical (must be resolved for M3)

**C1. No operation registry, so unclassified operations cannot be denied (FR-ARCH-02).**
- **Where:**
  - `crates/domain/src/lib.rs` 74-87: two capabilities, with a mode-only `permitted`.
  - `crates/application/src/ports.rs` 93-97: `AccessGate::guarded(capability, …)`.
  - `crates/application/src/demo.rs` 34 and 41: literal capability at each call site.
  - `crates/authorization/src/lib.rs` 146-168.
- **Why it matters:** a new use case can pass `Capability::Read` for a mutation and nothing detects it. Interface allowlists, field allowlists and confirmation rules cannot be expressed.
- **Fix:** introduce a closed `OperationId` enum with an exhaustive `spec()` match, so a missing classification fails to compile. Change the gate to take the operation, not the capability.
```rust
enum Exposure { Hidden, Read, Write, Confirm }  // the "— R W C" of v0.18 §10.10
struct OperationSpec {
    id: &'static str, capability: Capability,   // all 8 classes
    cli: Exposure, mcp: Exposure,
    cli_fields: &'static [Field], mcp_fields: &'static [Field],
    revision: RevisionRule, audit: AuditAction,
}
```
- **Mode rule:** derive permission from `Exposure`, not from `Capability`. `Hidden` is never allowed. `Read` needs ReadOnly or ReadWrite. `Write` and `Confirm` need ReadWrite, and `Confirm` also needs a bound confirmation. Capability alone cannot express the table, because CLI and MCP differ for the same operation (quote accept/reject is CLI `W`, MCP `—`).
- **Placement:** the descriptors must be visible to adapters, because advertised tools derive from them. `wl-backend-api` fits. A new crate would also need `EXPECTED_INTERNAL` (`tests/check_architecture.py`) and the packaging lists.
- **Field allowlists:** the key M3 case is client create/update and prospect conversion. MCP must not set currency, payment terms or economic conditions (CAP-03). Check the fields present in the typed request inside the use case, including nested payloads.

## Important

**I1. External binaries can name the policy administrator.**
- **Where:** `crates/backend-local/src/lib.rs` 99, 191-203, 373-398. `apps/cli` and `apps/mcp` link `wl-backend-local`, where `GuiBackend::open_profile` is public and not gated to tests.
- **Why it matters:** ACCESS-02 and AUTH-T01 forbid external adapters from invoking the policy mutation path. Current production code does not, but `tests/check_architecture.py` has no rule to keep it that way. The traceability matrix already records this as unproven (EV-I5).
- **Fix:** add a source check that rejects `GuiBackend`, `PolicyAdmin` and `set_policy` in non-test code under `apps/cli` and `apps/mcp`. A cargo feature is weaker because workspace builds unify features.

**I2. External callers touch the profile before authorization.**
- **Where:** `crates/backend-local/src/lib.rs` 139-144; `crates/application/src/demo.rs` 33-34; `crates/platform/src/layout.rs` `ProfileLayout::open`; `crates/platform/src/lock.rs` `try_lock_file`.
- **Why it matters:** a Disabled CLI or MCP call changes permissions and creates `dataset.lock`. During maintenance it gets `MAINTENANCE_BUSY` instead of `ACCESS_DENIED`, against ACCESS-T02 ("no side effects").
- **Fix:** for external callers, run a cheap read-only policy check before building `layout()`/`locks()`. Keep the held guard where it is. Add a test with a Disabled existing profile that asserts no filesystem change.

**I3. `initialize` can adopt a permissive unversioned policy store.**
- **Where:** `crates/authorization/src/lib.rs` 103-137.
- **Why it matters:** with `user_version=0` and existing rows such as `('cli','read_write')`, `CREATE TABLE IF NOT EXISTS` and `INSERT OR IGNORE` keep them, `validate` passes and the store is stamped v1. AUTH-01 says a permissive policy is never silently repaired. This needs prior file tampering or damage.
- **Fix:** inside the exclusive transaction, when `version == 0`, require that `sqlite_master` has no objects, otherwise return `AccessDenied`. Use plain `CREATE TABLE` and `INSERT`, and add a test.

**I4. The policy schema is short of AUTH-01 and has no upgrade path.**
- **Where:** `crates/authorization/src/lib.rs` 11, 41-99, 131-132.
- **Why it matters:** there is no profile ID or `updated_at`, and history has no revision. Any version bump denies every existing v1 store.
- **Fix:** keep the registry in code so that M3 needs no policy schema change. If AUTH-01 is completed in M3, ship a GUI-only, transactional v1 to v2 migration that preserves mode and revision.

**I5. The composition and ports will not scale to business operations.**
- **Where:** `crates/backend-local/src/lib.rs` 145-171 and 365-372; `crates/application/src/ports.rs` 51-90; `crates/application/src/demo.rs`.
- **Why it matters:** `Backend` is demo-only and `GuiBackend` hand-forwards each method. `BusinessTx` defaults record methods to `Err(Storage)`. Adding CRM, pricing, quotes and jobs there gives a very large trait whose missing implementations fail only at run time.
- **Fix:**
  - Add per-domain API traits (CRM, pricing, work, quotes) with a version constant (FR-ARCH-01).
  - Add per-aggregate repository ports with no default bodies.
  - Put one composition module per domain in `backend-local`; `lib.rs` is already 650 lines.
  - Write one use-case runner for lock, then gate, then transaction, then audit, so that no operation can skip a step.
  - Provide the mock backend that AUTH-T07 requires. None exists for CLI or MCP.

**I6. CLI contract is mostly absent (FR-CLI-01, CLI-04).**
- **Where:** `apps/cli/src/main.rs` 11-80; `crates/backend-api/src/error.rs`.
- **Gaps:**
  - Only `demo`, with JSON output; no CSV, table or `--format`.
  - Errors are a bare code on stderr, not structured.
  - There is no record-not-found or unsupported-feature error. Exit 4 is used for `DATASET_NOT_INITIALIZED`, and 10 is unused.
  - Exit 5 covers invalid values, although the spec assigns it to business rules.
- **Fix:** add `NotFound` and business-rule variants, a JSON error object on stderr, and `entity action` subcommands mapped one to one to registry IDs.

**I7. Dry-run, bound confirmation and idempotency do not exist (FR-CLI-02).**
- **Where:** `crates/backend-api/src/admin.rs` 17-23.
- **Why it matters:** `UserConfirmed::by_owner()` is a public unit token that any adapter can mint, bound to no plan or revision.
- **Fix:** have dry-run return a typed plan (affected IDs, amounts, revisions, policy revision) with a digest that execute must present and re-verify under the guard. Store idempotency keys and a payload hash in the business transaction, which needs a migration.

**I8. MCP discovery and parsing are not registry-driven (CAP-04).**
- **Where:** `apps/mcp/src/main.rs` 84-190.
- **Fix:** filter `list_tools` by registry and current mode, and deserialize arguments into typed structs with `deny_unknown_fields`. This needs a backend mode accessor. The full MCP catalogue is M6, so M3 should not add business tools without an explicit decision.

**I9. The held guard limits operation length, and contention is misreported.**
- **Where:** `crates/authorization/src/lib.rs` 8, 62-90, 146-210.
- **Why it matters:**
  - A restrictive change fails after 3 s with `STORAGE_UNAVAILABLE` while an operation holds the guard, so unbounded lists or bulk writes would block revocation.
  - A busy store seen by `validate` or `guarded` becomes `ACCESS_DENIED`. In the MCP monitor that ends the session.
- **Fix:** paginate every list and bound every batch (AUTH-04). Map `SQLITE_BUSY` to `BackendError::Busy`, which still denies. Changing the writer-side code also means updating `restrictive_update_times_out_without_acknowledging_a_change`.

## Suggestions
- **S1. Lock order:** the code and the M2 spec use maintenance, dataset, policy guard, transaction. AUTH-04 says guard first. The policy writer takes no file locks, so I found no deadlock. Keep the M2 order and record the deviation.
- **S2. Test constructor:** mark `open_profile` (`crates/backend-local/src/lib.rs` 195-203) `#[doc(hidden)]` alongside the I1 check.

## Test coverage
**Baseline (test counts from source, not run):**

| Area | Tests |
|---|---|
| `wl-authorization` | 9 |
| `wl-platform` | about 30 |
| `backend-local` | guard, composition, process, backup, restore and recovery suites |
| CLI | 9 |
| MCP | 13 |

**Already covered:**
- All nine mode pairs, on demo operations only.
- Cross-process revocation, and a killed guard holder.
- Corrupt or missing policy.
- Stale MCP discovery and session termination.

**Gaps for M3 (MC-02):**
- A table-driven test over every registry entry, three CLI modes and three MCP modes, asserting allow or deny and no side effect on deny.
- Field-allowlist rejection with no partial write.
- AUTH-T03: killed policy writer and hot journal.
- AUTH-T05: a read-only connection cannot mutate.
- AUTH-T06: downgrade during a batch.
- AUTH-T07: mock backend and conformance.
- Tests for I1, I2 and I3.

## What was done well
- The capability and the caller identity are never request parameters; `CallerGate` is built only by the composition (`backend-local/src/lib.rs` 50-72).
- `validate` rejects WAL, extra rows, missing history and unknown versions without repairing them, with tests for these.
- Revocation is tested across real processes, and dependency edges are enforced by an exact allowlist.

## Verdict
**REQUEST CHANGES** to the M3 design baseline: C1 has to be specified before business operations are written. This is not a defect in the shipped M2 behaviour.

## Spec Inputs

**Affected components**
- `crates/domain/src/lib.rs` (`Capability`)
- `crates/backend-api` (registry, per-domain traits, DTOs, errors)
- `crates/application` (`AccessGate`, ports, use cases)
- `crates/authorization` (mode decision)
- `crates/backend-local` (composition)
- `crates/persistence` (repositories, migrations)
- `apps/cli`, `apps/mcp`, `apps/gui`
- `tests/check_architecture.py`

**Patterns to follow**
- Lock, then gate, then one transaction holding both the change and its audit row.
- Revisions exposed through `revision::expose` (epoch-aware).
- Caller and audit actor fixed at composition.
- Code-only errors.
- Exhaustive matches with no wildcard arm.

**Integration constraints**
- `wl-application` may depend only on `backend-api` and `domain`.
- SQLite stays in `persistence` and `authorization`.
- The policy store stays in DELETE journal mode and out of backups.
- `DatasetService`, `BackupService` and `RestoreService` have no `AccessGate`. Do not expose them to external callers without adding one.
- New audit actions need an `AuditAction` variant and a category.
- `docs/traceability` cites test names and CI checks it, so do not rename cited tests without updating the matrix.

**Blocking tech debt**
- C1 and I5 first.
- Then I1 and I6 before CLI business commands.
- I7 before any `Confirm` operation.

**Open questions for the owner**
- Does M3 add any MCP business tools, or are the MCP combinations proved at backend level only?
- Which M3 operations are CLI `Confirm` (price lists and units, project or job cancel, client archive)?
- Are the AUTH-01 schema gaps closed in M3 or later?

**Test coverage baseline:** see "Test coverage" above.
