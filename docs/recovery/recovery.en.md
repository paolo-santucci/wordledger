# Recovering WordLegger data without WordLegger

This guide reads a backup archive, or a damaged dataset, with standard tools only: `age` or `rage`, `unzip` and the `sqlite3` command-line shell.

A backup is one file, `wordlegger-<date>-<run>.zip.age` (encrypted) or `.zip` (not encrypted). It contains:

| Path | Content |
|---|---|
| `database/business.sqlite` | the database |
| `export/json/`, `export/csv/` | every table as text; where CSV cannot tell an empty value from a missing one, JSON is authoritative |
| `files/` | the managed documents, named by their SHA-256; `export/csv/file.csv` maps each one to its original name |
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

Stay in the `restored` folder. The first command must print `ok` and nothing else. The counts must equal `summary.counts` in `manifest.json`. The sums in the last output (column, currency, sum) must equal `summary.totals`. Amounts are stored as integers in the smallest unit of their currency (cents for EUR).

```powershell
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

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

Stay in the `restored` folder. The first command must print `ok` and nothing else. The counts must equal `summary.counts` in `manifest.json`. The sums in the last output (column, currency, sum) must equal `summary.totals`. Amounts are stored as integers in the smallest unit of their currency (cents for EUR).

```sh
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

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
