# M6 run log

Evidence for the M6 phases. Each entry records the command, the git commit, the environment and the result. Nothing is recorded as PASS without the run; a command that was not run says `not run` and why.

## TASK-29 — Exit run for the capability and proposals phase

- Date: 2026-12-16
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (124 changed or untracked paths at the start of the run; the M6 work is not committed)
- Environment: development container, Linux 7.3.8-300.fc45.x86_64; rustc 1.100.0 (0ef1bc386 2026-11-09); cargo 1.100.0 (3acc79c0c 2026-11-05); Python 3 from the container; no Windows, macOS, packaged-build or CI run
- Scope: native Linux only. Packaged, Windows, macOS and CI-only gates are not covered by this run and stay PARTIAL.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | PASS: no diff, so `cargo fmt --all` was not needed |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS: finished with no warnings (build artefacts were already fresh) |
| 3 | `cargo test --workspace --locked` | exit 101 | FAIL: stops at the first failing binary, `wl-backend-local --lib`: 213 passed, 6 failed, 1 ignored (see blockers B1 and B2) |
| 4 | `python3 tests/check_architecture.py` | exit 1 | FAIL: `wl-application: third-party dependencies outside the allowlist: ['serde_json']`; `crates/application/src/proposals/codec.rs:80: f64 in an exact-arithmetic crate` (blocker B3) |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" (it runs `cargo test --workspace --locked -- --list` itself). It does not read this file |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 148 run, 3 failures (blockers B3 and B4) |

### Supplementary run (not one of the six)

`cargo test --workspace --locked --no-fail-fast`, same commit and environment: exit 101, 2402 passed, 13 failed, 9 ignored across all binaries. It lists every failure that command 3 hides behind the first failing binary. The 13 failures:

- `wl-backend-local --lib`: 6 (B1, B2 below)
- `wl-backend-local --test m5_mc01`: `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` (B5)
- `wl-backend-local --test recovery`: `a_published_encrypted_archive_recovers_with_the_guide` (B5)
- `wordlegger` (GUI bin): `messages::tests::every_field_code_has_a_bilingual_name` (B6)
- `wordlegger-cli` (bin): `commands::tests::a_regeneration_takes_the_archive_format_and_its_key`, `commands::tests::each_document_and_template_read_calls_its_method` (B7)

### Blockers (recorded and escalated, not fixed: outside TASK-29 scope)

- B1. Stale tests after TASK-15 (demo.* hidden from MCP). `composition_tests::an_absent_store_is_never_created_by_any_interface`, `a_zero_length_store_is_never_modified_by_any_interface`, `an_unadopted_legacy_store_is_refused_and_left_alone` (`crates/backend-local/src/composition_tests.rs`, `refusals()` calls `read_demo`/`increment_demo` on the MCP backend, which now answers AccessDenied before the store state) and `tests::independent_policies_and_revocation` (`crates/backend-local/src/lib.rs:499`, same cause). Owner: TASK-15 / backend-local tests.
- B2. `process_tests::a_restrictive_policy_change_commits_during_a_slow_migration` (expects Busy, gets AccessDenied) and `process_tests::restrictive_acknowledgement_waits_for_an_external_mutation_in_another_process` (child gets AccessDenied at `process_tests.rs:190`): same root cause as B1 (they use the demo operations through an external interface). Owner as B1.
- B3. `wl-application` uses `serde_json` (added with TASK-11/12 for canonical proposal JSON) which is not in the `tests/check_architecture.py` allowlist, and `crates/application/src/proposals/codec.rs:80` names `is_f64()`, which the exact-arithmetic scan reads as an `f64` use (the code rejects floats; the scan is textual). Needs an owner decision: allow `serde_json` for `wl-application` and exempt that line, or move the codec. Fails command 4 and `test_current_dependencies_pass` and `test_current_sources_pass` of command 6.
- B4. `tests.test_package_sources.test_build_inputs_are_staged` fails because files that sources include are untracked: `crates/persistence/migrations/0007_m6.sql`, `locales/en/LC_MESSAGES/fragments/proposals.po`, `locales/it/LC_MESSAGES/fragments/proposals.po` (and `locales/fragments/proposals.pot`). It clears when the owner stages or commits them; nothing was staged here (owner decision: no commit).
- B5. Environment, not code: `typst` CLI is missing (`WL_ALLOW_MISSING_TYPST` unset) and neither `age` nor `rage` is installed in this container. Both tests fail by design when the independent tool is absent; they are not evidenced here and stay PARTIAL (run in CI where the tools are installed).
- B6. `apps/gui/src/messages.rs:593` `every_field_code_has_a_bilingual_name`: the Italian and English names of `field.proposal.kind` are equal. A missing or untranslated string in the proposal fragments (`locales/*/LC_MESSAGES/fragments/proposals.po`); AGENTS.md requires equivalent Italian and English strings. Owner: the GUI proposal tasks.
- B7. `apps/cli/src/commands/mod.rs:334` (mock backend): "nothing is queued on the mock" (4 queued, 10 expected) in `a_regeneration_takes_the_archive_format_and_its_key` and `each_document_and_template_read_calls_its_method`. The mock-call accounting of those tests no longer matches the CLI command set (TASK-16/TASK-28 area). Owner to decide whether the tests or the mock queue is wrong.

Run-log checker used for this section: a scratch script (outside the repository) asserts that the section lists all six commands, each with an exit code or `not run: <reason>`. `python3 tests/check_traceability.py` does not parse this file; it passed (command 5) with the file present.

## TASK-43 — Exit run for the executor and grid phase

- Date: 2026-12-16
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (267 changed or untracked paths at the end of the run; the M6 work is not committed). The SHA is the base commit of that tree, not the tree measured.
- Environment: development container, Linux 7.3.8-300.fc45.x86_64, 16 CPUs, load about 2.3 during the run; rustc 1.100.0; cargo 1.100.0; Python 3 from the container; no Windows, macOS, packaged-build or CI run. Other agents edited the tree while the run was in progress.
- Scope: native Linux only. Packaged, Windows, macOS and CI-only gates are not covered and stay PARTIAL.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 1, then exit 0 after `cargo fmt --all` | First run: FAIL, diffs in `crates/application/tests/support/unused_ports.rs` and `crates/backend-local/src/lib.rs` (two places). `cargo fmt --all` applied (formatting only; allowed by TASK-43 scope), re-run exit 0: PASS. The other commands ran on the tree before the whitespace-only change |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS, no warnings |
| 3 | `cargo test --workspace --locked` | exit 101 | FAIL: stops at the first failing binary, `wl-backend-local --test conformance`: `paging_and_cursor_errors_conform` failed (see B8). The binaries before it passed: 757 passed, 2 failed (the same test reported by libtest and by cargo), 2 ignored |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS: "Production dependency and source boundaries verified for 17 workspace packages" (B3 of TASK-29 is cleared) |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 149 run, 1 failure: `test_build_inputs_are_staged` (B4: untracked `0007_m6.sql`, `fragments/proposals.po` and `fragments/grid.po` for en and it) |

### Supplementary runs (not among the six)

- `cargo test --workspace --locked --no-fail-fast`: exit 101, 2578 passed, 5 failed, 11 ignored across all binaries (3 targets failed). The failures: `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` and `a_published_encrypted_archive_recovers_with_the_guide` (B5, environment: no typst CLI, no age or rage; each is reported twice in the raw count because libtest and cargo both print it); `wordlegger-cli --test finance` `an_empty_list_is_an_object_with_no_rows` (B9). `paging_and_cursor_errors_conform` passed in this run (see B8: it is intermittent). The mode_matrix binary passed (about 11 min).
- 100k-row grid model test: `cargo test -p wordlegger --locked fr_ux_02_view_a_first_page_of_a_100k_result`, exit 0, 1 passed in 0.05 s (`widgets::grid::view_tests::fr_ux_02_view_a_first_page_of_a_100k_result_draws_the_visible_rows_only`: a first page of a 100000-row result draws the visible rows only). It is a model test of the windowing, not a frame-rate or scroll measurement. Native perf PARTIAL (native-perf job): no frame-rate, sort, UI-thread-block or idle-CPU measurement on a real display was made here.

### 500-job batch preview row (NFR-01)

500-job batch preview: PASS on native Linux, release build, backend path (`GuiBackend::preview_invoice_batch`).

- Command: `WORDLEGGER_GIT_SHA=f8f29d5 cargo test -p wl-backend-local --release --locked --test nfr01_m6_batch -- --ignored --nocapture`, exit 0, 1 passed.
- Measured: 500 jobs to invoice, 20 runs, p95 = 73.28 ms against a 2 s budget; the preview digest matched the oracle (369 drafts, `0x8507b9b585f07ac1`).
- Commit and environment: the commit above plus the uncommitted tree; the container described above (16 CPUs, load about 2.3, i7-class host, WAL SQLite on the build disk, synthetic 500-client, 10000-job dataset, seed 20261216).
- Earlier row: the GUI batch preview with 500 job names took 3.70 s (a FAIL recorded in plan section 6). That figure did not reproduce at the backend (TASK-32: nfr01_m4 p95 82 ms) and is not reproduced now. This run measures the backend call, not the GUI path with a real display, so the GUI figure is not re-proven: it stays a PARTIAL for the GUI frame path (native-perf job).

### Blockers (recorded and escalated, not fixed: outside TASK-43 scope)

- B3 (TASK-29): cleared; `tests/check_architecture.py` passes. B1, B2, B6 and B7 (TASK-29) no longer fail in the full run.
- B4: still open. Untracked files must be staged by the owner (index-only `git add`, no commit) at the final verification wave.
- B5: still open, environment: typst CLI, age and rage are not installed in this container; the two tests are not evidenced here and run in CI.
- B8 (new): `wl-backend-local --test conformance` `paging_and_cursor_errors_conform` is intermittent: failed once in the six-command run and in 3 of 4 isolated reruns (`cargo test -p wl-backend-local --locked --test conformance paging_and_cursor_errors_conform`), passed in the other runs. The failing assertion is `crates/backend-local/tests/conformance.rs:248` `paging()`, `job_pages`: left `[["C","A"],["B"]]` or `[["B","C"],["A"]]` or `[["C","B"],["A"]]`, right `[["A","B"],["C"]]`. The default job list order varies between runs while the test expects creation order; `crates/persistence/src/repo/work.rs` orders by `created_at, id` in older queries, so a tie on `created_at` or a different default sort in the new keyset list (TASK-36/37 area, uncommitted) would leave the order to the random id. Flaky is broken: owner to decide whether the default sort needs a deterministic tie-break or the test must create distinguishable sort keys. Not fixed here.
- B9 (new): `apps/cli/tests/finance.rs:273` `an_empty_list_is_an_object_with_no_rows`: left `{"rows":[],"next":null,"total":0}`, right `{"rows":[],"next":null}`. The CLI list output now carries `total` (Page.total is Some in local lists since TASK-36) and the test expectation is stale, or the output change is unintended. Owner: apps/cli (TASK-16/TASK-36 area) to decide.

Run-log checker used for this section: a scratch script (outside the repository) asserts that the section lists the six commands, each with an exit code or `not run: <reason>`, the `native perf PARTIAL (native-perf job)` text and the batch-preview row with PASS or FAIL. It failed before this section existed (no TASK-43 section). `python3 tests/check_traceability.py` does not parse this file.

## TASK-53 — Exit run for the UX and i18n phase

- Date: 2026-12-16
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (308 changed or untracked paths when the run ended; the M6 work is not committed). The SHA is the base commit of that tree, not the tree measured.
- Environment: development container, Linux 7.3.8-300.fc45.x86_64, 16 CPUs, load about 2.5 to 3 during the run; GNU gettext 0.21 (`msgfmt`); Python 3 from the container; no Windows, macOS, packaged-build or CI run. Other agents edited the tree while the run was in progress.
- Scope: native Linux only. Packaged, Windows, macOS, native accessibility and CI-only gates are not covered and stay PARTIAL.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 1, then exit 0 after `cargo fmt --all` | First run: FAIL, diffs in `apps/gui/src/worker.rs` (two places) and `crates/backend-api/src/lib.rs`. `cargo fmt --all` applied (formatting only; allowed by TASK-53 scope), re-run exit 0 (also exit 0 at the end of the run): PASS. Commands 2 to 7 ran on the tree before this whitespace-only change |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS, no warnings (16 s, incremental) |
| 3 | `cargo test --workspace --locked --no-fail-fast` | exit 101 | FAIL: summed libtest result lines 2617 passed, 4 failed (2 distinct tests, each printed by the libtest binary and by the wrapper process), 11 ignored; 2 targets failed: `wl-backend-local --test m5_mc01` `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` and `wl-backend-local --test recovery` `a_published_encrypted_archive_recovers_with_the_guide` (B5, environment). Run with `--no-fail-fast` so that every binary runs (plain `cargo test --workspace --locked` stops at the first failing binary); about 31 min including the mode_matrix binary |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS: "Production dependency and source boundaries verified for 17 workspace packages" (includes the AD-35 sentence rule of TASK-48) |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 159 run, 1 failure: `test_build_inputs_are_staged` (B4: six entries of untracked inputs, the first being `apps/gui/src/i18n/mod.rs needs locales/it/LC_MESSAGES/fragments/proposals.po`; untracked files that the package sources include) |
| 7 | `python3 tests/check_catalogs.py` | exit 0 | PASS: catalog gate PASS; 20 fragments, 63 files, 2326 contexts, 14 plural, 2274 used in code, 1 dynamic prefix, 0 findings; 18 Italian msgstr equal to the English msgid are listed for review; "native Italian review: pending" |
| 8 | `msgfmt --check -o /dev/null <file>` over every `.po` and `.pot` under `locales/` (63 files) | exit 0 for each of the 63 files | PASS: 63 files, 0 failures (a shell loop; the loop was run before the result was written here) |

The seven commands of the task are rows 1 to 7 (rows 1 to 6 are the six exit commands); row 8 is the `msgfmt --check` run over every catalog.

### PARTIAL gates (not run here)

- Native screen reader (Orca, NVDA, Narrator) walk: not run: native-a11y job. The headless AccessKit audits of TASK-52 ran inside command 3; they are not a screen-reader run.
- 200 % scaling and large-text layout on a real display: not run: native-a11y job.
- Native Windows accessibility (UI Automation) run: not run: native-a11y job.
- Native Italian review of the catalogs: pending (owner item; the 'job' term is inconsistent across catalogs: incarico, commessa, lavoro).
- Native perf (frame rate, sort, UI-thread block, idle CPU on a real display): not run: native-perf job.

### Blockers (recorded and escalated, not fixed: outside TASK-53 scope)

- B4: still open. Untracked files (`crates/persistence/migrations/0007_m6.sql` and the fragment catalogs that the package sources include) must be staged by the owner (index-only `git add`, no commit) at the final verification wave.
- B5: still open, environment: `typst` CLI, `age` and `rage` are not installed in this container (`which` finds none); the two tests fail by design when the independent tool is absent and run in CI.
- B8 and B9 of TASK-43 did not recur in this run: `paging_and_cursor_errors_conform` and `an_empty_list_is_an_object_with_no_rows` passed in the full run (one run each; B8 was intermittent, so one pass is not proof).
- The phase exit is NOT met on commands 3 and 6 until B4 is staged and B5 is run where typst and age exist (CI).

Run-log checker used for this section: a scratch script (outside the repository) asserts that the section lists the seven commands and the msgfmt run, each with an exit code or `not run: <reason>`, and names the `native-a11y job` and `native-perf job` PARTIAL gates. It failed before this section existed (no TASK-53 section). `python3 tests/check_traceability.py` does not parse this file.

## TASK-90 — Exit run for the ancillary services phase

- Date: 2026-12-16
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (401 changed or untracked paths when the run ended; the M6 work is not committed). The SHA is the base commit of that tree, not the tree measured.
- Environment: development container, Linux 7.3.8-300.fc45.x86_64, 16 CPUs, load average about 3.5 during the run (other agents edited and built in the same tree); rustc 1.100.0; GNU gettext (`msgfmt`); Python 3 from the container; `unshare -n` refused (Operation not permitted) but `unshare -rn` allowed; no `typst`, `age` or `rage`; no Windows, macOS, Flatpak, packaged-build or CI run.
- Scope: native Linux only. Packaged, Windows, Flatpak, native accessibility, native performance and CI-only gates are not covered and stay PARTIAL.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | PASS, no diff (no `cargo fmt --all` was needed) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS. Two Cargo manifest warnings (not clippy lints, not denied): `wl-migration` declares unused dependencies `wl-application` and `wl-tabular` (crates/migration/Cargo.toml); the crate is still a stub |
| 3 | `cargo test --workspace --locked --no-fail-fast` | exit 101 | FAIL: summed libtest result lines 2994 passed, 12 ignored, 12 failure entries (5 distinct tests; libtest and cargo each print some). Four targets failed. Environment (B5): `wl-backend-local --test m5_mc01` `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` and `--test recovery` `a_published_encrypted_archive_recovers_with_the_guide` (no typst, age or rage here; run in CI). New, genuine (B10, B11), re-run alone and reproduced: `wl-backend-local --lib` `business::ancillary_tests::every_ancillary_family_is_unsupported_for_the_owner` and `business::ancillary_tests::the_owner_only_ancillary_traits_are_unsupported_on_the_gui_backend` (left `Err(BusinessRootUnavailable)`, right `Err(Unsupported)`, crates/backend-local/src/business/mod.rs lines 1165 and 1178); `wl-persistence --test records` `no_source_file_sums_in_sql` (crates/persistence/src/repo/reminders.rs line 319 uses SQL `SUM(`). B8 and B9 of TASK-43 did not recur. About 33 min including the mode_matrix binary |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS: "Production dependency and source boundaries verified for 18 workspace packages" |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" (its own cargo test --no-run preamble printed no error) |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 182 run, 1 failure: `test_build_inputs_are_staged` (B4: 20 untracked inputs that the package sources include, the first being `apps/gui/src/i18n/mod.rs` needing `locales/it/LC_MESSAGES/fragments/proposals.po`) |
| 7 | `python3 tests/check_catalogs.py` | exit 0 | PASS: catalog gate PASS; 27 fragments, 84 files, 2693 contexts, 19 plural, 2626 used in code, 2 dynamic prefixes, 0 findings; 28 Italian msgstr equal to the English msgid listed for review; "native Italian review: pending" |
| 8 | `msgfmt --check -o /dev/null <file>` over every `.po` and `.pot` under `locales/` (shell loop) | exit 0 for each of the 84 files | PASS: 84 files, 0 failures (the loop printed warnings "header field 'Language' still has the initial default value" for the `.pot` templates only; those are warnings, not failures) |
| 9 | `python3 -m unittest -v tests.test_check_architecture.FrArch05OfflineSession.test_fr_arch_05_offline_session` | exit 0 | PASS in this container: the test used `unshare -rn` (plain `unshare -n` is refused), saw only the loopback interface and ran the `m6_proposals` and `m6_views` test binaries with `--test-threads=1` inside the network-less namespace, both passing (NFR-M6-16, scripted local-backend session). The `strace -f -e trace=network` CI session is not run: not run: offline job |
| 10 | `cargo test -p wl-backend-local --release --locked --test m6_search -- --ignored --nocapture nfr_m6_03_search_p95` | exit 0 | PASS: 1 passed; `records=100000 queries=200 p50=5.74ms p95=178.28ms max=182.02ms budget=300ms cores=4 os=linux` (NFR-M6-03 search budget 300 ms p95). Release profile, native Linux, synthetic index, loaded host |
| 11 | `cargo test -p wl-backend-local --release --locked --test m6_list_query_jobs -- --ignored --nocapture nfr_m6_03_job_first_page_100k` | exit 0 | PASS: 1 passed in 144 s; first page of 100 over 100000 synthetic jobs, p95 over 10 runs: default 198.78 ms, amount desc 42.95 ms, name asc 46.43 ms, client group 94.42 ms, search "job" 52.78 ms (the search row reports total=Some(0)). Backend path only; the grid frame path is not measured |
| 12 | release-profile dry run of a 100k-row synthetic CSV (NFR-M6-03, 60 s) | not run: no such test exists yet | The plan assigns `fr_mig_02_dry_run` and its 100k-row timing to the migration task (plan line 3757, TASK-92 set); `crates/migration` is a stub. Not invented here. Nothing is claimed for this budget |

### PARTIAL gates (not run here)

- Windows desktop notification: not run: windows-installer job.
- Flatpak desktop notification: not run: flatpak job.
- Native timing (frame rate, sort, UI-thread block, idle CPU on a real display; Windows and Flatpak timing): not run: native-perf job.
- Offline `strace -f -e trace=network` session of the packaged app: not run: offline job (row 9 is the in-container `unshare -rn` guard only).
- Native screen reader and 200 % scaling: not run: native-a11y job.
- Native Italian review of the catalogs: pending (open owner item: the term for 'job' is incarico, commessa or lavoro depending on the catalog).

### Declared-equals-offered and the CLI `pending_w4` module

`apps/cli/src/commands/pending_w4/mod.rs` contains only its header comment. The test `the_declared_operations_are_those_the_registry_offers_the_cli` in `apps/cli/src/commands/mod.rs` no longer lists any `pending_w4` constant, so the module and its `#[cfg(test)] mod pending_w4;` line (line 38 to 39) can be deleted. Not deleted here: out of the TASK-90 scope.

### Blockers (recorded and escalated, not fixed: outside TASK-90 scope)

- B4: still open (staging of untracked inputs; index-only `git add` by the owner).
- B5: still open, environment (typst, age, rage absent); run in CI.
- B10 (new): `wl-backend-local` `business::ancillary_tests` two tests expect `Unsupported` from the GUI backend for the owner-only ancillary traits and families; they now get `BusinessRootUnavailable` (the call reaches the store of a profile with no business root). Either the composed behaviour legitimately changed (TASK-73 to TASK-76 area) and the test expectation is stale, or the error mapping regressed. Owner of the ancillary composition to decide.
- B11 (new): `wl-persistence` `no_source_file_sums_in_sql` fails on the untracked `crates/persistence/src/repo/reminders.rs:319`, which uses `SELECT SUM(l.amount_minor)`. The guard exists to keep money arithmetic out of SQL (AGENTS.md: exact decimal arithmetic). Owner of the reminder repository to decide (compute in Rust, or justify and allowlist the guard).
- The phase exit is NOT met on commands 3 and 6; the timing budgets of rows 10 and 11 are met in the native release runs, row 12 is open.

Run-log checker used for this section: a scratch script (outside the repository) asserts that the section lists the seven exit commands, the msgfmt run, the offline session, the search timing and the dry-run row, each with an exit code or `not run: <reason>`, no PASS beside a `not run`, and the `native-perf job` PARTIAL gate. It failed before this section existed (no TASK-90 section). `python3 tests/check_traceability.py` does not parse this file.

### TASK-90 follow-up — B10 and B11 resolved (orchestrator, 2026-12-16)

Unplanned fix tasks after the Phase D exit run; commands re-run by the orchestrator in the same uncommitted tree (base commit f8f29d5):

| Fix | Command | Result |
|---|---|---|
| FIX-09 (SystemTime in apps/gui time model) | `python3 tests/check_architecture.py`; `cargo test --locked -p wordlegger --bins time` | exit 0; 18 passed |
| FIX-10 (MCP ancillary arms were UNSUPPORTED) | `cargo test --locked -p wordlegger-mcp` | all passed (15, 7, 5, 18) |
| FIX-11 / B10 (stale Unsupported expectations; empty CLI pending_w4 module removed) | `cargo test --locked -p wl-backend-local --lib`; `cargo test --locked -p wordlegger-cli` | 238 passed, 1 ignored; CLI all passed |
| FIX-12 / B11 (SQL SUM on money in reminders.rs moved to Rust checked totalling) | `cargo test --locked -p wl-persistence` | all passed incl. `no_source_file_sums_in_sql` |
| all | `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `python3 tests/check_architecture.py` | exit 0 each |

A full `cargo test --workspace --no-fail-fast` re-run is deferred to the final verification wave (TASK-... Wave 36). Remaining open from this phase: B4 (untracked inputs), B5 (typst, age, rage absent: environment, CI only), the 100k-row CSV dry-run timing (row 12: no test exists until the migration engine lands).


## TASK-103 — Exit run for the TO3000 import phase

- Date: 2026-12-17
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (439 changed or untracked paths when the run ended; the M6 work is not committed). The SHA is the base commit of that tree, not the tree measured.
- Environment: development container, Linux 7.3.8-300.fc45.x86_64, 16 CPUs, load average about 3 during the run (other agents were idle or editing elsewhere); rustc 1.100.0; GNU gettext (`msgfmt`); Python 3 from the container; plain `unshare -n` refused but `unshare -rn` allowed; no `typst`, `age` or `rage`; no Windows, macOS, Flatpak, packaged-build or CI run.
- Scope: native Linux only, synthetic fixtures only. No real 5D data was read or measured. Packaged, Windows, Flatpak, native accessibility, native performance and CI-only gates are not covered and stay PARTIAL.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | PASS, no diff (no `cargo fmt --all` was needed) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS |
| 3 | `cargo test --workspace --locked --no-fail-fast` | exit 101 | FAIL: summed libtest result lines 3117 passed, 14 ignored, 5 failed in 454 result lines; 3 distinct failing tests in 3 targets. Environment (B5, unchanged): `wl-backend-local --test m5_mc01` `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` and `--test recovery` `a_published_encrypted_archive_recovers_with_the_guide` (no typst, age or rage here; run in CI). New (B12), re-run alone twice and reproduced: `wordlegger --bin wordlegger` `features::migration::migration_tests::fr_mig_02_gui_signoff` (apps/gui/src/features/migration/migration_tests.rs line 291: after pressing `migration.signoff.accept` the mock backend saw 0 `migration_signoff` calls, expected 1). About 20 min wall clock for the run |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS: "Production dependency and source boundaries verified for 18 workspace packages" |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 182 run, 1 failure: `test_build_inputs_are_staged` (B4: 23 untracked inputs that the package sources include, the first being `apps/gui/src/i18n/mod.rs` needing `locales/it/LC_MESSAGES/fragments/proposals.po`) |
| 7 | `python3 tests/check_catalogs.py` | exit 0 | PASS: catalog gate PASS; 87 files, 2784 contexts, 0 findings; 33 Italian msgstr equal to the English msgid listed for review; native Italian review pending |
| 8 | `msgfmt --check -o /dev/null <file>` over every `.po` and `.pot` under `locales/` (shell loop) | exit 0 | PASS: 87 files, 0 failures |
| 9 | `python3 -m unittest -v tests.test_check_architecture.FrArch05OfflineSession.test_fr_arch_05_offline_session` | exit 0 | PASS in this container with `unshare -rn` (loopback only; m6_proposals and m6_views run inside). The `strace` CI session is listed under the PARTIAL gates |
| 10 | `cargo test -p wl-backend-local --release --locked --test m6_search -- --ignored --nocapture nfr_m6_03_search_p95` | exit 0 | PASS: 1 passed; `records=100000 queries=200 p50=5.58ms p95=169.89ms max=183.17ms budget=300ms cores=4 os=linux` |
| 11 | `cargo test -p wl-backend-local --release --locked --test m6_list_query_jobs -- --ignored --nocapture nfr_m6_03_job_first_page_100k` | exit 0 | PASS: 1 passed; first page of 100 over 100000 synthetic jobs, p95 over 10 runs: default 25.68 ms, amount desc 27.25 ms, name asc 29.14 ms, client group 76.42 ms, search "job" 46.18 ms. Backend path only; the grid frame path is not measured |
| 12 | `cargo test --release --locked -p wl-migration --test dry_run_scale -- --nocapture` | exit 0 | PASS (synthetic 100k-row CSV, NFR-M6-03): 2 passed; `dry run of 100000 rows: 86.290019ms, peak RSS Some(51140) KiB, input 5577820 bytes` against a 60 s budget and a 512 MiB RSS ceiling. Closes row 12 of the TASK-90 section |
| 13 | `cargo test --locked -p wl-migration` | exit 0 | PASS: 45 passed, 0 ignored (decode, mapping, dry run cases and fixture set, staging, error paths) |
| 14 | `cargo test --locked -p wl-backend-local --test m6_fin_fx_t06 --test m6_import --test m6_activation` | exit 0 | PASS: 23 passed, 1 ignored. The ignored test is `fr_mig_02_accept_through_the_gui_backend_activates_and_retains_the_prior_dataset` ("needs the imports::report composition of the staging task"); it is not counted as a pass |

### MC-04 evidence (synthetic fixtures only)

| Part | Evidence | Status |
|---|---|---|
| Dry run | Rows 12 and 13 (`dry_run_scale`, `dry_run_cases`, `dry_run_fixture_set`) over generated synthetic CSV and the committed synthetic TO3000 fixtures | PASS for the synthetic fixtures |
| Staging | Row 14 `m6_import` (stage end to end, retry, NULLs, changed source, external access) and row 13 `stage_fixtures` | PASS for the synthetic fixtures |
| Reconciliation and signoff | Row 14 `m6_activation` (never-staged run, stale report hash, reject, abandon) at backend level; GUI signoff test fails (row 3, B12); accept-through-GUI-backend test is ignored (row 14) | PARTIAL: not PASS until B12 is resolved and the ignored test runs |
| FIN-FX-T06 | Row 14 `m6_fin_fx_t06` (oracle is the hand-written entry; posted minor units kept; unknown base is never zero; per-currency posted totals equal the oracle) on staged synthetic data. Backup, restore and authorized export of an activated import are not among these four tests | PASS for staged synthetic data; the activated, backed-up and exported path is not evidenced here |
| Reconciliation against the sanitized real 5D dataset | Out of scope for M6 | not evidenced (M7) |

No statement in this section is about real 5D data.

### PARTIAL gates (not run here)

- Windows desktop notification: not run: windows-installer job.
- Flatpak desktop notification: not run: flatpak job.
- Native timing (frame rate, sort, UI-thread block, idle CPU on a real display; Windows and Flatpak timing): not run: native-perf job.
- Offline `strace -f -e trace=network` session of the packaged app: not run: offline job (row 9 is the in-container `unshare -rn` guard only).
- Native screen reader and 200 % scaling: not run: native-a11y job.
- Native Italian review of the catalogs: pending (open owner item: the term for 'job' is incarico, commessa or lavoro depending on the catalog).

### Blockers (recorded and escalated, not fixed: outside TASK-103 scope)

- B4: still open (23 untracked inputs; index-only `git add` by the owner).
- B5: still open, environment (typst, age, rage absent); run in CI.
- B12 (new): `fr_mig_02_gui_signoff` fails deterministically (2 of 2 solo re-runs): the accept press reaches no `migration_signoff` backend call. Either the GUI signoff wiring regressed after the test was written or the test's confirm step is stale; owner of the GUI migration screen (TASK-98 area) to decide.
- Ignored `fr_mig_02_accept_through_the_gui_backend_activates_and_retains_the_prior_dataset` still waits for the staging report composition; its un-ignoring is not part of this task.
- The phase exit is NOT met on commands 3 and 6.

Run-log checker used for this section: a scratch script (outside the repository) asserts that the section lists the exit commands, the msgfmt run, the offline session, the search, jobs and dry-run timings and the three backend test binaries, each row with an exit code or `not run: <reason>`, no PASS beside a `not run`, MC-04 qualified as synthetic, and the real-dataset part recorded `not evidenced (M7)`. It failed before this section existed.

### TASK-103 follow-up — B12 and the ignored accept test resolved (orchestrator, 2026-12-17)

FIX-13 (rust-engineer): B12 was a stale mock fixture in apps/gui (the mock refused the unregistered run id before recording the call), not a GUI wiring regression; the ignored backend test's fixture hand-staged a made-up digest, so it now stages through `GuiBackend::migration_stage` and takes the run id and report digest from the returned report. No production code changed. Commands re-run by the orchestrator in the same uncommitted tree:

| Command | Result |
|---|---|
| `cargo test --locked -p wordlegger --bins migration` | 5 passed, 0 ignored |
| `cargo test --locked -p wl-backend-local --test m6_activation --test m6_import --test m6_fin_fx_t06` | all passed, 0 ignored (the accept-through-GUI-backend test now runs: stale digest refused, accept activates, prior dataset retained) |
| `cargo fmt --all --check`; `python3 tests/check_catalogs.py` | exit 0; findings 0 |

MC-04 reconciliation/signoff row: now PASS for staged synthetic data at backend level and GUI level (synthetic fixtures only; real 5D data not evidenced, M7). Known limitation unchanged: activated imports are registered with origin 'restored' because the profile registry CHECK has no 'imported' value (owner decision). Open: B4, B5. A full workspace re-run is deferred to the final verification wave.


## TASK-113 — Final verification run of the milestone (Wave 36)

- Date: 2026-12-17
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus an uncommitted working tree (464 changed or untracked paths when the run ended; the M6 work is not committed). The SHA is the base commit of that tree, not the tree measured.
- Environment: development container, Linux 7.3.8-300.fc45.x86_64, 16 CPUs, load average about 2.4 at the start; rustc 1.100.0; Python 3.12; GNU gettext; no `typst`, `age`, `rage`, `strace`, PyYAML, Windows, macOS, Flatpak, packaged-build or CI run.
- Scope: native Linux only, synthetic fixtures only. Every command ran in this order, from the repository root, in one uncommitted tree with no other agent running work.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | PASS, no diff (no `cargo fmt --all` was needed) |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS |
| 3 | `cargo test --workspace --locked --no-fail-fast` | exit 101 | FAIL, 2 distinct tests in 2 targets, both environment (B5): 455 libtest result lines, 3126 passed, 15 ignored; the 4 FAILED result lines are the 2 tests and their child-process re-runs. `wl-backend-local --test m5_mc01` `fr_tpl_17_an_independent_typst_cli_reproduces_the_original` ("typst is missing and WL_ALLOW_MISSING_TYPST is not set") and `--test recovery` `a_published_encrypted_archive_recovers_with_the_guide` ("age and rage are both missing"). Every other test passed, including `mode_matrix`. About 34 min wall clock. `--no-fail-fast` was added to the plan's command so that all failures are listed; without it cargo stops at the first failing target |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS: "Production dependency and source boundaries verified for 18 workspace packages" |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS: "Traceability verified: requirements, canon" |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 1 | FAIL: 213 run, 1 failure: `test_build_inputs_are_staged` (B4, unchanged: 23 untracked build inputs that the package sources include, the first being `apps/gui/src/i18n/mod.rs` needing `locales/it/LC_MESSAGES/fragments/proposals.po`; passes once the owner stages them with an index-only `git add`) |
| 7 | `python3 tests/check_catalogs.py` | exit 0 | PASS: catalog gate PASS; 87 files, 2784 contexts, 0 findings; 33 Italian msgstr equal to the English msgid listed for review; native Italian review pending |
| 8 | `python3 tests/check_release_marker.py` | exit 0 | PASS: the not-releasable marker is present in every packaging input |
| 9 | `python3 -m unittest tests/test_check_catalogs.py tests/test_check_release_marker.py tests/test_ci_jobs.py tests/test_packaging_flatpak.py tests/test_packaging_windows.py tests/test_canon_amendment.py` (the remaining Python unit tests) | exit 0 | PASS: 90 run, 1 skipped (`test_fr_build_02_ci_jobs_yaml_parses_when_available`: PyYAML is not installed). The first run of this row failed with an error in `test_fr_build_02_ci_jobs_no_script_installs_verapdf`: the gitignored bytecode directory `scripts/ci/__pycache__` (created at 04:26 UTC by an earlier non-`-I` Python run in this tree) is read as a script by that test's `SCRIPTS.glob("*")`. The generated directory was deleted and the row re-run with `PYTHONDONTWRITEBYTECODE=1`: exit 0. The test is brittle in a tree where Python has written bytecode; no test was changed (out of scope) |
| 10 | `appstreamcli validate` (run by the Flatpak packaging test in row 9) | exit 3 | The tool exits 3 and reports `metadata-license-missing` (error), `url-homepage-missing`, `content-rating-missing`, `developer-info-missing`; the test tolerates only the licence finding. Open owner decision on the licence; none chosen here |

### Evidence not run here

- Flatpak build and desktop notification: not run: flatpak job.
- Windows installer run, Windows desktop notification and physical Windows: not run: windows-installer job.
- Native timing (frame rate, sort, UI-thread block, idle CPU on a real display): not run: native-perf job.
- Offline `strace -f -e trace=network` session of the packaged app: not run: offline job (the in-container `unshare -rn` guard was recorded in the TASK-103 section; it was not repeated in this run).
- Native screen reader and 200 % scaling: not run: native-a11y job.
- veraPDF conformance: not run: CI job.
- `.github/workflows/ci.yml` YAML parse: not run here (no YAML parser in the container); the GitHub Actions run is the evidence.
- typst, age and rage dependent tests (row 3): run in CI where the tools are installed.
- Native Italian review of the catalogs: pending (open owner item: the Italian term for 'job' is incarico, commessa or lavoro depending on the catalog).

### Result

Six mandatory commands: rows 1, 2, 4 and 5 exit 0; row 3 exit 101 (environment: typst, age and rage are absent) and row 6 exit 1 (B4: 23 untracked inputs). The plan is NOT marked complete: the milestone is blocked on B4 (owner stages the inputs) and B5 (run row 3 where typst, age and rage exist, that is CI). Rows 7, 8 and 9 exit 0. Known limitations unchanged: proposal execution is not one transaction with its business write; search catch-up runs at query time; activated imports register origin 'restored'; the calendar tick has day granularity; the apply-to-job-line dry-run quantity is computed in the GUI worker.

Run-log checker used for this section: a scratch script outside the repository asserts that the section lists the eight commands, every row carries an exit code or `not run: <job>`, no PASS sits beside a `not run`, and a full commit SHA and an environment line are present. It failed before this section existed (no TASK-113 section).

## TASK-113 — Re-run after B4 and B5 were cleared

- Date: 2026-12-17
- Git commit: `f8f29d5a8ceae4b76e1aebcc44879068db66b106` (branch `claude/m6-ux-interfaces-package`) plus the uncommitted M6 tree; the 23 build inputs of B4 are staged (index only, approved by the owner), nothing is committed.
- Environment: rebuilt development container; rustc 1.100.0, typst 0.14.2, age 1.1.1, sqlite3 3.55.0 (official build). Native Linux only, synthetic fixtures only. No `WL_ALLOW_MISSING_*` variable was set.

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | PASS |
| 2 | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 | PASS |
| 3 | `cargo test --workspace --locked --no-fail-fast` | exit 0 | PASS: 3130 passed, 0 failed, 15 ignored; no RECOVERY NOT VERIFIED line |
| 4 | `python3 tests/check_architecture.py` | exit 0 | PASS |
| 5 | `python3 tests/check_traceability.py` | exit 0 | PASS |
| 6 | `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py` | exit 0 | PASS: 213 run. Before the staging it failed on `test_build_inputs_are_staged` alone |
| 7 | `python3 tests/check_catalogs.py` | exit 0 | PASS: 0 findings; native Italian review pending |
| 8 | `python3 tests/check_release_marker.py` | exit 0 | PASS |
| 9 | the remaining Python unit tests (as in row 9 above) | exit 0 | PASS |

Rows 3 and 6 were the two failures above; B4 and B5 are closed. The CI-only gates listed under "Evidence not run here" are still not run (the YAML parser is now installed, but the parse of `ci.yml` was checked on the container branch, not recorded for this tree).

## First CI run of PR 10 (run 50180409802, commit d9f12f6)

- PASS: `Native (ubuntu-24.04)`, `Translation catalogs`.
- FAIL, fixed afterwards: `native-a11y` and `native-perf` (the `--exact` filters matched no test); `offline` (the CLI is disabled on a fresh profile); `Native (windows-2022)` (every Rust test passed; `test_fr_arch_05_offline_session` called `unshare`, which Windows lacks, and now reports "not run").
- Also fixed: the performance harness measured idle CPU before the scroll animation and tooltip delay had ended (9.8 % locally; 0 % once settled by time, budget unchanged), and it did not run on Windows.
- Local evidence after the fixes (Linux): `native-a11y.sh` and `native-perf.sh` pass; the offline profile setup and the three CLI commands exit 0 (no `strace` here). Nothing was run on Windows.
- FAIL, open: `flatpak` (`metainfo-license-invalid`): waited for the owner's choice of metadata licence; the owner chose CC0-1.0 on 2026-12-18 and the metainfo now declares it with `project_license` AGPL-3.0-or-later. The project licence is AGPL-3.0-or-later (commit b845d4f); the earlier "licence decision open" entries did not take it into account.
- Skipped because a job they need failed: cross-OS restore, packaged-install gates, Windows installer.

## Later CI runs of PR 10 (run 50270688166, commit 982ec7a)

- PASS: Native ubuntu (47 min) and windows (2 h 1 min), Flatpak, native accessibility and performance (both OS), offline, translation catalogs, both cross-OS restores.
- Flatpak fixes on the way: `librsvg2-common` for `appstreamcli compose`; homepage and bug tracker URLs in the metainfo; `flatpak.sh` validates the tracked metainfo (the staged tree holds only the desktop entry) and no longer tolerates licence findings.
- FAIL, fixed afterwards: `Packaged-install gates` (Git Bash on the Windows runner has no `unzip`; the Typst archive is now unpacked with `python -m zipfile`); `Windows installer smoke run` (the install step passed; `wordlegger-cli session check` is not a command, exit 2).
- The installer check now runs `--version`, then `clients list` and requires the fail-closed answer on a fresh profile (exit 3, ACCESS_DENIED). The CLI cannot create a dataset (only the owner-side GUI can), so the script creates a sentinel directory at the profile path and the later steps check that the uninstaller leaves it alone. That proves the uninstaller keeps a user-data location; it does not prove that the application's own data survives an uninstall. Not run locally (no PowerShell here).

## CI evidence for the committed M6 tree (run 50396467700, commit 013f9bd)

- Date: 2026-12-19. Branch `claude/m6-ux-interfaces-package`, pull request 10, head `013f9bd` (pull_request run: https://github.com/paolo-santucci/wordlegger/actions/runs/50396467700).
- Result: all 13 jobs passed. Native (ubuntu-24.04) 47 min, Native (windows-2022) 1 h 16, Native accessibility (both OS), Native performance (both OS), Offline session, Translation catalogs, Flatpak build 11 min, Cross-OS restore (both directions), Windows installer smoke run, Packaged-install gates 1 h 18.
- Earlier runs on the way: 50342852871 (`1779d3d`) failed only the installer smoke run (the expected exit 3 of the fail-closed CLI check leaked out of `pwsh -command`; fixed in `b4693b2`). 50362491871 (`b4693b2`) failed only Packaged-install gates, 13 tests, all `sqlite3 is missing` (the job had no sqlite3; `013f9bd` installs the checksum-pinned official 3.55.0 build).
- What this proves: the committed tree builds, passes the workspace tests and the packaging, offline, accessibility and performance gates on GitHub-hosted ubuntu-24.04 and windows-2022 runners, the Flatpak builds with a validated metainfo, and the installer installs and keeps the fail-closed CLI answer on a fresh profile.
- What it does not prove: a real display and screen reader, physical Windows 11, an installer upgrade or uninstall that keeps the application's own data (the smoke run checks a sentinel directory, not application data), independent PDF/A-2u validation, and the owner items (release decision, native Italian review, UI canon ratification).
- Matrix rows are not promoted by this section. Each M6 row cites the local run at `f8f29d5` plus an uncommitted tree; promoting a row to PASS needs its evidence block re-run at a commit with this run id, and rows with a `planned:` reference cannot be PASS.
