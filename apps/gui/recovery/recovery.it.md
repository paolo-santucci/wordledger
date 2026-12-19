# Recuperare i dati di WordLegger senza WordLegger

Questa guida legge un archivio di backup, o un archivio dati danneggiato, usando solo strumenti standard: `age` o `rage`, `unzip` e la riga di comando `sqlite3`.

Un backup è un solo file, `wordlegger-<data>-<esecuzione>.zip.age` (cifrato) o `.zip` (non cifrato). Contiene:

| Percorso | Contenuto |
|---|---|
| `database/business.sqlite` | il database |
| `export/json/`, `export/csv/` | ogni tabella in formato testo; dove il CSV non distingue un valore vuoto da uno mancante, fa fede il JSON |
| `files/` | i documenti gestiti, con il loro SHA-256 come nome (la cartella è formata dai primi due caratteri dell'hash); `export/csv/file.csv` associa ciascuno al nome originale. Dallo schema 6 contiene anche i PDF emessi, le rendition, i file dei modelli e i bundle. Dallo schema 7 contiene anche i valori di origine TO3000 conservati: sono blob, che si trovano tramite `export/csv/mig_payload.csv` (colonna `blob_sha256`). L'indice di ricerca non è nell'archivio, perché viene ricostruito. Per trovare il PDF originale di un documento emesso, cerca in `export/csv/doc_rendition.csv` la riga con il record e `role` `original`: il suo `pdf_sha256` è il nome del file in `files/` |
| `schema/` | lo schema SQL e un dizionario dei dati |
| `manifest.json`, `SHA256SUMS` | conteggi, totali e hash di ogni voce |
| `README-RECOVERY.txt`, `settings/profile-settings.json` | il rimando a questa guida; le impostazioni di lingua, cifratura e pianificazione, solo per consultazione (non vengono ripristinate) |

Prima di iniziare:

- Per aprire un backup cifrato serve il file di identità corrispondente (un file di testo con una riga che inizia con `AGE-SECRET-KEY-1`). Senza, nessuno può aprire il backup.
- Lavora su copie, in una cartella nuova e vuota. Non modificare mai l'unica copia di un backup.
- I dati decifrati ed estratti non sono protetti: cancellali quando hai finito.
- Nei comandi, `identity.txt`, `archive.zip.age` e `archive.zip` indicano i tuoi file: copiali nella cartella di lavoro con questi nomi. Sostituisci `DATASET_ID` con il nome della cartella che trovi.

## Windows

La cartella del profilo è `%LOCALAPPDATA%\WordLegger\WordLeggerDev\data`; un profilo di sviluppo con nome è nella sua sottocartella `profiles\dev-NOME`. Usa PowerShell.

### 1. Controllare gli strumenti

Installa `age` (o `rage`: ne basta uno), `unzip` e `sqlite3`, poi controlla che funzionino.

```powershell
age --version
rage --version
unzip -v
sqlite3 --version
```

### 2. Decifrare il backup

Salta questo passo se il backup termina già in `.zip`. Con `age`:

```powershell
age -d -i identity.txt -o archive.zip archive.zip.age
```

Oppure con `rage`:

```powershell
rage -d -i identity.txt -o archive.zip archive.zip.age
```

### 3. Estrarre e verificare

Estrai in una cartella nuova.

```powershell
unzip archive.zip -d restored
cd restored
```

Confronta ogni file con il suo hash registrato. Qualsiasi differenza o errore indica che la copia è danneggiata: usa un altro backup.

```powershell
Get-Content SHA256SUMS | ForEach-Object { $hash, $path = $_ -split '  ', 2; if ((Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash -ne $hash) { "MISMATCH $path" } }
```

Nessun output significa che tutti i file corrispondono.

### 4. Controllare il database

Resta nella cartella `restored`. Apri `manifest.json` e leggi `schema_version`: indica quali comandi si applicano a questo archivio.

- `3`: esegui solo il primo gruppo di comandi. Le tabelle e le colonne degli altri gruppi non esistono in un archivio di questo tipo.
- `4`: esegui il primo gruppo e poi il secondo. Le tabelle del terzo gruppo non esistono in un archivio di questo tipo.
- `5`: esegui i primi tre gruppi, uno dopo l'altro. Le tabelle del quarto gruppo non esistono in un archivio di questo tipo.
- `6`: esegui i primi quattro gruppi, uno dopo l'altro. Le tabelle del quinto gruppo non esistono in un archivio di questo tipo.
- `7`: esegui tutti e cinque i gruppi, uno dopo l'altro.

Primo gruppo, per gli schemi 3, 4, 5, 6 e 7. Il primo comando deve stampare solo `ok`. Il secondo stampa le righe di ogni tabella (tabella, numero), il terzo le somme delle colonne con importi (colonna, valuta, somma).

```powershell
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Secondo gruppo, per gli schemi 4, 5, 6 e 7. Conta le altre tabelle e somma le altre colonne con importi.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

Terzo gruppo, per gli schemi 5, 6 e 7. Il primo comando conta le 21 tabelle finanziarie (il cui nome inizia con `fin_`), il secondo somma le loro colonne con importi (il cui nome finisce con `_minor`), saltando i valori vuoti.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'fin_bank_fee', count(*) FROM fin_bank_fee UNION ALL SELECT 'fin_batch_item', count(*) FROM fin_batch_item UNION ALL SELECT 'fin_batch_run', count(*) FROM fin_batch_run UNION ALL SELECT 'fin_cash_reversal', count(*) FROM fin_cash_reversal UNION ALL SELECT 'fin_component', count(*) FROM fin_component UNION ALL SELECT 'fin_credit_note', count(*) FROM fin_credit_note UNION ALL SELECT 'fin_credit_note_line', count(*) FROM fin_credit_note_line UNION ALL SELECT 'fin_document_number', count(*) FROM fin_document_number UNION ALL SELECT 'fin_exchange_rate', count(*) FROM fin_exchange_rate UNION ALL SELECT 'fin_invoice', count(*) FROM fin_invoice UNION ALL SELECT 'fin_invoice_line', count(*) FROM fin_invoice_line UNION ALL SELECT 'fin_job_billing', count(*) FROM fin_job_billing UNION ALL SELECT 'fin_numbering_counter', count(*) FROM fin_numbering_counter UNION ALL SELECT 'fin_numbering_sequence', count(*) FROM fin_numbering_sequence UNION ALL SELECT 'fin_payment', count(*) FROM fin_payment UNION ALL SELECT 'fin_rate_snapshot', count(*) FROM fin_rate_snapshot UNION ALL SELECT 'fin_refund', count(*) FROM fin_refund UNION ALL SELECT 'fin_reversal', count(*) FROM fin_reversal UNION ALL SELECT 'fin_settlement', count(*) FROM fin_settlement UNION ALL SELECT 'fin_settlement_leg', count(*) FROM fin_settlement_leg UNION ALL SELECT 'fin_share_adjustment', count(*) FROM fin_share_adjustment;"
sqlite3 -readonly database/business.sqlite "SELECT 'fin_invoice.lines_total_minor', currency, sum(lines_total_minor) FROM fin_invoice WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.net_minor', currency, sum(net_minor) FROM fin_invoice WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_invoice WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_total_minor', currency, sum(tax_total_minor) FROM fin_invoice WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.total_minor', currency, sum(total_minor) FROM fin_invoice WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.base_total_minor', base_currency, sum(base_total_minor) FROM fin_invoice WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM fin_invoice_line l JOIN fin_invoice i ON i.id=l.invoice_id WHERE l.amount_minor IS NOT NULL GROUP BY i.currency UNION ALL SELECT 'fin_component.fixed_minor', coalesce(i.currency, n.currency), sum(c.fixed_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.fixed_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.basis_minor', coalesce(i.currency, n.currency), sum(c.basis_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.basis_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.amount_minor', coalesce(i.currency, n.currency), sum(c.amount_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.amount_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_credit_note.lines_total_minor', currency, sum(lines_total_minor) FROM fin_credit_note WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.net_minor', currency, sum(net_minor) FROM fin_credit_note WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_credit_note WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_total_minor', currency, sum(tax_total_minor) FROM fin_credit_note WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.total_minor', currency, sum(total_minor) FROM fin_credit_note WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.reduction_minor', currency, sum(reduction_minor) FROM fin_credit_note WHERE reduction_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.refundable_minor', currency, sum(refundable_minor) FROM fin_credit_note WHERE refundable_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.base_total_minor', base_currency, sum(base_total_minor) FROM fin_credit_note WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_credit_note_line.amount_minor', n.currency, sum(l.amount_minor) FROM fin_credit_note_line l JOIN fin_credit_note n ON n.id=l.credit_note_id WHERE l.amount_minor IS NOT NULL GROUP BY n.currency UNION ALL SELECT 'fin_payment.gross_minor', currency, sum(gross_minor) FROM fin_payment WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.observed_net_minor', currency, sum(observed_net_minor) FROM fin_payment WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_payment WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_refund.gross_minor', currency, sum(gross_minor) FROM fin_refund WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.observed_net_minor', currency, sum(observed_net_minor) FROM fin_refund WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_refund WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_bank_fee.amount_minor', currency, sum(amount_minor) FROM fin_bank_fee WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_bank_fee.base_minor', base_currency, sum(base_minor) FROM fin_bank_fee WHERE base_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement.difference_minor', base_currency, sum(difference_minor) FROM fin_settlement WHERE difference_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement_leg.amount_minor', currency, sum(amount_minor) FROM fin_settlement_leg WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_settlement_leg.base_minor', s.base_currency, sum(l.base_minor) FROM fin_settlement_leg l JOIN fin_settlement s ON s.id=l.settlement_id WHERE l.base_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.base_delta_minor', s.base_currency, sum(a.base_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.base_delta_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.difference_delta_minor', s.base_currency, sum(a.difference_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.difference_delta_minor IS NOT NULL GROUP BY s.base_currency;"
```

Quarto gruppo, per gli schemi 6 e 7. Conta le 16 tabelle che lo schema 6 aggiunge per l'emittente, i documenti emessi, le cartelle e i modelli (il loro nome inizia con `doc_`, `fs_` o `tpl_`). Nessuna ha colonne con importi, quindi non c'è nulla da sommare. La tabella `blob` non viene contata: non produce righe.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'doc_facts', count(*) FROM doc_facts UNION ALL SELECT 'doc_issue_journal', count(*) FROM doc_issue_journal UNION ALL SELECT 'doc_issuer', count(*) FROM doc_issuer UNION ALL SELECT 'doc_rendition', count(*) FROM doc_rendition UNION ALL SELECT 'fs_entry', count(*) FROM fs_entry UNION ALL SELECT 'fs_entry_version', count(*) FROM fs_entry_version UNION ALL SELECT 'fs_folder_template', count(*) FROM fs_folder_template UNION ALL SELECT 'fs_incident', count(*) FROM fs_incident UNION ALL SELECT 'fs_operation', count(*) FROM fs_operation UNION ALL SELECT 'fs_operation_step', count(*) FROM fs_operation_step UNION ALL SELECT 'fs_record_folder', count(*) FROM fs_record_folder UNION ALL SELECT 'tpl_default', count(*) FROM tpl_default UNION ALL SELECT 'tpl_legacy_source', count(*) FROM tpl_legacy_source UNION ALL SELECT 'tpl_template', count(*) FROM tpl_template UNION ALL SELECT 'tpl_version', count(*) FROM tpl_version UNION ALL SELECT 'tpl_version_file', count(*) FROM tpl_version_file;"
```

Quinto gruppo, solo per lo schema 7. Conta le 18 tabelle che lo schema 7 aggiunge per proposte, viste salvate, tempi, articoli della base di conoscenza, promemoria, importazioni e migrazioni (il loro nome inizia con `act_`, `ui_`, `time_`, `kb_`, `cal_`, `imp_` o `mig_`). Nessuna ha colonne con importi, quindi non c'è nulla da sommare.

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'act_proposal', count(*) FROM act_proposal UNION ALL SELECT 'act_proposal_target', count(*) FROM act_proposal_target UNION ALL SELECT 'ui_saved_view', count(*) FROM ui_saved_view UNION ALL SELECT 'time_session', count(*) FROM time_session UNION ALL SELECT 'time_interval', count(*) FROM time_interval UNION ALL SELECT 'time_entry', count(*) FROM time_entry UNION ALL SELECT 'time_entry_correction', count(*) FROM time_entry_correction UNION ALL SELECT 'kb_article', count(*) FROM kb_article UNION ALL SELECT 'kb_attachment', count(*) FROM kb_attachment UNION ALL SELECT 'cal_reminder', count(*) FROM cal_reminder UNION ALL SELECT 'imp_run', count(*) FROM imp_run UNION ALL SELECT 'imp_row', count(*) FROM imp_row UNION ALL SELECT 'mig_run', count(*) FROM mig_run UNION ALL SELECT 'mig_source_file', count(*) FROM mig_source_file UNION ALL SELECT 'mig_id_map', count(*) FROM mig_id_map UNION ALL SELECT 'mig_payload', count(*) FROM mig_payload UNION ALL SELECT 'mig_skipped', count(*) FROM mig_skipped UNION ALL SELECT 'mig_signoff', count(*) FROM mig_signoff;"
```

I conteggi devono essere uguali a `summary.counts` in `manifest.json` e le somme a `summary.totals`; per lo schema 4, considera insieme le righe dei primi due gruppi; per lo schema 5, quelle dei primi tre; per lo schema 6, quelle dei primi quattro; per lo schema 7, quelle di tutti e cinque. Una valuta senza nulla da sommare non produce righe. Gli importi sono numeri interi nell'unità minima della valuta (centesimi per EUR).

### 5. Recuperare un database danneggiato

Usa questa procedura quando WordLegger segnala che non può aprire il database e non ci sono backup ripristinabili. Chiudi WordLegger e tutti i programmi che lo usano (anche le interfacce a riga di comando e MCP). Il recupero lavora su una copia: i file originali restano come sono.

Se hai già usato *Copia da parte* in WordLegger, la copia è in una sottocartella della cartella `quarantine` del profilo, con la data nel nome; il suo file `copy.json` elenca ogni file con il suo hash, oppure come mancante. Copia la sottocartella che contiene `business.sqlite` in una cartella nuova di nome `recovery-work`, entraci e continua con i comandi di estrazione qui sotto. Altrimenti copia tutta la cartella del profilo in una cartella nuova:

```powershell
Copy-Item -Recurse "$env:LOCALAPPDATA\WordLegger\WordLeggerDev\data" recovery-work
Get-ChildItem -Recurse recovery-work -Filter business.sqlite
```

Il database attivo si trova di norma in `datasets`; in un profilo creato da una delle prime versioni può essere direttamente nella cartella del profilo. La cartella `protection` può contenere copie fatte prima degli aggiornamenti: prova prima quelle. Vai nella cartella del database:

```powershell
cd recovery-work\datasets\DATASET_ID
```

Estrai in un database nuovo tutto ciò che è leggibile:

```powershell
sqlite3 business.sqlite ".output recovered.sql" ".recover"
sqlite3 recovered.sqlite ".read recovered.sql"
sqlite3 recovered.sqlite "PRAGMA integrity_check;" ".tables"
```

`.recover` non garantisce che il risultato sia completo: confrontalo con i tuoi documenti. Le righe che non è riuscito ad attribuire a una tabella sono in `lost_and_found`. Conserva `recovered.sqlite` per consultazione e non copiarlo nella cartella del profilo.

`.recover` richiede un `sqlite3` compilato con la tabella `sqlite_dbpage`. Se risponde `no such table: sqlite_dbpage` (succede con il pacchetto di alcune distribuzioni Linux, tra cui Ubuntu 24.04), usa gli strumenti a riga di comando ufficiali da <https://sqlite.org/download.html>.

### 6. Mettere da parte un registro del profilo danneggiato

Quando WordLegger segnala che il registro del profilo (`profile.sqlite`) è danneggiato, in quel profilo non può creare né ripristinare nulla. Non cancellare e non spostare il solo `profile.sqlite`. Chiudi WordLegger e rinomina tutta la cartella del profilo; non viene cancellato nulla:

```powershell
Rename-Item "$env:LOCALAPPDATA\WordLegger\WordLeggerDev\data" data.damaged
```

Riavvia WordLegger: trova un profilo vuoto. Poi ripristina il backup più recente con *Ripristina un backup*, oppure recupera i dati con il passo 5 dalla cartella rinominata. Destinazioni di backup, destinatario, pianificazione, lingua e policy di accesso esterno vanno impostati di nuovo.

## Linux

La cartella del profilo è `~/.local/share/wordleggerdev` (sotto `$XDG_DATA_HOME` se impostata); un profilo di sviluppo con nome è nella sua sottocartella `profiles/dev-NOME`. Per il Flatpak è `~/.var/app/io.github.paolosantucci.WordLegger/data/wordleggerdev`: usa quel percorso nei comandi.

### 1. Controllare gli strumenti

Installa `age` (o `rage`: ne basta uno), `unzip` e `sqlite3`, poi controlla che funzionino.

```sh
age --version
rage --version
unzip -v
sqlite3 --version
```

### 2. Decifrare il backup

Salta questo passo se il backup termina già in `.zip`. Con `age`:

```sh
age -d -i identity.txt -o archive.zip archive.zip.age
```

Oppure con `rage`:

```sh
rage -d -i identity.txt -o archive.zip archive.zip.age
```

### 3. Estrarre e verificare

Estrai in una cartella nuova.

```sh
unzip archive.zip -d restored
cd restored
```

Confronta ogni file con il suo hash registrato. Qualsiasi differenza o errore indica che la copia è danneggiata: usa un altro backup.

```sh
sha256sum -c SHA256SUMS
```

Ogni riga deve terminare con `OK`.

### 4. Controllare il database

Resta nella cartella `restored`. Apri `manifest.json` e leggi `schema_version`: indica quali comandi si applicano a questo archivio.

- `3`: esegui solo il primo gruppo di comandi. Le tabelle e le colonne degli altri gruppi non esistono in un archivio di questo tipo.
- `4`: esegui il primo gruppo e poi il secondo. Le tabelle del terzo gruppo non esistono in un archivio di questo tipo.
- `5`: esegui i primi tre gruppi, uno dopo l'altro. Le tabelle del quarto gruppo non esistono in un archivio di questo tipo.
- `6`: esegui i primi quattro gruppi, uno dopo l'altro. Le tabelle del quinto gruppo non esistono in un archivio di questo tipo.
- `7`: esegui tutti e cinque i gruppi, uno dopo l'altro.

Primo gruppo, per gli schemi 3, 4, 5, 6 e 7. Il primo comando deve stampare solo `ok`. Il secondo stampa le righe di ogni tabella (tabella, numero), il terzo le somme delle colonne con importi (colonna, valuta, somma).

```sh
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Secondo gruppo, per gli schemi 4, 5, 6 e 7. Conta le altre tabelle e somma le altre colonne con importi.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

Terzo gruppo, per gli schemi 5, 6 e 7. Il primo comando conta le 21 tabelle finanziarie (il cui nome inizia con `fin_`), il secondo somma le loro colonne con importi (il cui nome finisce con `_minor`), saltando i valori vuoti.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'fin_bank_fee', count(*) FROM fin_bank_fee UNION ALL SELECT 'fin_batch_item', count(*) FROM fin_batch_item UNION ALL SELECT 'fin_batch_run', count(*) FROM fin_batch_run UNION ALL SELECT 'fin_cash_reversal', count(*) FROM fin_cash_reversal UNION ALL SELECT 'fin_component', count(*) FROM fin_component UNION ALL SELECT 'fin_credit_note', count(*) FROM fin_credit_note UNION ALL SELECT 'fin_credit_note_line', count(*) FROM fin_credit_note_line UNION ALL SELECT 'fin_document_number', count(*) FROM fin_document_number UNION ALL SELECT 'fin_exchange_rate', count(*) FROM fin_exchange_rate UNION ALL SELECT 'fin_invoice', count(*) FROM fin_invoice UNION ALL SELECT 'fin_invoice_line', count(*) FROM fin_invoice_line UNION ALL SELECT 'fin_job_billing', count(*) FROM fin_job_billing UNION ALL SELECT 'fin_numbering_counter', count(*) FROM fin_numbering_counter UNION ALL SELECT 'fin_numbering_sequence', count(*) FROM fin_numbering_sequence UNION ALL SELECT 'fin_payment', count(*) FROM fin_payment UNION ALL SELECT 'fin_rate_snapshot', count(*) FROM fin_rate_snapshot UNION ALL SELECT 'fin_refund', count(*) FROM fin_refund UNION ALL SELECT 'fin_reversal', count(*) FROM fin_reversal UNION ALL SELECT 'fin_settlement', count(*) FROM fin_settlement UNION ALL SELECT 'fin_settlement_leg', count(*) FROM fin_settlement_leg UNION ALL SELECT 'fin_share_adjustment', count(*) FROM fin_share_adjustment;"
sqlite3 -readonly database/business.sqlite "SELECT 'fin_invoice.lines_total_minor', currency, sum(lines_total_minor) FROM fin_invoice WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.net_minor', currency, sum(net_minor) FROM fin_invoice WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_invoice WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.tax_total_minor', currency, sum(tax_total_minor) FROM fin_invoice WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.total_minor', currency, sum(total_minor) FROM fin_invoice WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_invoice.base_total_minor', base_currency, sum(base_total_minor) FROM fin_invoice WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM fin_invoice_line l JOIN fin_invoice i ON i.id=l.invoice_id WHERE l.amount_minor IS NOT NULL GROUP BY i.currency UNION ALL SELECT 'fin_component.fixed_minor', coalesce(i.currency, n.currency), sum(c.fixed_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.fixed_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.basis_minor', coalesce(i.currency, n.currency), sum(c.basis_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.basis_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_component.amount_minor', coalesce(i.currency, n.currency), sum(c.amount_minor) FROM fin_component c LEFT JOIN fin_invoice i ON i.id=c.invoice_id LEFT JOIN fin_credit_note n ON n.id=c.credit_note_id WHERE c.amount_minor IS NOT NULL GROUP BY coalesce(i.currency, n.currency) UNION ALL SELECT 'fin_credit_note.lines_total_minor', currency, sum(lines_total_minor) FROM fin_credit_note WHERE lines_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.net_minor', currency, sum(net_minor) FROM fin_credit_note WHERE net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_basis_minor', currency, sum(tax_basis_minor) FROM fin_credit_note WHERE tax_basis_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.tax_total_minor', currency, sum(tax_total_minor) FROM fin_credit_note WHERE tax_total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.total_minor', currency, sum(total_minor) FROM fin_credit_note WHERE total_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.reduction_minor', currency, sum(reduction_minor) FROM fin_credit_note WHERE reduction_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.refundable_minor', currency, sum(refundable_minor) FROM fin_credit_note WHERE refundable_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_credit_note.base_total_minor', base_currency, sum(base_total_minor) FROM fin_credit_note WHERE base_total_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_credit_note_line.amount_minor', n.currency, sum(l.amount_minor) FROM fin_credit_note_line l JOIN fin_credit_note n ON n.id=l.credit_note_id WHERE l.amount_minor IS NOT NULL GROUP BY n.currency UNION ALL SELECT 'fin_payment.gross_minor', currency, sum(gross_minor) FROM fin_payment WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.observed_net_minor', currency, sum(observed_net_minor) FROM fin_payment WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_payment.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_payment WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_refund.gross_minor', currency, sum(gross_minor) FROM fin_refund WHERE gross_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.observed_net_minor', currency, sum(observed_net_minor) FROM fin_refund WHERE observed_net_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_refund.base_gross_minor', base_currency, sum(base_gross_minor) FROM fin_refund WHERE base_gross_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_bank_fee.amount_minor', currency, sum(amount_minor) FROM fin_bank_fee WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_bank_fee.base_minor', base_currency, sum(base_minor) FROM fin_bank_fee WHERE base_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement.difference_minor', base_currency, sum(difference_minor) FROM fin_settlement WHERE difference_minor IS NOT NULL GROUP BY base_currency UNION ALL SELECT 'fin_settlement_leg.amount_minor', currency, sum(amount_minor) FROM fin_settlement_leg WHERE amount_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'fin_settlement_leg.base_minor', s.base_currency, sum(l.base_minor) FROM fin_settlement_leg l JOIN fin_settlement s ON s.id=l.settlement_id WHERE l.base_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.base_delta_minor', s.base_currency, sum(a.base_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.base_delta_minor IS NOT NULL GROUP BY s.base_currency UNION ALL SELECT 'fin_share_adjustment.difference_delta_minor', s.base_currency, sum(a.difference_delta_minor) FROM fin_share_adjustment a JOIN fin_settlement_leg l ON l.id=a.leg_id JOIN fin_settlement s ON s.id=l.settlement_id WHERE a.difference_delta_minor IS NOT NULL GROUP BY s.base_currency;"
```

Quarto gruppo, per gli schemi 6 e 7. Conta le 16 tabelle che lo schema 6 aggiunge per l'emittente, i documenti emessi, le cartelle e i modelli (il loro nome inizia con `doc_`, `fs_` o `tpl_`). Nessuna ha colonne con importi, quindi non c'è nulla da sommare. La tabella `blob` non viene contata: non produce righe.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'doc_facts', count(*) FROM doc_facts UNION ALL SELECT 'doc_issue_journal', count(*) FROM doc_issue_journal UNION ALL SELECT 'doc_issuer', count(*) FROM doc_issuer UNION ALL SELECT 'doc_rendition', count(*) FROM doc_rendition UNION ALL SELECT 'fs_entry', count(*) FROM fs_entry UNION ALL SELECT 'fs_entry_version', count(*) FROM fs_entry_version UNION ALL SELECT 'fs_folder_template', count(*) FROM fs_folder_template UNION ALL SELECT 'fs_incident', count(*) FROM fs_incident UNION ALL SELECT 'fs_operation', count(*) FROM fs_operation UNION ALL SELECT 'fs_operation_step', count(*) FROM fs_operation_step UNION ALL SELECT 'fs_record_folder', count(*) FROM fs_record_folder UNION ALL SELECT 'tpl_default', count(*) FROM tpl_default UNION ALL SELECT 'tpl_legacy_source', count(*) FROM tpl_legacy_source UNION ALL SELECT 'tpl_template', count(*) FROM tpl_template UNION ALL SELECT 'tpl_version', count(*) FROM tpl_version UNION ALL SELECT 'tpl_version_file', count(*) FROM tpl_version_file;"
```

Quinto gruppo, solo per lo schema 7. Conta le 18 tabelle che lo schema 7 aggiunge per proposte, viste salvate, tempi, articoli della base di conoscenza, promemoria, importazioni e migrazioni (il loro nome inizia con `act_`, `ui_`, `time_`, `kb_`, `cal_`, `imp_` o `mig_`). Nessuna ha colonne con importi, quindi non c'è nulla da sommare.

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'act_proposal', count(*) FROM act_proposal UNION ALL SELECT 'act_proposal_target', count(*) FROM act_proposal_target UNION ALL SELECT 'ui_saved_view', count(*) FROM ui_saved_view UNION ALL SELECT 'time_session', count(*) FROM time_session UNION ALL SELECT 'time_interval', count(*) FROM time_interval UNION ALL SELECT 'time_entry', count(*) FROM time_entry UNION ALL SELECT 'time_entry_correction', count(*) FROM time_entry_correction UNION ALL SELECT 'kb_article', count(*) FROM kb_article UNION ALL SELECT 'kb_attachment', count(*) FROM kb_attachment UNION ALL SELECT 'cal_reminder', count(*) FROM cal_reminder UNION ALL SELECT 'imp_run', count(*) FROM imp_run UNION ALL SELECT 'imp_row', count(*) FROM imp_row UNION ALL SELECT 'mig_run', count(*) FROM mig_run UNION ALL SELECT 'mig_source_file', count(*) FROM mig_source_file UNION ALL SELECT 'mig_id_map', count(*) FROM mig_id_map UNION ALL SELECT 'mig_payload', count(*) FROM mig_payload UNION ALL SELECT 'mig_skipped', count(*) FROM mig_skipped UNION ALL SELECT 'mig_signoff', count(*) FROM mig_signoff;"
```

I conteggi devono essere uguali a `summary.counts` in `manifest.json` e le somme a `summary.totals`; per lo schema 4, considera insieme le righe dei primi due gruppi; per lo schema 5, quelle dei primi tre; per lo schema 6, quelle dei primi quattro; per lo schema 7, quelle di tutti e cinque. Una valuta senza nulla da sommare non produce righe. Gli importi sono numeri interi nell'unità minima della valuta (centesimi per EUR).

### 5. Recuperare un database danneggiato

Usa questa procedura quando WordLegger segnala che non può aprire il database e non ci sono backup ripristinabili. Chiudi WordLegger e tutti i programmi che lo usano (anche le interfacce a riga di comando e MCP). Il recupero lavora su una copia: i file originali restano come sono.

Se hai già usato *Copia da parte* in WordLegger, la copia è in una sottocartella della cartella `quarantine` del profilo, con la data nel nome; il suo file `copy.json` elenca ogni file con il suo hash, oppure come mancante. Copia la sottocartella che contiene `business.sqlite` in una cartella nuova di nome `recovery-work`, entraci e continua con i comandi di estrazione qui sotto. Altrimenti copia tutta la cartella del profilo in una cartella nuova:

```sh
cp -a "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev" recovery-work
find recovery-work -name business.sqlite
```

Il database attivo si trova di norma in `datasets`; in un profilo creato da una delle prime versioni può essere direttamente nella cartella del profilo. La cartella `protection` può contenere copie fatte prima degli aggiornamenti: prova prima quelle. Vai nella cartella del database:

```sh
cd recovery-work/datasets/DATASET_ID
```

Estrai in un database nuovo tutto ciò che è leggibile:

```sh
sqlite3 business.sqlite ".output recovered.sql" ".recover"
sqlite3 recovered.sqlite ".read recovered.sql"
sqlite3 recovered.sqlite "PRAGMA integrity_check;" ".tables"
```

`.recover` non garantisce che il risultato sia completo: confrontalo con i tuoi documenti. Le righe che non è riuscito ad attribuire a una tabella sono in `lost_and_found`. Conserva `recovered.sqlite` per consultazione e non copiarlo nella cartella del profilo.

`.recover` richiede un `sqlite3` compilato con la tabella `sqlite_dbpage`. Se risponde `no such table: sqlite_dbpage` (succede con il pacchetto di alcune distribuzioni Linux, tra cui Ubuntu 24.04), usa gli strumenti a riga di comando ufficiali da <https://sqlite.org/download.html>.

### 6. Mettere da parte un registro del profilo danneggiato

Quando WordLegger segnala che il registro del profilo (`profile.sqlite`) è danneggiato, in quel profilo non può creare né ripristinare nulla. Non cancellare e non spostare il solo `profile.sqlite`. Chiudi WordLegger e rinomina tutta la cartella del profilo; non viene cancellato nulla:

```sh
mv "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev" "${XDG_DATA_HOME:-$HOME/.local/share}/wordleggerdev.damaged"
```

Riavvia WordLegger: trova un profilo vuoto. Poi ripristina il backup più recente con *Ripristina un backup*, oppure recupera i dati con il passo 5 dalla cartella rinominata. Destinazioni di backup, destinatario, pianificazione, lingua e policy di accesso esterno vanno impostati di nuovo.
