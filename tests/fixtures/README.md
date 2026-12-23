# Fixtures

Synthetic data only. The FX example is a future domain regression fixture, not an implemented test. Never commit private databases, source exports, real documents or recovery keys.

## Schema 3 compatibility

Both fixtures are checked by `crates/backend-local/tests/v3_compat.rs` (needs the `sqlite3` tool). Do not regenerate them with a later build: they stand for data written by M2.

- `schema/v3-rows.sql`: hand-written rows with unknown status, currency and fee codes. Run it on an empty database after migrations 0001, 0002 and 0003. Its `file` row describes a managed file whose bytes are `synthetic attachment of the schema-3 fixture` and a final LF.
- `archives/v3-plain.zip`: unencrypted archive of those rows and that file, written by the M2 build (production code of `e66066a`). SHA-256: `9078c89369172708c72866763e4d2129b060ec6a01b653aaea77a942a9bd4d0b`.

How the archive was produced, on Linux with `XDG_DATA_HOME` set to a temporary directory:

1. `wordledger-diagnostics seed --profile v3gen --size small`, to create a synthetic profile.
2. In its dataset directory, delete the database, `files/` and the fixture manifest of the seed. Build `business.sqlite` from the three migrations and `v3-rows.sql` with `sqlite3 -bail`, and write the managed file as `files/<first two hex digits>/<sha256>`.
3. `wordledger-diagnostics backup --profile v3gen --destination <dir> --plaintext`, then copy the published archive to `archives/v3-plain.zip`.

## Schema 4 compatibility

Both fixtures stand for data written by M3, before any M4 code existed. Do not regenerate them with a later build.

- `schema/v4-rows.sql`: hand-written rows with the legacy finance cases: an invoice with stored `paid`, `JB-000001` on two invoices, the cancelled `JB-000002` on an invoice, and unknown status, currency and fee codes. Schema 4 has no rate on a payment: the payment without rate is `PM-000002`, in a foreign currency and with no allocation. Run it on an empty database after migrations 0001 to 0004. It has no managed file.
- `archives/v4-plain.zip`: unencrypted archive of those rows, written by the M3 build (production code of `62c1f89`). SHA-256: `d208771e199e70dbb2742164378fff90be8b545ed6e9d77b5f194fabf70bb55d`.

How the archive was produced, on Linux with `XDG_DATA_HOME` set to a temporary directory:

1. `wordledger-diagnostics seed --profile v4gen --size small`, to create a synthetic profile.
2. In its dataset directory, delete the database, `files/` and the fixture manifest of the seed. Create an empty `files/`, and build `business.sqlite` from the four migrations and `v4-rows.sql` with `sqlite3 -bail`.
3. `wordledger-diagnostics backup --profile v4gen --destination <dir> --plaintext`, then copy the published archive to `archives/v4-plain.zip`.

## M5 fixtures

- `archives/v5-plain.zip`: unencrypted schema-5 archive, pinned by SHA-256 in `crates/backend-local/tests/v5_compat.rs`, which restores it and upgrades it to schema 6. It stands for data written before M5; do not regenerate it with a later build.
- `rtf/letter.rtf`: a synthetic legacy RTF letter (a heading, a euro sign, braces, an unsupported picture and an unknown control word) read by `crates/documents/tests/rtf.rs`. It holds no real client text.
- `templates/hostile/`: synthetic Typst templates that try to escape the render sandbox (traversal, absolute and Windows paths, `plugin()` in several spellings, WebAssembly, network, packages, and time, memory, page and output bombs). `expected.json` names the denial each must meet; `crates/backend-local/tests/m5_mc02.rs` fails when a file is not listed there. Never change one to make it compile.

## Generated fixtures

`expected-manifests.json` pins the SHA-256 of the manifest of each size at seed 20261212; change it only together with `GENERATOR_VERSION`. From generator version 3 the finance rows are written to the `fin_*` tables only, and the legacy invoice, payment and allocation tables stay empty. The generator's own arithmetic is not an oracle for the financial rules: the hand-written files in `financial/` are.

## TO3000 synthetic set (M6)

`to3000/` holds the synthetic 5D-shaped source files of the import engine (spec AD-44, FR-97, FR-98). They are written by `crates/fixtures/src/to3000/`, a generator that `generate()` never calls, so `GENERATOR_VERSION` and the three SHA-256 values of `expected-manifests.json` are untouched. Table and column names are invented; no value comes from private data. Every name is built from synthetic lists, every email ends in `.example.invalid`, and the credential and access-policy tables hold placeholders (`NOT-A-SECRET-...`).

- `source/`: 14 files, nine mapped tables (clients, contacts, jobs, quotes, invoices with posted totals, payments, payment links, price lists, price items), three opaque tables (custom fields, saved filters, knowledge base) and two tables the import must skip (mail accounts, access policy). Encodings are CP1252 (no BOM), UTF-16LE with BOM and UTF-8 with BOM; delimiter, line ending and number and date spelling (`1.234,56` and `dd/mm/yyyy`, or `1234.56` and `yyyy-mm-dd`) differ per file. The cells hold `NULL`, empty and unknown (`?`, unknown codes) values, and the invoices and payments carry complete, missing and conflicting FX evidence.
- `edge/`: two small inputs that break one rule each (UTF-16LE without BOM, CP1252 with undefined bytes); they are not part of the 14.
- `manifest.json`: name, class, encoding, delimiter, line ending, rows, length and SHA-256 of every file. `expected.json`: the hand-written oracle (counts, per-currency posted totals in minor units, skipped counts, the evidence and the legacy FX difference of every link, and cells that must stay NULL, empty or unknown). The oracle is not produced by the generator; the test `nfr_m6_10_regenerate` re-derives each figure from the bytes with its own reader.
- `financial/fin_fx_t.json` entry `FIN-FX-T06` is the hand-written import case over five rows of this set.
- `.gitattributes` marks `to3000/` as binary so a checkout never converts the encodings or the line endings.

`cargo test --locked -p wl-fixtures to3000` regenerates the set in memory and compares it with the committed bytes. After a deliberate change of the generator, rewrite the files with `cargo test -p wl-fixtures to3000 -- --ignored write_the_committed_files`, review the diff of `expected.json` by hand, and update `MANIFEST_SHA256` in `crates/fixtures/src/to3000/tests.rs`.
