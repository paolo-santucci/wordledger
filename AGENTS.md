# Development rules

Implement only approved requirements. Keep UI, CLI and MCP adapters free of SQL and financial formulas. Use typed backend requests, explicit capabilities, fail-closed policies, exact decimal arithmetic and transactional writes. Never expose arbitrary SQL or arbitrary filesystem access. Preserve source-independent data recovery. Use synthetic fixtures only; keep private references and credentials outside the repository. Do not invent completed tests: record commands, results and remaining blockers. Keep Italian and English UI strings equivalent. Preserve the future service boundary.

This bootstrap is not the final product specification. Resolve uncertain requirements with the project owner before expanding scope.

## Development container


The development environment is the image `ghcr.io/paolo-santucci/wordledger`
(`container/`, guide `CONTAINER.md`), built by the rules in
`container/common/RULES.md`. When you work inside it:

- Run `wordledger-bootstrap` once per container (idempotent; it never needs
  root) and `wordledger-smoke-test` when the environment seems broken. Use
  `--project` to include the checkout, `--full` for what CI runs.
- In a Claude Code cloud session, start it as described in `CONTAINER.md`,
  section "Cloud".
- There is **no sudo**. Never try to obtain root, add packages at run time or
  disable SELinux; if a package or tool is missing, change
  `container/Containerfile` and say so.
- Never accept a licence on the user's behalf (`--accept-…` flags): ask.
- Never store tokens, keys or personal data in the repository, the image or
  logs.

When you change the container:

- Follow `container/common/RULES.md`: names, layout, required packages,
  what goes in the image and what in the bootstrap.
- **Never edit `container/common/`**: it is a submodule. Common changes go to
  `paolo-santucci/common-container`, then the submodule is updated.
- Keep `CONTAINER.md` in sync in the same commit (sections and tables listed
  in `RULES.md`, section 12) and `README.md`'s container section.
- Before committing: `shellcheck container/*.sh`, `bash -n` on every
  changed script, and parse `.github/workflows/container.yml` as YAML.
- The `Container image` workflow is the proof: an image change is done when
  it is green on the pull request. Report the run; do not claim checks you
  did not run.
