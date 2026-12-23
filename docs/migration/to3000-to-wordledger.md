# How to migrate a database from TO3000 to WordLedger

This guide takes the data of a TO3000 installation into a separate WordLedger dataset, checks it against the source, and activates it only when you accept the result.

## Read this first: what works today

| Step | State |
|---|---|
| Read CSV exports (UTF-8, Windows-1252, UTF-16), list files and rows, hash every file | Works. |
| Dry run: map the files, report problems by row and column, never show cell values | Works. |
| Stage into a separate dataset, idempotent, resumable | Works. |
| Reconciliation report (record counts, posted totals per currency), signoff, activation with a backup first | Works for staged data. |
| Restore a TO3000 5D `.bak` or `.mdf` and read it directly | **Not built** (FR-MIG-04, milestone M7). Export CSV files instead. |
| Mapping of the real `TO30005D` schema | **Not built.** The mapping that ships (`crates/migration/mapping/to3000.v1.json`) was written from the specification and synthetic fixtures. It covers 12 simplified source tables. You supply the real mapping (below). |
| Rows of clients, contacts, jobs, quotes, invoices, payments and price lists appear in the application after activation | **No.** Staging keeps those rows in `staged_rows.jsonl` inside the staged dataset, and nothing loads them into the business tables yet. After activation the dataset holds the provenance (id map, skipped tables, source file records, opaque payloads, audit trail), not browsable clients or invoices. |
| Validation against the real 5D data | **Not done** (M7, waits for your sanitized dataset). Only synthetic data has been tried. |

So today the migration is a safe, checked **rehearsal and archive**: you can prove that the files were read, mapped and totalled correctly, and keep every source value. It is not yet a way to start working in WordLedger on your TO3000 history. Plan on that gap being closed before you rely on it.

## What is never imported

Mail accounts and credentials, FTP accounts and credentials, and TO3000 access policy. The mapping sheet marks them as excluded, and the engine refuses a sheet that maps them. The inventory lists every skipped table and its row count, so nothing is dropped silently.

## Before you start

1. **Keep the original.** WordLedger opens your files read-only and never changes them. Still, work from a copy of the TO3000 database and of the Business folder.
2. **Install WordLedger** and create your dataset once in the application (no interface creates one by itself).
3. **Export the data to CSV** from TO3000 (its Advanced custom-query export, or the data export described in `ExportingTO30003DDataGuide.pdf`). One file per table, named `<table>.csv`. I did not verify the exact TO3000 menus; use the TO3000 help for them. The files can be semicolon- or comma-separated, with a header row.
4. **Limits:** at most 256 files and 256 MiB in total per run. A file name must be a plain name, not a path.
5. **Mapping.** The file name without `.csv` must equal a `source` in the mapping sheet (case-insensitive), and the header names must match the sheet's column `source` names. A file the sheet does not know is listed as **unknown** and kept unchanged, not interpreted. To use your real table and column names, copy `crates/migration/mapping/to3000.v1.json` to `<profile folder>/migration/to3000.v1.json` and edit it. The profile copy takes priority. The sheet must have `"version": 1`; each table says where it goes (`client`, `contact`, `job`, `quote`, `invoice`, `payment`, `payment_link`, `price_list`), `"opaque"` (kept byte for byte) or `{"excluded": "<reason>"}`. Money columns name their currency column, for example `"unit": "currency_column:currency"`.

The profile folder on Linux is `~/.local/share/wordledgerdev/` for the development build. A production location has not been fixed yet.

## Steps in the application (the owner's path)

Open **Migration**. Only the owner can sign off, activate or abandon; the command line and MCP cannot.

1. **Files.** Add each CSV by its path and choose **Read inventory**. Check the encoding, row counts and SHA-256 of every file, and the list of files the mapping does not know.
2. **Mapping.** Choose **Check the mapping**. Read the tables mapped, the tables kept unchanged, the tables left out and why, and the rows with problems (missing key, repeated key, a code the mapping does not know). Cell values are never shown. Fix the source files or the sheet, and repeat until you accept what is left.
3. **Staging.** Choose **Stage the dataset**. This builds a separate dataset under the profile (`imports/<run id>/`). Your active dataset is not touched. Cancel is available; staging again after a cancel or a crash resumes the same run and stages nothing twice.
4. **Reconciliation.** Compare record counts and posted totals per currency (in minor units) with the source. Any discrepancy disables **Accept**.
5. **Signoff.** Type `ACTIVATE` and choose **Accept and activate**, or choose **Reject**, or **Abandon the staged dataset**. Accepting makes a backup first and keeps the dataset you used before as the prior dataset.

## Steps on the command line (checks only)

Command line access is off until you enable it in the application. The command line reads your files and sends their bytes; it never sends a path to the backend.

```bash
wordledger-cli migration inventory --input clients.csv --input invoices.csv
wordledger-cli migration dry-run   --input clients.csv --input invoices.csv
wordledger-cli migration stage     --input clients.csv --input invoices.csv \
    --idempotency-key my-run-1 --dry-run
wordledger-cli migration stage     --input clients.csv --input invoices.csv \
    --idempotency-key my-run-1 --confirm <digest shown by the dry run>
wordledger-cli migration report <run id>
```

`stage` without `--dry-run` or `--confirm` is refused and reads nothing. Signoff, activation and abandon have no command.

## Checking the result

- The reconciliation report has a hash. Keep it with the source files' SHA-256 values: together they prove what was read.
- A preserved TO3000 document number is stored with origin `legacy`. It counts as taken, and WordLedger will never issue it again. A number repeated in the source is refused.
- A NULL, an empty value and an unknown code stay three different states in the staged rows.

## If something goes wrong

- **A file changed during the run:** the run stops with `MIGRATION_SOURCE_CHANGED`. Start again from the inventory.
- **A discrepancy in the report:** reject or abandon. Nothing active changed.
- **After activating:** the prior dataset and the pre-activation backup are kept. Restore the backup to go back.
- **An activated import is labelled `restored`, not `imported`,** in the profile registry. This is a known limitation (the registry has no `imported` value); the provenance is in the dataset itself.

## Known limitations

- No `.bak` or `.mdf` reading: M7, and it needs a compatible SQL Server environment.
- The shipped mapping is a stand-in; the real 5D column mapping and a data-level reconciliation against your sanitized dataset are M7 items.
- The mapped rows are not loaded into the business tables (see the table at the top).
- Custom fields, saved filters, knowledgebase, `.PX15` queries and reports, templates and AnyCount notes: the sheet can keep a table as an opaque payload, but only `saved_filters` is set up that way in the shipped sheet.
- This guide is in English only.

## Where it is implemented

`crates/migration` (decoding, mapping, dry run, staging, reconciliation), `crates/backend-local/src/imports.rs` (staging), `crates/backend-local/src/import_activation.rs` (signoff and activation), `apps/cli/src/commands/migration.rs`, `apps/gui/src/features/migration`. Requirements: spec section 8 (MIG-01 to MIG-03), FR-MIG-01 to FR-MIG-06.
