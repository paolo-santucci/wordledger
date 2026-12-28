# WordLedger

A local-first business management application for freelance translators: a
desktop app, a command line tool and an MCP server in one Rust workspace.
Windows 11 is the primary platform, Linux the secondary one.

The development rules are in `AGENTS.md`, imported here. Change rules there,
not in this file.

@AGENTS.md

## Where to look

Read only the document the task needs; several are very long, so search them
instead of reading them whole.

| Question | Source |
| --- | --- |
| What the product must do | `docs/wordledger-product-spec-v0.18.md` |
| How the UI must look and behave | `docs/canon/ui-design-bible.md` (the `-v0.5-ratified` file is history) and `docs/canon/mockups/` |
| Which crate owns what, and what it may depend on | `docs/ARCHITECTURE.md` |
| What is planned | `docs/plans/lp-20261207-wordledger-mvp-plan.md`; `archive/` holds finished plans |
| Which test proves which requirement | `docs/traceability/requirement-test-matrix.md` |
| How translations work | `locales/README.md` |
| How to set up or change the environment | `CONTAINER.md` |

When documents disagree, the product specification and decisions approved by
the project owner come first, then the UI design bible, then plans and code.

## Working notes

- **The full test suite is slow.** `mode_matrix`, `m4_invariants`,
  `concurrency_m4` and `access_m3` alone take minutes each. Run the narrowest
  test while you work. `python3 scripts/ci/test_shards.py core` (or `unit`,
  `backend`, `heavy-a`, `heavy-b`) runs one CI share; the five together are the
  whole suite.
- **Test tools must be present.** Tests fail, and never skip, when `age`,
  `sqlite3`, `unzip`, poppler or the Typst CLI 0.14.2 is missing. The
  development container has them all; do not work around a missing one.
- **UI changes:** `scripts/ui-sweep.sh` captures the real window in Italian and
  English, light and dark, into `target/ui-sweep`. Look at the captures before
  reporting a visual change as done.
- **CI on a pull request** skips the heavy Windows tests and the
  packaged-install gates. The `full-ci` label runs them.
