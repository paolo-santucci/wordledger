# Recuperare i dati di WordLegger senza WordLegger

Questa guida legge un archivio di backup, o un archivio dati danneggiato, usando solo strumenti standard: `age` o `rage`, `unzip` e la riga di comando `sqlite3`.

Un backup è un solo file, `wordlegger-<data>-<esecuzione>.zip.age` (cifrato) o `.zip` (non cifrato). Contiene:

| Percorso | Contenuto |
|---|---|
| `database/business.sqlite` | il database |
| `export/json/`, `export/csv/` | ogni tabella in formato testo; dove il CSV non distingue un valore vuoto da uno mancante, fa fede il JSON |
| `files/` | i documenti gestiti, con il loro SHA-256 come nome; `export/csv/file.csv` associa ciascuno al nome originale |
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

Resta nella cartella `restored`. La voce `schema_version` in `manifest.json` indica quali comandi usare: per un archivio di schema 3 solo il primo blocco; per un archivio di schema 4 il primo blocco e poi il secondo, che conta le nuove tabelle e somma le nuove colonne. Il primo comando deve stampare solo `ok`. I conteggi (tabella, numero) devono essere uguali a `summary.counts` in `manifest.json`. Le somme (colonna, valuta, somma), prese insieme da tutti i comandi eseguiti, devono essere uguali a `summary.totals`. Gli importi sono numeri interi nell'unità minima della valuta (centesimi per EUR).

```powershell
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Solo per gli archivi di schema 4:

```powershell
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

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

Resta nella cartella `restored`. La voce `schema_version` in `manifest.json` indica quali comandi usare: per un archivio di schema 3 solo il primo blocco; per un archivio di schema 4 il primo blocco e poi il secondo, che conta le nuove tabelle e somma le nuove colonne. Il primo comando deve stampare solo `ok`. I conteggi (tabella, numero) devono essere uguali a `summary.counts` in `manifest.json`. Le somme (colonna, valuta, somma), prese insieme da tutti i comandi eseguiti, devono essere uguali a `summary.totals`. Gli importi sono numeri interi nell'unità minima della valuta (centesimi per EUR).

```sh
sqlite3 -readonly database/business.sqlite "PRAGMA integrity_check;" "PRAGMA foreign_key_check;"
sqlite3 -readonly database/business.sqlite "SELECT 'client', count(*) FROM client UNION ALL SELECT 'job', count(*) FROM job UNION ALL SELECT 'invoice', count(*) FROM invoice UNION ALL SELECT 'invoice_line', count(*) FROM invoice_line UNION ALL SELECT 'payment', count(*) FROM payment UNION ALL SELECT 'allocation', count(*) FROM allocation UNION ALL SELECT 'file', count(*) FROM file UNION ALL SELECT 'audit_event', count(*) FROM audit_event;"
sqlite3 -readonly database/business.sqlite "SELECT 'job.amount_minor', currency, sum(amount_minor) FROM job GROUP BY currency UNION ALL SELECT 'invoice.total_minor', currency, sum(total_minor) FROM invoice GROUP BY currency UNION ALL SELECT 'invoice.base_total_minor', base_currency, sum(base_total_minor) FROM invoice GROUP BY base_currency UNION ALL SELECT 'invoice_line.amount_minor', i.currency, sum(l.amount_minor) FROM invoice_line l JOIN invoice i ON i.id=l.invoice_id GROUP BY i.currency UNION ALL SELECT 'payment.amount_minor', currency, sum(amount_minor) FROM payment GROUP BY currency UNION ALL SELECT 'payment.fee_minor', currency, sum(fee_minor) FROM payment WHERE fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'allocation.amount_minor', currency, sum(amount_minor) FROM allocation GROUP BY currency UNION ALL SELECT 'allocation.base_amount_minor', i.base_currency, sum(a.base_amount_minor) FROM allocation a JOIN invoice i ON i.id=a.invoice_id GROUP BY i.base_currency;"
```

Solo per gli archivi di schema 4:

```sh
sqlite3 -readonly database/business.sqlite "SELECT 'contact', count(*) FROM contact UNION ALL SELECT 'party_channel', count(*) FROM party_channel UNION ALL SELECT 'client_category', count(*) FROM client_category UNION ALL SELECT 'client_history', count(*) FROM client_history UNION ALL SELECT 'service_group', count(*) FROM service_group UNION ALL SELECT 'service', count(*) FROM service UNION ALL SELECT 'unit', count(*) FROM unit UNION ALL SELECT 'unit_ratio', count(*) FROM unit_ratio UNION ALL SELECT 'price', count(*) FROM price UNION ALL SELECT 'special_status', count(*) FROM special_status UNION ALL SELECT 'project', count(*) FROM project UNION ALL SELECT 'quote', count(*) FROM quote UNION ALL SELECT 'quote_item', count(*) FROM quote_item UNION ALL SELECT 'job_special_status', count(*) FROM job_special_status UNION ALL SELECT 'project_special_status', count(*) FROM project_special_status UNION ALL SELECT 'job_membership_change', count(*) FROM job_membership_change UNION ALL SELECT 'idempotency_record', count(*) FROM idempotency_record;"
sqlite3 -readonly database/business.sqlite "SELECT 'client.minimum_fee_minor', default_currency, sum(minimum_fee_minor) FROM client WHERE minimum_fee_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'client.invoice_threshold_minor', default_currency, sum(invoice_threshold_minor) FROM client WHERE invoice_threshold_minor IS NOT NULL GROUP BY default_currency UNION ALL SELECT 'job.minimum_fee_minor', currency, sum(minimum_fee_minor) FROM job WHERE minimum_fee_minor IS NOT NULL GROUP BY currency UNION ALL SELECT 'quote.total_minor', currency, sum(total_minor) FROM quote GROUP BY currency UNION ALL SELECT 'quote_item.amount_minor', q.currency, sum(i.amount_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id GROUP BY q.currency UNION ALL SELECT 'quote_item.minimum_fee_minor', q.currency, sum(i.minimum_fee_minor) FROM quote_item i JOIN quote q ON q.id=i.quote_id WHERE i.minimum_fee_minor IS NOT NULL GROUP BY q.currency;"
```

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
