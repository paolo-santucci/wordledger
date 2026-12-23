# Canon coverage matrix (MC-02)

Date: 2026-12-12. Canon: `docs/canon/ui-design-bible.md`, `UI-CANON-0.6-20261212`, ratified by the product owner on 2026-12-12. The previous revision is kept as `docs/canon/ui-design-bible-v0.5-ratified.md`. Compared against `docs/wordledger-product-spec-v0.18.md`.

- Result: 81 COVERED, 14 PARTIAL, 3 PROPOSED, 33 NO-UI. TASK-111 (M6, FR-58) appended UI-CANON-0.7 as section 22 of the bible, **awaiting ratification** and not normative until the owner ratifies it (OQ-03, an open blocker). It resolves OQ-16 for FILE-01 and TPL-03 (AM-03, AM-04) and OQ-28 for TPL-12/TPL-13 (AM-01, AM-02), so those three rows are PROPOSED, not COVERED. The OQ-16 rows TPL-06 and TPL-18 are not resolved by it and stay PARTIAL. It also records the components and states of the M6 views (AM-05 to AM-11). Sections 1 to 21 are unchanged; their `bible Lnnn` references stay valid.
- Static document comparison. No application, mockup renderer or accessibility check was run. Judged from each cited view's rule, field table and component contract; images were not inspected.
- `bible Lnnn` is a line in the current bible and goes stale when the bible is edited. A view's "Source mapping" line is never used as evidence.
- COVERED means the ratified design specifies the surface and its rule; it does not mean it is implemented.
- Mockup is `present` when every cited view is unchanged since 0.5, `partial` when some were amended or added in 0.6, `absent` when none has a current image. It never upgrades Status.
- `CR-` IDs are findings of the canon review in `docs/specs/sp-20261212-m1-baseline-traceability-assessment/canon-review.md`.
- Close in is the milestone by which the canon must be fixed. Rules and columns: `tests/traceability_contract.py`.

## Coverage

| Req (v0.18) | LP FR | Surface needed | Canon view / component | Status | Canon evidence | Mockup | Gap / action | Close in | Owner decision |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ARCH-01; ARCH-06 | FR-ARCH-01 | Typed backend boundary | - | NO-UI | - | absent | Backend contract; adds no screen | - | no |
| CAP-01; CAP-02; CAP-03; CAP-04 | FR-ARCH-02; FR-CAP-01 | Operation registry and allowlists | - | NO-UI | - | absent | Backend registry; denial and capability display are on the access and proposal rows | - | no |
| ARCH-02; ARCH-07 | FR-ARCH-03 | Dependency directions | - | NO-UI | - | absent | Build-time rule; no screen | - | no |
| ARCH-08 | FR-ARCH-04 | Transaction and authorization checkpoints | - | NO-UI | - | absent | Backend rule; no screen | - | no |
| DIST-02; ARCH-03 | FR-ARCH-05 | Offline operation without account | - | NO-UI | - | absent | No dedicated surface; the canon adds no account or network screen | - | no |
| ARCH-09 | FR-ARCH-06 | Backend conformance and mock | - | NO-UI | - | absent | Test harness; no screen | - | no |
| FIN-04 | FR-DOM-01 | Exact money storage | - | NO-UI | - | absent | Storage rule; decimal input behaviour is specified with the financial editors | - | no |
| DATA-01 | FR-DOM-02 | Injected clock | - | NO-UI | - | absent | Test seam; no screen | - | no |
| MIG-03 | FR-DOM-03 | Read-only needs-review state for unknown legacy values | C29; C40; C43; V99; V77 | COVERED | bible L710; bible L821; bible L4987; bible L4247 | partial | Closed in v0.6 (CR-I15) | - | no |
| FIN-02 | FR-DOM-04 | Identifiers never reused | V90 | NO-UI | - | present | Allocation rule in the backend; V90 already states that numbers are not reused | - | no |
| DATA-01 | FR-DATA-01 | Refusal of a newer or incompatible schema | V139; V126; C74 | COVERED | bible L6536; bible L6036 | partial | Closed in v0.6 | - | no |
| BAK-12 | FR-DATA-02 | Blocking state when the pre-operation backup fails | V36; V70; V126 | COVERED | bible L6036; bible L3981 | partial | Closed since v0.5 (CR-I11) | - | no |
| DATA-01; DATA-03 | FR-DATA-03 | Profile held by another interface or maintenance | C74; V139 | PARTIAL | bible L347; bible L6536 | absent | Busy is classified and proposed V139 covers a lock at startup; no message names the lock holder or next action during restore, migration or backup | M2 | no |
| DATA-01 | FR-DATA-04 | SQLite Backup API snapshots | - | NO-UI | - | absent | Persistence technique; no screen | - | no |
| DATA-02 | FR-DATA-05 | Portable archive contents | - | NO-UI | - | absent | File format; creation and progress are on the backup rows | - | no |
| DATA-03; BAK-10 | FR-DATA-06 | Staged verified restore with retained prior dataset | V70; V125 | COVERED | bible L3981; bible L5989 | partial | - | - | no |
| DATA-01 | FR-DATA-07 | Crash and fault survival | V71 | NO-UI | - | present | Durability behaviour verified by fault tests; load errors are on V71 | - | no |
| DATA-03 | FR-DATA-08 | Audit trail | - | NO-UI | - | absent | v0.18 asks for no audit viewer | - | no |
| CRM-01; OTHER-01 | FR-CRM-01 | Client, contact and conversion screens | V05; V06; V07; V08; V09; V57; V58; V78 | PARTIAL | bible L1872; bible L1931; bible L1964; bible L4285 | partial | V09 offers one alternate email and phone and no primary flag; add repeatable entries with a primary marker | M3 | no |
| CRM-01; OTHER-01; OTHER-02 | FR-CRM-01 | Prospect list, editor, marketing history and follow-ups | V52; V92; V94 | PARTIAL | bible L3355; bible L4758; bible L4823 | present | CR-S1: V52 offers New prospect but there is no prospect editor or detail and V57 is client-only | M3 | no |
| CRM-01 | FR-CRM-02 | Archive instead of delete | V07; V09 | COVERED | bible L1872; bible L1964 | partial | - | - | no |
| PRICE-01; OTHER-03; OTHER-04; OTHER-05 | FR-PRICE-01 | Service catalogue, units and price lists | V10; V11; V33; V34; V59 | COVERED | bible L2000; bible L2034; bible L2863; bible L2895 | present | - | - | no |
| PRICE-01 | FR-PRICE-02 | Price fallback and free, flat or per-unit pricing | V10; V41; C22 | COVERED | bible L2000; bible L3141; bible L640 | present | - | - | no |
| PRICE-01; UX-03 | FR-PRICE-03 | Stored agreed rate without silent repricing | V04; V17; V41 | COVERED | bible L1746; bible L3141 | present | - | - | no |
| WF-01 | FR-WF-01 | Mode selection including Mixed default | V35; V55; V75; C81 | COVERED | bible L2930; bible L3455; bible L4158 | partial | Closed in v0.5 (CR-C2) | - | no |
| WF-01 | FR-WF-01 | Mode-change preview | V75 | COVERED | bible L4158 | partial | Closed in v0.6 (CR-C3) | - | no |
| WF-01 | FR-WF-01 | Job creation and navigation per mode | V01; V02; V03; V12 | COVERED | bible L1703; bible L2070 | present | Closed in v0.5 (CR-C2) | - | no |
| WF-01 | FR-WF-02 | Consult existing projects from a client in every mode | V06; V13 | COVERED | bible L1823 | present | Closed in v0.5 (CR-C2) | - | no |
| WF-01 | FR-WF-02 | Same-client project and contact selection | V03; V14; C19 | COVERED | bible L1703; bible L610 | present | - | - | no |
| WF-03 | FR-WF-03 | Reassign or detach a job with preview | V02; V04; V109 | COVERED | bible L1746; bible L5348 | present | Closed in v0.5 (CR-I8) | - | no |
| WF-02; PRICE-01 | FR-WF-04 | Multi-item quotation editor and statuses | V15; V16; V17; V61; V62 | COVERED | bible L2179; bible L2213; bible L2251 | present | - | - | no |
| WF-02; WF-03 | FR-WF-04 | Accepted-quote conversion with both outcomes | V74 | COVERED | bible L4125 | present | Closed in v0.5 (CR-C2) | - | no |
| WF-02; UX-03 | FR-WF-05 | Project and job fields, work notes and completion | V02; V04; V13; V14 | COVERED | bible L1746; bible L2104; bible L2143 | present | - | - | no |
| OTHER-10; OTHER-11 | FR-WF-05 | Catalogue of flags and special statuses with name and colour | V137; V04 | COVERED | bible L6448 | present | Closed in v0.5 (CR-I9) | - | no |
| FIN-01 | FR-FIN-01 | Invoice list, draft, review and detail | V18; V19; V20; V63 | COVERED | bible L2287; bible L2321; bible L2358; bible L3749 | present | - | - | no |
| FIN-01 | FR-FIN-02 | Void with reason and immutable history | V20; V90 | COVERED | bible L2358; bible L4695 | present | - | - | no |
| FIN-02 | FR-FIN-03 | Document numbering configuration, global and per client | V32; V07 | PARTIAL | bible L2826; bible L2834 | partial | CR-S5: one Document numbering field only; add prefix, suffix, reset schedule and client-specific sequence | M4 | no |
| FIN-03 | FR-FIN-04 | Payment entry, partial and unallocated allocation | V23; V24; V64; V80; C61 | COVERED | bible L2510; bible L3783; bible L1034 | partial | - | - | no |
| FIN-09 | FR-FIN-10 | Cross-currency payment and refund allocation | V24; V26; V64; V66; V110; C82 | COVERED | bible L2510; bible L2589; bible L5384; bible L1247 | present | Closed in v0.5 (CR-C1) | - | no |
| FIN-03; FIN-08 | FR-FIN-05 | Credit note entry and review with principal versus refundable split | V21; V22; V65; V112 | COVERED | bible L2436; bible L3816; bible L5460 | partial | - | - | no |
| FIN-03 | FR-FIN-05 | Refund list and allocation across credit notes | V25; V26; V66 | COVERED | bible L2589; bible L3848 | partial | - | - | no |
| FIN-06; FIN-08 | FR-FIN-04; FR-FIN-05 | Payment, refund and credit note detail views | V21; V23; V25; V140; V141; V142 | COVERED | bible L6609; bible L6699 | partial | Closed in v0.6 (CR-I4) | - | no |
| FIN-04 | FR-FIN-06 | Ordered taxes, discounts, markups and adjustments | V19; V22; V97; V98 | PARTIAL | bible L4921; bible L4953 | present | No taxable flag for invoice adjustments is specified; add it to the component editor and breakdown | M4 | no |
| FIN-05 | FR-FIN-06 | Business expenses with evidence | V51; V81 | COVERED | bible L3322; bible L4384 | present | - | - | no |
| FIN-04 | FR-FIN-07 | Exchange-rate catalogue with explicit direction | V95; V96; V103 | COVERED | bible L4857; bible L4889; bible L5147 | present | - | - | no |
| FIN-04; FIN-06 | FR-FIN-07 | Applied FX snapshot and base value on posted documents | V20; V53; V103; C77 | COVERED | bible L2358; bible L5147; bible L1196 | present | Closed in v0.5 (CR-C5) | - | no |
| FIN-06; FIN-08 | FR-FIN-08 | Realized FX on payments and refunds | V20; V64; V89; V114 | COVERED | bible L2358; bible L3783; bible L5537 | present | Closed in v0.5 (CR-C5) | - | no |
| FIN-07 | FR-FIN-09 | Deterministic rounding residuals | - | NO-UI | - | absent | Calculation policy in the core; displayed values come from the backend | - | no |
| FIN-10 | FR-FIN-11 | As-of open-balance valuation with unavailable and coverage states | V115; V116; C83 | COVERED | bible L5576; bible L5615; bible L1257 | present | Closed in v0.5 (CR-C5) | - | no |
| FIN-11 | FR-FIN-12 | Bank fees and gross, fee and net amounts | V24; V26; V113; C84 | COVERED | bible L2510; bible L5499; bible L1267 | present | Closed in v0.5 (CR-C5) | - | no |
| FIN-05 | FR-FIN-13 | Batch invoicing and batch payments with preview | V79; V80 | PARTIAL | bible L4318; bible L4351 | present | Preview and confirmation are stated; no retained failure report is specified | M4 | no |
| FIN-05 | FR-FIN-14 | Client account and built-in financial summaries | V53; V89; V44; V111 | COVERED | bible L3388; bible L4661 | present | Closed in v0.5 (CR-C5) | - | no |
| FIN-04 | FR-FIN-15 | TO3000-compatible default calculation | V19 | NO-UI | - | present | Core calculation verified by fixtures; breakdown display is on the component row | - | no |
| FIN-03; FIN-11 | FR-FIN-16 | Explicit non-cash settlement adjustment | V23; V24; V53 | PARTIAL | bible L2471; bible L2510; bible L2526 | partial | V24 has a separate non-cash field but no typed kind (write-off, rounding, legacy phantom payment) | M4 | no |
| FILE-01 | FR-FILE-01 | Business root, folder patterns and default subfolders | V35; V27 | PROPOSED | bible L2930; bible L2940; bible L12990 | partial | OQ-16: the UI-CANON-0.7 amendment AM-04 (awaiting ratification) adds the client and Business-root subfolders and the unavailable-root state to V35; the ratified body is unchanged and the owner has not ratified | M6 | yes |
| FILE-01; FILE-03 | FR-FILE-02 | Link, copy, move and adopt choice | V27; V106; V128 | COVERED | bible L2627; bible L5250; bible L6116 | present | Closed in v0.5 (CR-I5) | - | no |
| FILE-02 | FR-FILE-03 | Collision and unsafe-path blocking | V27; V76; V128 | COVERED | bible L4215; bible L6116 | present | - | - | no |
| FILE-02 | FR-FILE-04 | Journaled dry-run relocation and recovery | V35; V76 | COVERED | bible L4215 | partial | - | - | no |
| FILE-04 | FR-FILE-05 | Reconcile external changes and relink | V27; V127; C89 | COVERED | bible L6080; bible L1317 | present | Closed in v0.5 (CR-I5) | - | no |
| FILE-03; FILE-04 | FR-FILE-06 | Delete and unlink confirmation and integrity incident | V27; V127; V129 | COVERED | bible L6080; bible L6153 | present | Closed in v0.5 (CR-I5) | - | no |
| TPL-01; TPL-02 | FR-TPL-01; FR-TPL-02 | Render worker and private protocol | - | NO-UI | - | absent | Internal process; no screen | - | no |
| TPL-03; TPL-14 | FR-TPL-03 | Template catalogue import and export | V28; V118; V119 | PROPOSED | bible L2662; bible L5728; bible L12974 | partial | CR-I7: import is specified on V119. OQ-16: the UI-CANON-0.7 amendment AM-03 (awaiting ratification) adds the export of a template bundle with its states; the ratified body is unchanged and the owner has not ratified | M6 | yes |
| TPL-04; TPL-05 | FR-TPL-04; FR-TPL-05 | Document schemas and authoritative amounts | - | NO-UI | - | absent | Data contract and core rule; the variable reference is on the source-editor row | - | no |
| TPL-12; TPL-13 | FR-TPL-11; FR-TPL-12 | Business issuer identity and PDF/A validator settings | V32; C55 | PROPOSED | bible L12951; bible L12969 | absent | OQ-28: the UI-CANON-0.7 amendment AM-01 (issuer) and AM-02 (validator) (awaiting ratification) place both in V32 Business settings as C55 groups; the ratified body is unchanged and the owner has not ratified | M6 | yes |
| TPL-06; OTHER-19 | FR-TPL-06 | Generate-document entry points for every document type | V02; V06; V10; V13; V16; V23; V25; V29; V53 | PARTIAL | bible L2721; bible L6263 | partial | CR-I6: no shared generate action on the listed records; payment and refund summaries cannot be generated. OQ-16: the canon is not revised; the GUI entry points M5 built are invoice and credit-note issue (V104) only | M5 | yes |
| TPL-06 | FR-TPL-06 | Client and global default template with incompatibility reporting | V07; V28; V120; C63 | COVERED | bible L1872; bible L2662; bible L5765 | partial | Closed in v0.6 (CR-I7) | - | no |
| TPL-07; I18N-04 | FR-TPL-07 | Document language independent of interface language | V28; V31; V120 | COVERED | bible L2790; bible L5765 | partial | - | - | no |
| TPL-08 | FR-TPL-08 | Parameter-based template customization | V117; C85 | COVERED | bible L5652; bible L1277 | present | Closed in v0.5 (CR-I7) | - | no |
| TPL-09; TPL-10 | FR-TPL-09 | Advanced source editor | V30; C37 | COVERED | bible L2756; bible L791 | present | - | - | no |
| TPL-11 | FR-TPL-10 | CPU raster preview with stale indication | V29; C36 | COVERED | bible L2721; bible L781 | present | - | - | no |
| TPL-12; I18N-04 | FR-TPL-11 | Format choice, PDF/A state and blocked issuance | V104; V105; V121; V122; C86 | COVERED | bible L5182; bible L5820; bible L5857 | present | Closed in v0.5 (CR-C6) | - | no |
| TPL-13 | FR-TPL-12 | Stored original document and snapshot access | V20; V123; C87 | COVERED | bible L2358; bible L5894 | present | - | - | no |
| TPL-14 | FR-TPL-13 | Version history and rollback | V28; V118; C63 | COVERED | bible L5691 | partial | Closed in v0.5 (CR-I7) | - | no |
| TPL-15 | FR-TPL-14 | Restricted compilation | V30 | NO-UI | - | present | Sandbox rule; diagnostics are on the source-editor row | - | no |
| TPL-20 | FR-TPL-15 | Separate preview, issue, regeneration and print | V29; V63; V104; V123 | COVERED | bible L2721; bible L5182; bible L5894 | present | - | - | no |
| TPL-17 | FR-TPL-16 | Legacy RTF preservation and mapping | V28; V91 | COVERED | bible L4726 | partial | - | - | no |
| TPL-19 | FR-TPL-17 | Standalone source and data bundle export | V123; C87 | COVERED | bible L5894; bible L1297 | present | Closed in v0.5 | - | no |
| TPL-18 | FR-TPL-18 | Open and print with the operating-system viewer | V29; V123; C36 | PARTIAL | bible L5894; bible L781 | present | No state for an unavailable viewer or printer handler with export fallback. OQ-16: M5 shows it as text with export offered, using existing components; the canon is not revised | M5 | yes |
| MIG-01 | FR-MIG-01 | CSV source selection and field mapping | V36; V67; V68 | COVERED | bible L2971; bible L3880; bible L3914 | present | - | - | no |
| MIG-02 | FR-MIG-02 | Staged import, discrepancy signoff and activation | V36; V69; V77; V107 | COVERED | bible L3947; bible L4247; bible L5283 | partial | - | - | no |
| MIG-03 | FR-MIG-03 | Preserved deferred data inventory | V99 | COVERED | bible L4987 | partial | - | - | no |
| MIG-01 | FR-MIG-04 | Owner-assisted MDF or BAK procedure | V67 | NO-UI | - | present | Documented procedure; V67 already refuses to parse MDF or BAK as SQLite | - | no |
| MIG-02 | FR-MIG-05 | Source checksums, skipped items and credential exclusion | V67; V69; V99 | COVERED | bible L3880; bible L4987 | partial | - | - | no |
| MIG-02 | FR-MIG-06 | Reconciliation totals, allocations, numbers and hashes | V77; V107 | COVERED | bible L4247; bible L5283 | partial | - | - | no |
| SEC-00 | FR-SEC-01 | Unencrypted database disclosure without encryption controls | V37 | COVERED | bible L3003 | present | - | - | no |
| BAK-01; BAK-02; BAK-03; BAK-04 | FR-BAK-01 | Multiple destinations with independent results | V85; V86; C59 | COVERED | bible L4520; bible L4556; bible L1014 | present | - | - | no |
| BAK-05 | FR-BAK-02 | Schedule default, missed run and manual backup | V37; V85 | COVERED | bible L3003; bible L4520 | present | Closed in v0.5 (CR-I11) | - | no |
| BAK-06 | FR-BAK-03 | Encryption default and warned disable | V37; V85; V124 | COVERED | bible L4520; bible L5932 | partial | Closed in v0.5 (CR-C7) | - | no |
| BAK-09 | FR-BAK-04 | Staged atomic publication | V86 | NO-UI | - | present | Publication mechanism; progress and failure are on the destination rows | - | no |
| BAK-08 | FR-BAK-05 | Per-destination status with remote unknown | V37; V85; V86; C59 | COVERED | bible L4520; bible L1014 | present | - | - | no |
| BAK-07 | FR-BAK-06 | Retention defaults and last-copy protection | V37; V85 | COVERED | bible L3003; bible L4520 | present | Closed in v0.5 (CR-I11) | - | no |
| BAK-11 | FR-BAK-07 | First-run destination and age identity onboarding with warning | V55; V70; V124; V125; C88; C92 | COVERED | bible L3455; bible L5932; bible L3981 | partial | Closed in v0.6 (CR-C7) | - | no |
| BAK-10 | FR-BAK-08 | Independent recovery documentation | - | NO-UI | - | absent | Written procedure outside the application | - | no |
| BAK-04; BAK-08 | FR-BAK-09 | Destination path refusal and 48 h stale warning | V37; V85; V124 | COVERED | bible L3003; bible L5932; bible L4530 | partial | Closed in v0.5 (CR-I11) | - | no |
| ACCESS-01; ACCESS-03; ACCESS-04 | FR-ACCESS-01 | Independent CLI and MCP mode settings and fail-closed state | V38; V87; V88; V108 | COVERED | bible L3038; bible L4588; bible L4632 | partial | - | - | no |
| ACCESS-05; ACCESS-06 | FR-ACCESS-02 | Per-operation enforcement | V88 | NO-UI | - | present | Backend rule; pending-downgrade acknowledgement is stated in the canon | - | no |
| CLI-01; CLI-02 | FR-CLI-01 | CLI command surface | - | NO-UI | - | absent | Console interface | - | no |
| CLI-03 | FR-CLI-02 | CLI dry-run and confirmation | - | NO-UI | - | absent | Console interface | - | no |
| MCP-01; MCP-03 | FR-MCP-01 | MCP server and tool catalogue | - | NO-UI | - | absent | Headless server; disclosure is on the next row | - | no |
| MCP-04 | FR-MCP-01 | Disclosure that an MCP client may send results to its provider | V38; V87 | COVERED | bible L3038; bible L4588 | partial | Closed in v0.6 (CR-I14) | - | no |
| MCP-05; MCP-06 | FR-MCP-02 | MCP exclusion of definitive and destructive operations | - | NO-UI | - | absent | Backend allowlist; no screen | - | no |
| PROP-01 | FR-PROP-01 | Action Proposal inbox | V100; C75 | COVERED | bible L5043; bible L1176 | present | Closed in v0.5 (CR-C4) | - | no |
| PROP-02; PROP-03; PROP-04 | FR-PROP-02 | Proposal review, approve, reject, stale and result | V101; V102; V135; C76; C90 | COVERED | bible L5076; bible L5114; bible L6375 | present | Closed in v0.5 (CR-C4) | - | no |
| UX-01 | FR-UX-01 | Shell, keyboard use, focus and AccessKit semantics | C01; C04; C71 | COVERED | bible L430; bible L460; bible L1135 | absent | - | - | no |
| UX-05; OTHER-06; OTHER-07; OTHER-08; OTHER-09 | FR-UX-02 | Virtualized grid, grouping, saved views and global date filter | V40; V54; C38; C73 | PARTIAL | bible L801; bible L3109; bible L1155 | present | CR-S2: saved filter presets exist; grouping has no surface | M6 | no |
| UX-02; UX-03 | FR-UX-03 | Priority job editor | V04; C26 | COVERED | bible L1746; bible L680 | present | - | - | no |
| UX-04 | FR-UX-03 | Clone a job as a new identity | V01; V02; V03 | PARTIAL | bible L1703 | present | CR-S3: clone is a rule on V03 with no action on V01 or V02 | M6 | no |
| UX-04 | FR-UX-04 | Several open records with independent drafts and conflicts | V73; C66 | COVERED | bible L4094; bible L1085 | present | - | - | no |
| UX-05 | FR-UX-05 | Background work with progress and cancel | C48; V72 | COVERED | bible L903; bible L4065 | present | - | - | no |
| I18N-01 | FR-I18N-01 | Italian default and persistent language selector | V31; V55 | COVERED | bible L2790; bible L3455 | present | - | - | no |
| I18N-02; I18N-03 | FR-I18N-02 | Localized strings, plurals and placeholders | - | COVERED | bible L6854 | absent | - | - | no |
| I18N-04 | FR-I18N-03 | Independent language, format, currency and timezone | V31 | COVERED | bible L2790 | present | - | - | no |
| I18N-04 | FR-I18N-04 | Same amounts in both languages | - | NO-UI | - | absent | Rendering test; document language choice is on the TPL-07 row | - | no |
| I18N-05 | FR-I18N-05 | Catalogue completeness in CI | - | NO-UI | - | absent | CI check; no screen | - | no |
| EXCL-MULTIBUSINESS | - | Dataset setup without multi-profile wording | V55 | COVERED | bible L3455 | present | Closed in v0.5 (CR-S6) | - | no |
| OTHER-12 | FR-OTHER-01 | Dashboard widgets and their visibility and order | V44; V131; C91 | COVERED | bible L3234; bible L6226 | present | Closed in v0.5 (CR-I13) | - | no |
| OTHER-06; OTHER-20 | FR-OTHER-01 | Global search over records, notes and knowledgebase | V39; V82 | COVERED | bible L3076; bible L4419 | present | - | - | no |
| OTHER-14 | FR-OTHER-02 | Timer with persisted sessions and audited correction | V83; V130; C64 | COVERED | bible L4451; bible L6189 | present | Closed in v0.5 (CR-I12) | - | no |
| OTHER-13 | FR-OTHER-03 | Markdown knowledgebase with external-edit reconciliation | V82; V136; C69 | COVERED | bible L4419; bible L6412 | present | - | - | no |
| OTHER-15; OTHER-18 | FR-OTHER-04 | CSV and XLSX import and CSV, JSON and XLSX export | V56; V84; V89; V133; V134 | COVERED | bible L3486; bible L4485; bible L6301; bible L6338 | present | Closed in v0.5 (CR-I10) | - | no |
| OTHER-19 | FR-OTHER-04 | Printable Italian and English account statement | V53; V132 | COVERED | bible L6263 | present | Closed in v0.5 (CR-I6) | - | no |
| OTHER-17 | FR-OTHER-05 | Calendar views, filters and in-app and desktop reminders | V45; V31; C46 | PARTIAL | bible L3267; bible L883 | present | Desktop notification behaviour and its unsupported state are not specified | M6 | no |
| OTHER-16 | FR-OTHER-06 | Contextual help and guided creation | V93 | PARTIAL | bible L4791 | present | CR-S4: help exists but no guided creation flows for the six record types | M6 | no |
| BUILD-01; BUILD-03 | FR-BUILD-01 | Native Linux and Windows builds | - | NO-UI | - | absent | Build pipeline | - | no |
| BUILD-06; DIST-01 | FR-BUILD-02 | Windows installer | - | NO-UI | - | absent | Packaging; the installer is not a canon view | - | no |
| BUILD-06 | FR-BUILD-03 | Flatpak bundle | - | NO-UI | - | absent | Packaging | - | no |
| TEST-02 | FR-TEST-01; FR-TEST-02 | Fixtures and diagnostics CLI | - | NO-UI | - | absent | Test tooling | - | no |
| TEST-04 | FR-TEST-04 | Physical Windows 11 gate | - | NO-UI | - | absent | Acceptance procedure | - | no |
| TEST-04 | FR-TEST-03 | Usable mockup set for design evidence | - | PARTIAL | bible L36 | absent | CR-I1: v0.5 images are present and linked; V139 to V142 have none and images of amended views are stale | M3 | yes |
| TEST-04 | FR-TEST-03 | Reproducible verification record for the canon | - | COVERED | bible L7223 | absent | Closed in v0.5 (CR-I2); v0.6 adds its own check record | - | no |
| all v0.18 | - | Canon baseline and requirement traceability | - | COVERED | bible L4 | absent | Closed in v0.5 (CR-I3); v0.6 itself is unapproved | - | no |

## Unmapped views

| View | Title | Reason |
| --- | --- | --- |
| V42 | No matching jobs | Generic no-matches state shared by lists; no own requirement row |
| V43 | Unsaved changes | Generic unsaved-changes dialog shared by editors; no own requirement row |
| V46 | CAT analysis | Deferred past MVP (v0.18 section 11); no production navigation |
| V47 | Count files | Deferred past MVP (v0.18 section 11); no production navigation |
| V48 | Custom fields | Deferred past MVP (v0.18 section 11); no production navigation |
| V49 | Custom reports | Deferred past MVP (v0.18 section 11); no production navigation |
| V50 | Custom query | Deferred past MVP (v0.18 section 11); no production navigation |
| V60 | New project | Create variant of V14; assessed through V14 |
| V138 | Local diagnostics export | Manual diagnostics export (v0.18 sections 12.1 to 12.3); no LP FR row of its own |

## Owner decisions

- A damaged database with no qualifying backup has no recovery path (bible section 14.5, OD-11); set the rule.
- Ratify FR-DOM-03 (OQ-10) in the MVP spec. The canon now specifies the needs-review state, but that requirement is still marked assumed.
- Mockups: produce images for V139 to V142 and the amended views, or drop images as required evidence (CR-I1).
