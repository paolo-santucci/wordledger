# Walking skeleton architecture

The four programs in `apps/` share one Rust workspace and one lockfile. The GUI, CLI and MCP adapters implement presentation and transport. They open an embedded backend and submit typed requests; the rendering worker has a separate stdin/stdout protocol.

| Executable | Responsibility |
|---|---|
| `wordlegger` | egui desktop UI, synthetic record and external access preferences. Uses eframe and wgpu. |
| `wordlegger-cli` | clap command parsing, JSON result on stdout, stable backend error identifier on stderr and nonzero exit on failure. |
| `wordlegger-mcp` | stdio MCP server for `read_demo` and `increment_demo`. Its tool list describes the implemented calls; the policy is checked again on every invocation. |
| `wordlegger-render-worker` | Compiles a fixed Typst smoke template and writes PDF bytes on stdout. Errors go to stderr. |

## Crate boundaries

- `wl-domain` defines capabilities, access modes, synthetic records, and checked arithmetic.
- `wl-backend-api` defines `Backend`, the separate `PolicyAdmin` interface, data types and stable backend errors. It has no transport or database dependency.
- `wl-backend-local` binds each adapter to an identity and coordinates application, policy, storage, and platform paths. `wl-platform` selects the local development data directory; a validated named profile can select a subordinate synthetic data set.
- `wl-application` implements the synthetic use cases. `wl-persistence` owns business SQL. `wl-authorization` owns policy SQL and the external operation guard.
- `wl-documents` owns the rendering protocol and process boundary. The worker does not link the application, authorization, persistence or backend crates.
- `wl-backup`, `wl-migration` and `wl-design-system` reserve boundaries for later implementation.

`python3 tests/check_architecture.py` checks the declared production dependency graph. This catches direct dependency violations, including adapters taking a SQLite dependency. It does not replace code review of composition and capability checks.

## Backend and authorization

`Backend::read_demo` returns a synthetic counter and its revision. `Backend::increment_demo` takes the expected revision; storage checks it inside the same transaction that updates the record and advances the revision. The GUI uses `PolicyAdmin` separately. No CLI command or MCP tool exposes this contract.

The CLI returns `ACCESS_DENIED` (exit 3), `INVALID_VALUE` (5), `REVISION_CONFLICT` (6), and `STORAGE_UNAVAILABLE` (8) on stderr. A successful operation returns one JSON record on stdout and exits 0. Clap usage failures use exit 2.

The local constructor chooses the GUI, CLI or MCP caller. The typed calls take no caller identity, arbitrary SQL, or database paths. CLI and MCP each have disabled, read-only and read-write modes, with disabled as the initial setting. Invalid or unavailable authorization data denies external access. Each external operation holds an authorization read transaction while the corresponding business operation runs. The business change commits before the guard drops. Each authorization operation also performs a cheap structural check (both required rows and relations, nonnegative revisions, expected transition-history schema) and fails closed on a malformed store; an existing store is never repaired, recreated or journal-converted.

The authorization database uses SQLite rollback journaling in DELETE mode. A restrictive update in an exclusive transaction waits for outstanding guarded operations. The update is acknowledged only after the policy and history commit; no newly forbidden mutation can commit after that acknowledgement. An authorization lock that does not clear within the three-second SQLite busy timeout yields an error without acknowledging the change.

The business database uses WAL for concurrent reads and writes and rejects other journal modes when opening an existing store. The two databases have separate schema versions. Concurrent first-run initializers re-read the version inside the initialization transaction and preserve changes already committed. WAL activation retries SQLite lock contention within the same three-second wait budget. These limits apply to lock acquisition and do not impose an overall operation deadline.

Policy edits also compare the last observed policy revision. A stale preference cannot overwrite a newer decision even if the mode has since returned to its original value.

MCP rejects startup on disabled or unreadable access policy. A session closes after it observes disablement. A later downgrade to read-only denies writes immediately at the backend, including invocations based on an earlier tool listing.

This is application-level authorization. Another process running under the same OS identity may have access to the files. A future protected service needs an OS identity and file permissions of its own to enforce isolation. Its IPC server would authenticate the peer, bind a caller identity, and dispatch the same typed application calls. An IPC implementation of the backend contract can replace the embedded composition root without moving business or authorization rules into the adapters.

## Rendering

The smoke request is versioned JSON with a synthetic label. The worker reads a bounded message and maps only the compiled template and supplied JSON into Typst's virtual file environment. The template and fonts are bundled; Typst does not resolve filesystem paths or download packages through this environment. A normal PDF is returned as binary stdout. The process separation does not itself configure an OS sandbox.

PDF/A-2u, advanced editing, financial document issuance and durable document archival require dedicated implementation and acceptance tests.
