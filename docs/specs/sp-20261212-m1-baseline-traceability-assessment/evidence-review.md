# M1 assessment: tests, CI and validation evidence

Date 2026-12-12. HEAD `7162af9`. Dirty files are `STATUS.yaml` and three shell scripts; no Rust, manifest or CI change.

## Verdicts (strict: a partial proof is not a pass)

| Requirement | Verdict | Proof commit |
|---|---|---|
| FR-ARCH-03 | **FAIL** (requirement violated, check incomplete) | checker green at `e9e781f`, `dd84d51`, HEAD |
| FR-TEST-03 | **FAIL** (no matrix exists) | none |
| FR-BUILD-02 | **FAIL** (VC++ runtime not bundled) | installer built at `e9e781f`, `dd84d51` |
| FR-BUILD-03 | **NOT PROVEN** (local only, no revision, no portals) | unrecorded |
| FR-BUILD-01 | **PASS** (versioning clause by static inspection) | `e9e781f`, `b352bb3`, `dd84d51` |

## Findings, highest severity first

### Critical

**C1. `wl-application` depends on a database crate, contrary to FR-ARCH-03.**
`crates/application/Cargo.toml:7-9` and `crates/application/src/lib.rs:14-18` use `wl-persistence` (owner of `rusqlite`). `tests/check_architecture.py:15` allowlists that edge, so CI approves it. FR-ARCH-03 forbids domain and application dependencies on database crates.
Fix (later milestone, not M1): declare a repository trait in application or domain, implement it in `wl-persistence`, inject it from `wl-backend-local`; or have the owner amend FR-ARCH-03. M1 must record FAIL either way.

**C2. The boundary check does not enforce transport, UI or platform bans.**
`tests/check_architecture.py:45-52` compares only workspace-internal edges and four SQLite package names. Demonstrated today: with `eframe`, `rmcp`, `tokio` and `directories` injected into `wl-domain` metadata (in memory, no file changed), it printed "boundaries verified for 15 workspace packages". "CI fails on a dependency-direction violation" is therefore unproven for third-party crates.
Fix: add an external-dependency allowlist, e.g. `EXTERNAL = {"wl-domain": {"serde"}, ...}` for domain, application and backend-api, rejecting any other non-dev dependency, plus a negative test feeding bad metadata. Today `wl-domain` declares only `serde`.

**C3. FR-BUILD-02 is not met.** `packaging/windows/wordlegger.iss:18-22` ships four executables and no Visual C++ runtime, although `docs/PHASE-0-VALIDATION.md:62` shows all import `VCRUNTIME140.dll`. A search of `packaging`, `.cargo`, `.github`, `scripts` and `Cargo.toml` found no `vcredist` or `crt-static`. Phase 0 accepted this as a limitation; acceptance is not coverage.
Fix: bundle `vc_redist.x64.exe` with a `[Run]` step that keeps the no-admin rule (that redistributable normally elevates), or app-local DLLs, or `-C target-feature=+crt-static` for the MSVC target; then test on a machine without the runtime.

### Important

**I1. Local Phase 0 evidence has no commit.** `docs/PHASE-0-VALIDATION.md:49-68`: the only commits named are `9c91562` (bootstrap, lines 21) and `e9e781f` (CI, line 66). Linux, Wine, MSVC, Flatpak and manual rows cannot be tied to a revision. Fix: in the matrix write `commit: unrecorded` and do not count them as PASS unless CI or a rerun backs them.

**I2. A documented CI job does not exist.** `docs/PHASE-0-VALIDATION.md:66` and `STATUS.yaml` next-steps cite an optional cargo-xwin job gated on `WORDLEGGER_MSVC_SDK_LICENSE_ACCEPTED`. `ci.yml` has only `native`, at HEAD and `e9e781f`; `git log -S` over `.github` finds no such string. Fix: correct both statements; MSVC cross-build (v0.18 BUILD-01) has local evidence only.

**I3. CI never runs on push.** `.github/workflows/ci.yml:3-5` triggers on `pull_request` and `workflow_dispatch`, so `docs/PHASE-0-VALIDATION.md:74` ("whenever the branch is pushed") is wrong. HEAD has no `CI` run of its own; `dd84d51` (identical tree, empty `git diff`) does. Fix: add `push: {branches: [main, bootstrap/walking-skeleton]}`.

**I4. "58 test entries" overstates product coverage.** `child_operation` (`crates/backend-local/src/process_tests.rs:58`) returns at once without its env var, and `locates_cli_when_cargo_embeds_an_unusable_host_path` (`apps/cli/tests/cli_process.rs:93`) tests the harness. 56 entries exercise product code. Fix: the matrix must not map requirements to either.

**I5. Admin API exposure is unchecked.** v0.18 ARCH-07 requires CI to cover transitive exposure of administrative APIs. CLI and MCP link `wl-backend-local`, which also provides `GuiBackend`; `check_architecture.py` allows that edge and checks no symbols. Fix: mark ARCH-07 partial; later split or feature-gate the policy-admin composition.

### Suggestion

- `docs/PHASE-0-VALIDATION.md:72` says native Windows idle "has not been measured"; line 61 reports an owner observation. Reword line 72 to "not instrumented".
- `container/common` is not initialised here (`git submodule status` shows `-`), so local container lint fails. Run `git submodule update --init` before using it as evidence.
- GUI tests `apps/gui/src/main.rs:755-796` check enum ranks, strings and backend selection, not GUI behaviour; do not map UX or accessibility requirements to them.

## Test inventory (58 entries; `cargo test -- --list` agrees)

| File | n | Tests (abbreviated) | Proves |
|---|---|---|---|
| `crates/domain/src/lib.rs` | 1 | permission_matrix | Read/Write by three modes |
| `crates/platform/src/lib.rs` | 1 | profile_cannot_select_an_arbitrary_path | dev profile names cannot traverse |
| `crates/persistence/src/lib.rs` | 2 | concurrent_initialization_keeps_the_first_store; non_wal_store_is_refused | first-run race, WAL gate |
| `crates/authorization/src/lib.rs` | 8 | negative_revision, missing_row, extra_row, history_schema, missing_history, reinitializing, wal_store, concurrent_init | policy store fails closed, no repair |
| `crates/backend-local/src/lib.rs` | 8 | independent_policies (9 pairs), missing_policy, monotonic revision, stale ABA, guard blocks, guard releases, downgrade, corrupt store | authorization semantics |
| `crates/backend-local/src/process_tests.rs` | 4 | child_operation (no-op), restrictive ack waits, kill releases guard, restrictive timeout | cross-process ordering |
| `crates/documents/src/lib.rs` | 5 | schema version, label bound, unknown fields, PDF envelope, reject before spawn | worker protocol validation |
| `apps/render-worker/src/main.rs` | 5 | label compiled, well-formed PDF, outside files denied, incompatible request, label changes bytes | fixed template render, virtual files |
| `apps/render-worker/tests/boundary.rs` | 7 | shared client, label, malformed, schema, unknown field, oversized, client reject | subprocess boundary |
| `apps/cli/tests/cli_process.rs` | 5 | help/version, harness fallback, corrupt policy, stderr errors, live policy and revision | CLI exit and stream contract |
| `apps/mcp/tests/stdio_protocol.rs` | 8 | disabled/unreadable startup, read-only, extra args, runtime modes, disable ends session, revision/narrow input, clean close | real stdio MCP policy |
| `apps/gui/src/main.rs` | 4 | bilingual messages, error mapping, mode rank, Vulkan requested | unit helpers only |

No tests: `application`, `backend-api`, `backup`, `design-system`, `migration`. No coverage, property, conformance, fixture, i18n or accessibility suite. `scripts/msvc-smoke` holds two probe binaries, not product tests.

## CI jobs

| Workflow / job | Does | Does not |
|---|---|---|
| `ci.yml` `native` ubuntu-24.04 | fmt, check, clippy `-D warnings`, test, arch check, debug and release build, four binaries, upload | Flatpak, shellcheck, actionlint, cargo audit, MSVC cross |
| `ci.yml` `native` windows-2022 | same gates, release build, four `.exe`, Inno Setup installer, upload | install/upgrade/uninstall test, runtime bundling, checksums, test result upload |
| `container.yml` `build-test-publish` | lint scripts, build image, smoke tests, bootstrap twice, offline full gates, publish | product packaging; MSVC SDK never downloaded |

Hosted results read with `gh run view`/`list`: `47718996855` (`e9e781f`) success; `47723808212` (`b352bb3`) success; `48725709156` (`dd84d51`) success, both matrix jobs including installer build; `48735505958` (container, `7162af9`) success. No Wine job exists.

## Phase 0 coverage detail

| Requirement | Actually proven (command, result) | Not proven |
|---|---|---|
| FR-BUILD-01 | Hosted `cargo build --workspace --release --locked` on Linux and Windows: success at `e9e781f`, `b352bb3`, `dd84d51`. All four apps use `version.workspace = true` (checked today). | No test asserts matching versions; only CLI `--version` was observed. |
| FR-BUILD-02 | CI `ISCC ... wordlegger.iss` succeeds; `PrivilegesRequired=lowest`; per-user install, run, uninstall under Wine (hosted installer) and by owner on Windows 11 (manual). | Runtime bundling (C3). No upgrade. No test that business data survives uninstall. Windows 11 commit and checksum unrecorded. |
| FR-BUILD-03 | `./scripts/package.sh flatpak`, `flatpak build-bundle`, isolated install: pass, narrow permissions (local). | Revision, so "matching revision"; portal integration; CI reproduction; update path. |
| FR-TEST-03 | Commands and counts for some gates; `STATUS.yaml` lists areas. | No requirement-to-test mapping. Flatpak, installer and GUI rows are partly prose without exact commands. |
| FR-ARCH-03 | `python3 tests/check_architecture.py`: internal edges equal the allowlist; SQLite direct dependencies confined to two crates. | C1, C2; transitive dependencies; negative test. |

## Acceptance IDs in v0.18

122 unique table rows match `^\|\s*([A-Z0-9]+(-[A-Z]+)?-T\d+[A-Z]?)\s*\|`, no duplicates:

| Family | n | Family | n | Family | n |
|---|---|---|---|---|---|
| FIN-T (01-09B, incl. 04B, 05B, 09A) | 12 | ACCESS-T01-10 | 10 | CAP-T01-04 | 4 |
| FIN-FX-T01-20 | 20 | MCP-T01-04 | 4 | PROP-T01-06 | 6 |
| TPL-T01-16 | 16 | CLI-T01-03 | 3 | WF-T01-03 | 3 |
| SEC-T00-06 | 7 | AUTH-T01-08 | 8 | FILE-T01-03 | 3 |
| BAK-T01-11 | 11 | SVC-T01-09 | 9 | OTHER-T01-04 | 4 |
| | | | | DIST-T01-02 | 2 |

Post-MVP: SVC-T01-09 and SEC-T01-06 (15), leaving 107 MVP rows. `I18N-05` (v0.18 line 82) is an acceptance test without a `-T` ID: add it explicitly (108 MVP, 123 total). `TEST-01..06` are requirements, not test IDs. FIN-T rows record observed TO3000 behaviour; FIN-T09B (delete and reuse number) conflicts with FR-FIN-02 and must be marked legacy evidence, not a target.

The LP spec has 116 FR and 11 NFR rows (127).

## Verification commands in this environment (container)

| Command | Result today |
|---|---|
| `python3 tests/check_architecture.py` | exit 0, "verified for 15 workspace packages" (see C1, C2) |
| `cargo test --workspace --locked` | exit 0, 58 passed, 0 failed, 0 ignored (includes I4) |
| `cargo fmt --all -- --check` | exit 0 |
| `shellcheck -x scripts/*.sh` | exit 0 (0.9.0) |
| `shellcheck -x --source-path=container/common container/*.sh` | exit 1, SC2034/SC1091; submodule not initialised |

Present, not run: clippy 0.1.100, cargo-xwin 0.23.1, wine, xvfb-run, vulkaninfo, qpdf, flatpak-builder (`vendor/` absent), gh. Missing: actionlint, cargo-audit, ISCC. An SDK licence marker already exists; nothing was accepted or installed here.

## Spec Inputs

1. Matrix key set: 116 FR + 11 NFR + 122 `-T` IDs + `I18N-05`. One row per ID; ranges expanded, never written as `T01-09`.
2. Columns: ID, scope (MVP, post-MVP, legacy evidence), milestone, test type (automated, manual), test reference, status (`PASS`, `PARTIAL`, `FAIL`, `PLANNED`), command, result, commit, environment.
3. Completeness check (small Python script, run in CI): extract IDs from both specs by the row regexes above (FR/NFR: `^\| ((FR-[A-Z0-9]+|NFR)-\d+) \|`); require set equality with matrix IDs and no duplicates; assert non-zero expected counts so a broken regex cannot pass; require milestone and test reference on every row; `PASS` requires command, result and commit; automated references marked existing must appear in `cargo test --workspace --locked -- --list`.
4. MC-03 statuses: FR-BUILD-01 PASS, FR-BUILD-02 FAIL, FR-BUILD-03 PARTIAL, FR-TEST-03 FAIL until the matrix and its check are merged, FR-ARCH-03 FAIL.
5. Owner decision needed: refactor `application` to a repository port, or amend FR-ARCH-03 (C1). Assign the fix, C2 and C3 to a milestone; LP section 1.1 currently overstates "CI-enforced dependency directions".
6. Do not cite Phase 0 local rows as passes without a rerun at a recorded commit (I1).
7. NFR-07 and NFR-05/11 (in the M1 brief): Phase 0 covers only parts (no property tests; dynamic labels unannounced; licence inventory and SBOM absent). Mark PARTIAL or PLANNED.
