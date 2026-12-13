# Consolidated inputs: M1 baseline traceability

Full detail: `canon-review.md` and `evidence-review.md` in this directory.

## Cross-module concerns

- One checker should validate both matrices (requirement-to-test and canon coverage): every FR ID appears in each.
- M1 records failures; it does not fix them. FR-ARCH-03 and FR-BUILD-02 currently FAIL, and the canon predates v0.18. Each needs a closing milestone, not a code or canon change here.
- `docs/` is untracked in git and CI runs only on pull requests. A CI step over `docs/` works only if the inputs are committed; committing is not part of this run.

## Spec Inputs

### Canon
- Deliverable: a coverage matrix in the format above; canon edits are out of M1 scope unless the owner says otherwise (resolves toward OQ-05, AR-08).
- Acceptance: every LP FR ID has a row; every non-COVERED row has a gap note and closing milestone; every view ID V01-V99 is mapped or listed as unmapped.
- Seed the matrix with C1-C7 and I1-I15.
- Milestone assignment of gaps: C2, C3, I8, I9 before M3; C1, C5, I4 before M4; C6, I5-I7 before M5; C4, I10, I13, I14 before M6; C7, I11 touch M2 backup work and need the decision before it starts.
- Owner decisions needed: who revises and ratifies the canon, and against which revision; whether the missing PNGs are to be restored or the images dropped as evidence.
- Do not record `static-verification.md` results as evidence in the requirement-to-test matrix.

### Tests and evidence

1. Matrix key set: 116 FR + 11 NFR + 122 `-T` IDs + `I18N-05`. One row per ID; ranges expanded, never written as `T01-09`.
2. Columns: ID, scope (MVP, post-MVP, legacy evidence), milestone, test type (automated, manual), test reference, status (`PASS`, `PARTIAL`, `FAIL`, `PLANNED`), command, result, commit, environment.
3. Completeness check (small Python script, run in CI): extract IDs from both specs by the row regexes above (FR/NFR: `^\| ((FR-[A-Z0-9]+|NFR)-\d+) \|`); require set equality with matrix IDs and no duplicates; assert non-zero expected counts so a broken regex cannot pass; require milestone and test reference on every row; `PASS` requires command, result and commit; automated references marked existing must appear in `cargo test --workspace --locked -- --list`.
4. MC-03 statuses: FR-BUILD-01 PASS, FR-BUILD-02 FAIL, FR-BUILD-03 PARTIAL, FR-TEST-03 FAIL until the matrix and its check are merged, FR-ARCH-03 FAIL.
5. Owner decision needed: refactor `application` to a repository port, or amend FR-ARCH-03 (C1). Assign the fix, C2 and C3 to a milestone; LP section 1.1 currently overstates "CI-enforced dependency directions".
6. Do not cite Phase 0 local rows as passes without a rerun at a recorded commit (I1).
7. NFR-07 and NFR-05/11 (in the M1 brief): Phase 0 covers only parts (no property tests; dynamic labels unannounced; licence inventory and SBOM absent). Mark PARTIAL or PLANNED.
