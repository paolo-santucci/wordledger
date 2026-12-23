# Plan B baseline (FR-29, NFR-12)

Snapshots of commit `22e3d4eba9b794ba44b3c87720a8529b962c7f5a`, taken before any
Plan B catalog task. Do not regenerate them from a later commit: they are what
the later tree is compared with.

| File | Content |
|---|---|
| `catalog-identity.json` | every msgctxt of the shared catalog and the fragments, with its set, msgid, msgid_plural and English msgstr; `base_commit` |
| `cli-help.txt` | `--help` of `wordledger-cli` and of every subcommand, depth first (`help` omitted) |
| `mcp-schema.json` | the `tools/list` reply of `wordledger-mcp` in the read-only and read-write modes, keys sorted |
| `capture.py` | writes the three files from a source tree |
| `dump_mcp_tools.rs` | helper `capture.py` compiles in a temporary copy of the sources |

## Commands

Produced on 2026-12-21 from a throwaway worktree outside the repository, not
from the working tree. Run at the repository root; `$TMP` is any directory
outside it:

```sh
git worktree add --detach "$TMP/base-22e3d4e" 22e3d4e
git -C "$TMP/base-22e3d4e" rev-parse HEAD   # 22e3d4eba9b794ba44b3c87720a8529b962c7f5a
python3 -B tests/fixtures/plan-b-baseline/capture.py \
  --source "$TMP/base-22e3d4e" --out tests/fixtures/plan-b-baseline \
  --target-dir "$TMP/cap-target"
git worktree remove "$TMP/base-22e3d4e"
```

Two runs gave byte-identical `cli-help.txt` and `mcp-schema.json`.

## Comparing

- Catalogs: `python3 tests/check_catalogs.py --identity`. A context removed on
  purpose goes into `REMOVED_CONTEXTS` of that script.
- CLI and MCP: run `capture.py --source . --out <temporary directory>` and
  compare `cli-help.txt` and `mcp-schema.json` byte for byte.
