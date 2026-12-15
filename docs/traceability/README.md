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

`python3 tests/check_architecture.py` also checks that no GUI, CLI or MCP closure holds a Typst compiler or WebAssembly crate, that the render worker has no persistence or network crate, that the licence inventory equals the worker's crate closure, and it reports every registry operation still waiting for a CLI command or a conformance sample. Those pending lists are an owner decision (below): the check exits 1 and names them until the decision is made, and it does not choose.

Columns, allowed values, ID sources and expected counts are defined in [tests/traceability_contract.py](../../tests/traceability_contract.py).

Finding IDs: `CR-C`, `CR-I` and `CR-S` come from `canon-review.md`, `EV-C` and `EV-I` from `evidence-review.md`, both in [the assessment folder](../specs/sp-20261212-m1-baseline-traceability-assessment/).

## Owner decisions

Architecture and build:

- LP spec section 1.1 says "CI-enforced dependency directions": confirm once CI has run the extended architecture check (FR-ARCH-03; EV-C1 and EV-C2 were addressed in M2). Confirm M7 for EV-C3 (VC++ runtime missing from the installer).
- Correct `docs/PHASE-0-VALIDATION.md`: it describes an optional cargo-xwin CI job that does not exist (EV-I2, also a next step in `STATUS.yaml`) and says CI runs on every push (EV-I3).

M4, to decide:

- Give FR-FIN-03, FR-FIN-06 and FR-FIN-13 tests named for them, or extend the naming exemption: their rows cite no `rust:` test.
- Tests named `fr_fin_NN` mix LP numbering with the FR numbering of the M4 spec.
- NFR-01: the GUI batch invoice preview with 500 job names exceeds 2 s; the backend operation is within budget.
- The canon matrix still has gaps marked to close in M4: the UI canon was not revised.

Milestones chosen while building the matrices, to confirm:

- NFR-04 is in no LP brief: M6.
- Acceptance IDs where the LP phase gates are silent or partial: see the requirement matrix preamble.
- CR-I12: M6. CR-I15: M2.

M5, to decide (recorded at the close of M5, not fixed):

- Registry operations offered to the CLI without a command (`document.preview`, `issuer.get`, `template.get`, `template.resolve`; spec 5.1.6 names none): add CLI commands for them, or mark them not exposed to the CLI. The architecture check reports them until then.
- 57 M5 operations have no conformance sample (`crates/backend-local/tests/support/samples.rs`) and are skipped by the mode matrix, so Disabled and Read-only are not tested across them: add samples, or accept and record the exclusion. TASK-25 could not add them (outside its files).
- MC-01: no veraPDF or Java exists here or in CI. Until a run is recorded, independent PDF/A-2u validation is "not evidenced" (OQ-01, OQ-24). Also decide whether CI should install veraPDF (a container or CI change the task rules exclude).
- Typst CLI hashes: the SHA-256 values in `.github/workflows/ci.yml` come from the GitHub release metadata of typst/typst v0.14.2 and equal the hash of a download made in this session; the Typst project publishes no separate checksum file for that release. Confirm that is an acceptable source.
- `tests/test_package_sources.py` fails on `crates/backend-local/src/document_ports.rs`: its `include_bytes!(concat!(...))` path cannot be verified by the test ("computed include path"), though `templates/*` is in the Flatpak allowlist. Teach the test to read `concat!` or avoid the computed path (the test and the source are outside TASK-25).
- Canon: the OQ-16 and OQ-28 gaps are recorded but the canon is not revised, and their Close in of M5 is overdue (five rows marked for an owner decision). OQ-29 (no spec canon to receive M5's changes) stays open.
- Acceptance rows (TPL-T, FILE-T, BAK-T) cite the tests of the requirements they verify (`PROOF_NAME_IDS`) because no test carries an acceptance ID: confirm the mapping, or ask for tests named for the acceptance IDs.
- From the M5 plan, section 6: a record picker or a per-record link into Files; a read that lists planned relocation clean-ups; per-path rows in the relocation plan; a Reveal action; whether defaults become per locale and whether the contract exposes a default's revision; the exit code of a CLI export of an incomplete bundle (now 0 with BUNDLE_INCOMPLETE on stderr); worker `Denial::Font` against `InvalidRequest`; narrowing the font magic check (a text asset that starts with "true" may be refused); AD-12 and AD-18 should say that issue may create client folders.

UI canon:

- A damaged database with no qualifying backup has no recovery path (bible section 14.5, OD-11).
- Ratify FR-DOM-03 (OQ-10) in the MVP spec; canon v0.6 specifies the needs-review state it describes.
- Mockups: produce images for V139 to V142 and the amended views, or drop images as required evidence (CR-I1).
