# Traceability

| File | Question it answers |
|---|---|
| [requirement-test-matrix.md](requirement-test-matrix.md) | For each LP FR, NFR and v0.18 acceptance ID: which test or procedure proves it, in which milestone, with what status and evidence? Includes the Phase 0 build and architecture evidence. |
| [canon-coverage-matrix.md](canon-coverage-matrix.md) | For each LP FR and canon view: does the UI canon specify the surface v0.18 needs, and by which milestone must a gap be fixed? |

## Check

From the repository root:

```
python3 tests/check_traceability.py
python3 -m unittest tests/test_check_traceability.py
```

The first command checks both matrices and exits 1 on any error. It runs `cargo test --workspace --locked -- --list` to verify `rust:` references; `--test-list PATH` reads that output from a file instead. `--only requirements` or `--only canon` checks one matrix. It checks completeness and consistency, not whether a recorded result is true. The `Native` job of `.github/workflows/ci.yml` runs both commands.

The canon view IDs are read from the JSON inventory in section 20.3 of the design bible.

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

UI canon:

- A damaged database with no qualifying backup has no recovery path (bible section 14.5, OD-11).
- Ratify FR-DOM-03 (OQ-10) in the MVP spec; canon v0.6 specifies the needs-review state it describes.
- Mockups: produce images for V139 to V142 and the amended views, or drop images as required evidence (CR-I1).
