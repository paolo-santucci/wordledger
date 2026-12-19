# Traceability

| File | Question it answers |
|---|---|
| [requirement-test-matrix.md](requirement-test-matrix.md) | For each LP FR, NFR and v0.18 acceptance ID: which test or procedure proves it, in which milestone, with what status and evidence? Includes the Phase 0 build and architecture evidence. |
| [canon-coverage-matrix.md](canon-coverage-matrix.md) | For each LP FR and canon view: does the UI canon specify the surface v0.18 needs, and by which milestone must a gap be fixed? |
| [licence-inventory.md](licence-inventory.md) | Which third-party crates the render worker links, which fonts the compiler is given and which assets are bundled, each with its licence (NFR-M5-10)? |

## Check

From the repository root:

```
python3 tests/check_traceability.py
python3 -m unittest tests/test_check_traceability.py
```

The first command checks both matrices and exits 1 on any error. It runs `cargo test --workspace --locked -- --list` to verify `rust:` references; `--test-list PATH` reads that output from a file instead. `--only requirements` or `--only canon` checks one matrix. It checks completeness and consistency, not whether a recorded result is true. The `Native` job of `.github/workflows/ci.yml` runs both commands.

The canon view IDs are read from the JSON inventory in section 20.3 of the design bible.

From M5 on, a `rust:` reference on a row that lists M4 or M5 carries the row ID in the test name. Where a row is proved by the tests of the requirements it verifies (an acceptance ID, or an LP NFR row and the NFR-M5 numbers of the M5 spec), the contract lists those IDs in `PROOF_NAME_IDS` and a name carrying one of them is accepted. A row whose proof needs an independent tool (`INDEPENDENT_EVIDENCE`: the veraPDF run for FR-TPL-11 and TPL-T08) is `PASS` only when its Command shows that tool; otherwise it is `PARTIAL` and says "not evidenced". The canon matrix must cite OQ-16 and OQ-28 (`CANON_GAP_QUESTION_IDS`) like the canon-review findings.

`python3 tests/check_architecture.py` also checks that no GUI, CLI or MCP closure holds a Typst compiler or WebAssembly crate, that the render worker has no persistence or network crate, that the licence inventory equals the worker's crate closure, and it reports every registry operation still waiting for a CLI command or a conformance sample. Since M6 it reports none: every operation offered to the CLI has a command and every non-exempt operation has a conformance sample (it exits 0 on 2026-12-17).

Columns, allowed values, ID sources and expected counts are defined in [tests/traceability_contract.py](../../tests/traceability_contract.py).

Finding IDs: `CR-C`, `CR-I` and `CR-S` come from `canon-review.md`, `EV-C` and `EV-I` from `evidence-review.md`, both in [the assessment folder](../specs/sp-20261212-m1-baseline-traceability-assessment/).

## Owner decisions

Architecture and build:

- LP spec section 1.1 says "CI-enforced dependency directions": confirm once CI has run the extended architecture check (FR-ARCH-03; EV-C1 and EV-C2 were addressed in M2). Confirm M7 for EV-C3 (VC++ runtime missing from the installer).
- Correct `docs/PHASE-0-VALIDATION.md`: it describes an optional cargo-xwin CI job that does not exist (EV-I2, also a next step in `STATUS.yaml`) and says CI runs on every push (EV-I3).

M4, to decide:

- Give FR-FIN-03, FR-FIN-06 and FR-FIN-13 tests named for them, or extend the naming exemption: their rows cite no `rust:` test.
- Tests named `fr_fin_NN` mix LP numbering with the FR numbering of the M4 spec.
- NFR-01: the GUI batch invoice preview with 500 job names took 3.70 s; the backend operation is within budget (p95 73.28 ms in the M6 release run, 82 ms in TASK-32) and the GUI figure did not reproduce at the backend. The GUI frame path is not re-measured, so the row stays PARTIAL (`native-perf` job, not run).
- The canon matrix still has gaps marked to close in M4: the UI canon was not revised.

Milestones chosen while building the matrices, to confirm:

- NFR-04 is in no LP brief: M6.
- Acceptance IDs where the LP phase gates are silent or partial: see the requirement matrix preamble.
- CR-I12: M6. CR-I15: M2.

M6, to decide or confirm (recorded 2026-12-17, not decided by an agent):

- Licence (OQ-01): the project is AGPL-3.0-or-later; the metainfo declares `project_license` AGPL-3.0-or-later and `metadata_license` CC0-1.0 (owner choice, 2026-12-18). Packaging stays not-releasable until the owner lifts the marker (`tests/check_release_marker.py`).
- Native Italian review of the catalogs (OQ-02) is pending; the Italian term for job is `incarico` (shared catalog, settings), `commessa` (jobs) or `lavoro` (proposals, invoices) and is not chosen.
- Ratify the UI-CANON-0.7 amendment (OQ-03).
- The M6 rows are PARTIAL with commit `unrecorded` because the tree is uncommitted; commit it (and stage the 23 untracked build inputs with an index-only `git add`, blocker B4), re-run the commands at that commit and run the CI jobs `flatpak`, `windows-installer`, `packaged-gates`, `native-perf`, `native-a11y`, `offline` and the `typst`, `age` and veraPDF tests (blocker B5) before any row is promoted to PASS.
- Acceptance rows of M6 cite no stem tests because `PROOF_NAME_IDS` has no M6 entries: add the mapping, or ask for tests named for the acceptance IDs.
- An activated TO3000 import registers origin `restored` (the profile registry CHECK has no `imported` value): a registry migration is an owner decision.
- `apps/cli/src/commands/pending_w4/mod.rs` is empty; the module and its `mod pending_w4;` line can be deleted (TASK-90 observation).

M5, recorded at the close of M5 (items marked resolved were fixed in M6):

- Registry operations offered to the CLI without a command (`document.preview`, `issuer.get`, `template.get`, `template.resolve`): resolved in M6 (TASK-16); the CLI has the commands, tests `fr_cli_01_*` pass and the architecture check reports no pending operation.
- Resolved: the claim of 57 M5 operations without a conformance sample was stale; it was re-checked on 2026-12-16 and every non-exempt operation has one (see the plan of M6, section 6). The exempt operations (`samples::EXEMPT`: `document.open`, `document.print`, `file.open`, `document.capture_facts`) are checked to be offered to no external interface.
- MC-01: no veraPDF or Java exists here or in CI. Until a run is recorded, independent PDF/A-2u validation is "not evidenced" (OQ-01, OQ-24). Also decide whether CI should install veraPDF (a container or CI change the task rules exclude).
- Typst CLI hashes: the SHA-256 values in `.github/workflows/ci.yml` come from the GitHub release metadata of typst/typst v0.14.2 and equal the hash of a download made in this session; the Typst project publishes no separate checksum file for that release. Confirm that is an acceptable source.
- Resolved: `tests/test_package_sources.py` passed its own cases on 2026-12-16 (its one failure in M6, `test_build_inputs_are_staged`, is the staging of untracked files, not a defect): `document_ports.rs` uses plain string literals for its includes, and the test now also resolves `include*!(concat!(env!("CARGO_MANIFEST_DIR"), "<literal>"))` and concatenations of string literals, and fails with `file:line` on any other computed path.
- Canon: the OQ-16 and OQ-28 gaps are addressed by the UI-CANON-0.7 amendment (design bible section 22), written in the final M6 waves and awaiting ratification (OQ-03); they are not closed until the owner ratifies it. OQ-29 (no spec canon to receive M5's changes) stays open.
- Acceptance rows (TPL-T, FILE-T, BAK-T) cite the tests of the requirements they verify (`PROOF_NAME_IDS`) because no test carries an acceptance ID: confirm the mapping, or ask for tests named for the acceptance IDs.
- From the M5 plan, section 6: a record picker or a per-record link into Files; a read that lists planned relocation clean-ups; per-path rows in the relocation plan; a Reveal action; whether defaults become per locale and whether the contract exposes a default's revision; worker `Denial::Font` against `InvalidRequest`. Settled by TASK-30: an incomplete bundle exits 5 after its bytes; the font magic check also reads the header, so a text asset that starts with "true" is accepted; AD-12 and AD-18 say that an issue may create client folders.

UI canon:

- A damaged database with no qualifying backup has no recovery path (bible section 14.5, OD-11).
- Ratify FR-DOM-03 (OQ-10) in the MVP spec; canon v0.6 specifies the needs-review state it describes.
- Mockups: produce images for V139 to V142 and the amended views, or drop images as required evidence (CR-I1).
