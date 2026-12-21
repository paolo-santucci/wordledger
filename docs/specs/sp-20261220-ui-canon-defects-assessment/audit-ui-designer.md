# UI canon compliance re-audit (ui-designer)

Date: 2026-12-20. Code: main = origin/main at 97633ff. Canon: docs/canon/ui-design-bible.md (UI-CANON-0.6 text with the PROPOSED amendments 0.7 AM-01..11 and 0.8 AM-12..16; both say "awaiting ratification", and they are treated here as the working rule). Mockups: docs/canon/mockups/. Repository not modified. I did not build, run or test the application. Screenshots are the egui engineer's, in /tmp/claude-1000/s/957874704021/scratchpad/audit2/screens/ (names below are relative to it). The DONE marker had not appeared when I stopped waiting (16:57 UTC, 45 minutes), so later captures are not covered.

Code paths are relative to apps/gui/src/ unless they start with crates/ or locales/. "Bible" means a line of ui-design-bible.md.

## Verdict

Much improved, still not compliant. The theme, type scale, bundled fonts, header, sidebar, icons and status footer are now in place. What remains is mostly layout and component anatomy: no fixed commit bar, single-column stacks without sections or cards, inconsistent action roles and order, two grid implementations, and several data legibility and copy faults.

## Status of the earlier findings (audit of f8f29d5)

| Earlier item | Status | Evidence now |
|---|---|---|
| P0-1 Design system not connected | Fixed | widgets/palette.rs installs colours, type, radii, fonts; crates/design-system/src/lib.rs matches the bible roles. Residual gaps in T1-T4 below |
| P0-2 Commit bar not fixed, clipped | Still open | features/jobs/view_form.rs:116 and :158 keep the bar inside the job-form scroll, itself inside app.rs:764. V04-edit-job-light-en shows no Save/Cancel at all; it appears only after scrolling (V04-edit-job-lower-dark-en) |
| P0-3 Status mark missing glyph | Fixed | Marks render (V01-jobs-selected-dark-en, V18-invoices-light-en) |
| P0-4 Contrast failures | Changed (mostly fixed) | Text roles pass; see Contrast below |
| P0-5 Prototype scaffolding | Fixed | Banner, test counter and Increment are gone; language moved to the footer. Home now shows only External access (see P1-3) |
| A. 9 pt labels | Fixed | Small is now the 12 pt caption (palette.rs text_styles); V37-data-protection-light-en is legible |
| B. Selection on first cell only | Changed | The shared grid now fills the whole row, but too faintly (P1-6); the older grid still lays out per cell (P1-5) |
| C. Empty "Blocking records" | Still open for payments | features/invoices/view_record.rs:339 named() drops records without number or code. V20-invoice-paid-void-blocked-light-en: empty list. A credit note blocker is named (V20-invoice-details-dark-en) |
| 6. Issued invoice lacks actions | Still open | view_record.rs:138 offers only Void for Issued, plain style (C12). No Record payment or Create credit note |
| 7. Shell and navigation | Changed (largely fixed) | Header, footer, groups, icons present. Missing breadcrumb and header action; module list still includes contextual modules (accepted by AM-07/AM-12) |
| 8. Heading stays on module name | Still open | "Jobs" above "Edit job", "Invoices" above "Review invoice"; the view title is body-size text (features/jobs/view_form.rs:98; V04-edit-job-light-en, V63-review-invoice-light-en) |
| 9. Three Italian words for job | Still open | "Commesse" (nav) against "Incarichi" (project record heading, same screen: V13-project-details-dark-it) and "lavoro" ("Stato del lavoro", V04-edit-job-dark-it). The 0.7 open items (22.4) record it as an owner decision |
| 10. Grid defects | Changed | Shared grid aligned; widgets/grid/legacy.rs:136 (add_sized) still centres the first cell (V23-payments-dark-en, V10-prices-dark-en, V28-templates-dark-en, V15-quotes-light-en) |
| 11. Job editor | Still open | P1-2 |
| 12. Single-column stacks | Still open | P1-4 |
| 13. Preview "Invalid value" | Still open (draft preview) | V29-document-preview-light-en. Cause not established. Template customization preview not re-captured in what I viewed |
| P2 empty state | Still open | "Nothing here yet" plus a second New button under an empty grid header and "0 of 0 rows" (V01-jobs-empty-light-en; C47, bible line 887) |
| P2 button label sits at top | Still open | 36 pt action rows: V55-first-run-dark-en, V37-data-protection-light-en, V82-knowledgebase-dark-en |
| P2 banner without warning_bg | Still open | Outline only, action stacked under text (V01-jobs-selected-dark-en; C50; components-02 mockup) |
| P2 unsaved dialog | Still open, now breaks AM-13 | P1-7 |
| P2 keyboard shortcuts | Changed | Ctrl+S, Ctrl+W, Ctrl+Shift+F, F1, Ctrl+Z, Alt+Left exist; I found no handler for Ctrl+N (bible 4.4, line 217). Ctrl+F not confirmed |
| P2 hard-coded colours | Still open | features/templates/editor.rs:854 (user colour, legitimate) and features/documents/view_preview.rs:31 (fixed grey, not a role) |
| P2 compact 900-1039 layout | Not verified | No compact captures were present |
| Light "faint" below 4.5:1 (canon issue) | Still open | 4.45 canvas, 4.32 subtle, 4.17 sidebar (brand-guardian) |

## Defects in what is implemented, prioritized

### P0

1. **User data in CJK (and possibly other) scripts renders as empty boxes.** Client names, job names, quote titles and invoice lines are unreadable (V01-jobs-selected-dark-en, V05-clients-light-en, V15-quotes-light-en, V20-invoice-paid-void-blocked-light-en). palette.rs fonts() bundles Inter plus egui fallbacks only; bible 2.3 (lines 120-133) requires Noto Sans fallback families, and section 13 says user text stays unchanged and must be tested.
2. **Commit bar is off screen on the priority editor** (bible 3.1 line 167, 5 line 256, C31). See table, P0-2. Save and Cancel are invisible on open.
3. **Two sidebar entries are both "Overview" / "Panoramica"** (shell/routes.rs:99 and :117; app.page.home and dashboard.title have the same text). Only the icon differs, and accessible names collide (C04, AM-12). Every screenshot.

### P1

1. **Dashboard metric cards overflow and wrap money** ("101,524.45 / EUR"), with the next card cut at the window edge (V44-overview-light-en; mockup V44 has four equal cards and two tables).
2. **Job editor differs from section 5** (bible lines 241-258): no sections; client and project come before the name in one long column; no Completed checkbox, completion time or Choose rate; Instructions always open instead of under disclosure; labels Name / Purchase order number / Rate instead of Job name / Client PO / Unit price; price total is a small read-only line, not the prominent figure; "Change pricing" and "Open the files of this job" stretch to the column width (V04-edit-job-light-en, -lower-dark-en against V04 mockup).
3. **Home page is only the External access setting**, which belongs under Settings (V38, bible section 10); the mockup Overview is the V44 dashboard, which the app shows as a second entry (V38-external-access-light-en). AM-12 approves merging them later.
4. **Records, editors and reviews are one narrow stack**: no summary card, line-item grid or label/value table (V20, V06, V02, V64 mockups). Record views scroll inside a narrow column with the scrollbar in mid-window (V02-job-details-light-en, V20-invoice-details-lower-light-en). Review invoice has Cancel at the top, "Issue invoice" at the bottom as a secondary button, no card (C62) and no commit bar; stage states sit 1100 pt from their names (V63-review-invoice-lower-dark-en, V104-issuance-review-blocked-dark-en).
5. **Second grid implementation** for payments, clients, projects, quotes, prices, catalog, templates and others: centred first column not under its header, no header fill, no surface, no selection column; row pitch differs from the shared grid (widgets/grid/legacy.rs:136). C38-C40, AM-05.
6. **Selected row is nearly invisible**: widgets/grid/view.rs:831 multiplies `selection` by 0.4. Measured row against canvas: 1.04:1 light, 1.23:1 dark. No leading check mark or 3 pt accent marker (mockup V01; AM-05 "selection plus a leading check"); only the small checkbox fill shows it.
7. **Action order and roles break AM-13** (bible 23, AM-13). Unsaved dialog: Keep editing, Discard, Save from the left, none primary or danger, about 390 pt wide with tight padding (shell/guard.rs:170; V43-unsaved-changes-dark-en; C51 480-600 and 24). Policy confirmation: Accept then Cancel, unstyled, so Accept is first in Tab order (main_view.rs:248, from code). "Reverse payment", "Reverse refund", "Archive client", "Cancel project", "Void credit note" and "Void invoice" use the neutral style, not `danger` (V23-payment-record-dark-en, V25-refund-record-dark-en, V13-project-details-light-en). Creation actions sit at the top of the body, not in the header (C03); record action rows are under the Back button with no primary.
8. **Raw internal code shown to users**: Method "bank_transfer" (features/payments/view_record.rs:158, features/refunds/view_record.rs:128; V23-payment-record-dark-en, V25-refund-record-dark-en). Bank fee line "1.00 EUR · 1.00 EUR · 02/01/2025" has no labels for the parts.
9. **Draft preview fails with "Invalid value"** and no explanation or fix (V29-document-preview-light-en; C74).
10. **Filters are rows of radio buttons** plus a separate search button row, not the search/filter toolbar; Jobs spends about 250 pt before the first row, with the persistent banner above (V01-jobs-selected-dark-en, V18-invoices-light-en; bible 4.3 and mockups V01, V18).

### P2

- Tokens (T1): `spacing.interact_size.y` is 32 (compact), bible standard is 36 (line 146); no 96/72 minimum widths for C11/C10. Most controls render about 32 pt.
- Tokens (T2): disabled buttons use egui's fade, not the `disabled`/`disabled_text` roles (widgets/button.rs; measured below); destructive hover equals its fill, so there is no hover feedback.
- Tokens (T3): read-only and grid header labels use 14 pt `muted` instead of 12-13/500 labels (widgets/form.rs read_only; C29, line 704); section titles such as Lines, Amounts, Source and Special statuses are plain body text instead of 17/600, while others (Jobs, Contacts) are 24 pt page-title size (V13-project-details-light-en).
- Tokens (T4): local constants repeat tokens (startup_view.rs:11-13, backup_view.rs:11, restore_view.rs:14-16). No token fault, but they bypass crates/design-system.
- Header search is an unnamed-looking box with a "Search" label and no placeholder or shortcut hint (mockups: icon, "Find records  Ctrl+Shift+F").
- Footer shows the backup warning that the banner already shows on every page; no active business (C65, line 1069). Last-verified time is printed as RFC 3339 (app.rs:703, from code; the same in view_model.rs:230 and backup_model.rs:172; not visible in captures because no backup exists).
- Sidebar does not fit 900 pt height: Resources and System are below the fold, against AM-12's stated reason for 32 pt rows. Italian labels truncate ("Estratti conto cli...", "Operazioni multi...", "Base di conosce...") (V01-jobs-light-it).
- Rail (900-1039) shows no module icons, only menu and W tile (shell/navigation.rs; from code). AM-16 says each module row has an icon; the rail intent is not stated.
- Knowledgebase with no business folder shows a red error and Try again rather than the empty state with a "choose folder" action that Files has (V82-knowledgebase-dark-en against V27-files-light-en; C47).
- Startup page has no primary action and predates the shell style (V55-first-run-dark-en); in V55-first-run-light-it the focused heading is underlined and ringed like a link.
- Mockup defect, not an app defect: V43-unsaved-changes-dark still draws Cancel before Save in the commit bar behind the dialog, against AM-13.

## Features not built (not counted as defects)

Seen as absent in the screens or mockups; I did not search the code for each: Prospects module and Expenses (in every mockup sidebar), breadcrumbs, completion controls in the job editor (status changes are record actions by design), client record summary counts, theme/density preferences, a native file chooser (typed paths; C34 kept as CANON GAP). Features added by M6 and now present: dashboard, calendar, time, knowledgebase, import/export, proposals, search box.

## Contrast (computed)

Token pairs from crates/design-system (WCAG formula), light / dark: text on canvas 14.64 / 15.25; muted on canvas 5.68 / 9.56; muted on sidebar 5.32 / 8.64; on_accent on accent 6.20 / 9.21; success 6.40 / 10.62; warning 5.99 / 10.64; danger 6.40 / 9.09; danger on danger_bg 5.88 / 6.23; control_border on canvas 3.05 / 4.81; disabled_text on disabled 3.86 / 4.59 (disabled is exempt); faint on canvas 4.45 / 7.57; line on canvas 1.33 / 2.20 (dividers, nonessential).

Measured from screenshot pixels: disabled button text 3.11-3.15 light, 4.61 dark (exempt, but below the 3.86 the canon roles would give in light); selected row against canvas 1.04 / 1.23; dark column header 9.56; dark button label 12.63. The selected row is the only measured failure that matters (state conveyed almost only by the checkbox).

## Per-view comparison

| View | State | Main deviations from mockup |
|---|---|---|
| V01 Jobs | Partial | Radio filters, no billing column or marker, faint selection; empty state doubled |
| V02 Job details | Partial | One narrow column, no sections, actions on top, no bottom bar |
| V04 Edit job | Partial | P0-2, P1-2 |
| V05 Clients | Partial | Older grid; no currency/terms/balance columns |
| V06 Client record | Partial | No summary card or related-information column |
| V10 Prices | Partial | Older grid, radios |
| V12 / V13 Projects | Partial | Older grid; record is a stack; "Incarichi" heading |
| V15 / V16 Quotes | Partial | Older grid; record stack |
| V18 Invoices | Partial | Status text cut off without ellipsis ("Partially settled · Ov"); two radio groups mixed in one row |
| V19 New invoice | Partial | Single column, no jobs grid or totals panel; commit bar in flow, not fixed |
| V20 Invoice | Partial | No summary card or line grid; only Void when issued; blocker list |
| V21 / V23 / V25 Credit notes, payments, refunds | Partial | Older grid; record stacks; neutral destructive buttons; raw method code |
| V27 Files | Built (no-folder state only) | Centred empty state is reasonable |
| V28 Templates | Partial | Older grid |
| V29 Preview | Built, fails | "Invalid value" |
| V31/V32 Settings | Partial | One long page, weak section hierarchy |
| V33 Service catalog | Partial | Older grid |
| V37 Data protection | Partial | Unstructured label/value list; clipped-looking action row |
| V38 External access | Partial | On Home, not Settings |
| V43 Unsaved changes | Partial | P1-7 |
| V44 Overview | Partial | P1-1, no deadline or invoice tables |
| V45 Calendar, V83 Time | Partial | Week view empty only; time is a flat job list |
| V53 Client account | Partial | Label and value about 1000 pt apart |
| V55 First run | Partial | No choice cards |
| V63 / V104 Review invoice | Partial | P1-4 |
| V79 Batch | Partial | Selection step only |
| V82 Knowledgebase | Partial | Error state where an empty state belongs |
| V84 Import | Partial | Option buttons look like plain text until selected |
| V100 Proposals | Built (empty) | "Nothing here yet" instead of the AM-10 sentence on where proposals come from; "State" label after the combo |

## What I viewed and did not view

Viewed full size (app): V01-jobs-selected-dark-en, V01-jobs-light-it, V01-jobs-empty-light-en, V02-job-details-light-en, V04-edit-job-light-en, V04-edit-job-lower-dark-en, V04-edit-job-dark-it, V05-clients-light-en, V06-client-record-dark-en, V06-client-record-lower-light-it, V10-prices-dark-en, V12-projects-dark-en, V13-project-details-light-en, V13-project-details-dark-it, V15-quotes-light-en, V16-quote-record-light-en, V18-invoices-light-en, V19-new-invoice-light-en, V20-invoice-draft-light-en, V20-invoice-details-dark-en, V20-invoice-details-lower-light-en, V20-invoice-paid-void-blocked-light-en, V90-void-invoice-blocked-payment-light-it, V21-credit-note-record-light-en, V23-payments-dark-en, V23-payment-record-dark-en, V25-refund-record-dark-en, V27-files-light-en, V28-templates-dark-en, V29-document-preview-light-en, V31-preferences-light-en, V33-service-catalog-light-en, V37-data-protection-light-en, V38-external-access-light-en, V43-unsaved-changes-dark-en, V44-overview-light-en, V45-calendar-dark-en, V53-client-account-light-en, V55-first-run-light-it, V55-first-run-dark-en, V63-review-invoice-light-en, V63-review-invoice-lower-dark-en, V104-issuance-review-blocked-dark-en, V79-batch-invoicing-dark-en, V82-knowledgebase-dark-en, V83-time-tracking-light-en, V84-import-records-light-en, V100-action-proposals-light-en.

Mockups viewed: V01 (light, dark), V02 light, V04 light, V06 dark, V20 light, V24 dark, V43 dark, V44 light, V64 dark, components 01 and 02 light. Other views were compared with the bible and code only.

Not viewed: every other theme/language variant of the captures listed (only the variant named was seen), including all remaining "-empty", "-lower", V63-review-invoice-changes-top, V21-credit-notes list, V25-refunds list, V95 exchange rates, and the tmp*/t93/t94 files; anything captured after 16:57 UTC.

Not verified at all: widths below 1440 (compact, rail, 900x640), DPI and text scaling, hover/pressed/focus traversal, AccessKit, loading and error states (V71-V73), the toast (AM-15), grid menus, client/price/payment/refund editors, payment and credit-note reviews, restore and migration screens. The canon was read for sections 1-5, 13, 22, 23 and a subset of section 9 components, not line by line.
