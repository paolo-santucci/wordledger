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
| Mapping of the real `TO30005D` schema | **Not built.** The mapping that ships (`crates/migration/mapping/to3000.v1.json`) was written from the specification and synthetic fixtures. It covers 12 simplified source tables and maps only a few columns of each. You supply the real mapping (below). |
| Clients, contacts, jobs, quotes, invoices, payments, allocations and prices appear in the application after activation | Works, for the columns the mapping sheet names. What each row becomes is described under "What the rows become". |
| Validation against the real 5D data | **Not done** (M7, waits for your sanitized dataset). Only synthetic data has been tried. |

The remaining gap is the real schema: the import has been proved on synthetic files only. Compare the result with TO3000 before you rely on it, and keep TO3000 until you have.

## What is never imported

Mail accounts and credentials, FTP accounts and credentials, and TO3000 access policy. The mapping sheet marks them as excluded, and the engine refuses a sheet that maps them. The inventory lists every skipped table and its row count, so nothing is dropped silently.

## Before you start

1. **Keep the original.** WordLedger opens your files read-only and never changes them. Still, work from a copy of the TO3000 database and of the Business folder.
2. **Install WordLedger** and create your dataset once in the application (no interface creates one by itself).
3. **Export the data to CSV** from TO3000 (its Advanced custom-query export, or the data export described in `ExportingTO30003DDataGuide.pdf`). One file per table, named `<table>.csv`. I did not verify the exact TO3000 menus; use the TO3000 help for them. The files can be semicolon- or comma-separated, with a header row.
4. **Limits:** at most 256 files and 256 MiB in total per run. A file name must be a plain name, not a path.
5. **Mapping.** The file name without `.csv` must equal a `source` in the mapping sheet (case-insensitive), and the header names must match the sheet's column `source` names. A file the sheet does not know is listed as **unknown** and kept unchanged, not interpreted. To use your real table and column names, copy `crates/migration/mapping/to3000.v1.json` to `<profile folder>/migration/to3000.v1.json` and edit it. The profile copy takes priority. The sheet must have `"version": 1`; each table says where it goes (`client`, `contact`, `job`, `quote`, `invoice`, `payment`, `payment_link`, `price_list`, `price_item`), `"opaque"` (kept byte for byte) or `{"excluded": "<reason>"}`. Money columns name their currency column, for example `"unit": "currency_column:currency"`. A complete example, for the synthetic files, is `tests/fixtures/to3000/sheet.v1.json`.

### Column targets

A column's `target` says which field it fills. Any other target is allowed: its values are kept as payloads and the report counts them.

| Entity | Targets |
|---|---|
| `client` | `source_id`, `name`, `company`, `address`, `country`, `vat_number`, `tax_code`, `currency`, `status`, `created_on`, `notes`, `email`, `phone` |
| `contact` | `source_id`, `client_source_id`, `name`, `role`, `email`, `phone`, `notes` |
| `job` | `source_id`, `client_source_id`, `invoice_source_id`, `title`, `status`, `currency`, `words`, `quantity`, `unit`, `rate`, `total`, `po_number`, `opened_on`, `deadline_on`, `completed_on`, `notes` |
| `quote` | `source_id`, `client_source_id`, `job_source_id`, `title`, `status`, `currency`, `total`, `requested_on`, `answered_on` |
| `invoice` | `source_id`, `client_source_id`, `number`, `status`, `final`, `void`, `currency`, `posted_total`, `rate`, `posted_base`, `issued_on`, `due_on`, `notes` |
| `payment` | `source_id`, `client_source_id`, `currency`, `amount`, `rate`, `posted_base`, `paid_on`, `method`, `reference`, `notes` |
| `payment_link` | `source_id`, `payment_source_id`, `invoice_source_id`, `amount`, `currency` |
| `price_list` | `source_id`, `name`, `currency`, `client_source_id` |
| `price_item` | `source_id`, `price_list_source_id`, `service`, `unit`, `price`, `valid_from` |

- `rate` of an invoice or a payment is base currency per one unit of the document currency. The currency of `posted_base` (its `unit`) becomes the base currency of the dataset, EUR when no column has that target. A sheet that names two is refused.
- A column with codes takes `"codes"`, which says what each source code means, for example `"codes": {"N": "open", "D": "delivered"}`. The meanings are: client `active`, `archived`, `client`, `prospect`; job `open`, `delivered`, `cancelled`; quote `received`, `corrected`, `accepted`, `rejected`; invoice `draft`, `issued`, `paid`, `void`; unit `words`, `hours`, `pages`, `flat`, `custom`. A code the sheet does not list is kept and reported.

The profile folder on Linux is `~/.local/share/wordledgerdev/` for the development build. A production location has not been fixed yet.

## Steps in the application (the owner's path)

Open **Migration**. Only the owner can sign off, activate or abandon; the command line and MCP cannot.

1. **Files.** Add each CSV by its path and choose **Read inventory**. Check the encoding, row counts and SHA-256 of every file, and the list of files the mapping does not know.
2. **Mapping.** Choose **Check the mapping**. Read the tables mapped, the tables kept unchanged, the tables left out and why, and the rows with problems (missing key, repeated key, a code the mapping does not know). Cell values are never shown. Fix the source files or the sheet, and repeat until you accept what is left.
3. **Staging.** Choose **Stage the dataset**. This builds a separate dataset under the profile (`imports/<run id>/`). Your active dataset is not touched. Cancel is available; staging again after a cancel or a crash resumes the same run and stages nothing twice.
4. **Reconciliation.** Compare record counts and posted totals per currency (in minor units) with the source. A row that could not be loaded is a discrepancy, and any discrepancy disables **Accept**. Read also the list **To check after the import**: it counts, per table and reason, the rows that were loaded with a doubt.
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

## What the rows become

- **Posted amounts are never recomputed.** When the jobs of an invoice do not add up to its posted total, the difference is an adjustment labelled `TO3000`. Tax is not mapped separately, so it is part of that adjustment.
- **Invoice** with a number, an issue date, a positive total and a base value or rate: an issued invoice. When the rate and the posted base value disagree, the posted base value is kept.
- **Invoice** without a rate and base value in a foreign currency, without a number, or with a total that is not positive: a read-only record, whose base value is shown as unavailable. Its last line shows the TO3000 number.
- **Invoice** that is not final, or has no issue date or total: a draft. The TO3000 number is in its notes.
- **Void** and **due** dates the source does not give are set to the issue date, and reported.
- **Payment link:** an allocation, with the exchange difference between the two posted base values. It is not loaded when it goes beyond what is open or joins two currencies or clients. A payment whose rate is unknown has no difference, never zero.
- **Invoice marked paid** without payments that cover it: stays open and is reported. No payment is made up.
- **Job** without an amount: loaded as needing review, so that it cannot be billed at zero.
- **Price list:** a service group with its services and prices. Of two prices for the same service, unit and currency the newest is active and the other is archived.
- Records get WordLedger codes (`CL-`, `JB-`, `IV-`, `PM-`, `QT-`). The link to each TO3000 key is in the dataset's id map.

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
- Not mapped: projects, credit notes, refunds, payment fees, tax as its own amount, languages of a job. Map such columns to a name of your own and they are kept as payloads.
- A run staged by an earlier version holds no business records and is not reused: stage again.
- Custom fields, saved filters, knowledgebase, `.PX15` queries and reports, templates and AnyCount notes: the sheet can keep a table as an opaque payload, but only `saved_filters` is set up that way in the shipped sheet.
- This guide is in English only.

## Where it is implemented

`crates/migration` (decoding, mapping, dry run, staging, reconciliation; `records/` makes the business records), `crates/persistence/src/import_load.rs` (loading), `crates/backend-local/src/imports.rs` (staging), `crates/backend-local/src/import_activation.rs` (signoff and activation), `apps/cli/src/commands/migration.rs`, `apps/gui/src/features/migration`. Requirements: spec section 8 (MIG-01 to MIG-03), FR-MIG-01 to FR-MIG-06.
