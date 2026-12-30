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
| Mapping of the real `TO30005D` schema | Works on synthetic files that have the real table and column names. The mapping that ships (`crates/migration/mapping/to3000.v1.json`) was written from the table and column list of a TO3000 5D database: 10 tables become records, 23 are kept unchanged and 5 are left out. |
| Clients, contacts, jobs, quotes, invoices, payments, allocations and prices appear in the application after activation | Works, for the columns the mapping sheet names. What each row becomes is described under "What the rows become". |
| Validation against the real 5D data | **Not done** (M7, waits for your sanitized dataset). Only synthetic data has been tried. |

The remaining gap is the real data: the import has been proved on synthetic files only. Compare the result with TO3000 before you rely on it, and keep TO3000 until you have.

## What is never imported

Mail accounts and credentials, FTP accounts and credentials, and TO3000 access policy. The mapping sheet marks them as excluded, and the engine refuses a sheet that maps them. The inventory lists every skipped table and its row count, so nothing is dropped silently.

## Before you start

1. **Keep the original.** WordLedger opens your files read-only and never changes them. Still, work from a copy of the TO3000 database and of the Business folder.
2. **Install WordLedger** and create your dataset once in the application (no interface creates one by itself).
3. **Export the data to CSV** with [`to3000-export.sql`](to3000-export.sql), in SQL Server Management Studio (SSMS) and on a restored copy of the database. The queries only read. They were written from the column list and have not been run against a TO3000 database yet.
   1. In SSMS, open **Tools > Options > Query Results > SQL Server > Results to Grid**. Turn on **Include column headers when copying or saving the results** and **Quote strings containing list separators when saving .csv results**. Leave **Retain CR/LF on copy or save** off. Then open a new query window, because the options apply to new windows only.
   2. Run the three checks at the top of the file. The base currency must be EUR, no invoice number may repeat for the same client, and every quote status other than `Unknown` needs a meaning in the mapping sheet (step 5).
   3. Run each query on its own, right-click the result, choose **Save Results As** and give the file the table name, for example `CLIENTS.csv`. The 14 tables of the first group are all needed, also when they are empty. The second group is optional.
4. **Limits:** at most 256 files and 256 MiB in total per run. A file name must be a plain name, not a path.
5. **Mapping.** The shipped sheet fits the files of step 3. To change it, copy `crates/migration/mapping/to3000.v1.json` to `<profile folder>/migration/to3000.v1.json` and edit it. The profile copy takes priority. You need this when:
   - **the quotes have a status other than `Unknown`**, which is read as received. Add it to the `codes` of `CQUO_STATUS`, for example `{"source": "CQUO_STATUS", "target": "status", "type": "code", "codes": {"Unknown": "received", "Sent": "received", "Accepted": "accepted"}}`. A status without a meaning is kept and reported, never guessed;
   - **the base currency is not EUR.** Change the `unit` of `CINV_TOTAL_B` and `CPAYM_TOTAL_B`.

### The mapping sheet

The file name without `.csv` must equal a `source` in the sheet (case-insensitive), and the header names must match the column `source` names. A file the sheet does not know is listed as **unknown** and kept unchanged, not interpreted.

- The sheet must have `"version": 1`. Each table says where it goes: an entity of the table below, `"opaque"` (kept byte for byte) or `{"excluded": "<reason>"}`.
- `"decimal_separator"` says how the files write decimals, `"."` or `","`. Without it the separator follows the field delimiter: a semicolon file is read with a decimal comma.
- Money columns name their currency column, for example `"unit": "currency_column:CURRENCY"`.
- `"lookups"` read a name through another table. `{"name": "CURRENCY", "column": "CURR_ID", "table": "CURR", "value": "CURR_NAME"}` adds a column `CURRENCY` with the `CURR_NAME` of the row of `CURR` whose key is in `CURR_ID`. With `"parent"`, the names above it come first, such as `Translation / EN>IT`. The other table must be in the sheet and among the files. An id it does not have gives no name.

A sheet for a different set of files, with a decimal comma and no lookups, is `tests/fixtures/to3000/sheet.v1.json`.

### Column targets

A column's `target` says which field it fills. Any other target is allowed: its values are kept as payloads and the report counts them.

| Entity | Targets |
|---|---|
| `client` | `source_id`, `name`, `company`, `address`, `address2`, `zip`, `city`, `state`, `country`, `vat_number`, `tax_code`, `currency`, `status`, `created_on`, `notes`, `email`, `email2`, `phone`, `phone2` |
| `contact` | `source_id`, `client_source_id`, `name`, `role`, `email`, `email2`, `phone`, `phone2`, `notes` |
| `project` | `source_id`, `client_source_id`, `name`, `status`, `started_on`, `deadline_on`, `completed_on` |
| `job` | `source_id`, `client_source_id`, `contact_source_id`, `project_source_id`, `invoice_source_id`, `title`, `service`, `status`, `currency`, `words`, `quantity`, `unit`, `rate`, `total`, `po_number`, `opened_on`, `deadline_on`, `completed_on`, `notes` |
| `quote` | `source_id`, `client_source_id`, `job_source_id`, `title`, `status`, `currency`, `total`, `requested_on`, `answered_on` |
| `quote_item` | `source_id`, `quote_source_id`, `name`, `service`, `unit`, `words`, `quantity`, `rate`, `total` |
| `invoice` | `source_id`, `client_source_id`, `number`, `status`, `final`, `void`, `currency`, `posted_total`, `rate`, `posted_base`, `issued_on`, `due_on`, `notes`; `discount1_total`, `discount1_value`, `discount1_label` and the same for `discount2`, `tax1` and `tax2`; `expense_total`, `expense_label`; `adjust_total`, `adjusted_on`, `adjust_notes`; `settled_total`, `credited_total` |
| `payment` | `source_id`, `client_source_id`, `currency`, `amount`, `rate`, `posted_base`, `paid_on`, `method`, `reference`, `notes` |
| `payment_link` | `source_id`, `payment_source_id`, `invoice_source_id`, `amount`, `currency` |
| `price_list` | `source_id`, `name`, `currency`, `client_source_id` |
| `price_item` | `source_id`, `price_list_source_id`, or `client_source_id` and `currency`; `service`, `unit`, `price`, `valid_from` |

- `rate` of an invoice or a payment is base currency per one unit of the document currency. The currency of `posted_base` (its `unit`) becomes the base currency of the dataset, EUR when no column has that target. A sheet that names two is refused.
- A column with codes takes `"codes"`, which says what each source code means, for example `"codes": {"N": "open", "D": "delivered"}`. The meanings are: client `active`, `archived`, `client`, `prospect`; project `open`, `completed`, `cancelled`; job `open`, `delivered`, `cancelled`; quote `received`, `corrected`, `accepted`, `rejected`; invoice `draft`, `issued`, `paid`, `void`; unit `words`, `hours`, `pages`, `flat`, `custom`. A code the sheet does not list is kept and reported.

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

- **Posted amounts are never recomputed.** The discounts, taxes and expenses of an invoice are kept one by one with their names and percentages, when together with the jobs they give exactly the posted total. When they do not, the whole difference is one adjustment labelled `TO3000`.
- **Settled without a payment:** the part of an invoice that TO3000 closed with an adjustment (`CINV_ADJUST_TOTAL`) is a settlement adjustment, not a payment.
- **Project** without a client: takes the client of its first job.
- **Client prices** without a price list: prices of the group `TO3000`, for one client or for all.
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
- A preserved TO3000 document number is stored with origin `legacy`. It counts as taken, and WordLedger will never issue it again. TO3000 can count the invoices of each client on their own, so several clients can have an invoice `0001`, and each keeps its number. A number repeated for the same client is refused.
- A NULL, an empty value and an unknown code stay three different states in the staged rows.

## If something goes wrong

- **A file changed during the run:** the run stops with `MIGRATION_SOURCE_CHANGED`. Start again from the inventory.
- **A discrepancy in the report:** reject or abandon. Nothing active changed.
- **After activating:** the prior dataset and the pre-activation backup are kept. Restore the backup to go back.
- **An activated import is labelled `restored`, not `imported`,** in the profile registry. This is a known limitation (the registry has no `imported` value); the provenance is in the dataset itself.

## Known limitations

- No `.bak` or `.mdf` reading: M7, and it needs a compatible SQL Server environment.
- **Credit notes and refunds are not loaded** as records. Their tables (`CN`, `CREFUNDS`, `CN_FINLINKS`) can be kept unchanged, and an invoice that had a credit note stays open for that amount and is listed under **To check after the import**.
- No reconciliation against your own data has been done yet: it is an M7 item.
- Not mapped: payment fees, languages of a job, suppliers and their jobs, invoices and payments, and the meaning of `CLIENT_TYPE`. The columns of a mapped table that the sheet does not name are kept as payloads.
- A run staged by an earlier version holds no business records and is not reused: stage again.
- Custom fields, saved filters, `.PX15` queries and reports, templates and AnyCount notes have no table in the shipped sheet, apart from the saved queries, the tasks and the knowledgebase, which are kept unchanged. Images and formatted text are not exported.
- This guide is in English only.

## Where it is implemented

`crates/migration` (decoding, mapping, dry run, staging, reconciliation; `records/` makes the business records), `crates/persistence/src/import_load.rs` (loading), `crates/backend-local/src/imports.rs` (staging), `crates/backend-local/src/import_activation.rs` (signoff and activation), `apps/cli/src/commands/migration.rs`, `apps/gui/src/features/migration`. Requirements: spec section 8 (MIG-01 to MIG-03), FR-MIG-01 to FR-MIG-06.
