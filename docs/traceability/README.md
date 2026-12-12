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

The first command checks both matrices and exits 1 on any error. It runs `cargo test --workspace --locked -- --list` to verify `rust:` references; `--test-list PATH` reads that output from a file instead. `--only requirements` or `--only canon` checks one matrix. It checks completeness and consistency, not whether a recorded result is true. No CI step runs it.

The canon view IDs are read from the JSON inventory in section 20.3 of the design bible.

Columns, allowed values, ID sources and expected counts are defined in [tests/traceability_contract.py](../../tests/traceability_contract.py).

Finding IDs: `CR-C`, `CR-I` and `CR-S` come from `canon-review.md`, `EV-C` and `EV-I` from `evidence-review.md`, both in [the assessment folder](../specs/sp-20261212-m1-baseline-traceability-assessment/).

## Owner decisions

Architecture and build:

- FR-ARCH-03 (EV-C1): move `wl-application` behind a repository port, or amend the requirement.
- Fix milestone for EV-C1 and EV-C2 (unassigned, M2 proposed). Confirm M7 for EV-C3 (VC++ runtime missing from the installer).
- LP spec section 1.1 says "CI-enforced dependency directions", which overstates the check (EV-C1, EV-C2).
- Correct `docs/PHASE-0-VALIDATION.md`: it describes an optional cargo-xwin CI job that does not exist (EV-I2, also a next step in `STATUS.yaml`) and says CI runs on every push (EV-I3).

Milestones chosen while building the matrices, to confirm:

- NFR-04 is in no LP brief: M6.
- Acceptance IDs where the LP phase gates are silent or partial: see the requirement matrix preamble.
- CR-I12: M6. CR-I15: M2.

UI canon:

- A damaged database with no qualifying backup has no recovery path (bible section 14.5, OD-11).
- Ratify FR-DOM-03 (OQ-10) in the MVP spec; canon v0.6 specifies the needs-review state it describes.
- Mockups: produce images for V139 to V142 and the amended views, or drop images as required evidence (CR-I1).
