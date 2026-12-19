# Recovering WordLegger data without WordLegger

This guide reads a backup archive, or a damaged dataset, with standard tools only: `age` or `rage`, `unzip` and the `sqlite3` command-line shell.

A backup is one file, `wordlegger-<date>-<run>.zip.age` (encrypted) or `.zip` (not encrypted). It contains:

| Path | Content |
|---|---|
| `database/business.sqlite` | the database |
| `export/json/`, `export/csv/` | every table as text; where CSV cannot tell an empty value from a missing one, JSON is authoritative |
| `files/` | the managed documents, named by their SHA-256 (the folder is the first two characters of the hash); `export/csv/file.csv` maps each one to its original name. From schema 6 it also holds issued PDFs, renditions, template files and bundles. From schema 7 it also holds the preserved TO3000 source values of a migration, as blobs: `export/csv/mig_payload.csv` lists each one, and its `blob_sha256` is the name of the file in `files/`. The search index is not in the archive: WordLegger rebuilds it from the data. To find the original PDF of an issued document, look in `export/csv/doc_rendition.csv` for the row with the record and `role` `original`: its `pdf_sha256` is the name of the file in `files/` |
| `schema/` | the SQL schema and a data dictionary |
| `manifest.json`, `SHA256SUMS` | counts, totals and the hash of every entry |
| `README-RECOVERY.txt`, `settings/profile-settings.json` | a pointer to this guide; the language, encryption and schedule settings, for reference only (they are not restored) |

Before you start:

- To open an encrypted backup you need the identity file that matches it (a text file with a line starting `AGE-SECRET-KEY-1`). Without it the backup cannot be opened by anyone.
- Work on copies, in a new empty folder. Never edit the only copy of a backup.
- Decrypted and extracted data is not protected: delete it when you have finished.
- In the commands, `identity.txt`, `archive.zip.age` and `archive.zip` stand for your files: copy them into the working folder under these names. Replace `DATASET_ID` with the folder name you find.

## Windows

The profile folder is `%LOCALAPPDATA%\WordLegger\WordLeggerDev\data`; a named development profile is in its `profiles\dev-NAME` subfolder. Use PowerShell.

### 1. Check the tools

Install `age` (or `rage`; one of the two is enough), `unzip` and `sqlite3`, then check that they run.

```powershell
age --version
rage --version
unzip -v
sqlite3 --version
```

### 2. Decrypt the backup

Skip this step for a backup that already ends in `.zip`. With `age`:

```powershell
age -d -i identity.txt -o archive.zip archive.zip.age
```

Or with `rage`:

```powershell
rage -d -i identity.txt -o archive.zip archive.zip.age
```

### 3. Extract and verify

Extract into a new folder.

```powershell
unzip archive.zip -d restored
cd restored
```

Compare every file with its recorded hash. Any mismatch or failure means the copy is damaged: use another backup.

```powershell
Get-Content SHA256SUMS | ForEach-Object { $hash, $path = $_ -split '  ', 2; if ((Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash -ne $hash) { "MISMATCH $path" } }
```

No output means that every file matches.

### 4. Check the database

Stay in the `restored` folder. Open `manifest.json` and read `schema_version`: it says which commands fit this archive.

- `3`: run the first set of commands only. The tables and columns of the other sets do not exist in such an archive.
- `4`: run the first set and then the second set. The tables of the third set do not exist in such an archive.
- `5`: run the first three sets, one after the other. The tables of the fourth set do not exist in such an archive.
- `6`: run the first four sets, one after the other. The tables of the fifth set do not exist in such an archive.
- `7`: run all five sets, one after the other.

First set, for schema 3, 4, 5, 6 and 7. The first command must print `ok` and nothing else. The second prints the rows of each table (table, rows), the third the sums of the money columns (column, currency, sum).

```powershell
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Second set, for schema 4, 5, 6 and 7. It counts the other tables and sums the other money columns.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

Third set, for schema 5, 6 and 7. The first command counts the 21 finance tables (their names start with `fin_`), the second sums their money columns (their names end in `_minor`), leaving out empty values.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'fin_bank_fee', count(*) FROM fin_bank_fee UNION ALL SELECT 'fin_batch_item', count(*) FROM fin_batch_item UNION ALL SELECT 'fin_batch_run', count(*) FROM fin_batch_run UNION ALL SELECT 'fin_cash_reversal', count(*) FROM fin_cash_reversal UNION ALL SELECT 'fin_component', count(*) FROM fin_component UNION ALL SELECT 'fin_credit_note', count(*) FROM fin_credit_note UNION ALL SELECT 'fin_credit_note_line', count(*) FROM fin_credit_note_line UNION ALL SELECT 'fin_document_number', count(*) FROM fin_document_number UNION ALL SELECT 'fin_exchange_rate', count(*) FROM fin_exchange_rate UNION ALL SELECT 'fin_invoice', count(*) FROM fin_invoice UNION ALL SELECT 'fin_invoice_line', count(*) FROM fin_invoice_line UNION ALL SELECT 'fin_job_billing', count(*) FROM fin_job_billing UNION ALL SELECT 'fin_numbering_counter', count(*) FROM fin_numbering_counter UNION ALL SELECT 'fin_numbering_sequence', count(*) FROM fin_numbering_sequence UNION ALL SELECT 'fin_payment', count(*) FROM fin_payment UNION ALL SELECT 'fin_rate_snapshot', count(*) FROM fin_rate_snapshot UNION ALL SELECT 'fin_refund', count(*) FROM fin_refund UNION ALL SELECT 'fin_reversal', count(*) FROM fin_reversal UNION ALL SELECT 'fin_settlement', count(*) FROM fin_settlement UNION ALL SELECT 'fin_settlement_leg', count(*) FROM fin_settlement_leg UNION ALL SELECT 'fin_share_adjustment', count(*) FROM fin_share_adjustment;"
sqlite3 -readonly database/business.sqlite "SELECT 'fin_invoice.lines_total_minor', currency, sum(lines_total_minor) FROM fin_invoice WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.net_minor', currency, sum(net_minor) FROM fin_invoice WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_invoice WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_total_minor', currency, sum(tax_total_minor) FROM fin_invoice WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.total_minor', currency, sum(total_minor) FROM fin_invoice WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.base_total_minor', base_currency, sum(base_total_minor) FROM fin_invoice WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM fin_invoice_line l JOIN fin_invoice i ON i.id=l.invoice_id WHERE l.amount_minor IS NOT NULL GROUP BY i.currency UNION ALL SELECT 'fin_component.fixed_minor', coalesce(i.currency, n.currency), sum(c.fixed_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.fixed_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.basis_minor', coalesce(i.currency, n.currency), sum(c.basis_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.basis_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.amount_minor', coalesce(i.currency, n.currency), sum(c.amount_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.amount_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_credit_note.lines_total_minor', currency, sum(lines_total_minor) FROM fin_credit_note WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.net_minor', currency, sum(net_minor) FROM fin_credit_note WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_credit_note WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_total_minor', currency, sum(tax_total_minor) FROM fin_credit_note WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.total_minor', currency, sum(total_minor) FROM fin_credit_note WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.reduction_minor', currency, sum(reduction_minor) FROM fin_credit_note WHERE reduction_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.refundable_minor', currency, sum(refundable_minor) FROM fin_credit_note WHERE refundable_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.base_total_minor', base_currency, sum(base_total_minor) FROM fin_credit_note WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_credit_note_line.amount_minor', n.currency, sum(l.amount_minor) FROM fin_credit_note_line l JOIN fin_credit_note n ON n.id=l.credit_note_id WHERE l.amount_minor IS NOT NULL GROUP BY n.currency UNION ALL SELECT 'fin_payment.gross_minor', currency, sum(gross_minor) FROM fin_payment WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.observed_net_minor', currency, sum(observed_net_minor) FROM fin_payment WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_payment WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_refund.gross_minor', currency, sum(gross_minor) FROM fin_refund WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.observed_net_minor', currency, sum(observed_net_minor) FROM fin_refund WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_refund WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_bank_fee.amount_minor', currency, sum(amount_minor) FROM fin_bank_fee WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_bank_fee.base_minor', base_currency, sum(base_minor) FROM fin_bank_fee WHERE base_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement.difference_minor', base_currency, sum(difference_minor) FROM fin_settlement WHERE difference_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement_leg.amount_minor', currency, sum(amount_minor) FROM fin_settlement_leg WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_settlement_leg.base_minor', s.base_currency, sum(l.base_minor) FROM fin_settlement_leg l JOIN fin_settlement s ON s.id=l.settlement_id WHERE l.base_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.base_delta_minor', s.base_currency, sum(a.base_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.base_delta_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.difference_delta_minor', s.base_currency, sum(a.difference_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.difference_delta_minor IS NOT NULL GROUP BY s.base_currency;"
```

Fourth set, for schema 6 and 7. It counts the 16 tables that schema 6 adds for the issuer, issued documents, folders and templates (their names start with `doc_`, `fs_` or `tpl_`). None of them has a money column, so there is nothing to sum. The `blob` table is not counted: it gives no line.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'doc_facts', count(*) FROM doc_facts UNION ALL SELECT 'doc_issue_journal', count(*) FROM doc_issue_journal UNION ALL SELECT 'doc_issuer', count(*) FROM doc_issuer UNION ALL SELECT 'doc_rendition', count(*) FROM doc_rendition UNION ALL SELECT 'fs_entry', count(*) FROM fs_entry UNION ALL SELECT 'fs_entry_version', count(*) FROM fs_entry_version UNION ALL SELECT 'fs_folder_template', count(*) FROM fs_folder_template UNION ALL SELECT 'fs_incident', count(*) FROM fs_incident UNION ALL SELECT 'fs_operation', count(*) FROM fs_operation UNION ALL SELECT 'fs_operation_step', count(*) FROM fs_operation_step UNION ALL SELECT 'fs_record_folder', count(*) FROM fs_record_folder UNION ALL SELECT 'tpl_default', count(*) FROM tpl_default UNION ALL SELECT 'tpl_legacy_source', count(*) FROM tpl_legacy_source UNION ALL SELECT 'tpl_template', count(*) FROM tpl_template UNION ALL SELECT 'tpl_version', count(*) FROM tpl_version UNION ALL SELECT 'tpl_version_file', count(*) FROM tpl_version_file;"
```

Fifth set, only for schema 7. It counts the 18 tables that schema 7 adds for proposals, saved views, time entries, the knowledge base, reminders, imports and the TO3000 migration (their names start with `act_`, `ui_`, `time_`, `kb_`, `cal_`, `imp_` or `mig_`). None of them has a money column, so there is nothing to sum.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'act_proposal', count(*) FROM act_proposal UNION ALL SELECT 'act_proposal_target', count(*) FROM act_proposal_target UNION ALL SELECT 'ui_saved_view', count(*) FROM ui_saved_view UNION ALL SELECT 'time_session', count(*) FROM time_session UNION ALL SELECT 'time_interval', count(*) FROM time_interval UNION ALL SELECT 'time_entry', count(*) FROM time_entry UNION ALL SELECT 'time_entry_correction', count(*) FROM time_entry_correction UNION ALL SELECT 'kb_article', count(*) FROM kb_article UNION ALL SELECT 'kb_attachment', count(*) FROM kb_attachment UNION ALL SELECT 'cal_reminder', count(*) FROM cal_reminder UNION ALL SELECT 'imp_run', count(*) FROM imp_run UNION ALL SELECT 'imp_row', count(*) FROM imp_row UNION ALL SELECT 'mig_run', count(*) FROM mig_run UNION ALL SELECT 'mig_source_file', count(*) FROM mig_source_file UNION ALL SELECT 'mig_id_map', count(*) FROM mig_id_map UNION ALL SELECT 'mig_payload', count(*) FROM mig_payload UNION ALL SELECT 'mig_skipped', count(*) FROM mig_skipped UNION ALL SELECT 'mig_signoff', count(*) FROM mig_signoff;"
```

The counts must equal `summary.counts` in `manifest.json` and the sums must equal `summary.totals`; for schema 4, take the lines of the first two sets together; for schema 5, the lines of the first three; for schema 6, the lines of the first four; for schema 7, the lines of all five. A currency with nothing to sum gives no line. Amounts are stored as integers in the smallest unit of their currency (cents for EUR).

### 5. Recover a damaged database

Use this when WordLegger reports that the database cannot be opened and no backup can be restored. Close WordLegger and every program that uses it (the command line and MCP interfaces too). Recovery works on a copy: the original files stay as they are.

If you have already used *Copy aside* in WordLegger, the copy is in a subfolder of the `quarantine` folder of the profile, named by date; its `copy.json` lists each file with its hash, or as missing. Copy the subfolder that holds `business.sqlite` into a new folder named `recovery-work`, go into it and continue with the extraction commands below. Otherwise copy the whole profile folder into a new folder:

```powershell
Copy-Item -Recurse "$env:LOCALAPPDATA\WordLegger\WordLeggerDev\data" recovery-work
Get-ChildItem -Recurse recovery-work -Filter business.sqlite
```

The active database is normally under `datasets`; a profile created by an early version can have it directly in the profile folder. The `protection` folder can hold copies made before upgrades: try them first. Go to the folder of the database:

```powershell
cd recovery-work\datasets\DATASET_ID
```

Extract whatever can be read into a new database:

```powershell
sqlite3 business.sqlite ".output recovered.sql" ".recover"
sqlite3 recovered.sqlite ".read recovered.sql"
sqlite3 recovered.sqlite "PRAGMA integrity_check;" ".tables"
```

`.recover` cannot guarantee completeness: compare the result with your documents. Rows it could not attribute to a table are in `lost_and_found`. Keep `recovered.sqlite` for consultation and do not copy it into the profile folder.

`.recover` needs a `sqlite3` built with the `sqlite_dbpage` table. If it answers `no such table: sqlite_dbpage` (the package of some Linux distributions does, Ubuntu 24.04 among them), use the official command-line tools from <https://sqlite.org/download.html>.

### 6. Set a damaged profile registry aside

When WordLegger reports a damaged profile registry (`profile.sqlite`), it cannot create or restore anything in that profile. Do not delete or move `profile.sqlite` alone. Close WordLegger and rename the whole profile folder; nothing is deleted:

```powershell
Rename-Item "$env:LOCALAPPDATA\WordLegger\WordLeggerDev\data" data.damaged
```

Start WordLegger again: it finds an empty profile. Then restore your latest backup with *Restore a backup*, or recover the data with step 5 from the renamed folder. Backup destinations, the recipient, the schedule, the language and the external access policy must be set again.

## Linux

The profile folder is `~/.local/share/wordleggerdev` (under `$XDG_DATA_HOME` when set); a named development profile is in its `profiles/dev-NAME` subfolder. For the Flatpak it is `~/.var/app/io.github.paolosantucci.WordLegger/data/wordleggerdev`: use that path in the commands.

### 1. Check the tools

Install `age` (or `rage`; one of the two is enough), `unzip` and `sqlite3`, then check that they run.

```sh
age --version
rage --version
unzip -v
sqlite3 --version
```

### 2. Decrypt the backup

Skip this step for a backup that already ends in `.zip`. With `age`:

```sh
age -d -i identity.txt -o archive.zip archive.zip.age
```

Or with `rage`:

```sh
rage -d -i identity.txt -o archive.zip archive.zip.age
```

### 3. Extract and verify

Extract into a new folder.

```sh
unzip archive.zip -d restored
cd restored
```

Compare every file with its recorded hash. Any mismatch or failure means the copy is damaged: use another backup.

```sh
sha256sum -c SHA256SUMS
```

Every line must end in `OK`.

### 4. Check the database

Stay in the `restored` folder. Open `manifest.json` and read `schema_version`: it says which commands fit this archive.

- `3`: run the first set of commands only. The tables and columns of the other sets do not exist in such an archive.
- `4`: run the first set and then the second set. The tables of the third set do not exist in such an archive.
- `5`: run the first three sets, one after the other. The tables of the fourth set do not exist in such an archive.
- `6`: run all four sets, one after the other.

First set, for schema 3, 4, 5, 6 and 7. The first command must print `ok` and nothing else. The second prints the rows of each table (table, rows), the third the sums of the money columns (column, currency, sum).

```sh
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Second set, for schema 4, 5, 6 and 7. It counts the other tables and sums the other money columns.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

Third set, for schema 5, 6 and 7. The first command counts the 21 finance tables (their names start with `fin_`), the second sums their money columns (their names end in `_minor`), leaving out empty values.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'fin_bank_fee', count(*) FROM fin_bank_fee UNION ALL SELECT 'fin_batch_item', count(*) FROM fin_batch_item UNION ALL SELECT 'fin_batch_run', count(*) FROM fin_batch_run UNION ALL SELECT 'fin_cash_reversal', count(*) FROM fin_cash_reversal UNION ALL SELECT 'fin_component', count(*) FROM fin_component UNION ALL SELECT 'fin_credit_note', count(*) FROM fin_credit_note UNION ALL SELECT 'fin_credit_note_line', count(*) FROM fin_credit_note_line UNION ALL SELECT 'fin_document_number', count(*) FROM fin_document_number UNION ALL SELECT 'fin_exchange_rate', count(*) FROM fin_exchange_rate UNION ALL SELECT 'fin_invoice', count(*) FROM fin_invoice UNION ALL SELECT 'fin_invoice_line', count(*) FROM fin_invoice_line UNION ALL SELECT 'fin_job_billing', count(*) FROM fin_job_billing UNION ALL SELECT 'fin_numbering_counter', count(*) FROM fin_numbering_counter UNION ALL SELECT 'fin_numbering_sequence', count(*) FROM fin_numbering_sequence UNION ALL SELECT 'fin_payment', count(*) FROM fin_payment UNION ALL SELECT 'fin_rate_snapshot', count(*) FROM fin_rate_snapshot UNION ALL SELECT 'fin_refund', count(*) FROM fin_refund UNION ALL SELECT 'fin_reversal', count(*) FROM fin_reversal UNION ALL SELECT 'fin_settlement', count(*) FROM fin_settlement UNION ALL SELECT 'fin_settlement_leg', count(*) FROM fin_settlement_leg UNION ALL SELECT 'fin_share_adjustment', count(*) FROM fin_share_adjustment;"
sqlite3 -readonly database/business.sqlite "SELECT 'fin_invoice.lines_total_minor', currency, sum(lines_total_minor) FROM fin_invoice WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.net_minor', currency, sum(net_minor) FROM fin_invoice WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_invoice WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_total_minor', currency, sum(tax_total_minor) FROM fin_invoice WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.total_minor', currency, sum(total_minor) FROM fin_invoice WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.base_total_minor', base_currency, sum(base_total_minor) FROM fin_invoice WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM fin_invoice_line l JOIN fin_invoice i ON i.id=l.invoice_id WHERE l.amount_minor IS NOT NULL GROUP BY i.currency UNION ALL SELECT 'fin_component.fixed_minor', coalesce(i.currency, n.currency), sum(c.fixed_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.fixed_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.basis_minor', coalesce(i.currency, n.currency), sum(c.basis_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.basis_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.amount_minor', coalesce(i.currency, n.currency), sum(c.amount_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.amount_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_credit_note.lines_total_minor', currency, sum(lines_total_minor) FROM fin_credit_note WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.net_minor', currency, sum(net_minor) FROM fin_credit_note WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_credit_note WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_total_minor', currency, sum(tax_total_minor) FROM fin_credit_note WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.total_minor', currency, sum(total_minor) FROM fin_credit_note WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.reduction_minor', currency, sum(reduction_minor) FROM fin_credit_note WHERE reduction_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.refundable_minor', currency, sum(refundable_minor) FROM fin_credit_note WHERE refundable_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.base_total_minor', base_currency, sum(base_total_minor) FROM fin_credit_note WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_credit_note_line.amount_minor', n.currency, sum(l.amount_minor) FROM fin_credit_note_line l JOIN fin_credit_note n ON n.id=l.credit_note_id WHERE l.amount_minor IS NOT NULL GROUP BY n.currency UNION ALL SELECT 'fin_payment.gross_minor', currency, sum(gross_minor) FROM fin_payment WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.observed_net_minor', currency, sum(observed_net_minor) FROM fin_payment WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_payment WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_refund.gross_minor', currency, sum(gross_minor) FROM fin_refund WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.observed_net_minor', currency, sum(observed_net_minor) FROM fin_refund WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_refund WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_bank_fee.amount_minor', currency, sum(amount_minor) FROM fin_bank_fee WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_bank_fee.base_minor', base_currency, sum(base_minor) FROM fin_bank_fee WHERE base_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement.difference_minor', base_currency, sum(difference_minor) FROM fin_settlement WHERE difference_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement_leg.amount_minor', currency, sum(amount_minor) FROM fin_settlement_leg WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_settlement_leg.base_minor', s.base_currency, sum(l.base_minor) FROM fin_settlement_leg l JOIN fin_settlement s ON s.id=l.settlement_id WHERE l.base_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.base_delta_minor', s.base_currency, sum(a.base_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.base_delta_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.difference_delta_minor', s.base_currency, sum(a.difference_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.difference_delta_minor IS NOT NULL GROUP BY s.base_currency;"
```

Fourth set, for schema 6 and 7. It counts the 16 tables that schema 6 adds for the issuer, issued documents, folders and templates (their names start with `doc_`, `fs_` or `tpl_`). None of them has a money column, so there is nothing to sum. The `blob` table is not counted: it gives no line.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'doc_facts', count(*) FROM doc_facts UNION ALL SELECT 'doc_issue_journal', count(*) FROM doc_issue_journal UNION ALL SELECT 'doc_issuer', count(*) FROM doc_issuer UNION ALL SELECT 'doc_rendition', count(*) FROM doc_rendition UNION ALL SELECT 'fs_entry', count(*) FROM fs_entry UNION ALL SELECT 'fs_entry_version', count(*) FROM fs_entry_version UNION ALL SELECT 'fs_folder_template', count(*) FROM fs_folder_template UNION ALL SELECT 'fs_incident', count(*) FROM fs_incident UNION ALL SELECT 'fs_operation', count(*) FROM fs_operation UNION ALL SELECT 'fs_operation_step', count(*) FROM fs_operation_step UNION ALL SELECT 'fs_record_folder', count(*) FROM fs_record_folder UNION ALL SELECT 'tpl_default', count(*) FROM tpl_default UNION ALL SELECT 'tpl_legacy_source', count(*) FROM tpl_legacy_source UNION ALL SELECT 'tpl_template', count(*) FROM tpl_template UNION ALL SELECT 'tpl_version', count(*) FROM tpl_version UNION ALL SELECT 'tpl_version_file', count(*) FROM tpl_version_file;"
```

Fifth set, only for schema 7. It counts the 18 tables that schema 7 adds for proposals, saved views, time entries, the knowledge base, reminders, imports and the TO3000 migration (their names start with `act_`, `ui_`, `time_`, `kb_`, `cal_`, `imp_` or `mig_`). None of them has a money column, so there is nothing to sum.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'act_proposal', count(*) FROM act_proposal UNION ALL SELECT 'act_proposal_target', count(*) FROM act_proposal_target UNION ALL SELECT 'ui_saved_view', count(*) FROM ui_saved_view UNION ALL SELECT 'time_session', count(*) FROM time_session UNION ALL SELECT 'time_interval', count(*) FROM time_interval UNION ALL SELECT 'time_entry', count(*) FROM time_entry UNION ALL SELECT 'time_entry_correction', count(*) FROM time_entry_correction UNION ALL SELECT 'kb_article', count(*) FROM kb_article UNION ALL SELECT 'kb_attachment', count(*) FROM kb_attachment UNION ALL SELECT 'cal_reminder', count(*) FROM cal_reminder UNION ALL SELECT 'imp_run', count(*) FROM imp_run UNION ALL SELECT 'imp_row', count(*) FROM imp_row UNION ALL SELECT 'mig_run', count(*) FROM mig_run UNION ALL SELECT 'mig_source_file', count(*) FROM mig_source_file UNION ALL SELECT 'mig_id_map', count(*) FROM mig_id_map UNION ALL SELECT 'mig_payload', count(*) FROM mig_payload UNION ALL SELECT 'mig_skipped', count(*) FROM mig_skipped UNION ALL SELECT 'mig_signoff', count(*) FROM mig_signoff;"
```

The counts must equal `summary.counts` in `manifest.json` and the sums must equal `summary.totals`; for schema 4, take the lines of the first two sets together; for schema 5, the lines of the first three; for schema 6, the lines of the first four; for schema 7, the lines of all five. A currency with nothing to sum gives no line. Amounts are stored as integers in the smallest unit of their currency (cents for EUR).

### 5. Recover a damaged database

Use this when WordLegger reports that the database cannot be opened and no backup can be restored. Close WordLegger and every program that uses it (the command line and MCP interfaces too). Recovery works on a copy: the original files stay as they are.

If you have already used *Copy aside* in WordLegger, the copy is in a subfolder of the `quarantine` folder of the profile, named by date; its `copy.json` lists each file with its hash, or as missing. Copy the subfolder that holds `business.sqlite` into a new folder named `recovery-work`, go into it and continue with the extraction commands below. Otherwise copy the whole profile folder into a new folder:

```sh
cp -a "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev" recovery-work
find recovery-work -name business.sqlite
```

The active database is normally under `datasets`; a profile created by an early version can have it directly in the profile folder. The `protection` folder can hold copies made before upgrades: try them first. Go to the folder of the database:

```sh
cd recovery-work/datasets/DATASET_ID
```

Extract whatever can be read into a new database:

```sh
sqlite3 business.sqlite ".output recovered.sql" ".recover"
sqlite3 recovered.sqlite ".read recovered.sql"
sqlite3 recovered.sqlite "PRAGMA integrity_check;" ".tables"
```

`.recover` cannot guarantee completeness: compare the result with your documents. Rows it could not attribute to a table are in `lost_and_found`. Keep `recovered.sqlite` for consultation and do not copy it into the profile folder.

`.recover` needs a `sqlite3` built with the `sqlite_dbpage` table. If it answers `no such table: sqlite_dbpage` (the package of some Linux distributions does, Ubuntu 24.04 among them), use the official command-line tools from <https://sqlite.org/download.html>.

### 6. Set a damaged profile registry aside

When WordLegger reports a damaged profile registry (`profile.sqlite`), it cannot create or restore anything in that profile. Do not delete or move `profile.sqlite` alone. Close WordLegger and rename the whole profile folder; nothing is deleted:

```sh
mv "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev" "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev.damaged"
```

Start WordLegger again: it finds an empty profile. Then restore your latest backup with *Restore a backup*, or recover the data with step 5 from the renamed folder. Backup destinations, the recipient, the schedule, the language and the external access policy must be set again.
