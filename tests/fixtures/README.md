# Fixtures

Synthetic data only. The FX example is a future domain regression fixture, not an implemented test. Never commit private databases, source exports, real documents or recovery keys.

## Schema 3 compatibility

Both fixtures are checked by `crates/backend-local/tests/v3_compat.rs` (needs the `sqlite3` tool). Do not regenerate them with a later build: they stand for data written by M2.

- `schema/v3-rows.sql`: hand-written rows with unknown status, currency and fee codes. Run it on an empty database after migrations 0001, 0002 and 0003. Its `file` row describes a managed file whose bytes are `synthetic attachment of the schema-3 fixture` and a final LF.
- `archives/v3-plain.zip`: unencrypted archive of those rows and that file, written by the M2 build (production code of `e66066a`). SHA-256: `9078c89369172708c72866763e4d2129b060ec6a01b653aaea77a942a9bd4d0b`.

How the archive was produced, on Linux with `XDG_DATA_HOME` set to a temporary directory:

1. `wordlegger-diagnostics seed --profile v3gen --size small`, to create a synthetic profile.
2. In its dataset directory, delete the database, `files/` and the fixture manifest of the seed. Build `business.sqlite` from the three migrations and `v3-rows.sql` with `sqlite3 -bail`, and write the managed file as `files/<first two hex digits>/<sha256>`.
3. `wordlegger-diagnostics backup --profile v3gen --destination <dir> --plaintext`, then copy the published archive to `archives/v3-plain.zip`.
