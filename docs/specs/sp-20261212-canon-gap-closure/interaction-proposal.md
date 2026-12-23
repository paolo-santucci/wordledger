# Interaction proposal: seven UI canon gaps

Target: `docs/canon/ui-design-bible.md` (UI-CANON-0.5). Authority: `docs/wordledger-product-spec-v0.18.md`.
Status: proposal for ui-designer, not canon. Desk analysis only; no user research, so user goals below are design assumptions.

## 0. Verification and shared conventions

| Gap | Re-check (text search and ranged reads) |
|---|---|
| 1 DATA-01 | Confirmed. Only V126 mentions schema upgrade, and only for a failed pre-operation backup. |
| 2 MIG-03 | Confirmed absent from the bible. MIG-03 does not literally say "needs review": the rule is LP FR-DOM-03, marked assumed (OQ-10). See OD-4. |
| 3 FIN-06/08 | Confirmed. V21/V23/V25 are grids, V111-V114 are scenario or summary pages, none is a per-record detail. |
| 4 WF-01 | Confirmed. Also V35 uses a C18 combo although C81 is the mode selector. |
| 5 TPL-06 | Confirmed. V07, V28 and V32 have no default field; V120 only reads defaults. |
| 6 BAK-11 | Confirmed, and wider: V124 and V125 name the identity but give no input for it. |
| 7 MCP-04 | Partly covered: §7.1 has the rule and V38's rule says "may transmit authorized data". No visible string on V38 or V87. |

Conventions for all gaps:
- State signals are text plus icon, never colour alone (C43). Errors use C30 or C50, never a toast (§4.5).
- On a full-page state or review, initial focus is the heading; Tab order follows visual order; Enter never triggers a primary action that replaces data or raises authority.
- Read-only values use C29: selectable, copyable, not disabled inputs.
- Eligibility, amounts and compatibility come from the backend. "Not available" is never shown as zero.
- Italian copy is a proposal for native review (§13). `{name}` marks a named placeholder.

## 1. DATA-01: database cannot be opened

**Clause.** "pre-migration verified backup, forward-only safe upgrade and rollback via restore [...] Detect newer incompatible schema and refuse writes."
**User and goal.** A translator opening the app after an update, a downgrade or a move between machines; wants their data intact and to know what to do.
**Flow.** Startup, before any business view or navigation: schema check. Current opens normally. Older leads to upgrade confirmation, pre-upgrade backup, upgrade, open. Newer or failed leads to V139.

**New V139 Database cannot be opened** (full window, no sidebar, C74 + C48).

| State | Content | Actions (first = safe default) |
|---|---|---|
| Upgrade required | Explanation, forward-only warning | Close WordLedger / Back up and upgrade |
| Backing up, upgrading | Named stage, indeterminate progress (C70) | None after the commit boundary; closing is explained |
| Pre-upgrade backup failed | Hand off to V126 | See V126 amendment |
| Newer schema | No business data rendered | Close WordLedger / Copy diagnostics |
| Upgrade failed, rollback confirmed | Data unchanged, backup location | Close WordLedger / Retry upgrade / Copy diagnostics |
| Upgrade failed, state not confirmed | No "unchanged" claim; writes refused | Close WordLedger / Restore a backup (V70) / Copy diagnostics |

Fields, all read-only: database schema version; highest version this app supports; app version; failed stage; sanitized reason; pre-upgrade backup (location, verification time, or "Not available"). No editable fields.

| Key | English | Italiano |
|---|---|---|
| Newer title | This database needs a newer WordLedger | Questo database richiede una versione più recente di WordLedger |
| Newer body | A newer version of WordLedger saved this data. This version will not change it. Install a newer version to open it. | Questi dati sono stati salvati da una versione più recente di WordLedger. Questa versione non li modificherà. Installa una versione più recente per aprirli. |
| Upgrade title | Database upgrade required | È necessario aggiornare il database |
| Upgrade body | WordLedger will first create and verify a backup. After the upgrade, earlier versions cannot use this database. | WordLedger creerà e verificherà prima un backup. Dopo l'aggiornamento, le versioni precedenti non potranno usare questo database. |
| Failed, unchanged | The upgrade failed. Your data has not been changed. | Aggiornamento non riuscito. I tuoi dati non sono stati modificati. |
| Failed, unconfirmed | The upgrade failed and the database state could not be confirmed. Restore the verified backup. | Aggiornamento non riuscito e non è stato possibile verificare lo stato del database. Ripristina il backup verificato. |
| Actions | Close WordLedger / Back up and upgrade / Retry upgrade | Chiudi WordLedger / Esegui backup e aggiorna / Riprova l'aggiornamento |

**Amend V126.** For the upgrade operation, Cancel reads "Close WordLedger". Add "Choose backup destination" (to V124/V85) for users who deferred onboarding; without it BAK-12 leaves no way forward.
**Amend V70.** A backup with a newer schema fails verification with the newer-schema message; Activate stays unavailable. **Amend C74** to include these error classes. CLI and MCP refusal is backend behavior, outside the bible.

## 2. MIG-03: needs-review legacy values

**Clause.** "Preserve deferred functionality as typed mapped values where known or losslessly archived opaque payloads with source identity and original type/encoding [...] Never silently omit unmapped fields." FIN-06: "flag missing/conflicting evidence rather than assume zero".
**User and goal.** A migrated TO3000 user who meets a status, currency or fee kind the app does not recognize; wants to see the original, and trust that saving will not destroy it.
**Flow.** Appears wherever the value appears; "View source" opens V99 filtered to that record; V77 reports counts before activation.

**Amend C43, C29, C40** with one variant. No new component.

| Surface | Presentation |
|---|---|
| Grid cell | Original value, warning icon, "Needs review". Full value and reason on focus as well as hover. Filter "Needs review" (C24). Sorts as its own group. |
| Detail | C29 row: original value, label, reason, "View source" link. |
| Editor | Same C29 row in place of the combo or input. Not editable. Other fields save normally; save never rewrites or clears this value. |
| Dependent action | Disabled only when the backend says so, with the reason beside it. Totals it affects show "Not available". |
| Aggregates | Coverage note with the excluded count, as V114 already does for incomplete evidence. |

States: recognized (no variant); needs review; original not displayable as text (show type and encoding, keep preserved); no original value ("Not available", distinct); source record unavailable (label stays, link explains).
Do not confuse this with the legitimate quote status "unknown" in WF-02.

| English | Italiano |
|---|---|
| Needs review | Da verificare |
| This imported value is not recognized. The original is preserved and cannot be edited here. | Questo valore importato non è riconosciuto. L'originale è conservato e non può essere modificato qui. |
| The original value is preserved but cannot be shown as text. | Il valore originale è conservato ma non può essere mostrato come testo. |
| Not available because a value needs review. | Non disponibile perché un valore è da verificare. |
| View source | Visualizza origine |

Accessibility: accessible name is "{field}: {original value}, needs review"; the reason is its description.
**Amend V99:** add a read-only list (record type, record link, field, original value, type/encoding, source identity) with empty state "No values need review" / "Nessun valore da verificare". **Amend V77:** needs-review count per entity.
No mapping, correction or "mark as reviewed" action: the spec supports none.

## 3. FIN-06 / FIN-08: payment, refund and credit note details

**Clauses.** "show gains, losses and net separately in invoice/payment/allocation details" (FIN-06). "Display refund FX alongside payment FX and report each only once." (FIN-08). "Credit notes link to the original invoice; refunds allocate against credit notes" (FIN-03).
**User and goal.** A translator reconciling a bank line or a client query; wants to see what a recorded movement settled, at which rate, and follow the links.
**Flow.** Enter or double click on V23/V25/V21 rows, or a link from V20, V53, V06, V114. Back restores list filters and selection. After V64-V66 commit, land on the new detail.

**New V140 Payment details, V141 Refund details, V142 Credit note details**, V20-style read pages (C29, C38/C40, C43, C77, C84). Everything is read-only. **Amend V23 rule** "open V24" to: row opens V140; "Record payment" opens V24.

| Region | V140 Payment | V141 Refund | V142 Credit note |
|---|---|---|---|
| Header | Code, client, received date | Code, client, refund date | Number, client, issue date, reason |
| Money | Method, reference, currency, gross, fee, net received, unallocated, notes | Method, reference, currency, gross, fee, net outflow, unallocated, notes | Currency, total, tax basis, reduces unpaid balance, refundable, refunded, remaining refundable |
| FX | Rate, direction, effective date, source, base value; fee rate and date | Same | Historical rate inherited from the invoice, base value |
| Links grid | Invoice allocations | Credit note allocations | Original invoice; refund allocations |
| Grid columns | Order, invoice, invoice-currency amount, payment-currency amount, implied cross rate, historical base, gross settlement base, realized FX, allocation date | Order, credit note, credit-currency amount, refund-currency amount, cross rate, historical base, refund base, realized FX, date | Order, refund, date, both native amounts, historical base, refund base, realized FX |
| Totals | FX gains, losses, net (separate) | Same | Refund FX from links; "No realized FX on credit issue" |
| Provenance | Calculation-policy version, import source | Same | Same, plus immutable document (V123) |
| Actions (first = default) | Back / Review correction (V111) | Back / Review correction (V111) | Back / Open original (V123) / Record refund |

Actions appear only when the backend reports them eligible. No edit, delete or void on these pages: the spec defines none for payments and refunds.
States: loading; load failed with Retry; record not found; no allocations; no linked refunds; fully non-refundable credit; legacy incomplete evidence (FX and dependent totals "Not available"); gross/fee split unknown (net shown, gross and fee not invented); needs review (§2).

| English | Italiano |
|---|---|
| Payment details / Refund details / Credit note details | Dettagli pagamento / Dettagli rimborso / Dettagli nota di credito |
| No allocations. The full amount is unallocated. | Nessuna allocazione. L'intero importo è non allocato. |
| No refunds recorded against this credit note. | Nessun rimborso registrato per questa nota di credito. |
| Exchange difference not available: the imported evidence is incomplete. | Differenza cambio non disponibile: i dati importati sono incompleti. |
| Realized exchange gain / loss / net | Utile su cambi realizzato / Perdita su cambi realizzata / Netto |
| Reduces unpaid balance / Refundable | Riduce il saldo da incassare / Rimborsabile |

Keyboard: grid follows §4.4; Enter opens the linked record; Alt+Left returns. Signs are written ("+", "-" and gain/loss words). Compact width keeps the link identifier column frozen and scrolls horizontally.

## 4. WF-01: change workflow mode (amend V75, V35, C81)

**Clause.** "No implicit default-project creation, reassignment, deletion, or folder relocation." Also "Preserve imported records regardless of the current mode."
**User and goal.** A translator changing how new work is organized; wants to be sure existing records and folders stay put.
**Flow.** V35 shows current mode read-only (replace C18) with "Change mode" opening V75.

| V75 row | Type | Editable |
|---|---|---|
| Current mode | C29 | No |
| New mode | C81, three radio rows, starts at current | **Yes** |
| New jobs | Consequence text for the selection | No |
| New projects | Consequence text | No |
| Existing projects and jobs | Backend counts; "remain visible and billable" | No |
| Records and folders changed | "None" | No |

Remove "Default project creation". "Independent jobs" is absorbed by "New jobs".
Actions: Cancel (default) / Apply mode, unavailable until the selection differs. States: loading; counts unavailable (Apply unavailable); pending; failed (current mode shown unchanged); changed elsewhere (reload, keep selection); applied.
An open job draft that no longer fits keeps its input and is validated on save.

| Key | English | Italiano |
|---|---|---|
| Project | New jobs must belong to a client project. | I nuovi incarichi devono appartenere a un progetto del cliente. |
| Independent | New jobs go directly under a client. New projects and project jobs are not available. | I nuovi incarichi sono associati direttamente al cliente. Non si possono creare nuovi progetti né incarichi di progetto. |
| Mixed | New jobs can belong to a project or go directly under a client. | I nuovi incarichi possono appartenere a un progetto o essere associati direttamente al cliente. |
| Impact | No existing record or folder will be created, moved, reassigned or deleted. | Nessun record o cartella esistente sarà creato, spostato, riassegnato o eliminato. |

Accessibility: arrows move within the radio group; consequence rows update without stealing focus and are announced once.

## 5. TPL-06: setting default templates (amend V28, V07, V120)

**Clause.** "Resolve explicit document choice > client default > global default, restricted to compatible type/schema/locale; make selection visible and report incompatible or missing templates."
**User and goal.** A translator who wants the right layout preselected, overall and for particular clients.
**Placement.** Global: V28, new local tab "Defaults" (C06), next to the templates themselves (not V32). Client: V07, disclosure "Document templates" (C72).

| Surface | Fields and editability | Actions |
|---|---|---|
| V28 Defaults | Rows per document type and locale: type, locale (RO); global default template and version (C63, editable); compatibility (C43, RO) | Change applies on explicit Save; Cancel is default. List tab shows a "Global default" text marker. |
| V07 | One row per client document type: C63 with first option "Use global default" (editable); inherited value and compatibility (RO) | Existing Save changes / Cancel |
| V120 | Explicit selection (C63, editable); all other rows RO, including client, global and resolved with its source | Cancel / Use template |

Only published, validated, compatible versions are selectable. Saved defaults that became invalid stay visible with a reason; they are not silently replaced.
States: not set; inherited; incompatible (locale or schema named); missing; no compatible template (V120 "Use template" unavailable, link to V28); validation pending; load or save failure with draft kept.
If a client default is incompatible or missing, V120 reports it, leaves the resolution empty and offers the global default as an explicit choice (OD-6).

| English | Italiano |
|---|---|
| Use global default ({template}) | Usa il predefinito generale ({template}) |
| Set as global default | Imposta come predefinito generale |
| This default is not compatible with {locale} or this document schema. | Questo predefinito non è compatibile con {locale} o con lo schema del documento. |
| The default template is no longer available. Choose another. | Il modello predefinito non è più disponibile. Scegline un altro. |
| No compatible template. Add or publish one in Templates. | Nessun modello compatibile. Aggiungine o pubblicane uno in Modelli. |

Accessibility: each combo is named by document type and locale; compatibility text is its description.

## 6. BAK-11: recovery identity (amend V70, V124, V125; new C92)

**Clause.** "guides the user through selecting at least one destination and setting up a separately recoverable age identity/passphrase as applicable [...] distinguish archive integrity checks from successful decrypt/restore verification."
**User and goal.** A translator recovering after data loss, possibly on a new machine, holding an archive and a separately stored key.
**Flow.** V55 or V37 to V70: choose archive; detect protection; supply secret if needed; verify; review; activate (after V126 gate).

**New C92 Recovery secret input.** Variant by detected archive: identity file (C34, filename shown, contents never) or passphrase (masked C27 with a labelled "Show passphrase" toggle; paste allowed). Not persisted, remembered or logged; cleared on leaving the flow. States: not required; empty; provided; file unreadable; does not match; wrong passphrase. Verify that AccessKit does not expose the masked value.

| V70 region | Component | Editable |
|---|---|---|
| Archive | C34 | Yes |
| Protection (age recipient, passphrase, none) | C29 | No |
| Identity file or passphrase | C92 | Yes, only when encrypted |
| Restore target: current business, staged first | C29 (replaces "Destination profile" chooser; EXCL-MULTIBUSINESS) | No |
| Manifest, Integrity, Decryption, Data reconciliation | C43 (replaces C27) | No |
| Retained previous copy, Activation status | C29 / C43 | No |

Actions: stage 1 Cancel (default) / Verify archive; final stage Cancel (default) / Activate replacement, explicit. Failures keep the chosen archive, focus the secret field and leave active data unchanged.

**V124.** Make "Recovery identity" a setup step: create a new identity file, or use an existing recipient (public key, editable C27); passphrase if supported (OD-7). Required confirmation (C15, unchecked): identity stored separately. Scheduled backups need only the recipient. States: not configured; configured; save failed; destination set but identity missing (no backup written, never plaintext). "Set up later" stays the safe default.
**V125.** Add C92; "Verify recovery" unavailable until the secret is provided. Results keep ciphertext integrity and decryption as separate rows. The secret is entered again for each drill. V126 needs no identity field.

| English | Italiano |
|---|---|
| Recovery identity file / Recovery passphrase | File dell'identità di recupero / Passphrase di recupero |
| This archive is encrypted. Provide the recovery identity you saved separately. | Questo archivio è cifrato. Fornisci l'identità di recupero salvata separatamente. |
| This identity cannot decrypt this archive. Your current data is unchanged. | Questa identità non può decifrare l'archivio. I dati attuali non sono stati modificati. |
| Keep the identity file away from your backups. Without it, encrypted backups cannot be recovered. | Conserva il file di identità separato dai backup. Senza di esso, i backup cifrati non sono recuperabili. |
| I have stored the identity file separately. | Ho conservato il file di identità in un luogo separato. |

## 7. MCP-04: provider disclosure (amend V38, V87, C57)

**Clause.** "No automatic transfer to model providers by WordLedger; the external MCP client may transmit authorized tool results to its provider, which must be disclosed to the user."
**User and goal.** A translator bound to client confidentiality deciding whether to let an assistant read business data.
**Flow and fields.** V38 MCP group: a read-only helper text below the radio group, visible in every mode including Disabled, so it precedes the choice; it is the group's accessible description. V87: the same sentence for each MCP increase. Add a V87 variant for Disabled to Read-only (current title covers only read and write). No disclosure on the CLI group, no acknowledgement checkbox, and nothing to edit.
Actions: Cancel (default, initial focus) / Confirm access; Esc cancels. States: unchanged §7.1 pending, failed and policy-unavailable (V88). Restricting access needs no dialog.

| Key | English | Italiano |
|---|---|---|
| Disclosure | WordLedger sends nothing to AI providers itself. Your MCP client may send the results it is authorized to read to its provider. | WordLedger non invia nulla ai fornitori di IA. Il tuo client MCP può inviare al proprio fornitore i risultati che è autorizzato a leggere. |
| Read-only title | Allow MCP read-only access? | Consentire a MCP l'accesso in sola lettura? |
| Read-only body | Allows structured reads and simulations only. No exports, backups or changes; CLI unchanged. | Consente solo letture strutturate e simulazioni. Nessuna esportazione, backup o modifica; CLI invariata. |

## Follow-through for ui-designer

- §10 route map: V139 before navigation; V140-V142 under Finance. §13 glossary: "Needs review / Da verificare", "Recovery identity / Identità di recupero".
- §17: DATA-01 (V139, V126, V70); MIG-03 (V99, V77, C43); FIN-06/08 (V140-V142); TPL-06 (V07, V28, V120); BAK-11 (V70, V124, V125, C92); MCP-04 (V38, V87, C57).
- §20 inventories and mockups need regeneration for new and changed surfaces.
- Seen but not addressed: generating payment/refund summary documents (TPL-06) has no entry point; V85 types "Archive encryption" as a folder chooser.

## Owner decisions

| ID | Question | Recommended default |
|---|---|---|
| OD-1 | Newer schema: block entirely, or allow read-only browsing? | Block; older code may misread newer data. |
| OD-2 | Upgrade automatically or after confirmation? | Confirm once, because it is forward-only. |
| OD-3 | Offer restore on the newer-schema screen? | No; restoring older data would drop newer work. |
| OD-4 | Ratify FR-DOM-03 / OQ-10 (raw, needs review, never coerced)? | Yes. |
| OD-5 | Which actions does an unrecognized currency, fee kind or status block? | Any whose result depends on the value; backend lists them. |
| OD-6 | Incompatible client default: fall back to global automatically? | No; report and ask. |
| OD-7 | Support passphrase archives in MVP (BAK-06 "when practical")? Create identities in-app? | Restore: both inputs. Setup: create or reuse identity; defer passphrase creation. |
| OD-8 | Global default per type, or per type and locale? Client default per locale? | Global per type and locale; client per type. |
| OD-9 | Does a default pin a version or follow the latest published one? | Pin; prompt on publishing a newer version. |
| OD-10 | Ship with built-in templates preset as global defaults? | Yes, for Italian and English. |
