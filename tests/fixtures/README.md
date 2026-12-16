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

## Schema 4 compatibility

Both fixtures stand for data written by M3, before any M4 code existed. Do not regenerate them with a later build.

- `schema/v4-rows.sql`: hand-written rows with the legacy finance cases: an invoice with stored `paid`, `JB-000001` on two invoices, the cancelled `JB-000002` on an invoice, and unknown status, currency and fee codes. Schema 4 has no rate on a payment: the payment without rate is `PM-000002`, in a foreign currency and with no allocation. Run it on an empty database after migrations 0001 to 0004. It has no managed file.
- `archives/v4-plain.zip`: unencrypted archive of those rows, written by the M3 build (production code of `62c1f89`). SHA-256: `d208771e199e70dbb2742164378fff90be8b545ed6e9d77b5f194fabf70bb55d`.

How the archive was produced, on Linux with `XDG_DATA_HOME` set to a temporary directory:

1. `wordlegger-diagnostics seed --profile v4gen --size small`, to create a synthetic profile.
2. In its dataset directory, delete the database, `files/` and the fixture manifest of the seed. Create an empty `files/`, and build `business.sqlite` from the four migrations and `v4-rows.sql` with `sqlite3 -bail`.
3. `wordlegger-diagnostics backup --profile v4gen --destination <dir> --plaintext`, then copy the published archive to `archives/v4-plain.zip`.

## M5 fixtures

- `archives/v5-plain.zip`: unencrypted schema-5 archive, pinned by SHA-256 in `crates/backend-local/tests/v5_compat.rs`, which restores it and upgrades it to schema 6. It stands for data written before M5; do not regenerate it with a later build.
- `rtf/letter.rtf`: a synthetic legacy RTF letter (a heading, a euro sign, braces, an unsupported picture and an unknown control word) read by `crates/documents/tests/rtf.rs`. It holds no real client text.
- `templates/hostile/`: synthetic Typst templates that try to escape the render sandbox (traversal, absolute and Windows paths, `plugin()` in several spellings, WebAssembly, network, packages, and time, memory, page and output bombs). `expected.json` names the denial each must meet; `crates/backend-local/tests/m5_mc02.rs` fails when a file is not listed there. Never change one to make it compile.

## Generated fixtures

`expected-manifests.json` pins the SHA-256 of the manifest of each size at seed 20261212; change it only together with `GENERATOR_VERSION`. From generator version 3 the finance rows are written to the `fin_*` tables only, and the legacy invoice, payment and allocation tables stay empty. The generator's own arithmetic is not an oracle for the financial rules: the hand-written files in `financial/` are.
