# Canon review: UI canon against product spec v0.18 (M1 baseline traceability)

Date: 2026-12-12. Scope: `docs/canon/` against `docs/wordlegger-product-spec-v0.18.md`, with FR IDs from the LP spec. Static document review; no code or tests run.
Paths: `bible` = `docs/canon/ui-design-bible.md`; `views.json` = `docs/canon/mockup/views.json`; `L` = line number.

## Summary

The canon is a broad, well-structured inventory (99 view IDs, 74 components), but it targets v0.9 and was rebuilt from v0.6 (bible L4, L10-16, `UI-CANON-0.3-draft`, unratified). Several v0.18 MVP surfaces are absent and some canon rules now contradict v0.18. It can seed the coverage matrix, but cannot yet serve as the design baseline for finance, workflow mode, issuance, backup setup or proposals.

## Critical

| # | Finding | Canon evidence | v0.18 / LP | Fix |
|---|---|---|---|---|
| C1 | Settlement restricted to one currency; cross-currency payments and refunds are MVP | bible L258, L260, L954 (C61), L1909 (V24); views.json L538 | FIN-09 (L122) / FR-FIN-10 | Revise C61, V24, V26, V64, V66, V80: both native amounts and currencies, both rates, implied cross rate, explicit confirmation. Same-client rule stays. Invoice same-currency rule (V19, L1774) is correct. |
| C2 | Mixed mode (the first-launch default) does not exist; canon describes two "strict" modes | bible L228, L236, L1132, L1312, L1586; no "Mixed" mode anywhere in bible or JSON | WF-01 (L88-96) / FR-WF-01 | Add Mixed to V35, V75, V03, navigation and quote conversion V74 (both choices). |
| C3 | V75 offers default-project creation on mode change, which v0.18 forbids | bible L3072 ("preview any necessary default projects"); V75 field "Default project creation" | WF-01 / FR-WF-01 | Delete the field and the clause. A mode change affects only new-record creation and presentation. |
| C4 | No Action Proposal surface (list, review, approve, reject, stale, expired, result) | No view or component; views.json has no proposal entry | PROP-01-04 (§10.13) / FR-PROP-01, 02 | Add a proposal inbox and review view: payload, affected records, amounts, source, expiry, validation, lifecycle states. GUI-only. |
| C5 | No realized FX, potential FX or bank-fee surface | No match for "bank fee", "valuation", "realized/unrealized FX" in bible; V53 only "dated FX" (L2522) | FIN-06, 08, 10, 11 (L116-126) / FR-FIN-08, 11, 12, 14 | Add fee and gross/net fields to V24/V26/V81; FX to V20/V53/V89; as-of valuation view with unavailable and coverage states. |
| C6 | No PDF/A state, validation result or ordinary-PDF choice; issue review has no format, template or document language | No "PDF/A" or validator text in bible; V63 fields (L2784-2808); V29 fields (L2028-2053) | TPL-12, TPL-06, I18N-04 / FR-TPL-11, 06 | Extend V63/V65 and V29 with template, language, format, passed/failed/unverified states, explicit ordinary-PDF selection and blocked issuance. |
| C7 | No first-run backup setup or age identity/passphrase flow; restore has no key input | V55 (L2562-2583) create/import/restore/language only; V70 and V85 lack identity fields | BAK-06, BAK-11 / FR-BAK-03, 07 | Add onboarding view (destination, identity custody, defer), persistent no-verified-backup banner, identity input on V70, warned encryption-off dialog. |

## Important

| # | Finding | Evidence | v0.18 / LP | Fix |
|---|---|---|---|---|
| I1 | All PNG links are broken: canon links `mockups/`, directory is `mockup/`, and only 7 PNGs exist against 204 unique targets (V04 light, dark, it-light; V24 light; V38 dark; V44 light; components-01). `canon/` is untracked, so the cause cannot be determined | bible L1141 and §11 table; `mockup/mockup-gallery.md` | FR-TEST-03 | Restore the PNG set or mark it absent; fix relative paths. Do not count mockups as coverage evidence until then. |
| I2 | `static-verification.md` claims all PNGs exist, 204 decoded and all links resolve; false for the tree as present. `build.py` and `write_docs.py` (bible L29, L3737) are also absent | static-verification.md L4-6 | FR-TEST-03 | Regenerate or annotate the file as not reproducible here. |
| I3 | Traceability is stale: "Product spec v0.9" is the normative source; AUTH/"older ACCESS" mappings called provisional; BAK cited as 01-08; DB-format and retention rules hedged on v0.9 | bible L4, L16, L44, L2241, L2262, L3732 | v0.18 is authoritative (OQ-06) | Re-baseline to v0.18 and cite ACCESS-01-07, BAK-01-12, FIN-06-11. |
| I4 | No payment, refund or credit-note detail view; FX must show in payment and allocation details | V21-V26 are grids and entry forms only | FIN-06, FIN-08 | Add detail views or define them as V20-style read modes. |
| I5 | No file reconciliation or relink flow, link vs managed choice, adopt folder, or delete/trash confirmation | V27 rule L1987 (add/move/rename only; missing state shown) | FILE-01, 03, 04 / FR-FILE-02, 05, 06 | Add reconcile/relink view, integrity-incident state, delete and unlink dialogs. |
| I6 | Generation entry points only for invoices; no price list, quotation, project/job confirmation, payment/refund summary. V53 has only "Export statement" | V29 is under Invoices (L2031) | TPL-06, OTHER-19 / FR-TPL-06, FR-OTHER-04 | Add a shared generate-document action on V06, V10, V13, V16, V02, V23, V25, V53. |
| I7 | No simple parameter customization, template export, version rollback or client/global default selection | V28/V30 (L2004-2078) | TPL-03, 06, 08, 14 / FR-TPL-03, 06, 08, 13 | Add parameter-editor view; export and version actions on V28; default template on V07 and V32. |
| I8 | No job reassign/detach action | No "detach" or "reassign" in bible | WF-03 / FR-WF-03 | Add action and preview dialog on V02/V04. |
| I9 | No management of flags and special statuses with name and colour (V04 only consumes them) | V33, V97 lack the type | OTHER-10/11 / FR-WF-05 | Add catalogue tab. |
| I10 | XLSX marked "gated"; it is MVP for import and export; V89 offers CSV only | bible L3288 (V84), V89 L3396-3420 | OTHER-15, 18 / FR-OTHER-04 | Require CSV and XLSX import; CSV, JSON, XLSX export. |
| I11 | Backup defaults not specified: 24 h schedule, 14/8/12 retention, 48 h stale warning, pre-operation backup gate on migration/restore | V37 L2241 ("retention scope provisional"), V85, V36, V70 | BAK-05, 07, 08, 12 / FR-BAK-02, 06, 09, FR-DATA-02 | State defaults on V37/V85 and add the blocking state on V36/V70. |
| I12 | Time tracking has no manual correction with audit | V83 fields (L3254) | OTHER-14 / FR-OTHER-02 | Add session edit dialog. |
| I13 | Dashboard lacks visibility/order configuration and project and FX widgets | V44 fields (L2395-2418) | OTHER-12 / FR-OTHER-01 | Add configure dialog and widgets. |
| I14 | No disclosure that an MCP client may send results to its provider | V38 L2258-2281; no "provider" in bible | MCP-04 / FR-MCP-01 | Add helper text on V38 and V87. |
| I15 | No read-only "needs review" state for unknown legacy values | No match in bible | MIG; FR-DOM-03 (LP) | Add a status variant to C43/C29 and use it in grids and editors. |

## Suggestion

- S1: No prospect editor or detail (V52 offers "New prospect"; V57 is client-only), no expense edit (V51/V81). Add them or state which form is reused.
- S2: Saved-view management is not a defined surface (V40 saves a filter name only). Grouping (L725) and global date range (C73) are component-level only. UX-05 / FR-UX-02.
- S3: Job clone is a rule on V03 (L1312) with no action on V01/V02. UX-04.
- S4: Guided creation flows are absent; V93 has help only. OTHER-16 / FR-OTHER-06 (Should).
- S5: Client-specific numbering has no field on V07/V32. FIN-02 / FR-FIN-03.
- S6: V55 "Create a new profile" can read as multi-profile; reword to dataset setup. EXCL-MULTIBUSINESS (L46).

## What is done well

- Three-state CLI/MCP access matches ACCESS-01-04 closely: fail-closed default, confirm on increase, no confirm on restriction, no OS-security claim (bible L270, V38/V87/V88).
- Exclusions hold: no SQLCipher controls, mail/FTP or SDI surfaces; V46-V50 are deferred with no placeholders.
- Data honesty is consistent: remote backup status unknown, no fabricated receipts, issued originals never overwritten.
- Colour values in `tokens.json` all appear in bible §2.

## Canon surface inventory

Views (`views.json`; each also has a bible §11 entry):

- V01-V04: Jobs; Job details; New job; Edit job
- V05-V11: Clients; Aster Languages (client detail); Edit client; Contacts; Edit contact; Prices; Edit price
- V12-V17: Projects; Project details; Edit project; Quotes; Edit quote; Edit quote item
- V18-V26: Invoices; New invoice; Invoice details; Credit notes; New credit note; Payments; Record payment; Refunds; Record refund
- V27-V30: Files; Templates; Document preview; Edit template
- V31-V38: Preferences; Business settings; Service catalog; Edit catalog entry; Workflow and folders; Import TO3000; Data protection; External access
- V39-V45: Find records; Filter jobs; Choose client rate; No matching jobs; Unsaved changes; Overview; Calendar
- V46-V50 (deferred): CAT analysis; Count files; Custom fields; Custom reports; Custom query
- V51-V56: Expenses; Prospects; Client account; Choose columns; Welcome to WordLegger; Export records
- V57-V62: New client; New contact; New price; New project; New quote; New quote item
- V63-V70: Review invoice; Review payment; Review credit note; Review refund; Import source; Map import fields; Import result; Restore backup
- V71-V78: Could not load jobs; Loading jobs; Job changed elsewhere; Convert accepted quote; Change workflow mode; Relocate managed folders; Migration reconciliation; Convert prospect
- V79-V89: Batch invoicing; Batch payments; New expense; Knowledgebase; Time tracking; Import records; Backup destinations; Backup progress; Change access mode; Authorization unavailable; Fixed summaries
- V90-V99: Void invoice; Legacy template migration; Marketing and follow-ups; Help and shortcuts; New follow-up; Exchange rates; Edit exchange rate; Payment methods and taxes; Edit financial reference; Review imported legacy data

Components C01-C74 (`components.json`) are reusable contracts, not surfaces.

## Recommended matrix format

One row per (requirement, surface) pair, so partial coverage is visible:

| Req (v0.18) | LP FR | Surface needed | Canon view / component | Status | Canon evidence | Mockup | Gap / action | Close in | Owner decision |
|---|---|---|---|---|---|---|---|---|---|
| FIN-09 | FR-FIN-10 | Cross-currency allocation | V24, V26, C61 | CONTRADICTS | bible L1909 | partial (V24 light) | C1 | M4 | no |

- Status: `COVERED` (fields, states and rule all specified), `PARTIAL`, `OUTDATED` (predates v0.18, not wrong in behaviour), `CONTRADICTS`, `MISSING`, `NO-UI` (backend-only, with reason), `DEFERRED/EXCLUDED`.
- Mockup is a separate column (`present`, `partial`, `absent`) and never upgrades Status.
- Include every LP FR ID once, `NO-UI` rows too, so completeness can be checked mechanically. Add a reverse list: view IDs cited by no row.
- A view ID in the bible's "Source mapping" line is not evidence; cite the rule or field line.

## Verdict

REQUEST CHANGES (canon revision needed before it is ratified or used as the M3-M6 design baseline). M1 itself can proceed: listing these gaps satisfies the phase 1 exit criterion.

Limits: gaps reported as "no match" rest on term searches plus reading the relevant view fields and rules; the 3,758-line bible was not read in full. Only one PNG (V44) was inspected.

## Spec Inputs

- Deliverable: a coverage matrix in the format above; canon edits are out of M1 scope unless the owner says otherwise (resolves toward OQ-05, AR-08).
- Acceptance: every LP FR ID has a row; every non-COVERED row has a gap note and closing milestone; every view ID V01-V99 is mapped or listed as unmapped.
- Seed the matrix with C1-C7 and I1-I15.
- Milestone assignment of gaps: C2, C3, I8, I9 before M3; C1, C5, I4 before M4; C6, I5-I7 before M5; C4, I10, I13, I14 before M6; C7, I11 touch M2 backup work and need the decision before it starts.
- Owner decisions needed: who revises and ratifies the canon, and against which revision; whether the missing PNGs are to be restored or the images dropped as evidence.
- Do not record `static-verification.md` results as evidence in the requirement-to-test matrix.
