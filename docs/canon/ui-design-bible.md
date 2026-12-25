# WordLedger — UI Design Bible

**Canon revision:** `UI-CANON-0.6-20261212`  
**Product baseline:** WordLedger Product Specification v0.18 (owner-supplied full text, dated 6 December 2026)  
**Status:** **RATIFIED — approved UI design; implementation acceptance remains pending**  
**Approval:** Product owner, 2026-12-12: v0.5, then the v0.6 amendments listed in §14.5. See [ratification record](#18-formal-ratification-record).  
**Supersedes:** UI-CANON-0.2 (GTK/Libadwaita) and UI design-system drafts v0.3–v0.5.  
**Date:** 2026-12-12  
**Edition:** Unified Markdown consolidation of 0.5, amended in place by the 0.6 changes listed in §14.5. The ratified 0.5 file is kept as `ui-design-bible-v0.5-ratified.md`.  
**Platform:** Windows 11 primary; Linux secondary (Flatpak).  
**UI stack:** Rust, egui + wgpu. Repository baseline: eframe/egui 0.33.3, wgpu 27.0.1 with Vulkan; AccessKit enabled. egui_extras remains a proposed dependency for tables, not verified as installed.  
**Language:** English design documentation; Italian is the default product UI, English fully supported.  
**Visual direction:** Ledger / a calm, high-density desktop workspace. Independent visual language; GNOME HIG is a usability and interaction reference only.

> **Authority and limitation.** The owner-supplied complete Product Specification v0.18 (verbatim source snapshot in Section 21) is the product baseline. This document consolidates the explicitly approved v0.5 design system into the normative UI canon. The approved visual language, component contracts and view/state inventory are retained; product scope and business invariants remain governed by v0.18. Static synthetic mockups are illustrative, not runtime evidence. Approval covers the design, not implementation, release readiness or a new product requirement. The owner approved the 0.6 amendments on 12 December 2026; every text they add or alter is listed by ID in §14.5.

### Normative hierarchy

1. Product Specification v0.18 and explicit approved product decisions (scope, data, security, business rules).
2. This Markdown UI design bible (presentation and interaction only).
3. Derived tokens, component and screen inventories, static image mockups and implementation test fixtures.
4. Implementation and plans. Mockups and prototypes are evidence, not independent requirements.

`MUST` denotes a binding requirement of this UI canon, not a claim that the product implements it now. `SHOULD` denotes an approved recommended default; departures require a documented rationale consistent with product requirements. `MAY` denotes an option only within approved product scope. A product-spec conflict supersedes every UI rule and must be reconciled explicitly. The Markdown is the single editable UI authority; derived references cannot add requirements or override it.

### Reading guide

- [v0.18 reconciliation](#16-reconciliation-with-product-specification-v018) records confirmed deltas and remaining validation gates. See [requirement traceability](#17-requirement-traceability).

- Sections 1–8 define the visual language, layout, interaction and engineering rules.
- Section 9 specifies every inventoried reusable component and its acceptance criterion.
- Section 10 defines routes and workflows; section 11 specifies every inventoried view and links its light/dark mockups where they exist.
- Sections 12–15 define implementation verification, localization, change control and source provenance.
- Sections 16–19 integrate the change record, requirement traceability, ratification and verification.
- Section 20 contains the exact machine-readable token, component and view inventories as fenced JSON. Section 21 reproduces the independent product specification verbatim for reference.
- All 282 approved PNG assets are in `mockups/`; the gallery is integrated directly into the corresponding view specifications and supplemental scenario/atlas sections. Historic generators remain in the preceding ratified ZIP; they are not the application source or the UI authority. Static mockups use fabricated examples and are not proof of egui behavior or product calculations.


### Contents

| Section | Subject |
|---|---|
| 1–8 | Product decisions, tokens, layout, interaction, job editor, financial rules, authorization/recovery, egui architecture |
| 9–11 | Component contracts, navigation, all view/state specifications and integrated mockups |
| 12–15 | Acceptance, localization, change control, sources |
| [16](#16-reconciliation-with-product-specification-v018) | v0.18 reconciliation |
| [17](#17-requirement-traceability) | Requirements and finance fixture display checklist |
| [18](#18-formal-ratification-record) | Approval evidence and historical hashes |
| [19](#19-verification-and-acceptance-status) | Static verification and outstanding gates |
| [20](#20-machine-readable-inventories) | Design tokens, components and views (JSON) |
| [21](#21-original-product-specification-v018) | Unchanged source snapshot (reference only) |

## 1. Product and UX decisions

### 1.1 Confirmed changes from the previous canon

| Concern | Current design boundary |
|---|---|
| Toolkit | egui immediate-mode widgets and custom shared design-system primitives; wgpu rendering. No GTK4, Libadwaita, Iced, Libcosmic, WebView or CSS-based UI. |
| GNOME HIG | Use its principles of simplicity, consistency, progressive disclosure, discoverability, accessible feedback and keyboard navigation. Do not copy Adwaita colors, widget geometry, icon assets or header conventions as mandatory visual rules. |
| Platforms | Windows 11 primary; Linux Flatpak secondary; native OS window chrome, file dialog/portal, IME, clipboard, accessibility and desktop integration verified independently. |
| Executables | Separate GUI, CLI and MCP executables. Shared typed application services; GUI controls interface authorization. |
| MVP persistence | Ordinary unencrypted SQLite, separate local SQLite authorization and transactional guard design. Interface authorization is not OS-level filesystem security or encryption. |
| Future architecture | Prepare shared backend/API facade for protected local service, authenticated IPC, service-exclusive database access and future SQLCipher. No protected-service activation, encryption-key management, unlock dialogs or service administration in MVP. When a future protected-service profile requires service access, there must be no direct-database fallback. |
| Backups | Portable age-encrypted local/cloud-folder backups default on; schedule 24h after setup; 14 daily/8 weekly/12 monthly; stale 48h. Distinguish archive encryption from DB encryption. |
| Exclusions | One active business, no business switching; no FatturaPA/SDI, statutory accounting or legally compliant preservation; no integrated email client or FTP client; legacy contact addresses and legitimate local files remain usable. Deferred CAT/counting, custom fields, custom query/report authoring and calendar/cloud integrations must not appear as working MVP actions. |

### 1.2 Design objectives

1. **Work first.** A translator can create, edit, complete and invoice jobs without hunting across tabs. Keep the annotated priority fields and Work notes on one main editing surface at standard desktop resolution.
2. **Financial confidence.** Distinguish job work status, billing, invoice lifecycle, allocation and cash receipt. Preserve original issued documents and explain consequential commands before committing them. Never use presentation-side binary floating-point money.
3. **Dense but readable.** Flat surfaces, clear type hierarchy, deliberately limited accent, stable row geometry, keyboard-first grids. Avoid dashboards made entirely of cards, ribbons, decorative gradients and icon-only critical actions.
4. **Predictability.** Keep control geometry and behavior consistent. Preserve filters, selection, drafts and scroll when navigating. Every destructive action states its consequences. Show why unavailable actions are disabled.
5. **Local-first and transparent.** Distinguish active profile, local DB status, verified archive, external-interface policy and file availability. A synced backup folder is not proof of a remote copy. No implied network or security capabilities.

### 1.3 Approved visual identity

The design uses a neutral, blue-gray ledger canvas with petrol-teal accent. Warmth comes from restrained typography and human-readable spacing, not imitation of a desktop environment. The wordmark is plain title case. The mockup `W` tile is a **temporary navigation mark**, not a replacement for the existing application icon. Any final brand icon must be supplied or approved separately. No gradients, glass, unnecessary shadows, rounded-pill navigation, or Windows/GNOME imitation. Native OS title-bar treatment is a platform concern, not part of the custom visual canon.


## 2. Design tokens

### 2.1 Coordinate system and scale

All dimensions are **egui logical points**, not physical pixels. WGPU rasterizes using the current viewport scale factor; never multiply all UI measurements by DPI manually. The logical size of a control remains stable across 100%, 125%, 150% and 200% monitor scaling. Pixel-align 1pt strokes using the renderer's pixels-per-point information where appropriate. User text scale is independent of OS scale: reflow, wrap and expand row heights rather than clip. Prefer normal 100% as default; offer text scale only if tested and persistent. Window minimum is a design target and requires real Windows/Linux validation.

### 2.2 Semantic palette

No hard-coded colors in view code. Use typed `ColorRole` names backed by the selected theme. All surface/text pairs below are the approved canonical values. Light/dark are complete themes rather than inverted colors. System appearance follows the OS only when configured as System. High contrast is a distinct accessibility behavior, not an automatic claim of conformance.

| Role | Light | Dark | Intended use |
|---|---|---|---|
| `canvas` | `#F6F7F9` | `#151B23` | Main application canvas |
| `sidebar` | `#EDF0F3` | `#1B2430` | Navigation surface |
| `surface` | `#FFFFFF` | `#212B37` | Controls, grids, dialogs, panels |
| `subtle` | `#F1F4F6` | `#293542` | Grid heading and quiet background |
| `line` | `#D3D9E1` | `#465362` | Nonessential dividers |
| `text` | `#172434` | `#EDF1F5` | Primary body and headings |
| `muted` | `#526477` | `#B5C2D0` | Secondary text |
| `faint` | `#657487` | `#9FADBC` | Tertiary text and placeholders, not essential information |
| `accent` | `#176B73` | `#83D5D4` | Primary action fill, active navigation, links and focus |
| `accent_hover` | `#125960` | `#A3E5E4` | Primary hover fill |
| `on_accent` | `#FFFFFF` | `#12272A` | Text and icon on accent |
| `selection` | `#DCEFF0` | `#244B50` | Selected row and navigation fill |
| `focus` | `#176B73` | `#83D5D4` | Keyboard focus stroke |
| `success` | `#236647` | `#8DDBAF` | Verified, complete, settled text/icon |
| `success_bg` | `#E5F3EA` | `#244235` | Success background when salient |
| `warning` | `#87530D` | `#F1C477` | Attention, due, stale text/icon |
| `warning_bg` | `#FFF1D8` | `#493921` | Warning banner background |
| `danger` | `#A82A3C` | `#FFA2AE` | Failure, irreversible action, overdue text/icon |
| `danger_bg` | `#FCE9EC` | `#502D37` | Danger banner or destructive button background |
| `info` | `#315B91` | `#A9C9FF` | Informational banner text/icon |
| `info_bg` | `#E6EEF9` | `#2B405D` | Informational background |
| `disabled` | `#E6E9ED` | `#303C48` | Disabled surface |
| `disabled_text` | `#687584` | `#9AA7B5` | Disabled explanation / control text |
| `control_border` | `#82909E` | `#77899A` | Essential input/control boundary; stronger than divider |

**State precedence:** disabled > blocking invalid > focused > pressed > hovered > selected > default. Focus is an independent 2pt outline and must remain visible over hover/selected and error states (outer offset ring if both focus/error). Selection is persistent, hover is transient. Do not encode financial or authorization state by color alone: always pair a text label and, when helpful, an icon. No green text on arbitrary dark fill; semantic role pairs only. Destructive action uses danger text on danger background with border; fill only after measured contrast of the dedicated on-danger role.

### 2.3 Typography

| Token | Size / weight | Line-height target | Example |
|---|---:|---:|---|
| Display / dashboard value | 28 / 600 | 36 | EUR 2,450.00 |
| Page title | 24 / 600 | 32 | Edit job |
| Section | 17 / 600 | 24 | Work and pricing |
| Body / grid | 14 / 400 | 20 | Job title, notes |
| Control label | 13 / 500 | 18 | Deadline |
| Caption / metadata | 12 / 400 | 17 | Last verified backup |
| Small section label | 11 / 600 | 16 | FINANCE |
| Code / template | 13 / 400 mono | 20 | `#data.client.name` |

Recommended bundled primary: Inter Regular/Medium/Semibold; Noto Sans fallback families for broad Unicode coverage; Noto Sans Mono for code. Confirm licenses and package only required font assets, plus script-specific fallbacks if available. Measure actual font metrics in pinned egui. Numeric columns require tabular figure alignment where available, or fixed measured digit cells; align right, never pad using fragile spaces. Text in table cells may ellipsize with full value accessible; form labels never rely on placeholder text. Avoid all-caps except short navigation group headings. Distinguish user-generated text from localized labels.

### 2.4 Spacing and geometry

| Token | Value (pt) | Rule |
|---|---:|---|
| `space.0`–`space.10` | 0, 2, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64 | Use this scale for layout; arbitrary spacing requires justification. |
| Page padding | 24 wide, 16 compact | Inner content edges aligned. |
| Form column gap | 24 | Two columns only when labels and controls fit. |
| Field label gap | 4–6 | Label immediately above control. |
| Field-to-field gap | 12 | Error/helper text increases height rather than overlap. |
| Section gap | 24–32 | Group by meaning, not decorative boxes. |
| Toolbar / commit height | 56 | Sticky and keyboard accessible. |
| Control / icon button | 36 standard; 32 compact | Minimum target 32 desktop; 44 for comfortable density or touch-relevant interaction. |
| Grid row | 30 compact / 36 standard / 44 comfortable | Adapt for font scaling; use one-line rows by default. |
| Grid header / footer | 36 | Header sticky, footer count visible. |
| Sidebar | 216 expanded / 56 compact rail | Width 200–260 user resizable only if tested. |
| Inspector | 320 default, 280–400 | Optional. Hide before squeezing primary content. |
| Radius | 6 controls, 8 panels, 12 modal | Avoid capsule buttons and rounded everything. |
| Stroke | 1 normal, 2 focus | Logical point. Essential control boundary has its own token. |

### 2.5 Iconography

Use a single coherent outline icon family, e.g. Lucide or another appropriately licensed 16×16 optical system, after license and legibility review. Stroke 1.5–2 logical points, simple silhouettes, 16 standard / 20 larger / 24 empty-state. Prefer one semantic icon per action, with visible text for important actions. Recommended mapping: Overview grid; Calendar calendar; Clients person; Prospects person-plus; Projects folder; Jobs clipboard-check; Quotes document; Invoices file-text; Credit notes file-minus; Payments incoming-arrow/money; Refunds outgoing-arrow/money; Expenses receipt; Prices tag; Files folder; Templates file-code; Knowledgebase book; Settings gear; search magnifier; filter funnel; export arrow-out; open external arrow; warning triangle; success check-circle; error x-circle; archive box; clock reminder; lock reserved for actual protection state. Do not use a lock to mean unencrypted DB authorization. No icon-font glyph without accessible name. The mockup renderer uses schematic placeholder line icons; final licensed icons are subject to approval.

### 2.6 Motion and layering

Hover transition ≤80 ms, short expansion ≤120 ms (optional); no motion required for comprehension. Prefer no modal entrance animation. Honor reduced motion where platform information is available and provide an explicit disable preference if not. No continuous repaint for idle UI; timer/progress updates request repaint at meaningful intervals. Layer ordering: canvas < panels < menus/tooltips < active modal < modal feedback. Only one blocking modal at a time; user cannot interact with underlying controls. Popups remain within viewport and return focus to invoker.


## 3. Layout system and responsive desktop behavior

### 3.1 Workspace geometry

Reference viewport 1440 × 900 logical points includes illustrative native title chrome. The actual OS controls and decoration height vary. Use top-level frame panels, not absolute screen-position drawing in application code. The canonical shell: native window; app left navigation; top route header with title, contextual action and global search; optional local toolbar; scrollable workspace; optional inspector; fixed commit bar for editors; compact profile/backup status footer. Keep task content near top; header and footer must not disappear during long forms. No permanent inspector if it crowds essential data.

| Window width (logical points) | Navigation | Content arrangement |
|---:|---|---|
| ≥ 1280 | Expanded sidebar 216 | 2-column forms when content ≥960; inspector only if enough content width. |
| 1040–1279 | Expanded or user-collapsible sidebar | Drop inspector first; two-column if field minima fit, otherwise one column. |
| 900–1039 | 56 rail plus labelled overlay drawer | One-column forms, grid horizontal scroll; actions overflow with discoverability; no critical field hidden. |
| Below 900 | Unsupported minimum unless OS forces smaller | Graceful scroll and reachable actions, never crash; validate resize behavior. |

Width conditions must use **available content width** rather than raw window width. At large font scale, use same branch logic based on measured text. Forms max 1200 pt; long records vertically scroll with persistent Save/Cancel. Wide standard job editor prioritizes all highlighted fields and notes. Compact mode follows same reading and Tab order even when columns collapse. On narrow grids preserve identifying column and sticky header; show horizontal scrollbar and column chooser instead of truncating every column. Support system file chooser via native adapter/portal rather than custom filesystem modal for arbitrary paths.

### 3.2 Design archetypes

| Archetype | Structure | Reuse |
|---|---|---|
| Operational list | Title, primary New, global search, local search/filter/date, data grid, selection/footer | Jobs, clients, prospects, projects, quotes, invoices, payments, refunds, expenses, catalog |
| Record detail | Breadcrumb, code/name, independent statuses, grouped read-only values, related records and actions | Client, project, job, issued invoice |
| Edit/create | Context → essential fields → relevant detail → persistent commit bar | Job, client, contact, price, project, expense, follow-up |
| Financial editor | Context, eligible items/allocations, authoritative breakdown, notes, explicit review | Quote, invoice, credit, payment, refund |
| Review/wizard | Source/target, material effects, blockers, explicit commit/cancel | Migration, mode changes, batch, restore, policy increase |
| System/settings | Flat groups of labeled rows, values, controls and helper text | Preferences, business profile, external access, protection |
| Specialized workspace | Split source/preview, file tree/table, calendar+agenda, article, timer | Templates, document preview, files, calendar, knowledgebase |
| State/overlay | Local empty/loading/error/conflict or confirmation | All routes; contextual, never hides persistent critical warning |

### 3.3 Multi-record navigation

A route is identified by view kind, stable record identity, current profile and optional parent context. Multiple records may be open with independent drafts; expose an open-record strip (C66) only when multiple records are open, not as a second global navigation system. Closing one draft uses its own guard; Ctrl+W closes the current record before the whole window. Preserve original grid filters, sort, selected IDs, column sizes and scroll on Back. Scoped lists (client/project) share the same grid implementation and only differ by fixed ownership predicate. Activation of a verified replacement dataset through an authorized exclusive migration/restore/recovery workflow requires all dirty records to be resolved, cancels in-flight reads, and re-evaluates local authorization. There is no user-facing business/profile switch.


## 4. Interaction rules

### 4.1 Command and state model

Immediate-mode redraw is not a transaction boundary. Widget events emit typed UI intents once on activation. Domain commands run only after validation/confirmation; repeated frames, held keys, stale background completions or UI redraw must not issue duplicate writes. Authoritative data and per-record drafts are distinct. Save is explicit for business edits; ordinary local display preferences may apply immediately. Do not bind a widget directly to persistent database state. Disable pending submit and show the actual stage; on failure keep every entered value and return focus to the relevant field. Dirty guard: Keep editing (safe), Save and continue (only on successful commit), Discard (deliberate). No automatic financial issuance on Enter, selection, blur or background render.

### 4.2 Forms and input

- Labels persistent; optional fields identified in helper text; required fields marked consistently and validated on submit. Input may contain temporarily invalid strings; parsing must not destroy text. Validation is local when cheap and domain-backed before save. A blocking field error includes specific resolution; multiple errors also get a top summary and first-invalid focus. Do not treat imported null as zero or “today”.
- Entity selectors use stable IDs and display code/name plus disambiguating metadata. Parent client change previews incompatible project, contact and price selections; clear with explicit consent and revalidate. Archive is not deletion. Read-only fields remain selectable and copyable; explain lock or derivation.
- Monetary/volume fields use exact decimals, locale-aware parsing, ISO currency suffix and configured scale. Never compute authoritative prices with f32/f64 or egui DragValue. Preserve typed intermediate inputs and use domain DTO for total, FX and rounding; unavailable total rendered as “Not available”. Show rate source and explicit override. In an issued document use original amount/currency/rate snapshot.
- Date-only controls and timestamp controls are separate typed components. A calendar picker is optional, keyboard input required. Date/time labels include timezone or contextual timezone; no implicit time when cleared; DST ambiguity must be resolved. Explicit Now / Assigned / Deadline shortcuts do not silently change other dates.
- Completion checkbox and date/time are distinct from billing/payment state; mark completion explicitly, enable completion time, save through domain rules. Reopening or voiding must honor financial invariants.
- Notes use wrapping multiline text with preserved newlines, optional Markdown preview if approved; Work notes visible on primary job form. Advanced details use disclosure; automatically expand if validation requires an otherwise hidden field.

### 4.3 Grids, search and filters

Default data table uses virtualized rows, sticky headers, bounded database queries, stable ordering plus stable ID tie-break, typed sort and filters. No synchronous query on the render path. Each column has semantic ID, localization key, type, default order, default width, min width, alignment, visibility and optional sort/filter operations. Row activation by double click or Enter; single selection updates inspector. Multi-select with Ctrl/Shift; select-all must distinguish loaded rows from all matches; all-matches commands pass a query scope token and preview eligibility. Context menu duplicates discoverable toolbar commands. Provide keyboard equivalents for reorder/resize. Persist layouts, saved filters and scroll independently of business data. Column filters and global date range clearly state scope; detail pages never vanish because global range changed. Date field used by each route must be stated, e.g. deadline for job planning, issue date for invoices, received date for payments.

Search local (Ctrl+F), global (Ctrl+Shift+F), case/Unicode semantics defined by backend, default debounce 250ms. Cancel or ignore stale generations. Display exact match count/range and active predicates; show no results separately from true empty database, unauthorized access or failed query. Data errors never look like an empty successful list. Keep selected record by stable ID on refresh if still present.

### 4.4 Keyboard map

| Shortcut | Context |
|---|---|
| Ctrl+N | New record for current list; no action if no eligible entity. |
| Ctrl+S | Save current editable draft only; never issue a financial document unless the explicit review action is focused and confirmed. |
| Ctrl+F / Ctrl+Shift+F | Local / global search. |
| Ctrl+W | Close current record or window with dirty guard. |
| Ctrl+Tab / Ctrl+Shift+Tab | Cycle open records when focus not inside control with own semantics. |
| Alt+Left | Back within route history with guard (platform validation). |
| F1 | Context help. |
| Tab / Shift+Tab | Traverse visible enabled controls in logical order; no focus trap except modal. |
| Arrows / Home / End / Page Up / Page Down | Navigate focused grid, combo, radio group or calendar; do not steal text-edit cursor. |
| Space / Enter | Activate focused control per semantics; Enter opens selected record, not dangerous default. |
| Escape | Close popup/modal safely; clear search when appropriate; never discard dirty draft silently. |
| Ctrl+C / Ctrl+A | Copy/select within focused text or grid; explicit distinction loaded vs all matches. |

Shortcut hints appear in menus/tooltips; localize key display appropriately. OS-reserved shortcuts must not be intercepted. Preserve IME composition and clipboard semantics. Provide keyboard-visible focus after pointer selection if navigation resumes by keyboard.

### 4.5 Feedback and destructive actions

Use inline errors for fields, persistent banners for ongoing conditions, nonblocking toasts for successful reversible work, modal review for irreversible or financially consequential actions. Never hide a failed backup, missing authorization or data integrity problem behind a toast. Show progress only when measured; otherwise label stage and indeterminate progress. Cancellation is cooperative and only offered before safe commit boundary; after commit distinguish already committed from canceled. Error details human-readable and sanitized, with explicit Retry, Copy diagnostics or appropriate recovery. Draft/record success announced only after backend acknowledgment. Pending authorization downgrade is not acknowledged until effective; no unauthorized commit thereafter.


## 5. Job editor: priority specification

The owner-provided annotated `Most important fields for the user.png` highlights client, project, PM/contact, client PO, job name, service group, service/language pair, volume/unit, price/lookup, total, assigned/deadline and completed time. Work notes are also mandatory prominent content per inherited canon. This is a workflow priority reference, not a screenshot to reproduce. The older crossed-out tabs do not mean delete all underlying fields. Code, reference, instructions, folder, special status and alerts remain accessible where supported. No AnyCount/CATCount/ExactSpent dependency or custom-field editor in MVP.

![Job editor light](mockups/V04-edit-job-light.png)

| Region | Order | Control and behavior |
|---|---|---|
| Context | Client → Project (required in Project mode, optional in Mixed mode, unavailable for new work in Independent mode) → Contact/PM → Client PO | Searchable pickers scoped by ownership; PO text. Existing stable code visible in heading. Independent mode prohibits new project-associated jobs; historical project links stay intact. Mixed mode permits both workflows. |
| Work | Job name → Service group → Service/language pair | Name text; hierarchical pickers. Changing group restricts service choices; preserve existing agreed price until explicitly changed. |
| Pricing | Volume → Unit → Unit price → Fee type → Choose rate → Total | Quantity exact decimal, unit typed, rate and currency explicit; per-unit/flat/free modes alter applicable controls; total read-only from backend. Price source or override visible. No silent reprice or false zero. |
| Timeline | Assigned timestamp → Deadline timestamp → Completed checkbox → Completion timestamp | Date and time editable by keyboard and picker. Completion timestamp disabled/unset until completed; validate chronological consistency according to domain. Completion can be reversed only if supported by rules. |
| Work notes | Multiline editor | 116pt minimum at normal layout; preserve content verbatim, allow notes-first keyboard access. |
| Additional details | Code/reference, instructions, special status, alerts, folder | Disclosure below priority controls; no obscuring core data. Open managed folder via platform adapter; if missing show create/repair action only if eligible. |
| Commit | Cancel / Save or Create | Fixed bottom; dirty indicator; revision conflict route V73; invalid focus; no lost edits. |

**Minimum fast path:** Ctrl+N → client → applicable project → name → service → volume/rate → assigned/deadline → notes → Ctrl+S. PM/PO should be reachable in the normal sequence; auto defaults must not prevent explicit overrides. Test same path in all three workflow modes, with keyboard only, all money types, 125/150/200% DPI, long translated text, and multiple drafts. Wide and compact example images do not certify runtime behavior.


### 5.1 Priority job editor — additional scenario images

| Scenario | Light | Dark |
|---|---|---|
| Completed, completion timestamp enabled | [Light](mockups/V04-edit-job-completed-light.png) | [Dark](mockups/V04-edit-job-completed-dark.png) |
| Independent jobs mode (no project required) | [Light](mockups/V04-edit-job-independent-light.png) | [Dark](mockups/V04-edit-job-independent-dark.png) |
| Italian labels and regional formatting; user content preserved | [Light](mockups/V04-edit-job-it-light.png) | [Dark](mockups/V04-edit-job-it-dark.png) |
| Compact viewport, upper scroll position (960 × 720) | [Light](mockups/V04-edit-job-compact-upper-light.png) | [Dark](mockups/V04-edit-job-compact-upper-dark.png) |
| Compact viewport, lower scroll position (960 × 720) | [Light](mockups/V04-edit-job-compact-lower-light.png) | [Dark](mockups/V04-edit-job-compact-lower-dark.png) |

The compact variants demonstrate reflow and a fixed action footer. Italian terminology is provisional and requires native review. This is a selected localized fixture, not a fully translated gallery.


**V04 edit job compact lower dark**

![V04-edit-job-compact-lower-dark](mockups/V04-edit-job-compact-lower-dark.png)


**V04 edit job compact lower light**

![V04-edit-job-compact-lower-light](mockups/V04-edit-job-compact-lower-light.png)


**V04 edit job compact upper dark**

![V04-edit-job-compact-upper-dark](mockups/V04-edit-job-compact-upper-dark.png)


**V04 edit job compact upper light**

![V04-edit-job-compact-upper-light](mockups/V04-edit-job-compact-upper-light.png)


**V04 edit job completed dark**

![V04-edit-job-completed-dark](mockups/V04-edit-job-completed-dark.png)


**V04 edit job completed light**

![V04-edit-job-completed-light](mockups/V04-edit-job-completed-light.png)


**V04 edit job independent dark**

![V04-edit-job-independent-dark](mockups/V04-edit-job-independent-dark.png)


**V04 edit job independent light**

![V04-edit-job-independent-light](mockups/V04-edit-job-independent-light.png)


**V04 edit job it dark**

![V04-edit-job-it-dark](mockups/V04-edit-job-it-dark.png)


**V04 edit job it light**

![V04-edit-job-it-light](mockups/V04-edit-job-it-light.png)

## 6. Financial interaction contract

| Object | Visible independent states | Primary user task | Guard |
|---|---|---|---|
| Job | Work state and billing state shown separately | Complete, edit, create invoice draft | No duplicate active billing; billed fields follow domain rules |
| Quote | Unknown/received/corrected/accepted/rejected or confirmed equivalent | Edit draft, convert accepted quote | Preserve agreed rates and item origin; no duplicate conversion |
| Invoice | Draft/issued/overdue/settled/void as supported | Review issue, view original, record payment/credit | Draft and posted distinguishable; issued immutable, void reason and allocation checks |
| Payment | Actual receipt, allocation, unallocated | Record and allocate | Same client; explicitly confirm both native amounts for cross-currency; partial/unallocated explicit, no fabricated cash |
| Credit note | Original invoice and credit status | Issue controlled credit | Original snapshot/tax basis and credit limits; no arbitrary edit after issue |
| Refund | Actual outgoing money, credit allocation | Record and allocate | Same client; dual currency amounts when different; no over-allocation on either side |
| Expense | Date, currency, amount, evidence | Record cost | Distinct from invoice expense and settlement adjustment |

Use invoice review (V63) and payment/credit/refund reviews (V64–66) as separate explicit confirmation stages. Display exact subtotal, ordered discount/tax components, adjustments, final total, currency, FX snapshot if relevant, and allocation breakdown. The domain owns calculations, scale, rounding, numbering, legal rules and eligibility. Numeric columns have right alignment and currency; mixed currency aggregates are prohibited absent explicit base conversion. No claim of tax/legal compliance. Issued document preview shows original stored snapshot, template version and language; export a copy, never silently regenerate over historical bytes. Batch invoice/payment previews show eligible/excluded IDs, reasons, grouped currency, amount, and explicit commit; restart does not duplicate issued documents. Static mockups are synthetic; the dedicated FX scenarios V110–V116 use the numerical examples in §5.4. No GUI arithmetic; actual backend test results required.


## 7. Authorization, backup and migration UX

### 7.1 External access (MVP)

Preferences → External access (V38) is the exclusive GUI mode-writing route. CLI and MCP groups independent; exactly three mutually exclusive choices per interface: **Disabled**, **Read-only**, **Read & write**. Default Disabled for fresh, unknown or invalid local policy. Show current committed mode and pending transition separately. Increase requires explicit confirmation (V87) naming old/new mode and capabilities; restriction requires no unnecessary prompt, but acknowledgment occurs only when effective. Failed transition shows reason and verified current mode; invalid/missing local policy fails closed (V88). CLI read-only permits allowlisted external export/backup; MCP read-only permits structured reads and pure simulation only, not exports/backup creation. MCP read-write permits ordinary authorized edits, drafts and Action Proposals, not direct definitive financial, destructive or maintenance actions, even with confirmation. Field-level allowlists and current grant enforced by backend. External MCP clients may transmit authorized tool results to their providers; disclose this. No attached-file content access. No CLI/MCP can write either mode. A restored or migrated business profile cannot import more permissive authorization. Show active session status only if backend supplies reliable information; otherwise omit or label unavailable. No claim that SQLite permission policy prevents direct file access by the same OS user/admin.

![External access dark](mockups/V38-external-access-dark.png)

### 7.2 Future protected local service / SQLCipher

The GUI talks to a backend abstraction, not SQLite. The MVP backend may use the approved local persistence/authorization boundary; future protected local service supplies the same typed API through authenticated IPC and exclusive DB access. The GUI MUST NOT silently fall back to direct storage when protected service is required. Future service/SQLCipher setup, unlocking, key rotation/recovery and privilege configuration are explicitly out of current MVP design and have no navigation placeholders. Design only future-proof error classifications (`BackendUnavailable`, `AuthorizationDenied`, `PolicyInvalid`, `Busy`, `Conflict`, `MaintenanceRequired`) without prematurely adding future commands or security claims.

### 7.3 Data protection

V37 shows current profile, ordinary SQLite (unencrypted), last verified portable backup, per-destination status and restore route. Archive encryption is separate and retained; use clear wording rather than a global “protected” badge. Never display remote-verified unless independent evidence exists. Show last local verified timestamp, stale/missed/failure, reason and retry; partial success preserves verified copies. Verify archive and manifest before activation, restore to separate staged profile, preserve previous valid profile and local authorization boundary. Retention defaults 14 daily, 8 weekly, 12 monthly, encryption enabled for all destinations, schedule 24h after setup, overdue startup retry, stale warning 48h. First-run onboarding V124 permits defer with persistent warning. V125 distinguishes ciphertext checks from full decrypt/restore drill. V126 blocks destructive activation on failed verified pre-operation backup. One active dataset only; staging and recovery copies never selectable businesses. No DB encryption controls in MVP. Data recovery/backup actions require accurate backend state and cannot bypass interface authorization.

### 7.4 Migration

V36/V67–69/V77 implement source selection, read-only inventory, field mapping, dry run, staged import, reconciliation, approval/activation. Never parse native MDF/BAK as SQLite or overwrite live source; source adapters only if supported. Display source identity and checksum, counts, links, financial totals per currency, original file hashes, unmapped/preserved payload and explicit exclusions. Deferred features preserved as data, not enabled. Discrepancies have a reason and explicit owner approval according to product policy; unresolved blockers prevent activation. Never activate restored local-interface permissions from imported business data. Re-run safely; show whether rollback/commit occurred. Reconciliation export should be inspectable without exposing credentials. V99 provides a read-only preservation inventory, not custom-field/report execution.


## 8. egui + wgpu implementation architecture

### 8.1 Crate boundary and implementation baseline

```text
apps/                 # wordledger, wordledger-cli, wordledger-mcp, wordledger-render-worker
crates/
  wl-domain           # capabilities, access modes, domain values
  wl-backend-api      # Backend, separate PolicyAdmin, typed DTOs/errors
  wl-backend-local    # embedded composition root and caller identity
  wl-application      # use cases
  wl-persistence      # business SQLite; no direct UI dependencies
  wl-authorization    # local policy SQLite and external operation guard
  wl-platform         # platform paths and integration
  wl-documents        # bounded rendering protocol and process boundary
  wl-backup           # reserved boundary in Phase 0
  wl-migration        # reserved boundary in Phase 0
  wl-design-system    # reserved boundary; theme and components specified here
```

This is the actual logical crate/program inventory reported by `docs/ARCHITECTURE.md`; crate names above are package identifiers, not a guarantee of exact folder names. The GUI calls `Backend` and uses `PolicyAdmin` separately for GUI-only policy administration. Backend-local chooses the caller identity; views cannot supply arbitrary identities or SQL. Business SQLite uses WAL; authorization SQLite uses DELETE journaling. Restrictive policy acknowledgement follows effective exclusive commit, including guarded external operations; lock acquisition has a three-second busy timeout in the skeleton (not an overall operation deadline). Compare observed policy revision; stale preference edits must not override newer ones. The GUI design must preserve responsiveness while waiting for the result. The renderer is a distinct executable with bounded versioned stdin JSON and PDF stdout, not an in-process Typst UI. Existing worker is a fixed-template smoke test only. User-editable templates, financial issuance, in-app preview and PDF/A-2u require separate implementation and acceptance. Future service transport and SQLCipher are first post-MVP security release according to repository status; no MVP direct-SQL fallback is implied.

The pinned repository manifest enables eframe `wgpu`, `default_fonts`, `x11`, `wayland`, `accesskit` and wgpu `vulkan`; do not assume alternate render backends are available. No dependency upgrade is proposed. Do not equate synthetic walking-skeleton acceptance with production UI readiness.

### 8.2 Primitive API shape (illustrative Rust, not compiled)

```rust
pub enum ThemeMode { System, Light, Dark }
pub enum ActionRole { Primary, Secondary, Destructive, Quiet }
pub enum Severity { Info, Success, Warning, Error }
pub enum LoadState<T, E> { Idle, Loading, Ready(T), Failed(E) }

pub struct WidgetKey {
    pub profile_id: ProfileId,
    pub view_id: ViewId,
    pub record_id: Option<RecordId>,
    pub field: FieldId,
}

// View owns draft strings. Domain supplies exact amounts and authoritative status.
// This is pseudocode, not a binding to a particular egui release.
fn ui_job(ui: &mut egui::Ui, draft: &mut JobDraft, model: &JobViewModel)
    -> Vec<UiIntent> {
    // DS widgets receive semantic roles and stable keys.
    // No DB I/O, business calculation or blocking waits here.
    todo!()
}
```

Build `Theme::apply(ctx)` using egui Style/Visuals/Spacing/FontDefinitions and explicit component overrides where base widgets cannot express the token. Use `eframe::Renderer::Wgpu` (exact API/features verified against pinned versions). Use a shared `ActionButton`, `LabeledTextField`, `EntityPicker`, `DateTimeField`, `MoneyField`, `DataGrid`, `StatusLabel`, `CommitBar`, `ModalController` and `StatePanel`. All stable IDs derive from route/record/field, never index in a sorted list or frame count. Component custom painters must register interaction and accessibility metadata. `egui_extras::TableBuilder` with visible-row rendering is a starting point, not proof it supplies grouping, sorting, reordering, frozen columns or complete semantics. Implement missing behavior via tested composite controls, avoid per-row allocation and avoid drawing invisible rows.

### 8.3 Rendering and async

WGPU owns rendering; do not add a competing renderer solely to mimic GNOME. Validate backend selection and availability on Windows and Linux including integrated/discrete GPU, DPI, minimized window and resume, device/surface loss, software/hardware support and clear startup error. No silent renderer fallback that violates selected stack. Use a background worker/executor for queries, exports, document compilation, import, backup, file operations and long commands; channel typed result with request ID, profile ID, view ID and generation. On receipt discard stale result if profile/route/generation changed. Do not block update/render on disk/network/worker joins. Use `request_repaint`/equivalent for result events; avoid continuous idle rendering. Bound caches for textures, grid rows and document previews; unload on profile change. Native file/print/open integration behind platform adapters; Flatpak portals and permissions tested rather than assume toolkit availability.

### 8.4 Accessibility caveat

egui is custom-drawn, not a native widget tree. AccessKit support and platform coverage depend on the pinned integration and feature flags. Windows and Linux assistive technology behavior must be independently tested; do not infer Linux screen-reader parity from Windows support. If essential screen-reader semantics cannot be delivered by the pinned stack, escalate as a release blocker or obtain an explicit product decision, not a silent waiver. Test accessible names/roles/value/state, focus order, virtual grid navigation, modal isolation, announcements, and keyboard alternatives for custom painting and drag operations. Use real assistive technology (Narrator and a supported Linux screen reader/AT stack); egui_kittest or equivalent automated semantic tests complement but do not replace manual platform evidence. A static image is never accessibility evidence.


## 9. Reusable UI component contracts

The 92 component IDs preserve the prior C01–C56 canon where meaningful; C57–C74 extend it for previously underspecified compositional behaviors; C75–C80 cover the initial v0.18 workstreams; C81–C91 reconcile the remaining scope changes; C92 was added in 0.6. All 92 contracts are normative UI requirements. Each component inherits the global palette, typography, focus, density, localization, state and async rules. No feature is introduced by an unused generic component.

**Global state matrix:** default, hover, pressed, keyboard focus, selected/checked, disabled (with reason where relevant), read-only, invalid with helper, pending, empty and stale/conflict when applicable. Noninteractive elements do not pretend to be buttons; every interactive target has semantic label, keyboard activation and visible focus. Actual egui widget/API names below are implementation candidates, not a compilation guarantee.

### C01 — Application window

| Aspect | Contract |
|---|---|
| Geometry | Min 900×640; normal 1440×900; native frame |
| Visual | Canvas + native chrome; no app-specific title buttons |
| Interaction / state | One active business dataset; OS maximize/close; dirty guard, restore geometry clamped to available monitor. |
| egui implementation | eframe NativeOptions + ViewportBuilder; native decorations |
| Acceptance | Reopen after monitor/DPI change; close dirty draft safely. |

### C02 — Toolbar container

| Aspect | Contract |
|---|---|
| Geometry | 56 header; optional 44 filter row; 28 status footer |
| Visual | Surface and 1pt line; no heavy shadow |
| Interaction / state | Fixed chrome; only content scrolls; one primary action per context. |
| egui implementation | TopBottomPanel + shared horizontal layout |
| Acceptance | Resize to minimum; buttons accessible without scrolling chrome. |

### C03 — Header bar

| Aspect | Contract |
|---|---|
| Geometry | 24 padding; title 24; actions 36 |
| Visual | Title left; search/actions right; native controls outside app surface |
| Interaction / state | Back preserves route state; search Ctrl+Shift+F; overflow for secondary commands. |
| egui implementation | Ui::horizontal + button wrappers; reserve title width |
| Acceptance | Long Italian title truncates with accessible full name. |

### C04 — Module navigation

| Aspect | Contract |
|---|---|
| Geometry | 216 wide / 56 rail; rows 36; groups 12 |
| Visual | Sidebar; selected tint and 3pt accent marker; line icons |
| Interaction / state | Single current route; group labels not selectable; rail opens labeled drawer at compact widths. |
| egui implementation | SidePanel + selectable widgets; stable route IDs |
| Acceptance | Arrow/Tab and Enter; pointer and keyboard select identical routes. |

### C05 — Navigation page

| Aspect | Contract |
|---|---|
| Geometry | 24 content inset; 16 section gaps |
| Visual | Title + optional breadcrumb; no repeated outer card |
| Interaction / state | Push route; Back restores grid selection, scroll and filters; guard dirty draft. |
| egui implementation | Typed route stack per open record |
| Acceptance | Navigate away and return without losing state. |

### C06 — Local tabs

| Aspect | Contract |
|---|---|
| Geometry | 36 high; 12 horizontal padding; 2 underline |
| Visual | Unselected muted text; selected accent underline + text |
| Interaction / state | 2–5 peers; longer related areas use menu or nav list; keyboard arrows when focus on tab list. |
| egui implementation | Selectable labels in horizontal ScrollArea if required |
| Acceptance | Long translated label and keyboard focus remain reachable. |

### C07 — Inspector

| Aspect | Contract |
|---|---|
| Geometry | 320 wide, 280–400 resize; 16 padding |
| Visual | Surface; divider; section headings, no nested cards |
| Interaction / state | Optional single-record read-only; toggle; narrow hides panel, detail remains accessible. |
| egui implementation | SidePanel::right with explicit width state |
| Acceptance | Selection changes update summary, never overwrite open draft. |

### C08 — Menu / popover

| Aspect | Contract |
|---|---|
| Geometry | Min 192; row 32–36; 8 inset; radius 8 |
| Visual | Surface + line; destructive commands last |
| Interaction / state | Escape restores focus; arrow/Enter navigation; anchored to invoker and viewport clamped. |
| egui implementation | Popup/menu APIs via DS wrapper |
| Acceptance | Disabled menu item has reason; no clipping near monitor edge. |

### C09 — Breadcrumb

| Aspect | Contract |
|---|---|
| Geometry | 28 high; 8 gaps |
| Visual | Muted separator; link accent; last current text |
| Interaction / state | Context jumps to related record with dirty guard; not sole Back mechanism. |
| egui implementation | Small text buttons + semantic labels |
| Acceptance | Archived parent visible and accessible. |

### C10 — Secondary button

| Aspect | Contract |
|---|---|
| Geometry | 36 high; min 72 width; 12 horizontal |
| Visual | Surface + line; text; 6 radius |
| Interaction / state | Verb label; hover and press distinct; disable pending; Space/Enter when focused. |
| egui implementation | egui Button with token style and stable Id |
| Acceptance | No duplicate command on held pointer/Enter. |

### C11 — Primary button

| Aspect | Contract |
|---|---|
| Geometry | 36 high; min 96 width; 12 horizontal |
| Visual | Accent fill / on_accent; 6 radius |
| Interaction / state | One per cluster; explicit action labels; disable with nearby reason. Enter only if safe. |
| egui implementation | Button wrapper with ActionRole::Primary |
| Acceptance | Submit once; retains focus on validation error. |

### C12 — Destructive button

| Aspect | Contract |
|---|---|
| Geometry | 36 high; 12 padding |
| Visual | Danger solid + appropriate contrasting on-danger or danger outline; no default emphasis before review |
| Interaction / state | Delete/void/discard explicit; confirmation consequence; Cancel safe default. |
| egui implementation | ActionRole::Destructive with domain command guard |
| Acceptance | Escape never performs destructive action; reason required when applicable. |

### C13 — Icon button

| Aspect | Contract |
|---|---|
| Geometry | 36×36; 16 icon; compact min 32 |
| Visual | Neutral background; focus ring; active selection tint |
| Interaction / state | Accessible label and tooltip; no icon-only primary financial action. |
| egui implementation | ImageButton or custom painter with WidgetInfo semantics |
| Acceptance | Screen reader announces purpose; touch/pointer target test. |

### C14 — Split action

| Aspect | Contract |
|---|---|
| Geometry | 36 high; 32 chevron segment |
| Visual | Joined border; divider; independent focus |
| Interaction / state | Primary action and closely related alternatives only; use menu if unclear. |
| egui implementation | Two separately interactive buttons, shared frame |
| Acceptance | Both controls independently tabbable, no accidental primary action. |

### C15 — Checkbox

| Aspect | Contract |
|---|---|
| Geometry | 18 glyph; min 32 hit height; 8 label gap |
| Visual | Border, checkmark; disabled/indeterminate distinct |
| Interaction / state | Space toggles; tri-state only for aggregate selection. |
| egui implementation | egui Checkbox wrapper |
| Acceptance | Click label toggles, state announced, partial selection not persisted as boolean. |

### C16 — Radio option

| Aspect | Contract |
|---|---|
| Geometry | 18 glyph; 36 row; 8 gap |
| Visual | Accent dot + outline; disabled muted |
| Interaction / state | Exclusive choices; arrow navigation in group; not for independent options. |
| egui implementation | RadioValue wrapper |
| Acceptance | Exactly one option selected where required. |

### C17 — Switch

| Aspect | Contract |
|---|---|
| Geometry | 36×20 track; 36 row |
| Visual | Accent active, border inactive; text label |
| Interaction / state | Immediate reversible preference only; completion and authority changes use explicit semantics. |
| egui implementation | Custom accessible toggle or checkbox representation |
| Acceptance | Keyboard activation and announced on/off; no color-only cue. |

### C18 — Combo box

| Aspect | Contract |
|---|---|
| Geometry | 36 high; min 144; menu ≤320 height |
| Visual | Surface border + chevron; selected value visible |
| Interaction / state | Finite typed choices; optional Not set; archived current value visible but unavailable for new records. |
| egui implementation | ComboBox with stable salt and typed values |
| Acceptance | Reorder options without changing stored identity. |

### C19 — Searchable entity picker

| Aspect | Contract |
|---|---|
| Geometry | 560×480 dialog; search 36; rows 40 |
| Visual | Search + list + metadata; selection tint |
| Interaction / state | Search large datasets; Up/Down/Enter; disambiguate by code/client; validate dependent parent changes. |
| egui implementation | Modal + TextEdit + bounded virtual list |
| Acceptance | Stale requests rejected; cancel preserves original field. |

### C20 — Date/time control

| Aspect | Contract |
|---|---|
| Geometry | Date min 152; time 100; 36 high |
| Visual | Labeled text fields + calendar icon; timezone/help below |
| Interaction / state | Locale-aware parse; calendar optional; explicit Now/Assigned/Deadline shortcuts; date-only distinct from timestamp. |
| egui implementation | TextEdit + custom date popup or vetted crate; typed domain adapter |
| Acceptance | Ambiguous date/time and DST transitions handled without silent coercion. |

### C21 — Numeric / money field

| Aspect | Contract |
|---|---|
| Geometry | Min 104; 36 high; suffix 48–64 |
| Visual | Right-aligned digits; separate currency/unit; error text |
| Interaction / state | Keep raw input until parse; accept locale decimal; exact scale validation; no float authoritative arithmetic. |
| egui implementation | TextEdit + decimal parse; no DragValue for money |
| Acceptance | 0, blank, invalid and unavailable distinct; decimal precision round-trip. |

### C22 — Rate lookup

| Aspect | Contract |
|---|---|
| Geometry | 36 button adjacent to rate |
| Visual | Text Choose rate; source caption below |
| Interaction / state | User explicitly applies client rate or fallback; no silent overwrite; show currency/unit. |
| egui implementation | C19 picker + domain pricing query |
| Acceptance | Override retained after unrelated changes. |

### C23 — Search entry

| Aspect | Contract |
|---|---|
| Geometry | 36 high; 220–360 width |
| Visual | Search icon, persistent accessible label, clear x |
| Interaction / state | Ctrl+F local; Ctrl+Shift+F global; debounce 250ms proposal; cancel stale generations. |
| egui implementation | TextEdit::singleline + clear button + query worker |
| Acceptance | Out-of-order query responses cannot replace current results. |

### C24 — Filter builder

| Aspect | Contract |
|---|---|
| Geometry | Rows 36; gap 8; dialog width 720 |
| Visual | Field/operator/value controls; AND/OR groups |
| Interaction / state | Apply/Reset/Clear; typed operators; saved presets; draft until apply. |
| egui implementation | Custom filter expression UI using ComboBox/TextEdit |
| Acceptance | Round-trip persisted filter; invalid predicate blocked with reason. |

### C25 — Filter summary

| Aspect | Contract |
|---|---|
| Geometry | 28 high; chips radius 5; 8 gap |
| Visual | Tint chips with remove label; count muted |
| Interaction / state | Show active predicates outside popover; remove individual or all; total actual matches. |
| egui implementation | Small buttons and Labels |
| Acceptance | Clear filters restores full list; count accurately matches query. |

### C26 — Form container

| Aspect | Contract |
|---|---|
| Geometry | Max 1200; two cols >=960 workspace; gap 24; vertical 12 |
| Visual | Flat sections and dividers; labels above fields |
| Interaction / state | Logical order context/work/pricing/timeline/notes; single column below breakpoint; commit fixed. |
| egui implementation | Grid / horizontal layout with width-aware branch; ScrollArea |
| Acceptance | At 900×640 and 150% scaling all fields reachable and no horizontal form scroll. |

### C27 — Single-line text input

| Aspect | Contract |
|---|---|
| Geometry | 36 high; min 120; label 13 |
| Visual | Surface 1pt border; focused 2pt ring; invalid danger |
| Interaction / state | Persistent label; required meaning explicit; hint not label; no auto commit on Enter in picker. |
| egui implementation | TextEdit with label relation and stable ID |
| Acceptance | Unicode IME and clipboard; error preserves exact text. |

### C28 — Multiline / notes

| Aspect | Contract |
|---|---|
| Geometry | Min 96; job notes 116; resize/scroll if long |
| Visual | Surface + border; label above; optional Markdown preview separate |
| Interaction / state | Wrap prose; retain line breaks; Ctrl+A local; explicit Save. |
| egui implementation | TextEdit::multiline + scroll |
| Acceptance | Long notes, non-Latin text, switching records and save failure. |

### C29 — Read-only field

| Aspect | Contract |
|---|---|
| Geometry | Label 12–13, value 14, min row 32 |
| Visual | No disabled input imitation; text selectable |
| Interaction / state | Copy value; indicate derived/locked/imported reason; long text wraps. |
| egui implementation | Label::selectable or readonly TextEdit only if semantics verified |
| Acceptance | Can copy without modifying; screen reader identifies label/value. |
| **0.6 amendment** | Needs-review variant for an unrecognized imported value [ASSUMED, OD-4]: original value, warning icon and “Needs review” label, reason, and a “View source” link to V99 filtered to the record. It replaces the combo or input in editors and is never editable; saving other fields never rewrites or clears the value. Sub-cases: not displayable as text (show type and encoding, keep preserved); no original value (“Not available”, no needs-review marker); source record unavailable (label stays, link explains). Accessible name “{field}: {value}, needs review”, reason as description. |

### C30 — Validation message

| Aspect | Contract |
|---|---|
| Geometry | 12 caption; 4 gap after field; 2 border |
| Visual | Danger/error text + icon; warning amber |
| Interaction / state | Inline message + top summary when multiple; first invalid focus on submit; preserve draft. |
| egui implementation | Widget response + validation model; accessible description |
| Acceptance | Message actionable; no color-only error or lost input. |

### C31 — Commit bar

| Aspect | Contract |
|---|---|
| Geometry | 56 high; 24 padding; 8 action gap |
| Visual | Surface divider; Save primary, Cancel secondary; dirty text left |
| Interaction / state | Ctrl+S current draft; pending disables repeated submit; failures remain in view. |
| egui implementation | Bottom panel or sticky frame + typed command |
| Acceptance | Navigation during pending commit cannot lose data. |

### C32 — Derived amount

| Aspect | Contract |
|---|---|
| Geometry | Total 28, labels 13–14; min width 120 |
| Visual | Tabular right-aligned, text; currency adjacent |
| Interaction / state | Domain-derived values only; unavailable rather than false zero; explicit breakdown. |
| egui implementation | Formatted decimal DTO + Label |
| Acceptance | Exact amount snapshot compared with domain result. |

### C33 — Line-item editor

| Aspect | Contract |
|---|---|
| Geometry | Grid row 36; controls 36; min 180 height |
| Visual | Grid + Add/Edit/Remove; total footer |
| Interaction / state | Local draft lines; eligible/excluded reasons; keyboard reorder if meaningful; no posted changes until commit. |
| egui implementation | C38 table + nested draft model |
| Acceptance | Cancel child retains parent; edit amounts recalculated by core. |

### C34 — Path chooser

| Aspect | Contract |
|---|---|
| Geometry | Field 36; Choose 36; full path tooltip |
| Visual | Read-only path + explicit Browse/Open; warning on missing |
| Interaction / state | Native picker/portal; validate access; no implicit file move; distinguish external link. |
| egui implementation | Platform adapter async; result tagged with route generation |
| Acceptance | Portal cancel, missing path and permission denial safe. |

### C35 — File browser

| Aspect | Contract |
|---|---|
| Geometry | Tree 220; file rows 36; path 36 |
| Visual | Folder tree + list, file type and availability text |
| Interaction / state | Open/reveal/copy path; add/drop with keyboard alternative; no silent overwrite; related folders. |
| egui implementation | C38 + tree widget; platform adapter |
| Acceptance | Unsafe traversal and duplicate names rejected before mutation. |

### C36 — Document preview

| Aspect | Contract |
|---|---|
| Geometry | Toolbar 44; centered page; zoom 25–200% proposal |
| Visual | Light paper on neutral canvas even dark theme; document not app-themed |
| Interaction / state | Real generated page; print/export, fit/page navigation; stale flag; accessible textual counterpart. |
| egui implementation | ScrollArea + texture cache; renderer worker |
| Acceptance | Output pagination and text alternative; failure never blank success. |

### C37 — Code editor

| Aspect | Contract |
|---|---|
| Geometry | 13 mono; line spacing 20; pane min 400 |
| Visual | Surface + subtle gutter; syntax roles with contrast; diagnostics list |
| Interaction / state | Typst source; explicit validate/preview/save version; variable picker; no network/file escape. |
| egui implementation | TextEdit::multiline with layouter; bounded syntax worker |
| Acceptance | Cursor/undo/IME, errors line/column, cancel stale compile. |

### C38 — Data grid

| Aspect | Contract |
|---|---|
| Geometry | Header 36; normal 36, compact 30, comfortable 44; cell inset 10 |
| Visual | Surface, horizontal separators, selected tint; no vertical grid by default |
| Interaction / state | Sticky header, sortable/filterable/resizable/reorderable columns, virtualized rows, stable selection, server/core sorting across matches. |
| egui implementation | egui_extras TableBuilder::body.rows; custom grouping/column controls; bounded queries |
| Acceptance | 100k-row fixture, sorting complete matches, selection stable after refresh. |

### C39 — Grid header

| Aspect | Contract |
|---|---|
| Geometry | 36 high; resizer hit 8; min widths per column |
| Visual | Muted label, sort arrow and direction; hover subtle |
| Interaction / state | Click sort, Shift multi-sort if supported; drag resize; menu for keyboard alternatives. |
| egui implementation | TableBuilder header + column state |
| Acceptance | No sorting by visible subset; localized headers and widths. |

### C40 — Grid row/cell

| Aspect | Contract |
|---|---|
| Geometry | 36 row; 10 x padding; 14 text |
| Visual | Text left, numbers right; status text + small dot; hover/selection distinct |
| Interaction / state | Single click selects, double/Enter opens; Copy full value; ellipsis with accessible full content. |
| egui implementation | Stable row ID and cell semantics; response per row |
| Acceptance | Row recycling does not mix record IDs or selection. |
| **0.6 amendment** | Needs-review cell [ASSUMED, OD-4]: original value, warning icon, “Needs review”. The label is never truncated; the value ellipsizes with full value and reason available on keyboard focus and hover. Column minimum widens to fit icon and label. |

### C41 — Bulk selection

| Aspect | Contract |
|---|---|
| Geometry | Checkbox 18; bar 44 |
| Visual | Selected count + eligible actions; disabled reasons |
| Interaction / state | Ctrl/Shift; select loaded vs all matches explicit; review eligibility before mutation. |
| egui implementation | Selection set by IDs + query scope token |
| Acceptance | Filter change invalidates all-matches token; no unintended records changed. |

### C42 — Grid footer

| Aspect | Contract |
|---|---|
| Geometry | 36 high; 12 padding |
| Visual | Muted count, range and scoped total |
| Interaction / state | Show actual count and loaded range; pagination or bounded lazy load; currency scope explicit. |
| egui implementation | Label + page controls |
| Acceptance | No 500-row false full count; total not sum of incompatible currencies. |

### C43 — Status label

| Aspect | Contract |
|---|---|
| Geometry | 12–13; dot 7; optional small tint 24 |
| Visual | Semantic text; tint only for salient warning/error; no status rainbow |
| Interaction / state | Use domain status, independent work/billing/payment; tooltip explanation; no color-only labels. |
| egui implementation | Label and optional small painted dot |
| Acceptance | Grayscale meaning remains; archived and unknown distinct. |
| **0.6 amendment** | Needs-review status [ASSUMED, OD-4]: `warning` text on `warning_bg` with icon and words, never colour alone. Filterable through C24 and sorts as its own group. Distinct from the legitimate quote status “unknown” (WF-02) and from “Not available”. |

### C44 — KPI metric

| Aspect | Contract |
|---|---|
| Geometry | Min 180×104; 16 padding; value 28 |
| Visual | Surface, thin border; label, value, period |
| Interaction / state | Click only if exact filtered destination exists; no invented trend. |
| egui implementation | Frame + typed metric DTO |
| Acceptance | Click count matches destination filter; scope accessible. |

### C45 — Chart

| Aspect | Contract |
|---|---|
| Geometry | Min 320×200; labels 12; 1–2px stroke |
| Visual | Neutral chart palette, no gradient; semantic axes, legend and table |
| Interaction / state | Only actual fixed report data; zero baseline for bars; distinguish currencies/period. |
| egui implementation | egui_plot or custom painter + accessible table |
| Acceptance | Data table equal to plotted data; no color-only series. |

### C46 — Calendar / timeline

| Aspect | Contract |
|---|---|
| Geometry | Toolbar 44; month cell min 96×80; agenda 280 |
| Visual | Grid, today accent outline, events text with status |
| Interaction / state | Day/week/month/timeline; keyboard day navigation; event opens detail; explicit timezone and local reminders. |
| egui implementation | Custom date layout and agenda list; typed times |
| Acceptance | DST, all-day vs timed event, narrow width agenda fallback. |

### C47 — Empty state

| Aspect | Contract |
|---|---|
| Geometry | Center within content; max 420 text width |
| Visual | Minimal icon, heading, explanation and one action |
| Interaction / state | Distinguish no data, no matches, no selection and unauthorized; retain search for no matches. |
| egui implementation | Reusable StatePanel enum |
| Acceptance | No generic empty state on database error. |

### C48 — Loading / progress

| Aspect | Contract |
|---|---|
| Geometry | Indeterminate 20 spinner or 6 progress bar |
| Visual | Muted label, accent progress; stage and cancel if safe |
| Interaction / state | Do not invent percent; existing safe rows may remain on refresh; worker results generation-tagged. |
| egui implementation | Spinner/ProgressBar + async job snapshot |
| Acceptance | Cancel, stale completion and error produce correct state. |

### C49 — Toast

| Aspect | Contract |
|---|---|
| Geometry | Max 380; bottom right; 12 padding; 5s proposed |
| Visual | Surface + line; success icon; close |
| Interaction / state | Nonblocking confirmation; Undo only real reversible command; never sole critical warning. |
| egui implementation | Toast queue with expiration; accessibility live announcement where supported |
| Acceptance | No notification flooding; important warning persists. |

### C50 — Persistent banner

| Aspect | Contract |
|---|---|
| Geometry | Min 44; 12 padding; 8 gap |
| Visual | Semantic tint and text + action |
| Interaction / state | Missing path, stale data, policy denied; dismissal only if safe; no secrets. |
| egui implementation | Frame + action button; live announcement validated |
| Acceptance | Critical unresolved warning survives navigation where relevant. |

### C51 — Confirmation dialog

| Aspect | Contract |
|---|---|
| Geometry | Width 480–600; 24 padding; 12 gap |
| Visual | Scrim, surface, explicit title and consequences |
| Interaction / state | Focus trap; safe default; Esc cancel; destructive not default; no nested modal stack. |
| egui implementation | egui Modal or equivalent DS modal controller |
| Acceptance | Keyboard and screen reader cannot interact with underlying view. |

### C52 — Task dialog

| Aspect | Contract |
|---|---|
| Geometry | 560–760 wide; max 80% height |
| Visual | Same form styling; persistent footer |
| Interaction / state | Short pickers and review tasks; long flows page-based; preserve parent draft. |
| egui implementation | Modal + ScrollArea + commit bar |
| Acceptance | At small viewport scroll body and keep footer visible. |

### C53 — Conflict resolver

| Aspect | Contract |
|---|---|
| Geometry | Comparison table; columns field/draft/current/resolution |
| Visual | Changed fields highlighted with labels; no red-only difference |
| Interaction / state | Reload / keep draft / merge explicitly; revalidate before retry; no unsafe Force Save. |
| egui implementation | Typed revision conflict DTO and draft resolution model |
| Acceptance | Concurrent GUI/CLI/MCP edit cannot overwrite silently. |

### C54 — Wizard / operation flow

| Aspect | Contract |
|---|---|
| Geometry | Left steps 200 or horizontal compact; body 24 |
| Visual | Numbered stages, current accent, completed check |
| Interaction / state | Source→mapping→preview→commit→result; back preserves data; cancel until safe boundary; result explicit. |
| egui implementation | Typed wizard state machine + progress worker |
| Acceptance | Restart/interruption and idempotent retry demonstrated. |

### C55 — Settings group

| Aspect | Contract |
|---|---|
| Geometry | Max 900; rows 56–64; section spacing 24 |
| Visual | Label + explanation left, control right; divider |
| Interaction / state | Personal settings immediate; material business/policy changes explicit transaction; searchable labels. |
| egui implementation | Shared settings row + typed settings commands |
| Acceptance | No policy write outside designated GUI route. |

### C56 — Help / about

| Aspect | Contract |
|---|---|
| Geometry | 600–800 dialog or full route |
| Visual | Text hierarchy, shortcuts table, version/links |
| Interaction / state | F1 context help; disclose what diagnostics include; copy with consent. |
| egui implementation | Modal or route + link via OS adapter |
| Acceptance | No secrets in copied diagnostics. |

### C57 — Authorization mode group

| Aspect | Contract |
|---|---|
| Geometry | Three radio rows 48; interface group min 220 |
| Visual | CLI/MCP separate surface groups; current mode textual |
| Interaction / state | Disabled default; increases confirmation, decreases effective before acknowledgement; no service toggle or DB encryption UI. |
| egui implementation | GUI-only authorization command; never call SQLite from widget |
| Acceptance | All nine combinations; failed policy update leaves current mode explicit. |
| **0.6 amendment** | The MCP group carries a read-only provider disclosure (C29 helper) below its radio rows, visible in every mode including Disabled; it is the group's accessible description. The CLI group has none. No acknowledgement control. |

### C58 — Authorization state summary

| Aspect | Contract |
|---|---|
| Geometry | 48 banner + 12 detail |
| Visual | Neutral/warning; explicit scope and limitations |
| Interaction / state | Fail closed invalid policy; state committed vs pending; session state only when observable. |
| egui implementation | Typed authorization snapshot; backend facade |
| Acceptance | No fabricated active session or security claim. |

### C59 — Backup destination row

| Aspect | Contract |
|---|---|
| Geometry | 64–80 row; path wrap; 36 Retry |
| Visual | Name, path, local verification, remote status text |
| Interaction / state | Independent destination status; cloud sync unknown absent evidence; retry only failed copy if safe. |
| egui implementation | Backup health DTO + platform path adapter |
| Acceptance | One failed destination does not invalidate good copies. |

### C60 — Reconciliation grid

| Aspect | Contract |
|---|---|
| Geometry | 36 row; frozen key; difference column |
| Visual | Exact numeric text; discrepancy warning + reason |
| Interaction / state | Compare source/imported counts and financial totals by currency; explicit acknowledgement and blockers. |
| egui implementation | C38 + reconciliation DTO |
| Acceptance | No activation when unresolved discrepancies remain. |

### C61 — Allocation editor

| Aspect | Contract |
|---|---|
| Geometry | Grid + 3 amount totals; footer |
| Visual | Received/allocated/unallocated separately; warning for over-allocation |
| Interaction / state | Same client; same-currency amounts equal; cross-currency explicitly confirm both native amounts, historical and actual base values. Reject over-allocation on either side. |
| egui implementation | C33 + decimal command; no float |
| Acceptance | One payment multi-invoice and partial payment test. |

### C62 — Financial review summary

| Aspect | Contract |
|---|---|
| Geometry | Max 760; 32 total; 36 action |
| Visual | Readable ordered breakdown and immutable consequence |
| Interaction / state | Confirm actual cash or issue action; distinguish draft/posted; no fake tax compliance. |
| egui implementation | Review DTO from domain; typed confirm command |
| Acceptance | Review matches committed totals, failed commit leaves draft. |

### C63 — Document/version selector

| Aspect | Contract |
|---|---|
| Geometry | 36 combo + 12 snapshot caption |
| Visual | Template/version and locale shown; archived snapshot label |
| Interaction / state | Select version and preview; issued output immutable; export copy, not replace original. |
| egui implementation | Typed template and document IDs |
| Acceptance | Changing current template does not alter historical document. |
| **0.6 amendment** | Default-template variant: chooses a published, validated, compatible, pinned version [ASSUMED, OD-9]. First option is “Use global default” (client scope) or “Not set” (global scope). A saved default that became invalid stays visible with its reason and is never silently replaced. |

### C64 — Timer control

| Aspect | Contract |
|---|---|
| Geometry | Elapsed 32 mono; 36 controls |
| Visual | Text state, Start/Pause/Resume/Stop |
| Interaction / state | Persist session; resume after restart through explicit recovery; apply time to volume only by confirm. |
| egui implementation | Timer state from backend, monotonic display |
| Acceptance | Clock changes/restart do not fabricate elapsed work. |

### C65 — Profile and protection indicator

| Aspect | Contract |
|---|---|
| Geometry | 28 status row; 12 text |
| Visual | Active business, DB unencrypted, backup verification separate |
| Interaction / state | Never imply permission means encryption; do not surface future SQLCipher configuration. |
| egui implementation | Profile snapshot from backend |
| Acceptance | Restored profile without policy is Disabled; security wording reviewed. |

### C66 — Open-record strip

| Aspect | Contract |
|---|---|
| Geometry | 36 high; tab min 120 max 240 |
| Visual | Tab title and dirty dot plus accessible unsaved state |
| Interaction / state | Independent drafts; close button and Ctrl+W; preserve focus/scroll per route. |
| egui implementation | Stable ViewId map; typed draft store outside egui memory |
| Acceptance | Multiple same-type records edited concurrently without ID collision. |

### C67 — Import mapping row

| Aspect | Contract |
|---|---|
| Geometry | 36 height; select source/target, sample |
| Visual | Unmapped warning with preserve/skip reason |
| Interaction / state | Typed transforms, encoding and locale; unmapped preserved, explicit exclusions only. |
| egui implementation | C38 + mapping editor |
| Acceptance | Retry mapping reproducible; original data intact. |

### C68 — Reminder / date shortcut

| Aspect | Contract |
|---|---|
| Geometry | 32–36 high; labeled icon |
| Visual | Explicit local date/time and status |
| Interaction / state | Set/clear/snooze only if supported; no remote sync or silent date change. |
| egui implementation | Date control + local reminder command |
| Acceptance | Timezone change and overdue reminder semantics verified. |

### C69 — Markdown article editor

| Aspect | Contract |
|---|---|
| Geometry | Two panes ≥1100; single tab fallback |
| Visual | Source mono or body type; preview separate |
| Interaction / state | Save explicit; safe local links; preserve original content; no remote fetch on preview. |
| egui implementation | TextEdit + sanitized Markdown rendering |
| Acceptance | Long content and missing attachment safe. |

### C70 — Accessible progress announcement

| Aspect | Contract |
|---|---|
| Geometry | No fixed visual dimensions; attaches to C48/C50 |
| Visual | Visible text always primary |
| Interaction / state | Meaningful state changes announced once; no frame-by-frame screen-reader spam. |
| egui implementation | AccessKit semantics via pinned supported integration; platform tests required |
| Acceptance | Narrator and Linux AT independently tested; fallback status still visible. |

### C71 — Keyboard reorder / resize

| Aspect | Contract |
|---|---|
| Geometry | 32 action controls in column settings |
| Visual | Move up/down, width input, reset |
| Interaction / state | Equivalent to pointer drag, stable column IDs, persist per view/profile. |
| egui implementation | Typed grid settings actions |
| Acceptance | No drag-only functionality; restore defaults undoable where supported. |

### C72 — Disclosure section

| Aspect | Contract |
|---|---|
| Geometry | 36 header; 12 indent |
| Visual | Chevron + label, open/closed state |
| Interaction / state | Progressive disclosure; advanced fields not removed; validation opens collapsed error section. |
| egui implementation | CollapsingHeader wrapper with explicit IDs |
| Acceptance | Keyboard activation and accessible expanded state. |

### C73 — Global date range

| Aspect | Contract |
|---|---|
| Geometry | 36 range selector; 2 date fields |
| Visual | Date preset and explicit scope text |
| Interaction / state | All time / custom; applies only declared date fields; independent local filters; never silently exclude detail records. |
| egui implementation | Typed date range in query state |
| Acceptance | Date filter scope documented per route; clear restores matching set. |

### C74 — Connection / backend error

| Aspect | Contract |
|---|---|
| Geometry | Banner or blocking state, 44–72 |
| Visual | Actionable local operation error; no generic network illustration |
| Interaction / state | MVP direct SQLite adapter, future service adapter; no fallback to direct access when protected service is required. |
| egui implementation | Backend error enum mapped to localized message |
| Acceptance | No authorization bypass; distinguish busy, denied and unavailable. |
| **0.6 amendment** | Additional blocking classes, shown by V139: upgrade required, upgrade failed, newer incompatible schema, integrity failure, database inaccessible. None offers a write path or renders business data. |

### C75 — Action proposal row

| Aspect | Contract |
|---|---|
| Geometry | 40–48pt; status and target columns |
| Visual | Text status, origin and target; no decorative urgency |
| Interaction / state | Selecting a proposal does not execute it. Eligibility and status are backend-provided; keyboard opens review. |
| egui implementation | Typed proposal DTO + virtual grid |
| Acceptance | Selection and keyboard never mutate records; unknown state is not actionable. |

### C76 — Proposal diff and review

| Aspect | Contract |
|---|---|
| Geometry | 2 columns at wide sizes; stacked at compact |
| Visual | Current and proposed values with field labels, reason and consequence |
| Interaction / state | Show authoritative before/after, revision and validation; explicit approve/reject only if supported; stale proposal blocked. |
| egui implementation | Typed review state + explicit command |
| Acceptance | Stale/revoked/failed proposal cannot be approved by stale UI; no duplicate apply. |

### C77 — FX provenance summary

| Aspect | Contract |
|---|---|
| Geometry | Full row; 36pt amount rows |
| Visual | Native and base amounts, source, direction, effective date |
| Interaction / state | Display exact backend-provided rate and converted amount. Never calculate posted amounts in UI; no silent substitution. |
| egui implementation | Read-only exact decimal DTO; typed rate picker |
| Acceptance | Invalid/missing rate shown; historical snapshot unaffected by rate edits. |

### C78 — Issuance stage summary

| Aspect | Contract |
|---|---|
| Geometry | Full-width list; 44pt stages |
| Visual | Stage name, text outcome, timestamp or unavailable |
| Interaction / state | Preview, validation, render, archival and issuance are distinct outcomes; only backend evidence marks a stage complete. |
| egui implementation | Operation result DTO + C48/C50 |
| Acceptance | Preview cannot show issued; PDF/A not run is not pass; retry respects operation identity. |

### C79 — File ownership indicator

| Aspect | Contract |
|---|---|
| Geometry | Grid cell 96–160pt |
| Visual | Managed / Linked text plus optional icon |
| Interaction / state | Expose location and availability separately; backup inclusion only if authoritative. |
| egui implementation | Typed file association DTO |
| Acceptance | Missing external link is not deleted; no silent source move. |

### C80 — Capability availability row

| Aspect | Contract |
|---|---|
| Geometry | 36–44pt; title and explicit status |
| Visual | Available / denied / unavailable with reason |
| Interaction / state | Render backend catalogue, no inference from mode alone; separate action availability from policy administration. |
| egui implementation | Capability DTO and effective policy revision |
| Acceptance | Mode changes invalidate stale capabilities; absent tool is not presented as runnable. |

### C81 — Workflow mode selector

| Aspect | Contract |
|---|---|
| Geometry | 3 radio rows, 44pt each |
| Visual | Name, creation consequences, Mixed default |
| Interaction / state | Never hides historical records; change only new creation rules. |
| egui implementation | Radio value typed enum; backend command |
| Acceptance | WF-T01–03 |
| **0.6 amendment** | In V75 the selection is a draft until Apply; it starts at the current mode. Arrows move within the group; consequence rows update without moving focus and are announced once. Mixed stays marked as default. |

### C82 — Dual-currency allocation editor

| Aspect | Contract |
|---|---|
| Geometry | Two explicit exact decimal fields, ≥160pt each |
| Visual | ISO codes, historical/actual rates, implied cross rate, residuals |
| Interaction / state | Both amounts explicitly confirmed; no silent settlement. |
| egui implementation | Typed backend draft and C21 |
| Acceptance | FIN-FX-T13–14 |

### C83 — FX valuation coverage

| Aspect | Contract |
|---|---|
| Geometry | 4 metric rows plus coverage label |
| Visual | As-of, historical, current, potential, missing rate |
| Interaction / state | Incomplete aggregates marked, no posting. |
| egui implementation | Read-only valuation DTO |
| Acceptance | FIN-FX-T16–19 |

### C84 — Cash reconciliation breakdown

| Aspect | Contract |
|---|---|
| Geometry | 5 right-aligned rows, 36pt each |
| Visual | Gross, fee, net, historical, realized |
| Interaction / state | Unknown gross/fee distinct from zero; FX from gross. |
| egui implementation | Exact backend DTO |
| Acceptance | FIN-FX-T15 |

### C85 — Declared template parameter editor

| Aspect | Contract |
|---|---|
| Geometry | Label + typed field, 36pt controls |
| Visual | Schema controls for color/logo/font/margin/text/section |
| Interaction / state | Only declared fields; reset/draft/version; no source rewrite. |
| egui implementation | Typed parameter enum, C18/C21/C34 |
| Acceptance | TPL-T05 |

### C86 — Archival format and validation choice

| Aspect | Contract |
|---|---|
| Geometry | Two radio options, persistent status |
| Visual | PDF/A-2u default, ordinary PDF explicit exception |
| Interaction / state | Failed compile blocks; failed/unavailable validation no verified label; record choice. |
| egui implementation | Typed issuance options and validation DTO |
| Acceptance | TPL-T08 |

### C87 — Immutable document provenance

| Aspect | Contract |
|---|---|
| Geometry | Read-only rows and linked hashes |
| Visual | Actual format, validation, compiler, snapshot and template |
| Interaction / state | Open original, export bundle, distinct rendition only. |
| egui implementation | Snapshot DTO, platform open |
| Acceptance | TPL-T09/T13/T15 |

### C88 — Backup onboarding and drill status

| Aspect | Contract |
|---|---|
| Geometry | Full-width step group and warning |
| Visual | Destination, encryption, key custody, integrity vs recovery |
| Interaction / state | Deferral warning until verified, no plaintext fallback. |
| egui implementation | Typed wizard, no secret in UI state persistence |
| Acceptance | BAK-T09–11 |

### C89 — File reconciliation row

| Aspect | Contract |
|---|---|
| Geometry | 44pt grid row |
| Visual | New/modified/missing/possible moved/integrity incident |
| Interaction / state | Retain association; explicit resolution, no inferred delete. |
| egui implementation | Reconciliation DTO; C38 |
| Acceptance | FILE-T01–03 |

### C90 — Proposal lifecycle and audit

| Aspect | Contract |
|---|---|
| Geometry | Status and immutable result section |
| Visual | Source, expiry, revision, review, execution, audit |
| Interaction / state | Terminal/inert cannot execute; revalidate at backend; exactly once. |
| egui implementation | Typed state DTO + C75–76 |
| Acceptance | PROP-T01–05 |

### C91 — Predefined widget ordering

| Aspect | Contract |
|---|---|
| Geometry | 36pt rows with toggles and up/down |
| Visual | Visible/order, named widget |
| Interaction / state | No arbitrary designer, keyboard reorder; display preference only. |
| egui implementation | C15/C71 + typed widget ID |
| Acceptance | OTHER-T01 |

### C92 — Recovery secret input

*Added in 0.6.*

| Aspect | Contract |
|---|---|
| Geometry | 36 field; Choose and Show controls ≥32 hit target; label 13 |
| Visual | Variant set by detected archive protection: identity file (filename only) or masked passphrase; inline error with icon |
| Interaction / state | Secret is never persisted, remembered, logged or echoed; cleared on leaving the flow. Identity file contents are never displayed. Paste allowed; passphrase masked until the labelled toggle is used. |
| egui implementation | C34 for the identity file; TextEdit password mode for the passphrase (candidate; verify on the pinned version) |
| Acceptance | AccessKit does not expose the masked value; widget undo/memory state is cleared on leaving the flow; BAK-T03, BAK-T08. Not yet verified. |

**Props (supplied by the view/backend):** `protection` (identity file, passphrase, none) [ASSUMED, OD-7]; `state`; `error` (localized, sanitized). Output: an in-memory secret handle for one typed verify command.

| State | Presentation (existing tokens; same roles in dark theme) |
|---|---|
| Default / empty | Label and empty field or “Choose identity file” button; dependent primary action unavailable |
| Hover | `subtle` fill on buttons; field border unchanged |
| Focus | 2 pt `focus` ring |
| Active | Pressed button; native file dialog or text entry in progress |
| Disabled | While verification runs; reason shown |
| Loading | Stage text and indeterminate progress (C48); value not re-displayed |
| Error | `danger` border, icon and message (C30): file unreadable, identity does not match, or wrong passphrase. Focus returns to the field; chosen archive kept |
| Provided | Identity filename, or masked passphrase |
| Not required | Control omitted; C29 row states the archive is not encrypted |

| English | Italiano |
|---|---|
| Recovery identity file | File dell'identità di recupero |
| Choose identity file | Scegli il file di identità |
| Recovery passphrase | Passphrase di recupero |
| Show passphrase | Mostra passphrase |
| This archive is encrypted. Provide the recovery identity you saved separately. | Questo archivio è cifrato. Fornisci l'identità di recupero salvata separatamente. |
| This archive is protected with a passphrase. Enter the recovery passphrase. | Questo archivio è protetto da passphrase. Inserisci la passphrase di recupero. |
| This file could not be read. | Impossibile leggere questo file. |
| This identity cannot decrypt this archive. Your current data is unchanged. | Questa identità non può decifrare l'archivio. I dati attuali non sono stati modificati. |
| Wrong passphrase. Your current data is unchanged. | Passphrase errata. I dati attuali non sono stati modificati. |
| This archive is not encrypted. | Questo archivio non è cifrato. |


### 9.1 Visual component atlas

The three atlas sheets show representative primitive and composite states; all 92 component contracts above govern (including C92 and the rows marked “0.6 amendment”); the atlas sheets do not depict them. The static examples are not interactive widgets or full runtime state coverage.

| Sheet | Light | Dark |
|---|---|---|
| Controls, input states, choice controls | [Light](mockups/components-01-controls-light.png) | [Dark](mockups/components-01-controls-dark.png) |
| Grid, selection, filtering and feedback | [Light](mockups/components-02-grid-feedback-light.png) | [Dark](mockups/components-02-grid-feedback-dark.png) |
| Navigation, dialogs, loading and empty states | [Light](mockups/components-03-navigation-states-light.png) | [Dark](mockups/components-03-navigation-states-dark.png) |


**components 01 controls dark**

![components-01-controls-dark](mockups/components-01-controls-dark.png)


**components 01 controls light**

![components-01-controls-light](mockups/components-01-controls-light.png)


**components 02 grid feedback dark**

![components-02-grid-feedback-dark](mockups/components-02-grid-feedback-dark.png)


**components 02 grid feedback light**

![components-02-grid-feedback-light](mockups/components-02-grid-feedback-light.png)


**components 03 navigation states dark**

![components-03-navigation-states-dark](mockups/components-03-navigation-states-dark.png)


**components 03 navigation states light**

![components-03-navigation-states-light](mockups/components-03-navigation-states-light.png)

## 10. Navigation and workflow map

Approved navigation grouping, with all labels localizable. Sidebar is the only persistent global module navigation. Some prior canon routes are contextual, not new top-level destinations.

```text
WordLedger
├─ Startup (before navigation; added in 0.6) → database check → upgrade confirmation / V139 → V126, V70
├─ Workspace
│  ├─ Overview → fixed summaries, FX summaries/exposure, operational filters, Action Proposals
│  ├─ Calendar → day/week/month/timeline → record
│  ├─ Clients → client profile → contacts/prices/quotes/projects/jobs/
│  │             invoices/credit notes/payments/refunds/account/files/marketing
│  ├─ Prospects → profile → convert
│  ├─ Projects (all modes; creation constrained) → detail → jobs/files/notes/calendar
│  ├─ Jobs → detail/new/edit → rate picker/notes/folder/timer
│  └─ Quotes → editor/items → accepted conversion review
├─ Finance
│  ├─ Invoices → new/review/issue → original preview/payment/credit/void/batch
│  ├─ Credit notes → details (V142) / create/review → original invoice
│  ├─ Payments → details (V140) / allocations/review/batch
│  ├─ Refunds → details (V141) / allocations/review
│  ├─ Expenses → editor
│  └─ Prices → general/client scope → editor
├─ Resources
│  ├─ Files → local managed/related folders
│  ├─ Templates → basic customization / advanced source / versions / portable import / preview / legacy mapping
│  └─ Knowledgebase → topics/articles/files
└─ System
   └─ Settings → Preferences, Business settings, Service catalog,
                 Workflow and folders, Import, Data protection, External access,
                 Help, Exchange rates and financial reference catalogs
Global search (action, not a module) → results → scoped record jump
```

Mixed is the first-launch default and permits both job types. Project requires a client-owned project; Independent permits client-only new jobs and prohibits new projects/project-associated work. All modes preserve access to existing projects and eligible billing. Explicit reassignment/detachment follows WF-03 and separately previews folder effects. No implicit default projects or folder relocation. Quote conversion uses explicit dry-run and origin links, with both choices in Mixed. No mail/FTP, deferred query/field/counting authoring, cloud-sync or encryption-key screens. External permissions and backup settings are reached from Settings, not ordinary records.

### 10.1 Route and overlay policy

Short pickers, column chooser, filters and financial confirmation may be modal tasks; long record editors and import/restore workflows are full pages. Modal tasks preserve parent draft and do not open nested confirmations. Record editor route does not create persisted data until explicit commit. Routes V02/V03/V04 share the job form component tree; New/Edit/Read mode affects content and behavior, not styling. Scoped lists reuse the same grid with fixed predicate and context heading. Repeated creation/editor routes retain their IDs for backwards traceability. Additional V74–V99 are proposed route/overlay/state coverage, not independent product features. V46–V50 are explicitly deferred in v0.18 §11. V109–V138 cover additional v0.18 workflows. No business selector or statutory fiscal workflow.

**0.6 route rules.**

- The schema and database check runs before navigation and before any business view. A current database opens normally. An older one needs confirmation, a verified pre-upgrade backup and the upgrade. A newer, failed, damaged or inaccessible one goes to V139. V139, and V126/V124/V70 when reached from it, render without sidebar, global search or business data.
- V140–V142 are reached by row activation on V23, V25 and V21, and by existing related-record links on V06, V20, V53 and V114. After a successful commit, V64 lands on V140, V66 on V141 and V65 on V142. Back restores the originating list's filters, sort, selection and scroll.
- “View source” on a needs-review value opens V99 filtered to that record; Back returns to the unchanged record or draft.


## 11. Per-view specifications and image mockups

Inventory: **142 view/state IDs**: **137 MVP** (133 from the ratified 0.5 inventory, 16 of which carry a 0.6 amendment, plus 4 IDs added in 0.6, V139–V142) and **5 deferred IDs**. The 133 ratified MVP IDs have a 1440×900 light and dark static PNG; V139–V142 have none, and the PNGs of amended views predate their amendment (both outstanding). The images use an English demo locale, Mixed mode and synthetic fixtures unless noted; IDs are design traceability labels in the mockup, not mandatory production text. Actual accessibility, complete localization, compact window and runtime behavior are not established by these images. The renderer is intentionally a deterministic static reference, not a production app. Where a specialized view has more fields than the single visible reference image, its specified scroll/disclosure/related routes govern; never omit a required field merely because a screenshot does not show it.

| ID | View/state | Layout | Source requirement family | Light / Dark |
|---|---|---|---|---|
| V01 | Jobs | grid | UX-02–05; WF-01–02; FIN-01 | [Light](mockups/V01-jobs-light.png) · [Dark](mockups/V01-jobs-dark.png) |
| V02 | Job details | job | UX-02–04; WF-02 | [Light](mockups/V02-job-details-light.png) · [Dark](mockups/V02-job-details-dark.png) |
| V03 | New job | job | UX-02–04; WF-01–03; PRICE-01 | [Light](mockups/V03-new-job-light.png) · [Dark](mockups/V03-new-job-dark.png) |
| V04 | Edit job | job | UX-02–04; WF-01–03; PRICE-01; FIN-01 | [Light](mockups/V04-edit-job-light.png) · [Dark](mockups/V04-edit-job-dark.png) |
| V05 | Clients | grid | CRM-01; UX-05 | [Light](mockups/V05-clients-light.png) · [Dark](mockups/V05-clients-dark.png) |
| V06 | Aster Languages | detail | CRM-01; WF-01–03; FIN-05; OTHER-19; FILE-01 | [Light](mockups/V06-aster-languages-light.png) · [Dark](mockups/V06-aster-languages-dark.png) |
| V07 | Edit client | form | CRM-01; PRICE-01; FIN-02; TPL-06 | [Light](mockups/V07-edit-client-light.png) · [Dark](mockups/V07-edit-client-dark.png) (0.5; stale, amendment outstanding) |
| V08 | Contacts | grid | CRM-01 | [Light](mockups/V08-contacts-light.png) · [Dark](mockups/V08-contacts-dark.png) |
| V09 | Edit contact | form | CRM-01 | [Light](mockups/V09-edit-contact-light.png) · [Dark](mockups/V09-edit-contact-dark.png) |
| V10 | Prices | grid | PRICE-01; CRM-01 | [Light](mockups/V10-prices-light.png) · [Dark](mockups/V10-prices-dark.png) |
| V11 | Edit price | form | PRICE-01; FIN-04 | [Light](mockups/V11-edit-price-light.png) · [Dark](mockups/V11-edit-price-dark.png) |
| V12 | Projects | grid | WF-01–02 | [Light](mockups/V12-projects-light.png) · [Dark](mockups/V12-projects-dark.png) |
| V13 | Project details | detail | WF-01–02; FILE-01; OTHER-17 | [Light](mockups/V13-project-details-light.png) · [Dark](mockups/V13-project-details-dark.png) |
| V14 | Edit project | form | WF-01–02; FILE-02 | [Light](mockups/V14-edit-project-light.png) · [Dark](mockups/V14-edit-project-dark.png) |
| V15 | Quotes | grid | WF-02; PRICE-01 | [Light](mockups/V15-quotes-light.png) · [Dark](mockups/V15-quotes-dark.png) |
| V16 | Edit quote | lines | WF-02; PRICE-01; FIN-04 | [Light](mockups/V16-edit-quote-light.png) · [Dark](mockups/V16-edit-quote-dark.png) |
| V17 | Edit quote item | form | WF-02; PRICE-01 | [Light](mockups/V17-edit-quote-item-light.png) · [Dark](mockups/V17-edit-quote-item-dark.png) |
| V18 | Invoices | grid | FIN-01–05 | [Light](mockups/V18-invoices-light.png) · [Dark](mockups/V18-invoices-dark.png) |
| V19 | New invoice | lines | FIN-01–04 | [Light](mockups/V19-new-invoice-light.png) · [Dark](mockups/V19-new-invoice-dark.png) |
| V20 | Invoice details | invoice | FIN-01–04; FIN-06–11; TPL-13 | [Light](mockups/V20-invoice-details-light.png) · [Dark](mockups/V20-invoice-details-dark.png) |
| V21 | Credit notes | grid | FIN-03–04; FIN-08 | [Light](mockups/V21-credit-notes-light.png) · [Dark](mockups/V21-credit-notes-dark.png) (0.5; stale, amendment outstanding) |
| V22 | New credit note | lines | FIN-03–04; FIN-07–08; TPL-12; TPL-20 | [Light](mockups/V22-new-credit-note-light.png) · [Dark](mockups/V22-new-credit-note-dark.png) |
| V23 | Payments | grid | FIN-03; FIN-05; FIN-06 | [Light](mockups/V23-payments-light.png) · [Dark](mockups/V23-payments-dark.png) (0.5; stale, amendment outstanding) |
| V24 | Record payment | lines | FIN-03; FIN-06–07; FIN-09; FIN-11 | [Light](mockups/V24-record-payment-light.png) · [Dark](mockups/V24-record-payment-dark.png) |
| V25 | Refunds | grid | FIN-03; FIN-05; FIN-08 | [Light](mockups/V25-refunds-light.png) · [Dark](mockups/V25-refunds-dark.png) (0.5; stale, amendment outstanding) |
| V26 | Record refund | lines | FIN-03; FIN-07–09; FIN-11 | [Light](mockups/V26-record-refund-light.png) · [Dark](mockups/V26-record-refund-dark.png) |
| V27 | Files | files | FILE-01–04 | [Light](mockups/V27-files-light.png) · [Dark](mockups/V27-files-dark.png) |
| V28 | Templates | grid | TPL-03; TPL-06–10; TPL-14 | [Light](mockups/V28-templates-light.png) · [Dark](mockups/V28-templates-dark.png) (0.5; stale, amendment outstanding) |
| V29 | Document preview | preview | TPL-11; TPL-13; TPL-18; TPL-20 | [Light](mockups/V29-document-preview-light.png) · [Dark](mockups/V29-document-preview-dark.png) |
| V30 | Edit template | code | TPL-09–11; TPL-14–16 | [Light](mockups/V30-edit-template-light.png) · [Dark](mockups/V30-edit-template-dark.png) |
| V31 | Preferences | settings | I18N-01–05; UX-01 | [Light](mockups/V31-preferences-light.png) · [Dark](mockups/V31-preferences-dark.png) |
| V32 | Business settings | settings | CRM-01; FIN-02–04 | [Light](mockups/V32-business-settings-light.png) · [Dark](mockups/V32-business-settings-dark.png) |
| V33 | Service catalog | grid | PRICE-01; OTHER-03–05 | [Light](mockups/V33-service-catalog-light.png) · [Dark](mockups/V33-service-catalog-dark.png) |
| V34 | Edit catalog entry | form | PRICE-01 | [Light](mockups/V34-edit-catalog-entry-light.png) · [Dark](mockups/V34-edit-catalog-entry-dark.png) |
| V35 | Workflow and folders | settings | WF-01–03; FILE-01–04 | [Light](mockups/V35-workflow-and-folders-light.png) · [Dark](mockups/V35-workflow-and-folders-dark.png) (0.5; stale, amendment outstanding) |
| V36 | Import TO3000 | wizard | MIG-01–03 | [Light](mockups/V36-import-to3000-light.png) · [Dark](mockups/V36-import-to3000-dark.png) |
| V37 | Data protection | backup | SEC-00; DATA-02–03; BAK-01–12 | [Light](mockups/V37-data-protection-light.png) · [Dark](mockups/V37-data-protection-dark.png) |
| V38 | External access | access | ACCESS-01–07; AUTH-01–05; CAP-01–04; MCP-04–06 | [Light](mockups/V38-external-access-light.png) · [Dark](mockups/V38-external-access-dark.png) (0.5; stale, amendment outstanding) |
| V39 | Find records | grid | UX-05; OTHER-06–09; OTHER-20 | [Light](mockups/V39-find-records-light.png) · [Dark](mockups/V39-find-records-dark.png) |
| V40 | Filter jobs | filter | UX-05 | [Light](mockups/V40-filter-jobs-light.png) · [Dark](mockups/V40-filter-jobs-dark.png) |
| V41 | Choose client rate | grid | PRICE-01; UX-02–03 | [Light](mockups/V41-choose-client-rate-light.png) · [Dark](mockups/V41-choose-client-rate-dark.png) |
| V42 | No matching jobs | state | UX-04–05 | [Light](mockups/V42-no-matching-jobs-light.png) · [Dark](mockups/V42-no-matching-jobs-dark.png) |
| V43 | Unsaved changes | dialog | UX-04 | [Light](mockups/V43-unsaved-changes-light.png) · [Dark](mockups/V43-unsaved-changes-dark.png) |
| V44 | Overview | dashboard | OTHER-12; FIN-06–11 | [Light](mockups/V44-overview-light.png) · [Dark](mockups/V44-overview-dark.png) |
| V45 | Calendar | calendar | OTHER-17 | [Light](mockups/V45-calendar-light.png) · [Dark](mockups/V45-calendar-dark.png) |
| V46 | CAT analysis | Deferred | CAT | None |
| V47 | Count files | Deferred | COUNT | None |
| V48 | Custom fields | Deferred | CUSTOM | None |
| V49 | Custom reports | Deferred | REP | None |
| V50 | Custom query | Deferred | REP | None |
| V51 | Expenses | grid | FIN-04–05 | [Light](mockups/V51-expenses-light.png) · [Dark](mockups/V51-expenses-dark.png) |
| V52 | Prospects | grid | CRM-01; OTHER-01/02 | [Light](mockups/V52-prospects-light.png) · [Dark](mockups/V52-prospects-dark.png) |
| V53 | Client account | account | FIN-03–11; OTHER-19 | [Light](mockups/V53-client-account-light.png) · [Dark](mockups/V53-client-account-dark.png) |
| V54 | Choose columns | columns | UX-05 | [Light](mockups/V54-choose-columns-light.png) · [Dark](mockups/V54-choose-columns-dark.png) |
| V55 | Welcome to WordLedger | welcome | EXCL-MULTIBUSINESS; WF-01; I18N-01; BAK-11 | [Light](mockups/V55-welcome-to-wordledger-light.png) · [Dark](mockups/V55-welcome-to-wordledger-dark.png) |
| V56 | Export records | form | OTHER-18; CAP-02 | [Light](mockups/V56-export-records-light.png) · [Dark](mockups/V56-export-records-dark.png) |
| V57 | New client | form | CRM-01; PRICE-01; FIN-02 | [Light](mockups/V57-new-client-light.png) · [Dark](mockups/V57-new-client-dark.png) |
| V58 | New contact | form | CRM-01 | [Light](mockups/V58-new-contact-light.png) · [Dark](mockups/V58-new-contact-dark.png) |
| V59 | New price | form | PRICE-01; FIN-04 | [Light](mockups/V59-new-price-light.png) · [Dark](mockups/V59-new-price-dark.png) |
| V60 | New project | form | WF-01–02; FILE-02 | [Light](mockups/V60-new-project-light.png) · [Dark](mockups/V60-new-project-dark.png) |
| V61 | New quote | lines | WF-02; PRICE-01; FIN-04 | [Light](mockups/V61-new-quote-light.png) · [Dark](mockups/V61-new-quote-dark.png) |
| V62 | New quote item | form | WF-02; PRICE-01 | [Light](mockups/V62-new-quote-item-light.png) · [Dark](mockups/V62-new-quote-item-dark.png) |
| V63 | Review invoice | review | FIN-01–04; TPL-12–13; TPL-20 | [Light](mockups/V63-review-invoice-light.png) · [Dark](mockups/V63-review-invoice-dark.png) |
| V64 | Review payment | review | FIN-03; FIN-06–07; FIN-09; FIN-11 | [Light](mockups/V64-review-payment-light.png) · [Dark](mockups/V64-review-payment-dark.png) |
| V65 | Review credit note | review | FIN-07–08; TPL-12; TPL-20 | [Light](mockups/V65-review-credit-note-light.png) · [Dark](mockups/V65-review-credit-note-dark.png) |
| V66 | Review refund | review | FIN-03; FIN-07–09; FIN-11 | [Light](mockups/V66-review-refund-light.png) · [Dark](mockups/V66-review-refund-dark.png) |
| V67 | Import source | wizard | MIG-01–03 | [Light](mockups/V67-import-source-light.png) · [Dark](mockups/V67-import-source-dark.png) |
| V68 | Map import fields | mapping | MIG-02–03; OTHER-15 | [Light](mockups/V68-map-import-fields-light.png) · [Dark](mockups/V68-map-import-fields-dark.png) |
| V69 | Import result | review | MIG-02–03 | [Light](mockups/V69-import-result-light.png) · [Dark](mockups/V69-import-result-dark.png) |
| V70 | Restore backup | wizard | DATA-01; DATA-03; BAK-10–12; EXCL-MULTIBUSINESS; PROP-04 | [Light](mockups/V70-restore-backup-light.png) · [Dark](mockups/V70-restore-backup-dark.png) (0.5; stale, amendment outstanding) |
| V71 | Could not load jobs | state | UX-04; DATA-01 | [Light](mockups/V71-could-not-load-jobs-light.png) · [Dark](mockups/V71-could-not-load-jobs-dark.png) |
| V72 | Loading jobs | loading | UX-04–05 | [Light](mockups/V72-loading-jobs-light.png) · [Dark](mockups/V72-loading-jobs-dark.png) |
| V73 | Job changed elsewhere | conflict | UX-04; DATA-01; v0.9 delta | [Light](mockups/V73-job-changed-elsewhere-light.png) · [Dark](mockups/V73-job-changed-elsewhere-dark.png) |
| V74 | Convert accepted quote | review | WF-01–03 | [Light](mockups/V74-convert-accepted-quote-light.png) · [Dark](mockups/V74-convert-accepted-quote-dark.png) |
| V75 | Change workflow mode | review | WF-01–03 | [Light](mockups/V75-change-workflow-mode-light.png) · [Dark](mockups/V75-change-workflow-mode-dark.png) (0.5; stale, amendment outstanding) |
| V76 | Relocate managed folders | mapping | FILE-02 | [Light](mockups/V76-relocate-managed-folders-light.png) · [Dark](mockups/V76-relocate-managed-folders-dark.png) |
| V77 | Migration reconciliation | mapping | MIG-01–03; FIN-06–11; BAK-12 | [Light](mockups/V77-migration-reconciliation-light.png) · [Dark](mockups/V77-migration-reconciliation-dark.png) (0.5; stale, amendment outstanding) |
| V78 | Convert prospect | review | CRM-01 | [Light](mockups/V78-convert-prospect-light.png) · [Dark](mockups/V78-convert-prospect-dark.png) |
| V79 | Batch invoicing | mapping | FIN-05 | [Light](mockups/V79-batch-invoicing-light.png) · [Dark](mockups/V79-batch-invoicing-dark.png) |
| V80 | Batch payments | mapping | FIN-03; FIN-05 | [Light](mockups/V80-batch-payments-light.png) · [Dark](mockups/V80-batch-payments-dark.png) |
| V81 | New expense | form | FIN-04–05 | [Light](mockups/V81-new-expense-light.png) · [Dark](mockups/V81-new-expense-dark.png) |
| V82 | Knowledgebase | knowledge | OTHER-13; OTHER-20; FILE-04 | [Light](mockups/V82-knowledgebase-light.png) · [Dark](mockups/V82-knowledgebase-dark.png) |
| V83 | Time tracking | timer | OTHER-14 | [Light](mockups/V83-time-tracking-light.png) · [Dark](mockups/V83-time-tracking-dark.png) |
| V84 | Import records | wizard | OTHER-15 | [Light](mockups/V84-import-records-light.png) · [Dark](mockups/V84-import-records-dark.png) |
| V85 | Backup destinations | settings | BAK-01–12 | [Light](mockups/V85-backup-destinations-light.png) · [Dark](mockups/V85-backup-destinations-dark.png) |
| V86 | Backup progress | progress | DATA-03; BAK-01–08 | [Light](mockups/V86-backup-progress-light.png) · [Dark](mockups/V86-backup-progress-dark.png) |
| V87 | Change access mode | dialog | AUTH-01–05; ACCESS-04; ACCESS-06; MCP-04 | [Light](mockups/V87-change-access-mode-light.png) · [Dark](mockups/V87-change-access-mode-dark.png) (0.5; stale, amendment outstanding) |
| V88 | Authorization unavailable | state | v0.9 AUTH-01–05 | [Light](mockups/V88-authorization-unavailable-light.png) · [Dark](mockups/V88-authorization-unavailable-dark.png) |
| V89 | Fixed summaries | account | FIN-05–11; OTHER-12; OTHER-18 | [Light](mockups/V89-fixed-summaries-light.png) · [Dark](mockups/V89-fixed-summaries-dark.png) |
| V90 | Void invoice | dialog | FIN-01–02 | [Light](mockups/V90-void-invoice-light.png) · [Dark](mockups/V90-void-invoice-dark.png) |
| V91 | Legacy template migration | mapping | TPL-05 | [Light](mockups/V91-legacy-template-migration-light.png) · [Dark](mockups/V91-legacy-template-migration-dark.png) |
| V92 | Marketing and follow-ups | grid | CRM-01; OTHER-01/02 | [Light](mockups/V92-marketing-and-follow-ups-light.png) · [Dark](mockups/V92-marketing-and-follow-ups-dark.png) |
| V93 | Help and shortcuts | settings | OTHER-16; UX-04 | [Light](mockups/V93-help-and-shortcuts-light.png) · [Dark](mockups/V93-help-and-shortcuts-dark.png) |
| V94 | New follow-up | form | CRM-01; OTHER-01/02 | [Light](mockups/V94-new-follow-up-light.png) · [Dark](mockups/V94-new-follow-up-dark.png) |
| V95 | Exchange rates | grid | FIN-04 | [Light](mockups/V95-exchange-rates-light.png) · [Dark](mockups/V95-exchange-rates-dark.png) |
| V96 | Edit exchange rate | form | FIN-04 | [Light](mockups/V96-edit-exchange-rate-light.png) · [Dark](mockups/V96-edit-exchange-rate-dark.png) |
| V97 | Payment methods and taxes | grid | FIN-04; CRM-01 | [Light](mockups/V97-payment-methods-and-taxes-light.png) · [Dark](mockups/V97-payment-methods-and-taxes-dark.png) |
| V98 | Edit financial reference | form | FIN-04 | [Light](mockups/V98-edit-financial-reference-light.png) · [Dark](mockups/V98-edit-financial-reference-dark.png) |
| V99 | Review imported legacy data | detail | MIG-03 | [Light](mockups/V99-review-imported-legacy-data-light.png) · [Dark](mockups/V99-review-imported-legacy-data-dark.png) (0.5; stale, amendment outstanding) |
| V100 | Action proposals | proposal_list | PROP-01–04; CAP-02 | [Light](mockups/V100-action-proposals-light.png) · [Dark](mockups/V100-action-proposals-dark.png) |
| V101 | Review action proposal | proposal | PROP-01–04; CAP-02–04 | [Light](mockups/V101-review-action-proposal-light.png) · [Dark](mockups/V101-review-action-proposal-dark.png) |
| V102 | Proposal no longer applicable | proposal | PROP-03–04 | [Light](mockups/V102-proposal-no-longer-applicable-light.png) · [Dark](mockups/V102-proposal-no-longer-applicable-dark.png) |
| V103 | Exchange rate review | fx | FIN-04; FIN-06–11 | [Light](mockups/V103-exchange-rate-review-light.png) · [Dark](mockups/V103-exchange-rate-review-dark.png) |
| V104 | Document issuance review | issuance | TPL-11–13; TPL-20; FIN-01–02 | [Light](mockups/V104-document-issuance-review-light.png) · [Dark](mockups/V104-document-issuance-review-dark.png) |
| V105 | Document generation result | issuance | TPL-12; TPL-20 | [Light](mockups/V105-document-generation-result-light.png) · [Dark](mockups/V105-document-generation-result-dark.png) |
| V106 | Managed and linked files | filelinks | FILE-01–04 | [Light](mockups/V106-managed-and-linked-files-light.png) · [Dark](mockups/V106-managed-and-linked-files-dark.png) |
| V107 | TO3000 5D source reconciliation | migration5d | MIG-01–03; BAK-12; FIN-06–11 | [Light](mockups/V107-to3000-5d-source-reconciliation-light.png) · [Dark](mockups/V107-to3000-5d-source-reconciliation-dark.png) |
| V108 | Capability catalogue | capabilities | CAP-01–04; ACCESS-01–07; MCP-03–06; CLI-02–04 | [Light](mockups/V108-capability-catalogue-light.png) · [Dark](mockups/V108-capability-catalogue-dark.png) |
| V109 | Workflow membership review | reconciled | WF-01; WF-03 | [Light](mockups/V109-workflow-membership-review-light.png) · [Dark](mockups/V109-workflow-membership-review-dark.png) |
| V110 | Cross-currency payment allocation | reconciled | FIN-06; FIN-07; FIN-09; FIN-11 | [Light](mockups/V110-cross-currency-payment-allocation-light.png) · [Dark](mockups/V110-cross-currency-payment-allocation-dark.png) |
| V111 | Allocation reconciliation | reconciled | FIN-03; FIN-06; FIN-07; FIN-09 | [Light](mockups/V111-allocation-reconciliation-light.png) · [Dark](mockups/V111-allocation-reconciliation-dark.png) |
| V112 | Credit and refund allocation | reconciled | FIN-07; FIN-08; FIN-09 | [Light](mockups/V112-credit-and-refund-allocation-light.png) · [Dark](mockups/V112-credit-and-refund-allocation-dark.png) |
| V113 | Bank fee reconciliation | reconciled | FIN-06; FIN-11 | [Light](mockups/V113-bank-fee-reconciliation-light.png) · [Dark](mockups/V113-bank-fee-reconciliation-dark.png) |
| V114 | Realized FX summary | reconciled | FIN-06; FIN-08; FIN-11; OTHER-12; OTHER-18 | [Light](mockups/V114-realized-fx-summary-light.png) · [Dark](mockups/V114-realized-fx-summary-dark.png) |
| V115 | Potential FX exposure | reconciled | FIN-10; FIN-11; OTHER-12; OTHER-18 | [Light](mockups/V115-potential-fx-exposure-light.png) · [Dark](mockups/V115-potential-fx-exposure-dark.png) |
| V116 | Valuation rate unavailable | reconciled | FIN-10; FIN-FX-T18 | [Light](mockups/V116-valuation-rate-unavailable-light.png) · [Dark](mockups/V116-valuation-rate-unavailable-dark.png) |
| V117 | Basic template customization | reconciled | TPL-03; TPL-08; TPL-11; TPL-14 | [Light](mockups/V117-basic-template-customization-light.png) · [Dark](mockups/V117-basic-template-customization-dark.png) |
| V118 | Template version history | reconciled | TPL-03; TPL-06; TPL-07; TPL-14; TPL-16 | [Light](mockups/V118-template-version-history-light.png) · [Dark](mockups/V118-template-version-history-dark.png) |
| V119 | Import portable template | reconciled | TPL-03; TPL-10; TPL-14; TPL-15; TPL-16 | [Light](mockups/V119-import-portable-template-light.png) · [Dark](mockups/V119-import-portable-template-dark.png) |
| V120 | Choose document template | reconciled | TPL-04; TPL-06; TPL-07; TPL-11 | [Light](mockups/V120-choose-document-template-light.png) · [Dark](mockups/V120-choose-document-template-dark.png) (0.5; stale, amendment outstanding) |
| V121 | PDF archival validation | reconciled | TPL-12; TPL-20; TPL-T08 | [Light](mockups/V121-pdf-archival-validation-light.png) · [Dark](mockups/V121-pdf-archival-validation-dark.png) |
| V122 | Confirm ordinary PDF | reconciled | TPL-12; TPL-20 | [Light](mockups/V122-confirm-ordinary-pdf-light.png) · [Dark](mockups/V122-confirm-ordinary-pdf-dark.png) |
| V123 | Issued document archive | reconciled | TPL-13; TPL-14; TPL-18; TPL-19; TPL-20 | [Light](mockups/V123-issued-document-archive-light.png) · [Dark](mockups/V123-issued-document-archive-dark.png) |
| V124 | Backup onboarding | reconciled | BAK-05; BAK-06; BAK-07; BAK-08; BAK-11 | [Light](mockups/V124-backup-onboarding-light.png) · [Dark](mockups/V124-backup-onboarding-dark.png) (0.5; stale, amendment outstanding) |
| V125 | Archive recovery drill | reconciled | BAK-09; BAK-10; BAK-11; DATA-03 | [Light](mockups/V125-archive-recovery-drill-light.png) · [Dark](mockups/V125-archive-recovery-drill-dark.png) (0.5; stale, amendment outstanding) |
| V126 | Pre-operation backup blocked | reconciled | BAK-12; DATA-01; MIG-02 | [Light](mockups/V126-pre-operation-backup-blocked-light.png) · [Dark](mockups/V126-pre-operation-backup-blocked-dark.png) (0.5; stale, amendment outstanding) |
| V127 | Reconcile external file changes | reconciled | FILE-02; FILE-03; FILE-04 | [Light](mockups/V127-reconcile-external-file-changes-light.png) · [Dark](mockups/V127-reconcile-external-file-changes-dark.png) |
| V128 | Associate or adopt files | reconciled | FILE-01; FILE-02; FILE-03 | [Light](mockups/V128-associate-or-adopt-files-light.png) · [Dark](mockups/V128-associate-or-adopt-files-dark.png) |
| V129 | Remove file reference | reconciled | FILE-03; FILE-04 | [Light](mockups/V129-remove-file-reference-light.png) · [Dark](mockups/V129-remove-file-reference-dark.png) |
| V130 | Time entry correction | reconciled | OTHER-14; CAP-03 | [Light](mockups/V130-time-entry-correction-light.png) · [Dark](mockups/V130-time-entry-correction-dark.png) |
| V131 | Dashboard configuration | reconciled | OTHER-12; UX-05 | [Light](mockups/V131-dashboard-configuration-light.png) · [Dark](mockups/V131-dashboard-configuration-dark.png) |
| V132 | Client account statement | reconciled | OTHER-19; TPL-06; TPL-07; FIN-03; FIN-06; FIN-11 | [Light](mockups/V132-client-account-statement-light.png) · [Dark](mockups/V132-client-account-statement-dark.png) |
| V133 | Structured import scenario | reconciled | OTHER-15; MIG-02 | [Light](mockups/V133-structured-import-scenario-light.png) · [Dark](mockups/V133-structured-import-scenario-dark.png) |
| V134 | Structured export options | reconciled | OTHER-18; UX-05; CAP-02 | [Light](mockups/V134-structured-export-options-light.png) · [Dark](mockups/V134-structured-export-options-dark.png) |
| V135 | Proposal execution result | reconciled | PROP-02; PROP-03; PROP-04 | [Light](mockups/V135-proposal-execution-result-light.png) · [Dark](mockups/V135-proposal-execution-result-dark.png) |
| V136 | Knowledgebase external edit conflict | reconciled | OTHER-13; FILE-04; UX-04 | [Light](mockups/V136-knowledgebase-external-edit-conflict-light.png) · [Dark](mockups/V136-knowledgebase-external-edit-conflict-dark.png) |
| V137 | Flags and special statuses | reconciled | OTHER-10; OTHER-11; UX-05 | [Light](mockups/V137-flags-and-special-statuses-light.png) · [Dark](mockups/V137-flags-and-special-statuses-dark.png) |
| V138 | Local diagnostics export | reconciled | DIST-02; GUI-TECH-01; ARCH-09 | [Light](mockups/V138-local-diagnostics-export-light.png) · [Dark](mockups/V138-local-diagnostics-export-dark.png) |
| V139 | Database cannot be opened (proposed) | state | DATA-01; BAK-12 | Outstanding · Outstanding |
| V140 | Payment details (proposed) | detail | FIN-03; FIN-06–07; FIN-09; FIN-11 | Outstanding · Outstanding |
| V141 | Refund details (proposed) | detail | FIN-03; FIN-07–09; FIN-11 | Outstanding · Outstanding |
| V142 | Credit note details (proposed) | detail | FIN-03; FIN-07–09; TPL-13 | Outstanding · Outstanding |
### V01 — Jobs

**Purpose:** Find and act on translation work.  
**Navigation context:** Jobs · `grid` · **Primary action:** New job  
**Source mapping:** UX-02–05; WF-01–02; FIN-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Default deadline ascending; client/project/status/billing/date filters; select multiple for eligible completion or invoice preview. Work status and billing are independent. Double-click or Enter opens V02; New opens V03.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Job | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Deadline | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Work status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Billing | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Total | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V01-jobs-light.png) · [Dark](mockups/V01-jobs-dark.png).

**Light theme**

![V01-jobs — light](mockups/V01-jobs-light.png)

**Dark theme**

![V01-jobs — dark](mockups/V01-jobs-dark.png)

### V02 — Job details

**Purpose:** Review one job and linked records.  
**Navigation context:** Jobs · `job` · **Primary action:** Edit job  
**Source mapping:** UX-02–04; WF-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C34, C43, C53, C66, C72.

**Layout.** Wide two-column priority editor (Section 5); fixed commit bar. Narrow single-column order context → work/pricing → timeline → notes → disclosure. In read mode show selectable values instead of disabled input controls.

**Business and interaction rule.** Read-only values with copy actions; completion, invoicing and folder actions separately enabled by domain; Edit opens V04.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Project | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Contact / PM | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Client PO | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Job name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service / language pair | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Volume | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Unit price | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Fee type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Assigned | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Completed | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Completion date / time | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Work notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V02-job-details-light.png) · [Dark](mockups/V02-job-details-dark.png).

**Light theme**

![V02-job-details — light](mockups/V02-job-details-light.png)

**Dark theme**

![V02-job-details — dark](mockups/V02-job-details-dark.png)

### V03 — New job

**Purpose:** Create a new independent or project job.  
**Navigation context:** Jobs · `job` · **Primary action:** Create job  
**Source mapping:** UX-02–04; WF-01–03; PRICE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C34, C43, C53, C66, C72.

**Layout.** Wide two-column priority editor (Section 5); fixed commit bar. Narrow single-column order context → work/pricing → timeline → notes → disclosure. In read mode show selectable values instead of disabled input controls.

**Business and interaction rule.** Mixed default: optional same-client project; Project requires project; Independent creates client-only job. Existing project work remains visible. Client first, scoped project/contact, clone new identity. Membership changes use V109.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Project | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Contact / PM | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Client PO | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Job name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service / language pair | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Volume | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Unit price | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Fee type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Assigned | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Completed | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Completion date / time | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Work notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V03-new-job-light.png) · [Dark](mockups/V03-new-job-dark.png).

**Light theme**

![V03-new-job — light](mockups/V03-new-job-light.png)

**Dark theme**

![V03-new-job — dark](mockups/V03-new-job-dark.png)

### V04 — Edit job

**Purpose:** Edit job efficiently with priority fields visible.  
**Navigation context:** Jobs · `job` · **Primary action:** Save changes  
**Source mapping:** UX-02–04; WF-01–03; PRICE-01; FIN-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C34, C43, C53, C66, C72.

**Layout.** Wide two-column priority editor (Section 5); fixed commit bar. Narrow single-column order context → work/pricing → timeline → notes → disclosure. In read mode show selectable values instead of disabled input controls.

**Business and interaction rule.** Load stored agreed rate, not current catalog price; explicit Choose rate; preserve draft on conflict or save error; completion timestamp only when marked. Billed fields obey domain lock. Project association/detachment is explicit V109, constrained by mode, same-client and accounting locks; no implicit folder move.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Project | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Contact / PM | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Client PO | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Job name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service / language pair | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Volume | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Unit price | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Fee type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Assigned | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Completed | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Completion date / time | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Work notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V04-edit-job-light.png) · [Dark](mockups/V04-edit-job-dark.png).

**Light theme**

![V04-edit-job — light](mockups/V04-edit-job-light.png)

**Dark theme**

![V04-edit-job — dark](mockups/V04-edit-job-dark.png)

### V05 — Clients

**Purpose:** Find customers and their account context.  
**Navigation context:** Clients · `grid` · **Primary action:** New client  
**Source mapping:** CRM-01; UX-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Search name/code; archive referenced records; open V06, New V57; balance scoped by currency.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Country | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Payment terms | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Open balance | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V05-clients-light.png) · [Dark](mockups/V05-clients-dark.png).

**Light theme**

![V05-clients — light](mockups/V05-clients-light.png)

**Dark theme**

![V05-clients — dark](mockups/V05-clients-dark.png)

### V06 — Aster Languages

**Purpose:** Client overview and related records.  
**Navigation context:** Clients · `detail` · **Primary action:** Edit client  
**Source mapping:** CRM-01; WF-01–03; FIN-05; OTHER-19; FILE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C05–C09, C29, C43, C50, C72.

**Layout.** Heading with stable code/name and statuses; read-only grouped values; related destinations context-scoped. Optional inspector only where space remains. Back preserves origin state.

**Business and interaction rule.** Scoped lists reuse global grid contracts; Projects and historical jobs remain consultable in all modes; hide or disable prohibited creation only. Account statement V132. No mail client.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client code | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Company | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Country | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| VAT / tax ID | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Website | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Currency | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Payment terms | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Minimum fee | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Invoice policy | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Contacts | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Prices | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Quotes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Projects | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Jobs | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Invoices | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Credit notes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Payments | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Refunds | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Account | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Files | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Marketing history | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Notes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V06-aster-languages-light.png) · [Dark](mockups/V06-aster-languages-dark.png).

**Light theme**

![V06-aster-languages — light](mockups/V06-aster-languages-light.png)

**Dark theme**

![V06-aster-languages — dark](mockups/V06-aster-languages-dark.png)

### V07 — Edit client

**Purpose:** Edit company and business defaults, including default document templates.  
**Navigation context:** Clients · `form` · **Primary action:** Save changes  
**Source mapping:** CRM-01; PRICE-01; FIN-02; TPL-06 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C63, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure. A collapsed “Document templates” disclosure (C72) holds one row per document type; rows stack label above control below 1040 pt.

**Business and interaction rule.** Validate unique code and typed money/locale; changes affect new records only; archive referenced client rather than cascade delete. Each client default is stored per document type (the nine types listed with their strings in V28) [ASSUMED, OD-8] and pins a version [ASSUMED, OD-9]. “Use global default” shows the inherited global default for this client's document locale. Changing the draft locale re-evaluates compatibility. An incompatible or missing default is kept, explained and reported; it is not replaced.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Company name | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Client code | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Street address 1 | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Street address 2 | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| City | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Region | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Postal code | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft, validation per product/domain. |
| Country | C18 · editable choice | Min 144 pt | Typed catalog; optional Not set where allowed. |
| VAT / tax ID | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft. |
| Website | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft. |
| Email | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft. |
| Phone | C27 · editable text | Min 160 pt; full in compact | Persistent label, preserve raw draft. |
| Currency | C18 · editable choice | Min 144 pt | ISO catalog; an unrecognized imported value uses the C29 needs-review variant. |
| Document locale | C18 · editable choice | Min 144 pt | Typed locale. |
| Payment terms | C27 · editable text | Min 160 pt | Preserve raw draft. |
| Minimum fee | C21 · editable decimal | Min 104 pt; currency suffix | Exact domain parser. |
| Invoice threshold | C21 · editable decimal | Min 104 pt; currency suffix | Exact domain parser. |
| Invoice period | C18 · editable choice | Min 144 pt | Typed choice. |
| Category | C18 · editable choice | Min 144 pt | Typed catalog. |
| Notes | C28 · editable multiline | Min 96 pt height | Preserve Unicode and line breaks. |
| Template for each document type | C63 · editable selector | 36 pt control | First option “Use global default”; only compatible published versions. |
| Inherited global default | C29 · read-only | Full-width row, 44–52 pt | Template and version, or “Not set”. |
| Compatibility | C43 · read-only status | Min 100 pt | Accessible description of the matching selector; names locale or schema. |

| English | Italiano |
|---|---|
| Document templates | Modelli dei documenti |
| Use global default ({template}) | Usa il predefinito generale ({template}) |
| No global default is set. | Nessun predefinito generale impostato. |
| This default is not compatible with {locale} or this document schema. | Questo predefinito non è compatibile con {locale} o con lo schema del documento. |
| The default template is no longer available. Choose another. | Il modello predefinito non è più disponibile. Scegline un altro. |
| Newer version available | È disponibile una versione più recente |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, load or save failure with draft kept, conflict, committed and canceled. Template rows: not set, inherited, incompatible, missing, validation pending. Actions stay Save changes / Cancel. Each selector is named by document type; verify keyboard-only and compact reflow.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V07-edit-client-light.png) · [Dark](mockups/V07-edit-client-dark.png).

**Light theme**

![V07-edit-client — light](mockups/V07-edit-client-light.png)

**Dark theme**

![V07-edit-client — dark](mockups/V07-edit-client-dark.png)

### V08 — Contacts

**Purpose:** Manage client contacts.  
**Navigation context:** Clients · `grid` · **Primary action:** New contact  
**Source mapping:** CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Scope to client if entered from client; allow alternate emails and phones in editor, no integrated sending; PM selection uses contact identity.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Name | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Role / title | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Email | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Phone | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V08-contacts-light.png) · [Dark](mockups/V08-contacts-dark.png).

**Light theme**

![V08-contacts — light](mockups/V08-contacts-light.png)

**Dark theme**

![V08-contacts — dark](mockups/V08-contacts-dark.png)

### V09 — Edit contact

**Purpose:** Maintain contact details.  
**Navigation context:** Clients · `form` · **Primary action:** Save changes  
**Source mapping:** CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Client association required; email syntax warning without altering imported content; archive when referenced.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Salutation | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Full name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Title / role | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Email | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Alternate email | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Phone | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Alternate phone | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V09-edit-contact-light.png) · [Dark](mockups/V09-edit-contact-dark.png).

**Light theme**

![V09-edit-contact — light](mockups/V09-edit-contact-light.png)

**Dark theme**

![V09-edit-contact — dark](mockups/V09-edit-contact-dark.png)

### V10 — Prices

**Purpose:** Compare general and client-specific rates.  
**Navigation context:** Prices · `grid` · **Primary action:** New price  
**Source mapping:** PRICE-01; CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Scope selector General / Client; copy from general with preview; indicate override/fallback; historic jobs do not reprice.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Service group | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Service | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Unit | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Rate | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Source | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V10-prices-light.png) · [Dark](mockups/V10-prices-dark.png).

**Light theme**

![V10-prices — light](mockups/V10-prices-light.png)

**Dark theme**

![V10-prices — dark](mockups/V10-prices-dark.png)

### V11 — Edit price

**Purpose:** Edit a price entry.  
**Navigation context:** Prices · `form` · **Primary action:** Save changes  
**Source mapping:** PRICE-01; FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Typed exact rate, unit and currency; prevent ambiguous duplicate active key; archive rather than modify history.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Scope | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Effective date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V11-edit-price-light.png) · [Dark](mockups/V11-edit-price-dark.png).

**Light theme**

![V11-edit-price — light](mockups/V11-edit-price-light.png)

**Dark theme**

![V11-edit-price — dark](mockups/V11-edit-price-dark.png)

### V12 — Projects

**Purpose:** Find projects in every mode.  
**Navigation context:** Projects · `grid` · **Primary action:** New project  
**Source mapping:** WF-01–02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Projects remain visible and historical records consultable/billable in all modes. Independent prohibits New project and new project-associated jobs; Mixed default allows both.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Project | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Started | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Deadline | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Jobs | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V12-projects-light.png) · [Dark](mockups/V12-projects-dark.png).

**Light theme**

![V12-projects — light](mockups/V12-projects-light.png)

**Dark theme**

![V12-projects — dark](mockups/V12-projects-dark.png)

### V13 — Project details

**Purpose:** Review project and related jobs.  
**Navigation context:** Projects · `detail` · **Primary action:** Edit project  
**Source mapping:** WF-01–02; FILE-01; OTHER-17 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C05–C09, C29, C43, C50, C72.

**Layout.** Heading with stable code/name and statuses; read-only grouped values; related destinations context-scoped. Optional inspector only where space remains. Back preserves origin state.

**Business and interaction rule.** Completion distinct from job completion; show pending jobs and let domain decide transition; related folders, calendar and client jumps.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Project code | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Project name | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Client | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Contact / PM | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Start | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Deadline | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Completed | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Description | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Jobs | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Files | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Notes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Calendar | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V13-project-details-light.png) · [Dark](mockups/V13-project-details-dark.png).

**Light theme**

![V13-project-details — light](mockups/V13-project-details-light.png)

**Dark theme**

![V13-project-details — dark](mockups/V13-project-details-dark.png)

### V14 — Edit project

**Purpose:** Edit project metadata.  
**Navigation context:** Projects · `form` · **Primary action:** Save changes  
**Source mapping:** WF-01–02; FILE-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Require client; protect ownership when jobs exist; dates validated; changes to folder naming previewed.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Project name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Project code | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Contact / PM | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Start | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Completed | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Special status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Description | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V14-edit-project-light.png) · [Dark](mockups/V14-edit-project-dark.png).

**Light theme**

![V14-edit-project — light](mockups/V14-edit-project-light.png)

**Dark theme**

![V14-edit-project — dark](mockups/V14-edit-project-dark.png)

### V15 — Quotes

**Purpose:** Manage quotations.  
**Navigation context:** Quotes · `grid` · **Primary action:** New quote  
**Source mapping:** WF-02; PRICE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Filter lifecycle and client; clone as new quote; accepted quote opens conversion review, duplicate conversion blocked.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Quote | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Sent | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Deadline | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Total | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V15-quotes-light.png) · [Dark](mockups/V15-quotes-dark.png).

**Light theme**

![V15-quotes — light](mockups/V15-quotes-light.png)

**Dark theme**

![V15-quotes — dark](mockups/V15-quotes-dark.png)

### V16 — Edit quote

**Purpose:** Edit quotation and its draft jobs.  
**Navigation context:** Quotes · `lines` · **Primary action:** Save quote  
**Source mapping:** WF-02; PRICE-01; FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Add/edit/remove lines V17/V62; totals domain-derived; accepted conversion retains agreed values, requires explicit review V74.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Quote name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Sent date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Estimated start | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Request | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Answer | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Draft jobs | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |
| Tax / discount components | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V16-edit-quote-light.png) · [Dark](mockups/V16-edit-quote-dark.png).

**Light theme**

![V16-edit-quote — light](mockups/V16-edit-quote-light.png)

**Dark theme**

![V16-edit-quote — dark](mockups/V16-edit-quote-dark.png)

### V17 — Edit quote item

**Purpose:** Edit one quotation line.  
**Navigation context:** Quotes · `form` · **Primary action:** Save item  
**Source mapping:** WF-02; PRICE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Same pricing components as job, no completion/invoice status; parent quote draft only, cancel leaves original unchanged.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Job name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service / language pair | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Fee type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Volume | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V17-edit-quote-item-light.png) · [Dark](mockups/V17-edit-quote-item-dark.png).

**Light theme**

![V17-edit-quote-item — light](mockups/V17-edit-quote-item-light.png)

**Dark theme**

![V17-edit-quote-item — dark](mockups/V17-edit-quote-item-dark.png)

### V18 — Invoices

**Purpose:** Track bills and collections.  
**Navigation context:** Invoices · `grid` · **Primary action:** New invoice  
**Source mapping:** FIN-01–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Filter draft/issued/overdue/settled/void; show amount and balance separately; no mixed-currency totals.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Invoice | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Issue date | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Due date | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Total | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Outstanding | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V18-invoices-light.png) · [Dark](mockups/V18-invoices-dark.png).

**Light theme**

![V18-invoices — light](mockups/V18-invoices-light.png)

**Dark theme**

![V18-invoices — dark](mockups/V18-invoices-dark.png)

### V19 — New invoice

**Purpose:** Build draft invoice from eligible jobs.  
**Navigation context:** Invoices · `lines` · **Primary action:** Review invoice  
**Source mapping:** FIN-01–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Show rejected jobs with reason; same client/currency; no duplicate billing; issue number only at confirmed issuance; proceed V63.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Issue date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Due date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Payment method | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Reference | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Eligible jobs | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |
| Tax / discount | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |
| Expenses / adjustments | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V19-new-invoice-light.png) · [Dark](mockups/V19-new-invoice-dark.png).

**Light theme**

![V19-new-invoice — light](mockups/V19-new-invoice-light.png)

**Dark theme**

![V19-new-invoice — dark](mockups/V19-new-invoice-dark.png)

### V20 — Invoice details

**Purpose:** Review an issued or draft invoice.  
**Navigation context:** Invoices · `invoice` · **Primary action:** Preview document  
**Source mapping:** FIN-01–04; FIN-06–11; TPL-13 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C32–C33, C36, C43, C62–C63.

**Layout.** Immutable issued summary, line grid, settlement breakdown, linked documents and correction actions. Show original version and currency; draft editor remains separately accessible.

**Business and interaction rule.** Issued financial fields immutable; original rendered PDF preserved; corrections via explicit void/credit; never mark paid without payment evidence. Show historical rate/base, allocation provenance and realized FX, separate non-cash adjustments; view archived original via V123; never revalue posted invoice.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Invoice number | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Client | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Issue date | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Due date | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Status | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Currency | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Lines | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Tax / discount | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Total | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Paid / credited | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Outstanding | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Allocations | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Documents | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V20-invoice-details-light.png) · [Dark](mockups/V20-invoice-details-dark.png).

**Light theme**

![V20-invoice-details — light](mockups/V20-invoice-details-light.png)

**Dark theme**

![V20-invoice-details — dark](mockups/V20-invoice-details-dark.png)

### V21 — Credit notes

**Purpose:** Track credits.  
**Navigation context:** Credit notes · `grid` · **Primary action:** New credit note  
**Source mapping:** FIN-03–04; FIN-08 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Linked original invoice and signed display conventions; scope outstanding refundable amount. The Invoice cell link opens the original invoice (V20). A draft row opens the V22 editor instead of V142. Enter or double click on a row opens V142 (read-only). Cells are read-only.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Credit note | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Invoice | C40 · read-only link | 104–160 pt; left | Stable row identity; full value accessible. |
| Client | C40 · read-only text | 144–280 pt; left | Ellipsis with copyable value. |
| Date | C40 · read-only date | 136–176 pt; left | Localized date; chronological sorting. |
| Status | C43 · read-only status | 116–136 pt; left | Domain enum. |
| Credit total | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Remaining | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |

| English | Italiano |
|---|---|
| Open details | Apri dettagli |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V21-credit-notes-light.png) · [Dark](mockups/V21-credit-notes-dark.png).

**Light theme**

![V21-credit-notes — light](mockups/V21-credit-notes-light.png)

**Dark theme**

![V21-credit-notes — dark](mockups/V21-credit-notes-dark.png)

### V22 — New credit note

**Purpose:** Compose a credit against original invoice.  
**Navigation context:** Credit notes · `lines` · **Primary action:** Review credit note  
**Source mapping:** FIN-03–04; FIN-07–08; TPL-12; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Use original invoice tax and historical FX snapshots; show credit limits and split of unpaid receivable reduction vs refundable credit. Credit issue realizes no FX. V112 and V65.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Original invoice | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Credit date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Reason | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Credit components | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |
| Tax basis | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V22-new-credit-note-light.png) · [Dark](mockups/V22-new-credit-note-dark.png).

**Light theme**

![V22-new-credit-note — light](mockups/V22-new-credit-note-light.png)

**Dark theme**

![V22-new-credit-note — dark](mockups/V22-new-credit-note-dark.png)

### V23 — Payments

**Purpose:** Track actual receipts.  
**Navigation context:** Payments · `grid` · **Primary action:** Record payment  
**Source mapping:** FIN-03; FIN-05; FIN-06 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Positive exact amounts; distinguish cash vs non-cash adjustments; filter allocation status. “Record payment” opens V24. Enter or double click on a row opens V140 (read-only). Cells are read-only.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Payment | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Client | C40 · read-only text | 144–280 pt; left | Ellipsis with copyable value. |
| Received date | C40 · read-only date | 136–176 pt; left | Localized date; chronological sorting. |
| Method | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Received | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Allocated | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Unallocated | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |

| English | Italiano |
|---|---|
| Open details | Apri dettagli |
| Record payment | Registra pagamento |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V23-payments-light.png) · [Dark](mockups/V23-payments-dark.png).

**Light theme**

![V23-payments — light](mockups/V23-payments-light.png)

**Dark theme**

![V23-payments — dark](mockups/V23-payments-dark.png)

### V24 — Record payment

**Purpose:** Record a receipt and allocate it.  
**Navigation context:** Payments · `lines` · **Primary action:** Review payment  
**Source mapping:** FIN-03; FIN-06–07; FIN-09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Same-client many-to-many; cross-currency explicitly confirm both positive native amounts and enforce both residuals; gross actual rate vs historical value. Bank fee separately; missing evidence unavailable; V110–111, V113 then V64.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Received date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Cash currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Gross receipt | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Actual FX rate and date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Payment method | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Reference | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Invoice allocations (both native amounts) | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Bank fee and currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Net cash impact | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Unallocated cash | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Realized FX | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Non-cash settlement separately | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V24-record-payment-light.png) · [Dark](mockups/V24-record-payment-dark.png).

**Light theme**

![V24-record-payment — light](mockups/V24-record-payment-light.png)

**Dark theme**

![V24-record-payment — dark](mockups/V24-record-payment-dark.png)

### V25 — Refunds

**Purpose:** Review refunded money.  
**Navigation context:** Refunds · `grid` · **Primary action:** Record refund  
**Source mapping:** FIN-03; FIN-05; FIN-08 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Filter client/date/linked credit; distinguish refund from credit issuance. “Record refund” opens V26. Enter or double click on a row opens V141 (read-only). Cells are read-only.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Refund | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Client | C40 · read-only text | 144–280 pt; left | Ellipsis with copyable value. |
| Date | C40 · read-only date | 136–176 pt; left | Localized date; chronological sorting. |
| Method | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Amount | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Allocated | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Unallocated | C40 · read-only amount | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |

| English | Italiano |
|---|---|
| Open details | Apri dettagli |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V25-refunds-light.png) · [Dark](mockups/V25-refunds-dark.png).

**Light theme**

![V25-refunds — light](mockups/V25-refunds-light.png)

**Dark theme**

![V25-refunds — dark](mockups/V25-refunds-dark.png)

### V26 — Record refund

**Purpose:** Record actual refund against credit.  
**Navigation context:** Refunds · `lines` · **Primary action:** Review refund  
**Source mapping:** FIN-03; FIN-07–09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Many-to-many eligible refundable credit, same client; cross-currency dual amounts. Historical refundable-credit base less gross refund base. Distinguish receivable reduction and refundable credit; fees separate. V112 then V66.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Refund date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Cash currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Gross refund | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Actual FX rate and date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Credit allocations (both native amounts) | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Bank fee and currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Net cash outflow | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Unallocated refund | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Realized FX | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V26-record-refund-light.png) · [Dark](mockups/V26-record-refund-dark.png).

**Light theme**

![V26-record-refund — light](mockups/V26-record-refund-light.png)

**Dark theme**

![V26-record-refund — dark](mockups/V26-record-refund-dark.png)

### V27 — Files

**Purpose:** Browse managed and linked local files.  
**Navigation context:** Files · `files` · **Primary action:** Add files  
**Source mapping:** FILE-01–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34–C35, C38–C43, C50–C51.

**Layout.** Current path/related folders, tree and bounded file grid, explicit file operations, native Open/Reveal and safe conflict confirmation.

**Business and interaction rule.** Managed files included in backup inventory; linked content explicit opt-in. Drop copies by default; move/link/adopt explicit V128; rescan V127; unlink V129; archived artifacts immutable.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Folder tree | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Path | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Name | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Type | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Size | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Modified | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Availability | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Related folders | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V27-files-light.png) · [Dark](mockups/V27-files-dark.png).

**Light theme**

![V27-files — light](mockups/V27-files-light.png)

**Dark theme**

![V27-files — dark](mockups/V27-files-dark.png)

### V28 — Templates

**Purpose:** Manage versioned Typst templates and the global default templates.  
**Navigation context:** Templates · `grid` · **Primary action:** New template  
**Source mapping:** TPL-03; TPL-06–10; TPL-14 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C02, C03, C06, C23–C25, C31, C38–C43, C47–C50, C63, C71, C73.

**Layout.** Local tabs (C06): “Templates” (the operational list: header action, search/filter, one virtualized grid, count footer) and “Defaults” (one row per document type and locale, commit bar C31 with Save changes / Cancel). Switching tabs or leaving with unsaved changes uses the dirty guard (V43). On narrow widths the type and locale column stays frozen and the grid scrolls horizontally.

**Business and interaction rule.** Multiple compatible templates per type incl account statements; built-ins immutable; Basic customization V117, Advanced V30, versions V118, portable import V119; choose locale/version V120. The global default is stored per document type and locale [ASSUMED, OD-8] and pins a version [ASSUMED, OD-9]; publishing a newer version never changes it, and the row says a newer version is available. Built-in templates are preset as the global defaults for Italian and English [ASSUMED, OD-10]. The list marks current defaults with the text “Global default”; “Set as global default” opens the Defaults tab with the value staged, not saved.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Template | C40 · read-only text | 144–280 pt; left | Stable row identity; marker “Global default”. |
| Document type | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Language | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Version | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Validation | C43 · read-only status | 116–136 pt; left | Domain enum. |
| Modified | C40 · read-only date | 136–176 pt; left | Localized date; chronological sorting. |
| Defaults: document type | C40 · read-only text | 144–280 pt | All nine TPL-06 types. |
| Defaults: locale | C40 · read-only text | 104–160 pt | Typed locale. |
| Defaults: global default template and version | C63 · editable selector | Min 220 pt | Only published, validated, compatible versions; “Not set” allowed. |
| Defaults: compatibility | C43 · read-only status | Min 100 pt | Accessible description of the selector. |

| English | Italiano |
|---|---|
| Templates | Modelli |
| Defaults | Predefiniti |
| Global default | Predefinito generale |
| Set as global default | Imposta come predefinito generale |
| Not set | Non impostato |
| Newer version available | È disponibile una versione più recente |
| Save changes | Salva modifiche |
| Cancel | Annulla |
| The default template is no longer available. Choose another. | Il modello predefinito non è più disponibile. Scegline un altro. |
| Price list | Listino prezzi |
| Quotation | Preventivo |
| Project confirmation | Conferma di progetto |
| Job confirmation | Conferma di incarico |
| Invoice | Fattura |
| Credit note | Nota di credito |
| Payment summary | Riepilogo pagamento |
| Refund summary | Riepilogo rimborso |
| Client account statement | Estratto conto cliente |
| Compatible / Not compatible / Validation pending | Compatibile / Non compatibile / Convalida in corso |

**States and acceptance.** List tab: bounded queries; true empty, filtered empty, error, refresh and selection distinct. Defaults tab: not set, incompatible (locale or schema named), missing, newer version available, validation pending, load or save failure with draft kept. Each selector is named by document type and locale. Saved invalid defaults stay visible with a reason.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V28-templates-light.png) · [Dark](mockups/V28-templates-dark.png).

**Light theme**

![V28-templates — light](mockups/V28-templates-light.png)

**Dark theme**

![V28-templates — dark](mockups/V28-templates-dark.png)

### V29 — Document preview

**Purpose:** Preview rendered printable output.  
**Navigation context:** Invoices · `preview` · **Primary action:** Export PDF  
**Source mapping:** TPL-11; TPL-13; TPL-18; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C36, C48, C50, C63.

**Layout.** Fixed preview toolbar, zoom/fit/page navigation, white paper, scroll, real output status and accessible text alternative; print/export through platform adapter.

**Business and interaction rule.** CPU-rendered paginated draft preview and final output share pinned compiler/layout inputs. Debounce, cancel, bounded lazy cache, ignore stale results and retain last valid with stale label. Issued original opens OS viewer V123; draft never reserves number.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Template | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Document language | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Page | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Zoom | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Fit | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Print | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Export | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Snapshot status | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V29-document-preview-light.png) · [Dark](mockups/V29-document-preview-dark.png).

**Light theme**

![V29-document-preview — light](mockups/V29-document-preview-light.png)

**Dark theme**

![V29-document-preview — dark](mockups/V29-document-preview-dark.png)

### V30 — Edit template

**Purpose:** Edit Typst text with variables and diagnostics.  
**Navigation context:** Templates · `code` · **Primary action:** Save version  
**Source mapping:** TPL-09–11; TPL-14–16 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C37, C31, C48, C63.

**Layout.** Versioned template source pane, variable browser, diagnostics and explicit preview/save; narrow uses source/preview tabs, same draft.

**Business and interaction rule.** Advanced Typst source: local file navigation, syntax highlighting, variable reference incl canonical/display/optional/schema, synthetic default; explicit real-record preview, sanitized diagnostics with line/column, external edit reload/conflict; publish immutable new version only after validation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Template name | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Document type | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Language | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Source | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Variables | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Diagnostics | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Preview | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V30-edit-template-light.png) · [Dark](mockups/V30-edit-template-dark.png).

**Light theme**

![V30-edit-template — light](mockups/V30-edit-template-light.png)

**Dark theme**

![V30-edit-template — dark](mockups/V30-edit-template-dark.png)

### V31 — Preferences

**Purpose:** Set personal appearance and usability preferences.  
**Navigation context:** Settings · `settings` · **Primary action:** Done  
**Source mapping:** I18N-01–05; UX-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C18, C26, C34, C50, C55.

**Layout.** Flat labeled settings groups, short descriptions and right-aligned controls. Personal display preference applies immediately; business or authority changes use typed transactional commands and explicit review.

**Business and interaction rule.** Italian default; English independent of formatting and document language; immediate safe preference changes; preserve drafts on restart.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Appearance | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Theme | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Density | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Text scale | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Interface language | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Regional format | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Date format | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Notifications | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Keyboard shortcuts | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V31-preferences-light.png) · [Dark](mockups/V31-preferences-dark.png).

**Light theme**

![V31-preferences — light](mockups/V31-preferences-light.png)

**Dark theme**

![V31-preferences — dark](mockups/V31-preferences-dark.png)

### V32 — Business settings

**Purpose:** Configure business profile and references.  
**Navigation context:** Settings · `settings` · **Primary action:** Save changes  
**Source mapping:** CRM-01; FIN-02–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C18, C26, C34, C50, C55.

**Layout.** Flat labeled settings groups, short descriptions and right-aligned controls. Personal display preference applies immediately; business or authority changes use typed transactional commands and explicit review.

**Business and interaction rule.** Business changes transactional; material accounting defaults never mutate issued records; numbering uniqueness enforced.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Business name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Business address | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| VAT / tax ID | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Base currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Document numbering | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Payment methods | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Taxes | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Discounts / markups | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Countries | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Categories | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V32-business-settings-light.png) · [Dark](mockups/V32-business-settings-dark.png).

**Light theme**

![V32-business-settings — light](mockups/V32-business-settings-light.png)

**Dark theme**

![V32-business-settings — dark](mockups/V32-business-settings-dark.png)

### V33 — Service catalog

**Purpose:** Manage groups, services and units.  
**Navigation context:** Settings · `grid` · **Primary action:** New entry  
**Source mapping:** PRICE-01; OTHER-03–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Tabs Groups / Services / Units / Unit ratios; archive referenced; preserve old values.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Group | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Service | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Language pair | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Default unit | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V33-service-catalog-light.png) · [Dark](mockups/V33-service-catalog-dark.png).

**Light theme**

![V33-service-catalog — light](mockups/V33-service-catalog-light.png)

**Dark theme**

![V33-service-catalog — dark](mockups/V33-service-catalog-dark.png)

### V34 — Edit catalog entry

**Purpose:** Create or edit reference data.  
**Navigation context:** Settings · `form` · **Primary action:** Save entry  
**Source mapping:** PRICE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Only show applicable fields per entry type; positive exact conversion ratio; detect cycles/duplicate names.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Entry type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Parent group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Source language | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Target language | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Conversion ratio | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V34-edit-catalog-entry-light.png) · [Dark](mockups/V34-edit-catalog-entry-dark.png).

**Light theme**

![V34-edit-catalog-entry — light](mockups/V34-edit-catalog-entry-light.png)

**Dark theme**

![V34-edit-catalog-entry — dark](mockups/V34-edit-catalog-entry-dark.png)

### V35 — Workflow and folders

**Purpose:** Show the workflow mode and configure managed storage.  
**Navigation context:** Settings · `settings` · **Primary action:** Review changes  
**Source mapping:** WF-01–03; FILE-01–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10, C15, C26–C27, C29, C34, C50, C55.

**Layout.** Flat labeled settings groups, short descriptions and right-aligned controls. Personal display preference applies immediately; business or authority changes use typed transactional commands and explicit review.

**Business and interaction rule.** The workflow mode is read-only here; “Change mode” (C10) opens V75, the only place it changes. Mixed first-launch default; Project requires membership, Independent blocks new projects/project jobs. All historical records remain visible and billable. Mode changes do not create/reassign/move/delete data. Folder change dry-run separately.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Workflow mode | C29 · read-only | Full-width row, 44–52 pt | Committed mode from backend. |
| Change mode | C10 · secondary button | 36 pt | Opens V75; unsaved folder settings use the dirty guard. |
| Business root | C34 · read-only path + Browse | Full row; browse 36 pt | Relocation is previewed (V76); cancel safe. |
| Client folder pattern | C27 · editable text | Full width | Naming pattern, not a path chooser. |
| Project folder pattern | C27 · editable text | Full width | Naming pattern. |
| Independent job folder pattern | C27 · editable text | Full width | Naming pattern. |
| Incoming / Work / Outgoing | C27 · editable text | Min 160 pt | Folder names; domain validation. |
| Create automatically | C15 · editable checkbox | Min 32 hit target | Explicit boolean. |
| Preview folder changes | C10 · secondary button | 36 pt | Dry run; no filesystem change. |

| English | Italiano |
|---|---|
| Workflow mode | Modalità di lavoro |
| Change mode | Cambia modalità |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V35-workflow-and-folders-light.png) · [Dark](mockups/V35-workflow-and-folders-dark.png).

**Light theme**

![V35-workflow-and-folders — light](mockups/V35-workflow-and-folders-light.png)

**Dark theme**

![V35-workflow-and-folders — dark](mockups/V35-workflow-and-folders-dark.png)

### V36 — Import TO3000

**Purpose:** Stage legacy migration.  
**Navigation context:** Settings · `wizard` · **Primary action:** Choose source  
**Source mapping:** MIG-01–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34, C48, C50, C54, C60, C67.

**Layout.** Numbered stages, current stage and status, main scrollable form, sticky Back/Continue/Cancel where safe. Review results and blockers before activation; no silent overwrite.

**Business and interaction rule.** Read-only source; no live overwrite; staged import and explicit discrepancy approval; preserve deferred payloads and originals; V67–69/V77.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source selection | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Inventory | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Mapping | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Reconciliation | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Activation | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V36-import-to3000-light.png) · [Dark](mockups/V36-import-to3000-dark.png).

**Light theme**

![V36-import-to3000 — light](mockups/V36-import-to3000-light.png)

**Dark theme**

![V36-import-to3000 — dark](mockups/V36-import-to3000-dark.png)

### V37 — Data protection

**Purpose:** Monitor data durability and backup health.  
**Navigation context:** Settings · `backup` · **Primary action:** Back up now  
**Source mapping:** SEC-00; DATA-02–03; BAK-01–12 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34, C48–C50, C54, C59, C65.

**Layout.** Verified status summary, per-destination rows, archive vs database distinction, schedule/retention and restore action. Failure remains visible until resolved.

**Business and interaction rule.** Standard unencrypted SQLite only; archive age encryption default for local and cloud. Automatic 24h after setup; overdue startup retry, stale 48h, retention 14 daily/8 weekly/12 monthly; last verified copy protected. Distinguish local/ciphertext verification from full recovery drill. V124–126.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Active data location | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Database format | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |
| Last verified backup | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |
| Destinations | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Schedule | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Retention | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Archive encryption | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Restore drill | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V37-data-protection-light.png) · [Dark](mockups/V37-data-protection-dark.png).

**Light theme**

![V37-data-protection — light](mockups/V37-data-protection-light.png)

**Dark theme**

![V37-data-protection — dark](mockups/V37-data-protection-dark.png)

### V38 — External access

**Purpose:** GUI-only external authorization, with the MCP provider disclosure.  
**Navigation context:** Settings · `access` · **Primary action:** Done  
**Source mapping:** ACCESS-01–07; AUTH-01–05; CAP-01–04; MCP-04–06 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C16, C29, C43, C50–C51, C55, C57–C58, C65.

**Layout.** Independent side-by-side CLI and MCP groups; stack on narrow screen. Current effective mode and plain-language consequences; one confirmation on increase; no encryption/service UI. The disclosure sits directly below the MCP radio group, before any confirmation, and wraps.

**Business and interaction rule.** GUI-only independent Disabled/Read-only/Read & write. Confirm increase, restriction acknowledged only after commit; show pending/failure. CLI permits authorized external export/backup, MCP does not; MCP never definitive financial/destructive/maintenance actions. No attachment contents; external client may transmit authorized data; same-user filesystem access not isolated. V108. The disclosure is shown in every MCP mode including Disabled.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| CLI access mode | C57 · editable radio group | Full-width group | Three exclusive modes; current vs pending distinct. |
| MCP access mode | C57 · editable radio group | Full-width group | Same; described by the disclosure. |
| MCP provider disclosure | C29 · read-only helper text | Below MCP group | Always visible; nothing to acknowledge. |
| Effective policy | C58 · read-only summary | 48 banner + detail | Backend snapshot. |
| Active session status | C43 · read-only status | Min 100 pt | Unknown is distinct from success. |
| Authorization scope | C29 · read-only | Full-width row, 44–52 pt | Backend value. |
| Database protection | C29 · read-only | Full-width row, 44–52 pt | Unencrypted SQLite; no encryption control. |

| English | Italiano |
|---|---|
| WordLedger does not automatically send data to AI providers. Your MCP client may send the results it receives from WordLedger to its provider. | WordLedger non invia automaticamente dati ai fornitori di IA. Il tuo client MCP può inviare al proprio fornitore i risultati che riceve da WordLedger. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change. The radio group exposes the disclosure as its accessible description.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V38-external-access-light.png) · [Dark](mockups/V38-external-access-dark.png).

**Light theme**

![V38-external-access — light](mockups/V38-external-access-light.png)

**Dark theme**

![V38-external-access — dark](mockups/V38-external-access-dark.png)

### V39 — Find records

**Purpose:** Search across supported entities.  
**Navigation context:** Search · `grid` · **Primary action:** Search  
**Source mapping:** UX-05; OTHER-06–09; OTHER-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Search structured records, notes, Work Notes and Markdown article text; no attachment contents/OCR. Scope/filter and record jump preserve drafts.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Type | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Record | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Matching field | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V39-find-records-light.png) · [Dark](mockups/V39-find-records-dark.png).

**Light theme**

![V39-find-records — light](mockups/V39-find-records-light.png)

**Dark theme**

![V39-find-records — dark](mockups/V39-find-records-dark.png)

### V40 — Filter jobs

**Purpose:** Build compound filters.  
**Navigation context:** Jobs · `filter` · **Primary action:** Apply filters  
**Source mapping:** UX-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C24–C25, C31, C52.

**Layout.** Typed field/operator/value rows, match-all/any grouping, saved name and apply/reset/cancel. Preserve active list until Apply.

**Business and interaction rule.** Typed operators and values; preserve working set until Apply; reset and save preset; show active chips and count.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Match all / any | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Field | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Operator | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Value | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Saved filter name | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V40-filter-jobs-light.png) · [Dark](mockups/V40-filter-jobs-dark.png).

**Light theme**

![V40-filter-jobs — light](mockups/V40-filter-jobs-light.png)

**Dark theme**

![V40-filter-jobs — dark](mockups/V40-filter-jobs-dark.png)

### V41 — Choose client rate

**Purpose:** Pick an applicable rate explicitly.  
**Navigation context:** Jobs · `grid` · **Primary action:** Apply rate  
**Source mapping:** PRICE-01; UX-02–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Show client-specific match and general fallback, selection preview; incompatible currency/unit disabled with reason; no implicit repricing.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Service | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Unit | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Rate | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Source | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V41-choose-client-rate-light.png) · [Dark](mockups/V41-choose-client-rate-dark.png).

**Light theme**

![V41-choose-client-rate — light](mockups/V41-choose-client-rate-light.png)

**Dark theme**

![V41-choose-client-rate — dark](mockups/V41-choose-client-rate-dark.png)

### V42 — No matching jobs

**Purpose:** Explain filtered empty state.  
**Navigation context:** Jobs · `state` · **Primary action:** Clear filters  
**Source mapping:** UX-04–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C47, C49–C50, C74.

**Layout.** Local content state, short explanation, one eligible next action, retained context/filters. Persistent errors use a banner where needed; never present error as success-empty.

**Business and interaction rule.** Retain filters and search; clear them explicitly; different from new empty database.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| No matching jobs | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Try a different search or clear the current filters. | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V42-no-matching-jobs-light.png) · [Dark](mockups/V42-no-matching-jobs-dark.png).

**Light theme**

![V42-no-matching-jobs — light](mockups/V42-no-matching-jobs-light.png)

**Dark theme**

![V42-no-matching-jobs — dark](mockups/V42-no-matching-jobs-dark.png)

### V43 — Unsaved changes

**Purpose:** Guard dirty navigation.  
**Navigation context:** Jobs · `dialog` · **Primary action:** Save changes  
**Source mapping:** UX-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C51–C52, C12, C30.

**Layout.** Centered 480–600pt modal over parent context; focus trapped; consequence, safe Cancel and explicitly labeled action. No nested modal; underlying controls inactive.

**Business and interaction rule.** Safe default Keep editing; Save commits then navigates on success; Discard requires deliberate selection; preserve draft on failed save.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Save changes before leaving? | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Your edits to J-1042 have not been saved. | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Keep editing | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Discard changes | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V43-unsaved-changes-light.png) · [Dark](mockups/V43-unsaved-changes-dark.png).

**Light theme**

![V43-unsaved-changes — light](mockups/V43-unsaved-changes-light.png)

**Dark theme**

![V43-unsaved-changes — dark](mockups/V43-unsaved-changes-dark.png)

### V44 — Overview

**Purpose:** Daily operational dashboard.  
**Navigation context:** Overview · `dashboard` · **Primary action:** New job  
**Source mapping:** OTHER-12; FIN-06–11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C44–C45, C38, C43, C73.

**Layout.** Two to four scoped KPI metrics, deadline list and receivables list, links to exact filters. Reflow cards to 2/1 columns.

**Business and interaction rule.** Predefined due jobs, invoices, projects, realized and potential FX widgets; visibility/order configurable V131; separate turnover, gross cash, refunds, fees and FX. No custom designer.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Due today | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Due this week | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Overdue invoices | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Unbilled work | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Upcoming deadlines | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Outstanding invoices | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V44-overview-light.png) · [Dark](mockups/V44-overview-dark.png).

**Light theme**

![V44-overview — light](mockups/V44-overview-light.png)

**Dark theme**

![V44-overview — dark](mockups/V44-overview-dark.png)

### V45 — Calendar

**Purpose:** Review local job/project schedule.  
**Navigation context:** Calendar · `calendar` · **Primary action:** Today  
**Source mapping:** OTHER-17 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C20, C43, C46, C68.

**Layout.** Header period controls, mode switch, timezone and filters, calendar/timeline and accessible agenda. At narrow widths prioritize agenda; no drag-only operations.

**Business and interaction rule.** Event opens detail; accessible agenda equivalent; day/week/month/timeline; no remote Google sync; explicit deadline reminders.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Day | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Week | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Month | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Timeline | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Client filter | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Status filter | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |
| Time zone | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Agenda | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V45-calendar-light.png) · [Dark](mockups/V45-calendar-dark.png).

**Light theme**

![V45-calendar — light](mockups/V45-calendar-light.png)

**Dark theme**

![V45-calendar — dark](mockups/V45-calendar-dark.png)

### V46 — CAT analysis

**Scope:** deferred; preserve legacy payload where applicable. **Reference:** CAT (§11). No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes. No production mockup, placeholder menu or active control.

### V47 — Count files

**Scope:** deferred; preserve legacy payload where applicable. **Reference:** COUNT (§11). No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes. No production mockup, placeholder menu or active control.

### V48 — Custom fields

**Scope:** deferred; preserve legacy payload where applicable. **Reference:** CUSTOM (§11). No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes. No production mockup, placeholder menu or active control.

### V49 — Custom reports

**Scope:** deferred; preserve legacy payload where applicable. **Reference:** REP (§11). No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes. No production mockup, placeholder menu or active control.

### V50 — Custom query

**Scope:** deferred; preserve legacy payload where applicable. **Reference:** REP (§11). No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes. No production mockup, placeholder menu or active control.

### V51 — Expenses

**Purpose:** Record business costs.  
**Navigation context:** Expenses · `grid` · **Primary action:** New expense  
**Source mapping:** FIN-04–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Expense amount and currency explicit; supporting documents linked; cash/invoice adjustments not silently conflated.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Date | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Description | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Category | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Amount | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Attachment | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V51-expenses-light.png) · [Dark](mockups/V51-expenses-dark.png).

**Light theme**

![V51-expenses — light](mockups/V51-expenses-light.png)

**Dark theme**

![V51-expenses — dark](mockups/V51-expenses-dark.png)

### V52 — Prospects

**Purpose:** Maintain potential clients.  
**Navigation context:** Clients · `grid` · **Primary action:** New prospect  
**Source mapping:** CRM-01; OTHER-01/02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Convert retaining identity/history via review V78; marketing notes and follow-ups; no built-in mail.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Code | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Company | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Country | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Contact | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Stage | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Next follow-up | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V52-prospects-light.png) · [Dark](mockups/V52-prospects-dark.png).

**Light theme**

![V52-prospects — light](mockups/V52-prospects-light.png)

**Dark theme**

![V52-prospects — dark](mockups/V52-prospects-dark.png)

### V53 — Client account

**Purpose:** Reconcile account activity.  
**Navigation context:** Clients · `account` · **Primary action:** Export statement  
**Source mapping:** FIN-03–11; OTHER-19 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C32, C38–C45, C61, C73.

**Layout.** Scoped totals with explicit currency basis, account activity grid, link to original records and CSV export. Separate cash/non-cash.

**Business and interaction rule.** Show native balances and explicit base amounts, gross receipts/refunds, bank fees, non-cash, realized/potential FX separate. Print authoritative account statement V132; no mixed-currency sums.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Invoices | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Credit notes | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Payments | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Refunds | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Adjustments | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Outstanding | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V53-client-account-light.png) · [Dark](mockups/V53-client-account-dark.png).

**Light theme**

![V53-client-account — light](mockups/V53-client-account-light.png)

**Dark theme**

![V53-client-account — dark](mockups/V53-client-account-dark.png)

### V54 — Choose columns

**Purpose:** Customize grid columns.  
**Navigation context:** Jobs · `columns` · **Primary action:** Apply columns  
**Source mapping:** UX-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C39, C52, C71.

**Layout.** Visible/available column lists, selection, reorder buttons and reset; persist per grid profile; close cancels draft preferences if not applied.

**Business and interaction rule.** Stable column IDs; keyboard reorder alternative; persist per view/profile; essential identifying column cannot be hidden if no alternate.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Visible columns | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Available columns | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Move up | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Move down | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Reset defaults | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V54-choose-columns-light.png) · [Dark](mockups/V54-choose-columns-dark.png).

**Light theme**

![V54-choose-columns — light](mockups/V54-choose-columns-light.png)

**Dark theme**

![V54-choose-columns — dark](mockups/V54-choose-columns-dark.png)

### V55 — Welcome to WordLedger

**Purpose:** First-run entry.  
**Navigation context:** Overview · `welcome` · **Primary action:** Create business  
**Source mapping:** EXCL-MULTIBUSINESS; WF-01; I18N-01; BAK-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C11, C34, C47, C54.

**Layout.** Single initial entry screen with create/import/restore choices and Italian-default language selection. No existing profile mutation without review.

**Business and interaction rule.** One active business only; fresh create/import/restore, never a business selector. Italian default, Mixed default. Route to backup onboarding V124; deferral persistent warning.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Create a new business | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Import TO3000 data | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Restore a backup | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Interface language | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V55-welcome-to-wordledger-light.png) · [Dark](mockups/V55-welcome-to-wordledger-dark.png).

**Light theme**

![V55-welcome-to-wordledger — light](mockups/V55-welcome-to-wordledger-light.png)

**Dark theme**

![V55-welcome-to-wordledger — dark](mockups/V55-welcome-to-wordledger-dark.png)

### V56 — Export records

**Purpose:** Export grid data.  
**Navigation context:** Jobs · `form` · **Primary action:** Export  
**Source mapping:** OTHER-18; CAP-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** CSV, JSON and XLSX exports with applicable filters, type/currency/locale semantics. Select external destination; no arbitrary MCP export; V134.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Scope | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Format | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Selected rows / all matches | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Columns | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Delimiter | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Encoding | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Destination | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V56-export-records-light.png) · [Dark](mockups/V56-export-records-dark.png).

**Light theme**

![V56-export-records — light](mockups/V56-export-records-light.png)

**Dark theme**

![V56-export-records — dark](mockups/V56-export-records-dark.png)

### V57 — New client

**Purpose:** Create company and business defaults.  
**Navigation context:** Clients · `form` · **Primary action:** Create client  
**Source mapping:** CRM-01; PRICE-01; FIN-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Reuse V07 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Validate unique code and typed money/locale; changes affect new records only; archive referenced client rather than cascade delete.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Company name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Client code | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Street address 1 | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Street address 2 | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| City | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Region | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Postal code | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Country | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| VAT / tax ID | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Website | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Email | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Phone | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Document locale | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Payment terms | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Minimum fee | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Invoice threshold | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Invoice period | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Category | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V57-new-client-light.png) · [Dark](mockups/V57-new-client-dark.png).

**Light theme**

![V57-new-client — light](mockups/V57-new-client-light.png)

**Dark theme**

![V57-new-client — dark](mockups/V57-new-client-dark.png)

### V58 — New contact

**Purpose:** Maintain contact details.  
**Navigation context:** Clients · `form` · **Primary action:** Create contact  
**Source mapping:** CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Reuse V09 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Client association required; email syntax warning without altering imported content; archive when referenced.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Salutation | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Full name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Title / role | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Email | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Alternate email | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Phone | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Alternate phone | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V58-new-contact-light.png) · [Dark](mockups/V58-new-contact-dark.png).

**Light theme**

![V58-new-contact — light](mockups/V58-new-contact-light.png)

**Dark theme**

![V58-new-contact — dark](mockups/V58-new-contact-dark.png)

### V59 — New price

**Purpose:** Create a price entry.  
**Navigation context:** Prices · `form` · **Primary action:** Create price  
**Source mapping:** PRICE-01; FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Reuse V11 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Typed exact rate, unit and currency; prevent ambiguous duplicate active key; archive rather than modify history.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Scope | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Effective date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V59-new-price-light.png) · [Dark](mockups/V59-new-price-dark.png).

**Light theme**

![V59-new-price — light](mockups/V59-new-price-light.png)

**Dark theme**

![V59-new-price — dark](mockups/V59-new-price-dark.png)

### V60 — New project

**Purpose:** Create project metadata.  
**Navigation context:** Projects · `form` · **Primary action:** Create project  
**Source mapping:** WF-01–02; FILE-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Reuse V14 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Require client; protect ownership when jobs exist; dates validated; changes to folder naming previewed.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Project name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Project code | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Contact / PM | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Start | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Completed | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Special status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Description | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V60-new-project-light.png) · [Dark](mockups/V60-new-project-dark.png).

**Light theme**

![V60-new-project — light](mockups/V60-new-project-light.png)

**Dark theme**

![V60-new-project — dark](mockups/V60-new-project-dark.png)

### V61 — New quote

**Purpose:** Create quotation and its draft jobs.  
**Navigation context:** Quotes · `lines` · **Primary action:** Create quote  
**Source mapping:** WF-02; PRICE-01; FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C22, C26–C33, C61–C63, C51.

**Layout.** Context form above line or allocation grid; ordered authoritative breakdown and notes; sticky review/commit actions. Show excluded items and reason. Child item editor returns to the same parent draft.

**Business and interaction rule.** Reuse V16 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Add/edit/remove lines V17/V62; totals domain-derived; accepted conversion retains agreed values, requires explicit review V74.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Quote name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Sent date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Estimated start | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Deadline | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Request | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Answer | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Draft jobs | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |
| Tax / discount components | C33 / C61 | Full width virtual list | Typed lines and amount breakdown; explicitly add/remove, eligibility and limits domain-validated. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V61-new-quote-light.png) · [Dark](mockups/V61-new-quote-dark.png).

**Light theme**

![V61-new-quote — light](mockups/V61-new-quote-light.png)

**Dark theme**

![V61-new-quote — dark](mockups/V61-new-quote-dark.png)

### V62 — New quote item

**Purpose:** Create one quotation line.  
**Navigation context:** Quotes · `form` · **Primary action:** Add item  
**Source mapping:** WF-02; PRICE-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Reuse V17 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Same pricing components as job, no completion/invoice status; parent quote draft only, cancel leaves original unchanged.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Job name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Service group | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Service / language pair | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Fee type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Volume | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Unit | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V62-new-quote-item-light.png) · [Dark](mockups/V62-new-quote-item-dark.png).

**Light theme**

![V62-new-quote-item — light](mockups/V62-new-quote-item-light.png)

**Dark theme**

![V62-new-quote-item — dark](mockups/V62-new-quote-item-dark.png)

### V63 — Review invoice

**Purpose:** Confirm a financially consequential operation.  
**Navigation context:** Invoices · `review` · **Primary action:** Issue invoice  
**Source mapping:** FIN-01–04; TPL-12–13; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Review exact invoice totals/eligibility; V104 issuance review, V121/V122 format exception, V123 archived output. No preview numbering; immutable issuance journal, retry idempotency.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Invoice number preview | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Issue date | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Jobs | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Taxes / discounts | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Total | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Due date | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V63-review-invoice-light.png) · [Dark](mockups/V63-review-invoice-dark.png).

**Light theme**

![V63-review-invoice — light](mockups/V63-review-invoice-light.png)

**Dark theme**

![V63-review-invoice — dark](mockups/V63-review-invoice-dark.png)

### V64 — Review payment

**Purpose:** Confirm a financially consequential operation.  
**Navigation context:** Payments · `review` · **Primary action:** Record payment  
**Source mapping:** FIN-03; FIN-06–07; FIN-09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Confirm actual receipt and exact per-side native allocation, gross/net/fee, historical and actual FX with realized gain/loss, unallocated residual and non-cash distinction. No guessed amounts.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Actual received amount | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Allocated | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Unallocated | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Received date | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Reference | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V64-review-payment-light.png) · [Dark](mockups/V64-review-payment-dark.png).

**Light theme**

![V64-review-payment — light](mockups/V64-review-payment-light.png)

**Dark theme**

![V64-review-payment — dark](mockups/V64-review-payment-dark.png)

### V65 — Review credit note

**Purpose:** Confirm a financially consequential operation.  
**Navigation context:** Credit notes · `review` · **Primary action:** Issue credit note  
**Source mapping:** FIN-07–08; TPL-12; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Confirm historical rate and split between receivable reduction and refundable credit; no realized FX on credit issue; PDF/A default or explicit ordinary PDF; immutable snapshot.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Original invoice | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Credit amount | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Remaining creditable | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Tax basis | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Reason | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V65-review-credit-note-light.png) · [Dark](mockups/V65-review-credit-note-dark.png).

**Light theme**

![V65-review-credit-note — light](mockups/V65-review-credit-note-light.png)

**Dark theme**

![V65-review-credit-note — dark](mockups/V65-review-credit-note-dark.png)

### V66 — Review refund

**Purpose:** Confirm a financially consequential operation.  
**Navigation context:** Refunds · `review` · **Primary action:** Record refund  
**Source mapping:** FIN-03; FIN-07–09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Review actual gross refund, fee, net outflow, historical refundable credit, actual FX and both native allocations; enforce remaining credit; no duplicate refund.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Actual refund | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Allocated | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Unallocated | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Credit notes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V66-review-refund-light.png) · [Dark](mockups/V66-review-refund-dark.png).

**Light theme**

![V66-review-refund — light](mockups/V66-review-refund-light.png)

**Dark theme**

![V66-review-refund — dark](mockups/V66-review-refund-dark.png)

### V67 — Import source

**Purpose:** Select and inspect migration input.  
**Navigation context:** Settings · `wizard` · **Primary action:** Inspect source  
**Source mapping:** MIG-01–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34, C48, C50, C54, C60, C67.

**Layout.** Numbered stages, current stage and status, main scrollable form, sticky Back/Continue/Cancel where safe. Review results and blockers before activation; no silent overwrite.

**Business and interaction rule.** Do not parse MDF/BAK as SQLite; source unchanged; show available adapters and source validation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| CSV directory / export | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Source database copy | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Business folder | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Templates | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Encoding | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Source checksum | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V67-import-source-light.png) · [Dark](mockups/V67-import-source-dark.png).

**Light theme**

![V67-import-source — light](mockups/V67-import-source-light.png)

**Dark theme**

![V67-import-source — dark](mockups/V67-import-source-dark.png)

### V68 — Map import fields

**Purpose:** Map and preview data.  
**Navigation context:** Settings · `mapping` · **Primary action:** Preview import  
**Source mapping:** MIG-02–03; OTHER-15 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** Explicit null, locale, encoding and key mapping; archive unknown fields; validate duplicate handling.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source field | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Destination field | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Transform | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Sample | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Result | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Preserve unmapped | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V68-map-import-fields-light.png) · [Dark](mockups/V68-map-import-fields-dark.png).

**Light theme**

![V68-map-import-fields — light](mockups/V68-map-import-fields-light.png)

**Dark theme**

![V68-map-import-fields — dark](mockups/V68-map-import-fields-dark.png)

### V69 — Import result

**Purpose:** Review staging import outcome.  
**Navigation context:** Settings · `review` · **Primary action:** Review reconciliation  
**Source mapping:** MIG-02–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Never claim activation on staging success; unresolved discrepancies block activation, export report and retry safely.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Imported | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Preserved | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Warnings | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Skipped | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Error report | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Staging profile | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Source untouched | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V69-import-result-light.png) · [Dark](mockups/V69-import-result-dark.png).

**Light theme**

![V69-import-result — light](mockups/V69-import-result-light.png)

**Dark theme**

![V69-import-result — dark](mockups/V69-import-result-dark.png)

### V70 — Restore backup

**Purpose:** Restore verified data safely.  
**Navigation context:** Settings · `wizard` (also from V55 and V139) · **Primary action:** Verify archive  
**Source mapping:** DATA-01; DATA-03; BAK-10–12; EXCL-MULTIBUSINESS; PROP-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C29, C34, C43, C48, C50, C54, C60, C92.

**Layout.** Numbered stages, current stage and status, main scrollable form, sticky Back/Continue/Cancel where safe. Review results and blockers before activation; no silent overwrite. Stages: choose archive → supply recovery secret if encrypted → verify → review → activate.

**Business and interaction rule.** Verify archive, isolated staged restore, pre-operation verified backup if active dataset exists (V126), reconcile and exclusively activate replacement; prior copy recovery only, no profile switch. Imported policy and proposals inert. The only target is the current business, staged first; there is no destination-profile chooser. An archive with a newer schema fails verification and cannot be activated. When the current database cannot be opened, V139's restore rule applies [ASSUMED, OD-11].

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Archive | C34 · editable path | Full row; browse 36 pt | Choosing another archive resets results and clears the secret. |
| Protection (age recipient, passphrase, none) | C29 · read-only | Full-width row, 44–52 pt | Detected by backend. |
| Identity file or passphrase | C92 · editable secret | 36 pt control | Only when encrypted [ASSUMED, OD-7]. |
| Restore target | C29 · read-only | Full-width row, 44–52 pt | Current business, staged first. |
| Manifest | C43 · read-only status | Full-width row, 44–52 pt | Not run / passed / failed. |
| Integrity | C43 · read-only status | Full-width row, 44–52 pt | Ciphertext/hash integrity only. |
| Decryption | C43 · read-only status | Full-width row, 44–52 pt | Separate from integrity; “Not required” when unencrypted. |
| Schema compatibility | C43 · read-only status | Full-width row, 44–52 pt | Newer schema is a blocker. |
| Data reconciliation | C43 · read-only status | Full-width row, 44–52 pt | Discrepancies listed (C60). |
| Retained previous copy | C29 · read-only | Full-width row, 44–52 pt | Recovery copy; never a selectable business. |
| Activation status | C43 · read-only status | Full-width row, 44–52 pt | Success only after backend confirms. |

**Actions.** Before review: Cancel (default) / Verify archive. After review: Cancel (default) / Activate replacement. Enter never triggers activation.

| English | Italiano |
|---|---|
| Cancel | Annulla |
| Verify archive | Verifica archivio |
| Activate replacement | Attiva la sostituzione |
| Current business, staged first | Attività corrente, prima in area temporanea |
| This backup was saved by a newer version of WordLedger and cannot be restored by this version. | Questo backup è stato salvato da una versione più recente di WordLedger e non può essere ripristinato con questa versione. |
| Protection | Protezione |
| Restore target | Destinazione del ripristino |
| Decryption | Decifratura |
| Schema compatibility | Compatibilità dello schema |
| Retained previous copy | Copia precedente conservata |
| Activation status | Stato dell'attivazione |
| Not run / Passed / Failed / Not required | Non eseguita / Superata / Non superata / Non necessaria |

**States and acceptance.** Choose, secret required, verifying, verification failed (archive kept, secret field focused, active data unchanged), blocked (V126), review, activating, activated, failed with verified current state. Cancellation only before the commit boundary.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V70-restore-backup-light.png) · [Dark](mockups/V70-restore-backup-dark.png).

**Light theme**

![V70-restore-backup — light](mockups/V70-restore-backup-light.png)

**Dark theme**

![V70-restore-backup — dark](mockups/V70-restore-backup-dark.png)

### V71 — Could not load jobs

**Purpose:** Recover from failed loading.  
**Navigation context:** Jobs · `state` · **Primary action:** Retry  
**Source mapping:** UX-04; DATA-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C47, C49–C50, C74.

**Layout.** Local content state, short explanation, one eligible next action, retained context/filters. Persistent errors use a banner where needed; never present error as success-empty.

**Business and interaction rule.** No silent empty grid; retain filters/selection; actionable safe diagnostic, retry.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Could not load jobs | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| The database is temporarily unavailable. Your changes are safe. | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V71-could-not-load-jobs-light.png) · [Dark](mockups/V71-could-not-load-jobs-dark.png).

**Light theme**

![V71-could-not-load-jobs — light](mockups/V71-could-not-load-jobs-light.png)

**Dark theme**

![V71-could-not-load-jobs — dark](mockups/V71-could-not-load-jobs-dark.png)

### V72 — Loading jobs

**Purpose:** Communicate pending query.  
**Navigation context:** Jobs · `loading` · **Primary action:** Cancel  
**Source mapping:** UX-04–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C48, C70.

**Layout.** Label operation and indeterminate/measured progress. Preserve safe prior content on refresh, cancel if supported. No invented percentages.

**Business and interaction rule.** Indeterminate progress unless measured; retain safe previous rows on refresh; cancel or discard stale requests.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Loading jobs | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Fetching matching records… | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V72-loading-jobs-light.png) · [Dark](mockups/V72-loading-jobs-dark.png).

**Light theme**

![V72-loading-jobs — light](mockups/V72-loading-jobs-light.png)

**Dark theme**

![V72-loading-jobs — dark](mockups/V72-loading-jobs-dark.png)

### V73 — Job changed elsewhere

**Purpose:** Resolve concurrent revision conflicts.  
**Navigation context:** Jobs · `conflict` · **Primary action:** Review changes  
**Source mapping:** UX-04; DATA-01; v0.9 delta (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C53, C38, C31, C50.

**Layout.** Warning banner and comparison table with per-field resolution; retain both copies and explicit revalidate/retry.

**Business and interaction rule.** Compare only changed fields, keep draft, choose values, reload/revalidate; never force overwrite silently.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Field | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Your draft | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Current saved value | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Resolution | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V73-job-changed-elsewhere-light.png) · [Dark](mockups/V73-job-changed-elsewhere-dark.png).

**Light theme**

![V73-job-changed-elsewhere — light](mockups/V73-job-changed-elsewhere-light.png)

**Dark theme**

![V73-job-changed-elsewhere — dark](mockups/V73-job-changed-elsewhere-dark.png)

### V74 — Convert accepted quote

**Purpose:** Preview quote conversion.  
**Navigation context:** Quotes · `review` · **Primary action:** Create jobs  
**Source mapping:** WF-01–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Project: project + jobs only; Independent: independent jobs only; Mixed: user chooses either. Explicit preview, immutable agreed values, origin links and idempotent conversion. No duplicate conversion.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Quote | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Workflow mode | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Target project | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Draft jobs | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Agreed amount | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Existing conversion | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V74-convert-accepted-quote-light.png) · [Dark](mockups/V74-convert-accepted-quote-dark.png).

**Light theme**

![V74-convert-accepted-quote — light](mockups/V74-convert-accepted-quote-light.png)

**Dark theme**

![V74-convert-accepted-quote — dark](mockups/V74-convert-accepted-quote-dark.png)

### V75 — Change workflow mode

**Purpose:** Choose a workflow mode and preview what it changes.  
**Navigation context:** Settings · `review` · **Primary action:** Apply mode  
**Source mapping:** WF-01–03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C29, C31, C48, C50, C81.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview. Single column, max 1200 pt: current mode, mode radio group, consequences, commit bar.

**Business and interaction rule.** Project / Independent / Mixed (default). Preserve all historical relationships, folders and billing; mode only governs creation/presentation. No implicit default-project creation or relocation. The new mode starts at the current one; Apply mode stays unavailable until it differs. An open job draft that no longer fits keeps its input and is validated on save.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Current mode | C29 · read-only | Full-width row, 44–52 pt | Committed backend value. |
| New mode | C81 · editable radio group | 3 rows, 44 pt each | The only editable control. |
| New jobs | C29 · read-only | Full-width row, 44–52 pt | Consequence of the selection. |
| New projects | C29 · read-only | Full-width row, 44–52 pt | Consequence of the selection. |
| Existing projects and jobs | C29 · read-only | Full-width row, 44–52 pt | Backend counts. |
| Records and folders changed | C29 · read-only | Full-width row, 44–52 pt | “None”. |

**Actions.** Cancel (default) / Apply mode.

| English | Italiano |
|---|---|
| Current mode | Modalità attuale |
| New mode | Nuova modalità |
| Project / Independent / Mixed (default) | Progetto / Indipendente / Mista (predefinita) |
| New jobs | Nuovi incarichi |
| New projects | Nuovi progetti |
| New jobs must belong to a client project. | I nuovi incarichi devono appartenere a un progetto del cliente. |
| New jobs go directly under a client. | I nuovi incarichi sono associati direttamente al cliente. |
| New jobs can belong to a project or go directly under a client. | I nuovi incarichi possono appartenere a un progetto o essere associati direttamente al cliente. |
| You can create new projects. | Puoi creare nuovi progetti. |
| New projects and project jobs cannot be created. | Non si possono creare nuovi progetti né incarichi di progetto. |
| Existing projects and jobs | Progetti e incarichi esistenti |
| Projects: {projects}. Jobs: {jobs}. All remain visible; eligible jobs remain billable. | Progetti: {projects}. Incarichi: {jobs}. Restano tutti visibili; gli incarichi idonei restano fatturabili. |
| Records and folders changed: none | Record e cartelle modificati: nessuno |
| No existing record or folder will be created, moved, reassigned or deleted. | Nessun record o cartella esistente sarà creato, spostato, riassegnato o eliminato. |
| Record counts are not available. The mode cannot be applied. | Il conteggio dei record non è disponibile. Non è possibile applicare la modalità. |
| The mode was not changed. | La modalità non è stata modificata. |
| The mode was changed elsewhere. Review the current mode. | La modalità è stata modificata altrove. Controlla la modalità attuale. |
| Apply mode | Applica modalità |
| Cancel | Annulla |

**States and acceptance.** Loading; counts unavailable (Apply unavailable); ready; pending; failed (current mode shown unchanged); changed elsewhere (reload, keep selection); applied. Arrows move in the radio group; consequence rows are announced once without taking focus.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V75-change-workflow-mode-light.png) · [Dark](mockups/V75-change-workflow-mode-dark.png).

**Light theme**

![V75-change-workflow-mode — light](mockups/V75-change-workflow-mode-light.png)

**Dark theme**

![V75-change-workflow-mode — dark](mockups/V75-change-workflow-mode-dark.png)

### V76 — Relocate managed folders

**Purpose:** Review journaled relocation or bulk rename.  
**Navigation context:** Settings · `mapping` · **Primary action:** Start relocation  
**Source mapping:** FILE-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** Block invalid paths, symlink escape, collisions; preserve source until verified; recover interrupted operation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Current path | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Proposed path | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Action | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Collision / validation | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Rollback status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V76-relocate-managed-folders-light.png) · [Dark](mockups/V76-relocate-managed-folders-dark.png).

**Light theme**

![V76-relocate-managed-folders — light](mockups/V76-relocate-managed-folders-light.png)

**Dark theme**

![V76-relocate-managed-folders — dark](mockups/V76-relocate-managed-folders-dark.png)

### V77 — Migration reconciliation

**Purpose:** Reconcile staged profile before activation.  
**Navigation context:** Settings · `mapping` · **Primary action:** Approve and activate  
**Source mapping:** MIG-01–03; FIN-06–11; BAK-12 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** Reconcile source counts, IDs, financial totals, independent rates, both native/base allocations, FX/fee evidence, hashes and unknown payloads; incomplete values marked unavailable, owner discrepancy signoff; pre-operation backup V126. Each entity row also shows the backend count of needs-review values [ASSUMED, OD-4] before approval. The count is information, not by itself a blocker; blockers remain those the backend reports.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Entity | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Source count | C40 · read-only number | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Imported count | C40 · read-only number | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Difference | C40 · read-only number | 112–144 pt; right | Exact value with ISO currency; null distinct from zero. |
| Needs review | C40 · read-only number | 112–144 pt; right | Count per entity; “Not available” if not computed. |
| Reconciliation status | C43 · read-only status | 116–136 pt; left | Explicit status text. |

| English | Italiano |
|---|---|
| Needs review | Da verificare |
| Approve and activate | Approva e attiva |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V77-migration-reconciliation-light.png) · [Dark](mockups/V77-migration-reconciliation-dark.png).

**Light theme**

![V77-migration-reconciliation — light](mockups/V77-migration-reconciliation-light.png)

**Dark theme**

![V77-migration-reconciliation — dark](mockups/V77-migration-reconciliation-dark.png)

### V78 — Convert prospect

**Purpose:** Convert prospect without losing history.  
**Navigation context:** Clients · `review` · **Primary action:** Convert to client  
**Source mapping:** CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31–C32, C51, C60–C62.

**Layout.** Focused review surface: subject/context, exact effect, blockers and explicit consequence-specific primary action. Cancel is safe; no commit during preview.

**Business and interaction rule.** Keep identity and linked history; no duplicate active client; show any merge concern separately.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Prospect | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Target client identity | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Contacts | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Quotes | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| History | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |
| Follow-ups | C29 / C32 | Read-only; wrap or right-align amount | Authoritative backend value. Explain absent/locked state, no fake disabled field; link related record if applicable. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V78-convert-prospect-light.png) · [Dark](mockups/V78-convert-prospect-dark.png).

**Light theme**

![V78-convert-prospect — light](mockups/V78-convert-prospect-light.png)

**Dark theme**

![V78-convert-prospect — dark](mockups/V78-convert-prospect-dark.png)

### V79 — Batch invoicing

**Purpose:** Dry-run mass invoicing.  
**Navigation context:** Invoices · `mapping` · **Primary action:** Review batch  
**Source mapping:** FIN-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** Group by client/currency; review exact eligibility and IDs; transactional policy; retry without duplicate issuance.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Eligible jobs | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Excluded jobs | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Estimated total | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Reason | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V79-batch-invoicing-light.png) · [Dark](mockups/V79-batch-invoicing-dark.png).

**Light theme**

![V79-batch-invoicing — light](mockups/V79-batch-invoicing-light.png)

**Dark theme**

![V79-batch-invoicing — dark](mockups/V79-batch-invoicing-dark.png)

### V80 — Batch payments

**Purpose:** Preview actual receipts and batch allocations.  
**Navigation context:** Payments · `mapping` · **Primary action:** Review batch  
**Source mapping:** FIN-03; FIN-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** No automatic cash recognition; input actual amounts, show exclusion reasons, confirm and reconcile results.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Invoice | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Received amount | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Allocation | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Remaining | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Eligibility | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V80-batch-payments-light.png) · [Dark](mockups/V80-batch-payments-dark.png).

**Light theme**

![V80-batch-payments — light](mockups/V80-batch-payments-light.png)

**Dark theme**

![V80-batch-payments — dark](mockups/V80-batch-payments-dark.png)

### V81 — New expense

**Purpose:** Create or edit a business expense.  
**Navigation context:** Expenses · `form` · **Primary action:** Save expense  
**Source mapping:** FIN-04–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Exact amount/scale; explicit currency and FX; choose file with safe association; no duplicate attachment overwrite.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Description | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Category | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Amount | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Exchange rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Supporting file | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V81-new-expense-light.png) · [Dark](mockups/V81-new-expense-dark.png).

**Light theme**

![V81-new-expense — light](mockups/V81-new-expense-light.png)

**Dark theme**

![V81-new-expense — dark](mockups/V81-new-expense-dark.png)

### V82 — Knowledgebase

**Purpose:** Find and edit local knowledge articles.  
**Navigation context:** Knowledgebase · `knowledge` · **Primary action:** New article  
**Source mapping:** OTHER-13; OTHER-20; FILE-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C28, C35, C69.

**Layout.** Topic navigation, article view/editor and associated files; narrow stacks topic drawer and content; safe Markdown preview.

**Business and interaction rule.** Hierarchical Markdown categories/articles under Business root; article text indexed, attachments metadata only; external edit conflict V136; retain formatting, safe file association.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Topic tree | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Article title | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Markdown content | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Associated files | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Modified | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V82-knowledgebase-light.png) · [Dark](mockups/V82-knowledgebase-dark.png).

**Light theme**

![V82-knowledgebase — light](mockups/V82-knowledgebase-light.png)

**Dark theme**

![V82-knowledgebase — dark](mockups/V82-knowledgebase-dark.png)

### V83 — Time tracking

**Purpose:** Record time against a job.  
**Navigation context:** Jobs · `timer` · **Primary action:** Start timer  
**Source mapping:** OTHER-14 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C64, C38, C21, C51.

**Layout.** Job context, elapsed/state, explicit start/pause/resume/stop, persisted sessions and apply-to-volume review.

**Business and interaction rule.** Persist start/pause/resume/stop sessions and per-job totals; recover after exit/crash, audited corrections V130; explicit application to billable hourly volume; no automatic invoicing.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Job | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Session state | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |
| Elapsed | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Started | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Paused | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Recorded sessions | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Apply to volume | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V83-time-tracking-light.png) · [Dark](mockups/V83-time-tracking-dark.png).

**Light theme**

![V83-time-tracking — light](mockups/V83-time-tracking-light.png)

**Dark theme**

![V83-time-tracking — dark](mockups/V83-time-tracking-dark.png)

### V84 — Import records

**Purpose:** Reusable structured data import.  
**Navigation context:** Settings · `wizard` · **Primary action:** Choose file  
**Source mapping:** OTHER-15 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34, C48, C50, C54, C60, C67.

**Layout.** Numbered stages, current stage and status, main scrollable form, sticky Back/Continue/Cancel where safe. Review results and blockers before activation; no silent overwrite.

**Business and interaction rule.** Reusable CSV and XLSX import scenarios with mapping, encoding/formats, insert/update, duplicate preview and error report. Legacy TXT/DBF/XML catalog only; V133.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Saved scenario | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Source file | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Format | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Encoding | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Field mapping | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Insert / update policy | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Duplicate policy | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Preview | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V84-import-records-light.png) · [Dark](mockups/V84-import-records-dark.png).

**Light theme**

![V84-import-records — light](mockups/V84-import-records-light.png)

**Dark theme**

![V84-import-records — dark](mockups/V84-import-records-dark.png)

### V85 — Backup destinations

**Purpose:** Configure independent backup destinations.  
**Navigation context:** Settings · `settings` · **Primary action:** Save destinations  
**Source mapping:** BAK-01–12 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C18, C26, C34, C50, C55.

**Layout.** Flat labeled settings groups, short descriptions and right-aligned controls. Personal display preference applies immediately; business or authority changes use typed transactional commands and explicit review.

**Business and interaction rule.** Local/external/synced destinations independently verified. Encryption default on for all; disable only explicit warning/choice. Schedule enabled after key/destination setup; startup missed-run retry; last verified copy protected. Remote unknown absent independent proof.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Destination name | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Folder | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Enabled | C15 / typed choice | Min 32 hit target | Explicit boolean or finite choice; completion timestamp availability tied to checked state; no billing-state mutation. |
| Archive encryption (default on) | C34 / native chooser | Full row; browse 36 pt | Show path, validate access, distinguish managed/external; cancel safe; never silently overwrite. |
| Schedule (24h) | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Retention (14 daily / 8 weekly / 12 monthly) | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Stale warning (48h) | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Last local verification | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Remote status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V85-backup-destinations-light.png) · [Dark](mockups/V85-backup-destinations-dark.png).

**Light theme**

![V85-backup-destinations — light](mockups/V85-backup-destinations-light.png)

**Dark theme**

![V85-backup-destinations — dark](mockups/V85-backup-destinations-dark.png)

### V86 — Backup progress

**Purpose:** Report backup stages and partial outcomes.  
**Navigation context:** Settings · `progress` · **Primary action:** Done  
**Source mapping:** DATA-03; BAK-01–08 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C48, C54, C59, C70.

**Layout.** Stage list, per-stage status and progress where measurable, per-destination results if relevant. Cancellation only before safe boundary; report partial outcomes.

**Business and interaction rule.** Measured progress only; per-destination failure/retry; archive encryption failures must not downgrade silently; protect last good copy.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Create snapshot | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Build archive | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Verify manifest | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Publish destinations | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Verify local copies | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V86-backup-progress-light.png) · [Dark](mockups/V86-backup-progress-dark.png).

**Light theme**

![V86-backup-progress — light](mockups/V86-backup-progress-light.png)

**Dark theme**

![V86-backup-progress — dark](mockups/V86-backup-progress-dark.png)

### V87 — Change access mode

**Purpose:** Confirm an increase in external authority.  
**Navigation context:** Settings · `dialog` · **Primary action:** Confirm access  
**Source mapping:** AUTH-01–05; ACCESS-04; ACCESS-06; MCP-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C29–C30, C51–C52.

**Layout.** Centered 480–600pt modal over parent context; focus trapped; consequence, safe Cancel and explicitly labeled action. No nested modal; underlying controls inactive.

**Business and interaction rule.** GUI only; show old/new mode and capabilities; policy write confirmation only after effective commit; restrict immediately without unnecessary prompt. Every MCP increase repeats the provider disclosure, including Disabled → Read-only, which has its own title and body. CLI increases carry no disclosure. Restricting access needs no dialog.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Title | C29 · read-only heading | Dialog title | Names the requested mode. |
| Current and new mode | C29 · read-only | Full-width row, 44–52 pt | Committed and requested values. |
| Capabilities | C29 · read-only text | Wraps | Variant for the requested mode. |
| MCP provider disclosure | C29 · read-only text | Wraps | MCP variants only. |
| Cancel | C10 · secondary button | 36 pt | Default, initial focus; Esc. |
| Confirm access | C11 · primary button | 36 pt | Explicit activation; pending disables repeat. |

| English | Italiano |
|---|---|
| Allow MCP read-only access? | Consentire a MCP l'accesso in sola lettura? |
| Allows structured reads and simulations only. No exports, backups or changes; CLI unchanged. | Consente solo letture strutturate e simulazioni. Nessuna esportazione, backup o modifica; CLI invariata. |
| Allow MCP read & write? | Consentire a MCP lettura e scrittura? |
| Allows authorized ordinary edits, drafts and proposals only. No definitive financial, destructive or maintenance actions; CLI unchanged. | Consente solo modifiche ordinarie autorizzate, bozze e proposte. Nessuna azione finanziaria definitiva, distruttiva o di manutenzione; CLI invariata. |
| Current mode: {current}. New mode: {requested}. | Modalità attuale: {current}. Nuova modalità: {requested}. |
| WordLedger does not automatically send data to AI providers. Your MCP client may send the results it receives from WordLedger to its provider. | WordLedger non invia automaticamente dati ai fornitori di IA. Il tuo client MCP può inviare al proprio fornitore i risultati che riceve da WordLedger. |
| Cancel | Annulla |
| Confirm access | Conferma accesso |

**States and acceptance.** Ready, pending, failed (verified current mode shown), policy unavailable (V88), committed. Success only after the backend confirms the effective mode.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V87-change-access-mode-light.png) · [Dark](mockups/V87-change-access-mode-dark.png).

**Light theme**

![V87-change-access-mode — light](mockups/V87-change-access-mode-light.png)

**Dark theme**

![V87-change-access-mode — dark](mockups/V87-change-access-mode-dark.png)

### V88 — Authorization unavailable

**Purpose:** Communicate fail-closed authorization state.  
**Navigation context:** Settings · `state` · **Primary action:** Review settings  
**Source mapping:** v0.9 AUTH-01–05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C47, C49–C50, C74.

**Layout.** Local content state, short explanation, one eligible next action, retained context/filters. Persistent errors use a banner where needed; never present error as success-empty.

**Business and interaction rule.** No override/reset through CLI/MCP; explain current profile; recover using supported GUI workflow. No secrets in diagnostics.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| External access disabled | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Local authorization could not be verified. Business requests from CLI and MCP are blocked. | C43 / semantic readout | Fit content; min 100 pt | Textual state/metadata from backend; unknown is distinct from success; provide reason when actionable. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V88-authorization-unavailable-light.png) · [Dark](mockups/V88-authorization-unavailable-dark.png).

**Light theme**

![V88-authorization-unavailable — light](mockups/V88-authorization-unavailable-light.png)

**Dark theme**

![V88-authorization-unavailable — dark](mockups/V88-authorization-unavailable-dark.png)

### V89 — Fixed summaries

**Purpose:** Review built-in operational summaries.  
**Navigation context:** Overview · `account` · **Primary action:** Export CSV  
**Source mapping:** FIN-05–11; OTHER-12; OTHER-18 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C32, C38–C45, C61, C73.

**Layout.** Scoped totals with explicit currency basis, account activity grid, link to original records and CSV export. Separate cash/non-cash.

**Business and interaction rule.** Built-in summaries only: net turnover, gross receipts, refunds, fees, realized gains/losses/net and potential exposure separately; native/base currencies, period and coverage; V114–116.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Period | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Client filter | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Invoiced revenue | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Cash receipts | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Outstanding | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Expenses | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Currency basis | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V89-fixed-summaries-light.png) · [Dark](mockups/V89-fixed-summaries-dark.png).

**Light theme**

![V89-fixed-summaries — light](mockups/V89-fixed-summaries-light.png)

**Dark theme**

![V89-fixed-summaries — dark](mockups/V89-fixed-summaries-dark.png)

### V90 — Void invoice

**Purpose:** Request controlled invoice voiding.  
**Navigation context:** Invoices · `dialog` · **Primary action:** Void invoice  
**Source mapping:** FIN-01–02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C51–C52, C12, C30.

**Layout.** Centered 480–600pt modal over parent context; focus trapped; consequence, safe Cancel and explicitly labeled action. No nested modal; underlying controls inactive.

**Business and interaction rule.** Destructive confirmation, reason required, allocation blockers explicit; preserve original and never reuse number.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Void invoice INV-2026-042? | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| The original invoice and document remain in history. Enter a reason and resolve incompatible allocations first. | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Cancel | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |
| Void invoice | Specialized component (see layout) | Use component contract | Apply view-specific behavior; no unsupported action or fabricated backend result. |

**States and acceptance.** Ready/pending/blocked/failure/committed or verified, plus safe cancellation where allowed. Commit label names actual action and appears successful only after backend confirms effect. If a financial, policy or recovery boundary is irreversible, confirm explicitly and retain audit/context; never bypass authorization. Verify failure/retry and no partial unauthorized state change.

**Reference images:** [Light](mockups/V90-void-invoice-light.png) · [Dark](mockups/V90-void-invoice-dark.png).

**Light theme**

![V90-void-invoice — light](mockups/V90-void-invoice-light.png)

**Dark theme**

![V90-void-invoice — dark](mockups/V90-void-invoice-dark.png)

### V91 — Legacy template migration

**Purpose:** Map and review legacy RTF template.  
**Navigation context:** Templates · `mapping` · **Primary action:** Review mapping  
**Source mapping:** TPL-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C54, C60, C67.

**Layout.** Preview banner, typed mapping/reconciliation table, discrepancy reasons, actual counts and explicit commit/review. Keep filter/sort and export diagnostic report if supported.

**Business and interaction rule.** Unknown placeholders and original bytes preserved; compare representative outputs; no promise of automatic lossless conversion.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Legacy variable | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Typst field | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Mapping status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Sample output | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Preserve original | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V91-legacy-template-migration-light.png) · [Dark](mockups/V91-legacy-template-migration-dark.png).

**Light theme**

![V91-legacy-template-migration — light](mockups/V91-legacy-template-migration-light.png)

**Dark theme**

![V91-legacy-template-migration — dark](mockups/V91-legacy-template-migration-dark.png)

### V92 — Marketing and follow-ups

**Purpose:** Manage local CRM history and reminders.  
**Navigation context:** Clients · `grid` · **Primary action:** New follow-up  
**Source mapping:** CRM-01; OTHER-01/02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** No email client; preserve historical notes and schedule local reminder, complete explicitly.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Date | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Client / prospect | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Subject | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Next follow-up | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |
| Notes | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V92-marketing-and-follow-ups-light.png) · [Dark](mockups/V92-marketing-and-follow-ups-dark.png).

**Light theme**

![V92-marketing-and-follow-ups — light](mockups/V92-marketing-and-follow-ups-light.png)

**Dark theme**

![V92-marketing-and-follow-ups — dark](mockups/V92-marketing-and-follow-ups-dark.png)

### V93 — Help and shortcuts

**Purpose:** Provide discoverable assistance.  
**Navigation context:** Settings · `settings` · **Primary action:** Close  
**Source mapping:** OTHER-16; UX-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C18, C26, C34, C50, C55.

**Layout.** Flat labeled settings groups, short descriptions and right-aligned controls. Personal display preference applies immediately; business or authority changes use typed transactional commands and explicit review.

**Business and interaction rule.** F1 opens contextual topic; no secret payload in diagnostics; show version and supported platform information.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Getting started | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Context-sensitive help | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Keyboard shortcuts | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Version and license | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Copy diagnostics | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V93-help-and-shortcuts-light.png) · [Dark](mockups/V93-help-and-shortcuts-dark.png).

**Light theme**

![V93-help-and-shortcuts — light](mockups/V93-help-and-shortcuts-light.png)

**Dark theme**

![V93-help-and-shortcuts — dark](mockups/V93-help-and-shortcuts-dark.png)

### V94 — New follow-up

**Purpose:** Create or update a follow-up.  
**Navigation context:** Clients · `form` · **Primary action:** Save follow-up  
**Source mapping:** CRM-01; OTHER-01/02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Date/time and reminder explicit; no send or remote sync.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client / prospect | C19 / searchable picker | Min 220 pt; full in compact | Stable entity ID; required where domain specifies; scope by parent, disambiguate by code/name, guard incompatible dependent values. |
| Subject | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Event date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Next follow-up | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Reminder | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V94-new-follow-up-light.png) · [Dark](mockups/V94-new-follow-up-dark.png).

**Light theme**

![V94-new-follow-up — light](mockups/V94-new-follow-up-light.png)

**Dark theme**

![V94-new-follow-up — dark](mockups/V94-new-follow-up-dark.png)

### V95 — Exchange rates

**Purpose:** Review exchange-rate catalog.  
**Navigation context:** Settings · `grid` · **Primary action:** New rate  
**Source mapping:** FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Direction explicit; never update historical snapshots; no auto FX network dependency.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Target currency | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Rate | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Effective date | C40 / date | 136–176 pt; left | Localized date/time, timezone context where timed; typed chronological sorting, not formatted string. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V95-exchange-rates-light.png) · [Dark](mockups/V95-exchange-rates-dark.png).

**Light theme**

![V95-exchange-rates — light](mockups/V95-exchange-rates-light.png)

**Dark theme**

![V95-exchange-rates — dark](mockups/V95-exchange-rates-dark.png)

### V96 — Edit exchange rate

**Purpose:** Edit an exchange rate.  
**Navigation context:** Settings · `form` · **Primary action:** Save rate  
**Source mapping:** FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Positive exact rate and distinct currencies; direction preview, no retrospective recalc.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Target currency | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Rate | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Effective date | C20 / date-time | Date ≥152; time ≥100 pt | Typed date/timestamp as appropriate; locale, timezone, optional clear; validate chronology and DST ambiguity. |
| Notes | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V96-edit-exchange-rate-light.png) · [Dark](mockups/V96-edit-exchange-rate-dark.png).

**Light theme**

![V96-edit-exchange-rate — light](mockups/V96-edit-exchange-rate-light.png)

**Dark theme**

![V96-edit-exchange-rate — dark](mockups/V96-edit-exchange-rate-dark.png)

### V97 — Payment methods and taxes

**Purpose:** Maintain financial reference catalog.  
**Navigation context:** Settings · `grid` · **Primary action:** New entry  
**Source mapping:** FIN-04; CRM-01 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C02, C03, C23–C25, C38–C43, C47–C50, C71, C73.

**Layout.** Use operational list: header with contextual action; local search/filter/date/columns/export as applicable; one virtualized grid; count and range footer. Default sort first useful timestamp or identifier, stable ID tie-break. At narrow width keep record identifier and horizontal scroll; no hidden primary action.

**Business and interaction rule.** Tabs payment methods, taxes, discounts and markups; archive references; no tax compliance claim.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Type | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Name | C40 / text | 144–280 pt; left | Stable row identity; ellipsis with full accessible/copyable value; typed text filter as applicable. |
| Value / rate | C40 / numeric | 112–144 pt; right | Exact typed value and ISO currency/unit where applicable; null distinct from zero; sortable by value if supported. |
| Basis | C40 / text | 104–160 pt; left | Display typed field without altering original; stable column ID, full value accessible; sort/filter only if supported. |
| Status | C43 | 116–136 pt; left | Explicit status text; tooltip/reason for blocked values; sort/filter by domain enum, not color. |

**States and acceptance.** Load with bounded queries; true empty, filtered empty, error, refresh and selected rows distinct. Sort and filter typed values, preserve stable selection and viewport. Context action only on eligible records. Verify with a large fixture and localized long values. Scope/date predicates explicit; no silent truncation.

**Reference images:** [Light](mockups/V97-payment-methods-and-taxes-light.png) · [Dark](mockups/V97-payment-methods-and-taxes-dark.png).

**Light theme**

![V97-payment-methods-and-taxes — light](mockups/V97-payment-methods-and-taxes-light.png)

**Dark theme**

![V97-payment-methods-and-taxes — dark](mockups/V97-payment-methods-and-taxes-dark.png)

### V98 — Edit financial reference

**Purpose:** Edit a financial reference entry.  
**Navigation context:** Settings · `form` · **Primary action:** Save entry  
**Source mapping:** FIN-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C19–C21, C26–C31, C34, C53, C72.

**Layout.** Group contextual identifiers and main fields first, reference/notes second. Use two columns only when measured widths fit; one scroll body and fixed commit bar. Choose type-specific pickers and inputs; no field hidden without disclosure.

**Business and interaction rule.** Type-specific controls, validate exact rate/order; affects new transactions only.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Type | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Name | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Rate / value | C21 / C32 | Min 104 pt; currency/unit suffix | Exact decimal domain parser, precision and scope validated; derived totals read-only; invalid retained for correction. |
| Tax basis | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |
| Order | C27 / text | Min 160 pt; full in compact | Persistent label, preserve raw draft, uniqueness/format/required validation according to product/domain. Do not invent max length. |
| Description | C28 / multiline | Min 96 pt height | Preserve Unicode, line breaks and draft; optional unless product requires; explicit save. |
| Status | C18 / finite choice | Min 144 pt; wrap label | Typed catalog/enum, optional Not set where allowed; archive retained value; validate domain constraints. |

**States and acceptance.** Initial/loaded, editable, dirty, invalid, pending, conflict/authorization failure, committed and canceled. Keep raw draft on failure, first invalid focus, no duplicate commands. Read-only or unavailable controls explain reason. Verify keyboard-only path, compact reflow and independent record draft.

**Reference images:** [Light](mockups/V98-edit-financial-reference-light.png) · [Dark](mockups/V98-edit-financial-reference-dark.png).

**Light theme**

![V98-edit-financial-reference — light](mockups/V98-edit-financial-reference-light.png)

**Dark theme**

![V98-edit-financial-reference — dark](mockups/V98-edit-financial-reference-dark.png)

### V99 — Review imported legacy data

**Purpose:** Inspect preserved data, including values needing review, without activating deferred features.  
**Navigation context:** Settings · `detail` (also from “View source”) · **Primary action:** Export inventory  
**Source mapping:** MIG-03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C05–C09, C29, C38, C40, C43, C47, C50, C72.

**Layout.** Heading with stable code/name and statuses; read-only grouped values; related destinations context-scoped. Optional inspector only where space remains. Back preserves origin state. A “Values needing review” read-only grid follows the preservation groups; from “View source” it is filtered to that record with a visible, removable filter.

**Business and interaction rule.** Read-only original metadata, no runner, editor or count engine. Export safely; credentials excluded. Needs-review values [ASSUMED, OD-4] offer no mapping, correction or “mark as reviewed” action.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source identity | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Original file | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Legacy custom fields | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Legacy queries / reports | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Counting notes | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Import manifest | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Preserved payload | C29 · read-only | Full-width row, 44–52 pt | Authoritative backend value; explain absence. |
| Record type | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Record | C40 · read-only link | 144–280 pt | Opens the record. |
| Field | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Original value | C40 · read-only text | 144–280 pt | Copyable; unchanged. |
| Type / encoding | C40 · read-only text | 104–160 pt; left | Stable row identity; full value accessible. |
| Source identity (per value) | C40 · read-only text | 144–280 pt | Source record and table. |

| English | Italiano |
|---|---|
| Values needing review | Valori da verificare |
| No values need review | Nessun valore da verificare |
| Record type | Tipo di record |
| Record | Record |
| Field | Campo |
| Original value | Valore originale |
| Type / encoding | Tipo / codifica |
| Source identity | Identità di origine |
| Export inventory | Esporta inventario |
| This imported value is not recognized. The original is preserved and cannot be edited here. | Questo valore importato non è riconosciuto. L'originale è conservato e non può essere modificato qui. |
| The original value is preserved but cannot be shown as text. | Il valore originale è conservato ma non può essere mostrato come testo. |
| View source | Visualizza origine |
| {field}: {value}, needs review | {field}: {value}, da verificare |

**States and acceptance.** Loading, load failure with Retry, empty (“No values need review”), filtered to one record, source record unavailable, export pending or failed. Keyboard grid navigation per §4.4.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V99-review-imported-legacy-data-light.png) · [Dark](mockups/V99-review-imported-legacy-data-dark.png).

**Light theme**

![V99-review-imported-legacy-data — light](mockups/V99-review-imported-legacy-data-light.png)

**Dark theme**

![V99-review-imported-legacy-data — dark](mockups/V99-review-imported-legacy-data-dark.png)

### V100 — Action proposals

**Purpose:** Inspect pending externally proposed actions.  
**Navigation context:** Overview · `proposal_list` · **Primary action:** Review proposal  
**Source mapping:** PROP-01–04; CAP-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C75–C76.

**Layout.** Virtual grid of proposals, with eligibility and explicit navigation to review; no direct execution.

**Business and interaction rule.** List persisted sensitive allowlisted proposals with source, creation, expiration, status, target and review eligibility. Pending has no business effect, no numbering. Read-only external simulation cannot persist. Imported/restored proposals inert.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Proposal | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |
| Action | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |
| Target | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |
| Origin | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |
| Created | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |
| Review state | C75 / proposal row | 40–48pt row; title and status text | Explicit proposal identity and state; selection opens review only. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V100-action-proposals-light.png) · [Dark](mockups/V100-action-proposals-dark.png).

**Light theme**

![V100-action-proposals — light](mockups/V100-action-proposals-light.png)

**Dark theme**

![V100-action-proposals — dark](mockups/V100-action-proposals-dark.png)

### V101 — Review action proposal

**Purpose:** Review an externally proposed operation before any authoritative change.  
**Navigation context:** Overview · `proposal` · **Primary action:** Approve and execute  
**Source mapping:** PROP-01–04; CAP-02–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31, C43, C50, C53, C75–C76.

**Layout.** Full-page review with origin, target, expected/current revisions, typed before/after diff, validation and explicit actions. Compact view stacks values. Blocked state has no approval action.

**Business and interaction rule.** Only GUI reviews, approves/rejects and initiates exact execution. Confirm real receipt occurred, exact amounts and allocations. No lock during review; revalidate payload, revisions, expiry, dataset and source grant at execution. No external approval; changed payload requires new review.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Proposal ID | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Origin | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Action | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Exact immutable payload | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Affected records and revisions | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Amounts and currencies | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Expiry | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Source policy revision | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Validation | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Consequences | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Approval / rejection | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V101-review-action-proposal-light.png) · [Dark](mockups/V101-review-action-proposal-dark.png).

**Light theme**

![V101-review-action-proposal — light](mockups/V101-review-action-proposal-light.png)

**Dark theme**

![V101-review-action-proposal — dark](mockups/V101-review-action-proposal-dark.png)

### V102 — Proposal no longer applicable

**Purpose:** Explain why a proposed action cannot be applied.  
**Navigation context:** Overview · `proposal` · **Primary action:** Review current record  
**Source mapping:** PROP-03–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C29, C31, C43, C50, C53, C75–C76.

**Layout.** Full-page review with origin, target, expected/current revisions, typed before/after diff, validation and explicit actions. Compact view stacks values. Blocked state has no approval action.

**Business and interaction rule.** Expired/invalidated/stale proposals cannot execute; permission revocation invalidates pending proposals even if status cleanup lags. Re-enable cannot revive; new proposal and review required. No silent rebase.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Proposal ID | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Target record | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Expected revision | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Current revision | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Reason | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |
| Next action | C76 / typed diff or readout | Two columns at wide sizes; stack at compact | Read-only authoritative current and proposed values; revision and validation supplied by backend; no mutation on display. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V102-proposal-no-longer-applicable-light.png) · [Dark](mockups/V102-proposal-no-longer-applicable-dark.png).

**Light theme**

![V102-proposal-no-longer-applicable — light](mockups/V102-proposal-no-longer-applicable-light.png)

**Dark theme**

![V102-proposal-no-longer-applicable — dark](mockups/V102-proposal-no-longer-applicable-dark.png)

### V103 — Exchange rate review

**Purpose:** Inspect the conversion applicable to a financial operation.  
**Navigation context:** Invoices · `fx` · **Primary action:** Use selected rate  
**Source mapping:** FIN-04; FIN-06–11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C21, C29, C32, C77.

**Layout.** Read-only exact native and base totals, rate direction/date/provenance, rate selector only if supported. Stack two columns at compact width.

**Business and interaction rule.** Show native/base amounts, direction, dated provenance and applied immutable rate. Missing rate/evidence unavailable not zero; distinguish actual historical settlement rate from valuation catalogue. No GUI arithmetic.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Transaction currency | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Base currency | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Rate direction | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Exact rate | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Effective date | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Rate source | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Native total | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |
| Base equivalent | C77 / exact decimal readout | Rate and amounts right-aligned; direction and ISO currency explicit | Display backend-calculated values, source and effective date; missing distinct from zero. Any rate selection requires supported command. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V103-exchange-rate-review-light.png) · [Dark](mockups/V103-exchange-rate-review-dark.png).

**Light theme**

![V103-exchange-rate-review — light](mockups/V103-exchange-rate-review-light.png)

**Dark theme**

![V103-exchange-rate-review — dark](mockups/V103-exchange-rate-review-dark.png)

### V104 — Document issuance review

**Purpose:** Review the issuance boundary and versioned document artefacts.  
**Navigation context:** Invoices · `issuance` · **Primary action:** Confirm issuance  
**Source mapping:** TPL-11–13; TPL-20; FIN-01–02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C36, C48, C50, C62–C63, C78.

**Layout.** Ordered or grouped stage summaries from operation DTO, each with explicit result and no inferred success. A preview is not an issuance. Fixed consequence-specific action bar.

**Business and interaction rule.** Preview is not issuance. Explicit document type, language, template version, PDF/A-2u default, exact amounts and revision; independent validation required; explicit ordinary PDF via V121–122. Backend owns numbering and publication.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Draft document | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Template version | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Locale | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Data snapshot | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Financial validation | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Render result | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Archive result | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V104-document-issuance-review-light.png) · [Dark](mockups/V104-document-issuance-review-dark.png).

**Light theme**

![V104-document-issuance-review — light](mockups/V104-document-issuance-review-light.png)

**Dark theme**

![V104-document-issuance-review — dark](mockups/V104-document-issuance-review-dark.png)

### V105 — Document generation result

**Purpose:** Expose the actual result of a generation or archival operation.  
**Navigation context:** Invoices · `issuance` · **Primary action:** View result  
**Source mapping:** TPL-12; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C36, C48, C50, C62–C63, C78.

**Layout.** Ordered or grouped stage summaries from operation DTO, each with explicit result and no inferred success. A preview is not an issuance. Fixed consequence-specific action bar.

**Business and interaction rule.** Render/validation/publication/issuance outcomes separate. Compilation failure blocks all issue; failed PDF/A may retry or explicit ordinary PDF; recover journal/reservation without duplicate issue. Prior valid output retained.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Document ID | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Issuance state | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| PDF generation | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| PDF/A verification | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Archive status | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Diagnostic | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |
| Next action | C78 / stage summary | 44–50pt row; textual result at trailing edge | Independent backend-confirmed result; pending/not run/failed distinct; no optimistic issuance or archival success. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V105-document-generation-result-light.png) · [Dark](mockups/V105-document-generation-result-dark.png).

**Light theme**

![V105-document-generation-result — light](mockups/V105-document-generation-result-light.png)

**Dark theme**

![V105-document-generation-result — dark](mockups/V105-document-generation-result-dark.png)

### V106 — Managed and linked files

**Purpose:** Distinguish managed and linked files and their availability.  
**Navigation context:** Files · `filelinks` · **Primary action:** Add file  
**Source mapping:** FILE-01–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C34–C35, C38–C43, C79.

**Layout.** Virtualized file grid, explicit managed/linked labels, location and availability; inspect backup inventory separately.

**Business and interaction rule.** Managed included in backup inventory, linked references retained and content only explicit opt-in. Missing association retained; relink/reconcile V127. Copy default, explicit move/link/adopt V128; immutable archived output protected.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Name | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |
| Association | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |
| Storage kind | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |
| Location | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |
| Availability | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |
| Checksum | C79 / file metadata | 96–280pt columns; availability text | Stable association identity and explicit ownership; missing linked source retained; no inferred backup coverage. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V106-managed-and-linked-files-light.png) · [Dark](mockups/V106-managed-and-linked-files-dark.png).

**Light theme**

![V106-managed-and-linked-files — light](mockups/V106-managed-and-linked-files-light.png)

**Dark theme**

![V106-managed-and-linked-files — dark](mockups/V106-managed-and-linked-files-dark.png)

### V107 — TO3000 5D source reconciliation

**Purpose:** Review source reconciliation and activation readiness.  
**Navigation context:** Settings · `migration5d` · **Primary action:** Review discrepancies  
**Source mapping:** MIG-01–03; BAK-12; FIN-06–11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C43, C50, C54, C60, C67.

**Layout.** Read-only evidence summary and reconciliation blockers; owner sign-off and activation are separate gated commands if supported.

**Business and interaction rule.** 5D primary migration target; structural evidence 125 tables, 1190 columns, 111 procedures, 168 triggers; no representative record fixture. Read-only source, stage and reconcile exact posted values/rates/allocations/fees; owner signoff and verified pre-operation backup before activation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Source identity | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |
| Dataset type | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |
| Imported records | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |
| Unmapped records | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |
| Financial reconciliation | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |
| Owner sign-off | C60 / reconciliation evidence | Full-width readout; wrap long reasons | Actual source identity and counts only; owner-gated activation blocked if required evidence absent. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V107-to3000-5d-source-reconciliation-light.png) · [Dark](mockups/V107-to3000-5d-source-reconciliation-dark.png).

**Light theme**

![V107-to3000-5d-source-reconciliation — light](mockups/V107-to3000-5d-source-reconciliation-light.png)

**Dark theme**

![V107-to3000-5d-source-reconciliation — dark](mockups/V107-to3000-5d-source-reconciliation-dark.png)

### V108 — Capability catalogue

**Purpose:** Expose available CLI/MCP capabilities without inventing unsupported actions.  
**Navigation context:** Settings · `capabilities` · **Primary action:** Inspect capability  
**Source mapping:** CAP-01–04; ACCESS-01–07; MCP-03–06; CLI-02–04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C38–C43, C57–C58, C80.

**Layout.** Virtual grid with implemented/permitted/unavailable status and reason. No runnable action or policy editing in this catalogue.

**Business and interaction rule.** Read-only registry view: operation ID, capability, CLI/MCP allowlist, allowed fields, confirmation, implemented and effective state; unknown deny. Not a policy editor; no generic dispatch. Direct MCP sensitive operations never exposed, even Read & write.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Capability | C80 / capability metadata | 104–280pt grid columns | Backend-provided capability, interface, authorization status and reason; no command or policy write. |
| Interface | C80 / capability metadata | 104–280pt grid columns | Backend-provided capability, interface, authorization status and reason; no command or policy write. |
| Mode | C80 / capability metadata | 104–280pt grid columns | Backend-provided capability, interface, authorization status and reason; no command or policy write. |
| Availability | C80 / capability metadata | 104–280pt grid columns | Backend-provided capability, interface, authorization status and reason; no command or policy write. |
| Reason | C80 / capability metadata | 104–280pt grid columns | Backend-provided capability, interface, authorization status and reason; no command or policy write. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V108-capability-catalogue-light.png) · [Dark](mockups/V108-capability-catalogue-dark.png).

**Light theme**

![V108-capability-catalogue — light](mockups/V108-capability-catalogue-light.png)

**Dark theme**

![V108-capability-catalogue — dark](mockups/V108-capability-catalogue-dark.png)

### V109 — Workflow membership review

**Purpose:** Review a move between independent and project-associated work.  
**Navigation context:** Jobs · `reconciled` · **Primary action:** Review reassignment  
**Source mapping:** WF-01; WF-03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Mixed allows both directions; Project forbids detach; Independent forbids new association. Validate same client, posted locks and revision. Folder changes require separate preview and consent.

**Reference scenario (synthetic):** Job: J-1042 · November bulletin; Current membership: Independent; Proposed membership: P-1275 · Aster Languages; Folder effect: None until separately approved; Validation: Same client; eligible.

**Action sequence:** Cancel / Apply reassignment. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Job | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Current membership | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Proposed membership | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Folder effect | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Validation | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V109-workflow-membership-review-light.png) · [Dark](mockups/V109-workflow-membership-review-dark.png).

**Light theme**

![V109-workflow-membership-review — light](mockups/V109-workflow-membership-review-light.png)

**Dark theme**

![V109-workflow-membership-review — dark](mockups/V109-workflow-membership-review-dark.png)

### V110 — Cross-currency payment allocation

**Purpose:** Review two explicitly agreed settlement amounts.  
**Navigation context:** Payments · `reconciled` · **Primary action:** Review settlement  
**Source mapping:** FIN-06; FIN-07; FIN-09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Confirm both native amounts, historical and actual rate direction/date, implied cross rate, allocated gross base amounts and residuals. Same client and both allocation limits. No third rate required; use authoritative exact backend values.

**Reference scenario (synthetic):** Invoice amount extinguished: USD 1,000.00; Cash allocated: GBP 800.00; Historical rate: 0.92 EUR/USD · 1 Dec 2026; Actual cash rate: 1.1875 EUR/GBP · 6 Dec 2026; Implied cross rate: 1.25 USD/GBP; Historical / actual base: EUR 920.00 / EUR 950.00; Realized gain: EUR +30.00; Remaining invoice / cash: USD 0.00 / GBP 0.00.

**Action sequence:** Cancel / Confirm amounts. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Invoice amount extinguished | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Cash allocated | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Historical rate | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Actual cash rate | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Implied cross rate | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Historical / actual base | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized gain | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Remaining invoice / cash | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V110-cross-currency-payment-allocation-light.png) · [Dark](mockups/V110-cross-currency-payment-allocation-dark.png).

**Light theme**

![V110-cross-currency-payment-allocation — light](mockups/V110-cross-currency-payment-allocation-light.png)

**Dark theme**

![V110-cross-currency-payment-allocation — dark](mockups/V110-cross-currency-payment-allocation-dark.png)

### V111 — Allocation reconciliation

**Purpose:** Inspect cumulative residuals and corrections.  
**Navigation context:** Payments · `reconciled` · **Primary action:** Review correction  
**Source mapping:** FIN-03; FIN-06; FIN-07; FIN-09 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Show ordered per-side native/base allocations, unallocated residual and policy version. Append never alters earlier allocations; reversal/correction requires atomic before/after audited recalculation. Residual is not cash or fee.

**Reference scenario (synthetic):** Posted invoice: USD 1.00 · EUR 0.92; Allocation 1: USD 0.33 → EUR 0.30; Allocation 2: USD 0.33 → EUR 0.31; Allocation 3: USD 0.34 → EUR 0.31; Remaining: USD 0.00 · EUR 0.00; Calculation policy: Cumulative half-up; stable registration order.

**Action sequence:** Back / Review correction. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Posted invoice | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Allocation 1 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Allocation 2 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Allocation 3 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Remaining | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Calculation policy | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V111-allocation-reconciliation-light.png) · [Dark](mockups/V111-allocation-reconciliation-dark.png).

**Light theme**

![V111-allocation-reconciliation — light](mockups/V111-allocation-reconciliation-light.png)

**Dark theme**

![V111-allocation-reconciliation — dark](mockups/V111-allocation-reconciliation-dark.png)

### V112 — Credit and refund allocation

**Purpose:** Separate reduction of receivables from refundable credit.  
**Navigation context:** Refunds · `reconciled` · **Primary action:** Review refund  
**Source mapping:** FIN-07; FIN-08; FIN-09 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Credit inherits historical invoice rate; unpaid reduction generates no realized FX. Refund uses actual gross rate with historical credit minus gross refund sign; cross-currency requires both native amounts.

**Reference scenario (synthetic):** Original invoice: USD 1,000.00; Already paid: USD 700.00; Credit note: USD 400.00 @ 0.92 EUR/USD; Receivable reduction: USD 300.00 · no FX; Refundable credit: USD 100.00; Refund now: USD 40.00 @ 0.90 EUR/USD; Historical / refund base: EUR 36.80 / EUR 36.00; Realized gain / credit remaining: EUR +0.80 / USD 60.00.

**Action sequence:** Cancel / Review refund. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Original invoice | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Already paid | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Credit note | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Receivable reduction | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Refundable credit | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Refund now | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Historical / refund base | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized gain / credit remaining | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V112-credit-and-refund-allocation-light.png) · [Dark](mockups/V112-credit-and-refund-allocation-dark.png).

**Light theme**

![V112-credit-and-refund-allocation — light](mockups/V112-credit-and-refund-allocation-light.png)

**Dark theme**

![V112-credit-and-refund-allocation — dark](mockups/V112-credit-and-refund-allocation-dark.png)

### V113 — Bank fee reconciliation

**Purpose:** Separate fee, gross receipt and actual net cash.  
**Navigation context:** Payments · `reconciled` · **Primary action:** Review receipt  
**Source mapping:** FIN-06; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** FX calculated from gross not net. Store fee currency/rate/date/link/provenance; net-only import shows unknown gross and fee, dependent FX unavailable. Do not invent amounts.

**Reference scenario (synthetic):** Historical invoice base: EUR 920.00; Gross receipt: EUR 950.00; Bank fee: EUR 5.00; Net cash received: EUR 945.00; Realized exchange gain: EUR +30.00; Fee date / source: 6 Dec 2026 · Bank statement; Completeness: Gross and fee verified in this fixture.

**Action sequence:** Cancel / Review receipt. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Historical invoice base | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Gross receipt | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Bank fee | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Net cash received | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized exchange gain | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Fee date / source | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Completeness | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V113-bank-fee-reconciliation-light.png) · [Dark](mockups/V113-bank-fee-reconciliation-dark.png).

**Light theme**

![V113-bank-fee-reconciliation — light](mockups/V113-bank-fee-reconciliation-light.png)

**Dark theme**

![V113-bank-fee-reconciliation — dark](mockups/V113-bank-fee-reconciliation-dark.png)

### V114 — Realized FX summary

**Purpose:** Analyze realized FX by effective settlement date.  
**Navigation context:** Overview · `reconciled` · **Primary action:** Export summary  
**Source mapping:** FIN-06; FIN-08; FIN-11; OTHER-12; OTHER-18 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Group gains/losses/net separately from cash and turnover; include payment and refund FX once, exclude advances/non-cash. Coverage flag for incomplete legacy evidence. Export scope and policy provenance.

**Reference scenario (synthetic):** Period: December 2026 · settlement date; Payment gains: EUR +30.00; Refund gains: EUR +20.00; Realized losses: EUR 0.00; Net realized FX: EUR +50.00; Net turnover: EUR 0.00; Gross receipt / refund: EUR 950.00 / EUR 900.00; Incomplete evidence: 0 allocations in this fixture.

**Action sequence:** Open allocations / Export summary. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Period | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Payment gains | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Refund gains | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized losses | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Net realized FX | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Net turnover | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Gross receipt / refund | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Incomplete evidence | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V114-realized-fx-summary-light.png) · [Dark](mockups/V114-realized-fx-summary-dark.png).

**Light theme**

![V114-realized-fx-summary — light](mockups/V114-realized-fx-summary-light.png)

**Dark theme**

![V114-realized-fx-summary — dark](mockups/V114-realized-fx-summary-dark.png)

### V115 — Potential FX exposure

**Purpose:** Inspect non-destructive dated valuation.  
**Navigation context:** Overview · `reconciled` · **Primary action:** Refresh valuation  
**Source mapping:** FIN-10; FIN-11; OTHER-12; OTHER-18 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Select as-of date and dated rate; historical effective balances only. Receivable current less historical; refundable liability historical less current. Missing rate = unavailable with coverage count; no posted changes. Export inputs/results.

**Reference scenario (synthetic):** Valuation as of: 6 Dec 2026; USD receivable remaining: USD 600.00; Historical carrying value: EUR 552.00; Dated valuation rate: 0.98 EUR/USD; Current equivalent: EUR 588.00; Potential gain: EUR +36.00; Realized gain (separate): EUR +12.00; Coverage: 1 valued · 0 missing rates.

**Action sequence:** Export valuation / Refresh valuation. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Valuation as of | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| USD receivable remaining | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Historical carrying value | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Dated valuation rate | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Current equivalent | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Potential gain | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized gain (separate) | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Coverage | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V115-potential-fx-exposure-light.png) · [Dark](mockups/V115-potential-fx-exposure-dark.png).

**Light theme**

![V115-potential-fx-exposure — light](mockups/V115-potential-fx-exposure-light.png)

**Dark theme**

![V115-potential-fx-exposure — dark](mockups/V115-potential-fx-exposure-dark.png)

### V116 — Valuation rate unavailable

**Purpose:** Make incomplete valuation visible.  
**Navigation context:** Overview · `reconciled` · **Primary action:** Open exchange rates  
**Source mapping:** FIN-10; FIN-FX-T18 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Missing dated rate cannot be counted as zero. Show affected currency, date and native exposure; aggregate marked incomplete. Adding a rate affects potential valuation only.

**Reference scenario (synthetic):** As-of date: 6 Dec 2026; GBP outstanding: GBP 400.00; Historical base: EUR 460.00; Required dated rate: Unavailable; Potential FX: Unavailable; Coverage: 1 of 2 exposures valued · incomplete.

**Action sequence:** Back / Open exchange rates. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| As-of date | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| GBP outstanding | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Historical base | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Required dated rate | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Potential FX | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Coverage | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V116-valuation-rate-unavailable-light.png) · [Dark](mockups/V116-valuation-rate-unavailable-dark.png).

**Light theme**

![V116-valuation-rate-unavailable — light](mockups/V116-valuation-rate-unavailable-light.png)

**Dark theme**

![V116-valuation-rate-unavailable — dark](mockups/V116-valuation-rate-unavailable-dark.png)

### V117 — Basic template customization

**Purpose:** Customize only declared template parameters.  
**Navigation context:** Templates · `reconciled` · **Primary action:** Save new draft  
**Source mapping:** TPL-03; TPL-08; TPL-11; TPL-14 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Use typed schema-declared controls; validate ranges, allowed font and asset IDs, reset defaults, CPU preview and new draft/version. No arbitrary source rewrite, no WYSIWYG.

**Reference scenario (synthetic):** Template: Standard invoice · draft v4; Logo: studio-logo.svg; Accent: #176B73; Font: Inter · approved font; Margins: 20 mm; Header text: Example Translation Studio; Footer text: Payment instructions; Show optional terms: Yes.

**Action sequence:** Reset defaults / Save new draft. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Template | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Logo | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Accent | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Font | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Margins | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Header text | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Footer text | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Show optional terms | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V117-basic-template-customization-light.png) · [Dark](mockups/V117-basic-template-customization-dark.png).

**Light theme**

![V117-basic-template-customization — light](mockups/V117-basic-template-customization-light.png)

**Dark theme**

![V117-basic-template-customization — dark](mockups/V117-basic-template-customization-dark.png)

### V118 — Template version history

**Purpose:** Inspect immutable and draft template versions.  
**Navigation context:** Templates · `reconciled` · **Primary action:** Select version  
**Source mapping:** TPL-03; TPL-06; TPL-07; TPL-14; TPL-16 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Built-ins immutable. Clone a draft, validate before publication/activation, select prior compatible version for new documents; never delete historical dependencies. Show source hash, locale, schema, asset/font/package manifest.

**Reference scenario (synthetic):** Template: invoice-standard; Draft v4: Not published · editable; Published v3: Active · immutable; Published v2: Retained · 12 documents; Built-in v1: Original · immutable; Document schema / locale: 1 · it / en.

**Action sequence:** Clone draft / Select version. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Template | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Draft v4 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Published v3 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Published v2 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Built-in v1 | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Document schema / locale | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V118-template-version-history-light.png) · [Dark](mockups/V118-template-version-history-dark.png).

**Light theme**

![V118-template-version-history — light](mockups/V118-template-version-history-light.png)

**Dark theme**

![V118-template-version-history — dark](mockups/V118-template-version-history-dark.png)

### V119 — Import portable template

**Purpose:** Stage a portable template ZIP.  
**Navigation context:** Templates · `reconciled` · **Primary action:** Validate bundle  
**Source mapping:** TPL-03; TPL-10; TPL-14; TPL-15; TPL-16 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Validate manifest, compatibility, paths, duplicates, links, sizes, fonts/licenses, packages and allowed entrypoint before activation. Unsafe bundle rejected without changing library.

**Reference scenario (synthetic):** Bundle: invoice-standard.zip; Manifest: schema 1 · invoice · it/en; Entrypoint: main.typ; Paths and resource limits: Passed (fixture); Font / package licences: Review notices; Validation: Pending compile with synthetic data.

**Action sequence:** Cancel / Validate bundle. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Bundle | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Manifest | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Entrypoint | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Paths and resource limits | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Font / package licences | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Validation | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V119-import-portable-template-light.png) · [Dark](mockups/V119-import-portable-template-dark.png).

**Light theme**

![V119-import-portable-template — light](mockups/V119-import-portable-template-light.png)

**Dark theme**

![V119-import-portable-template — dark](mockups/V119-import-portable-template-dark.png)

### V120 — Choose document template

**Purpose:** Select compatible template, version and document locale.  
**Navigation context:** Invoices · `reconciled` · **Primary action:** Use template  
**Source mapping:** TPL-04; TPL-06; TPL-07; TPL-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C18, C29, C43, C50, C63.

**Layout.** Labelled rows, contextual notice and fixed action bar; two-column readouts stack at compact width.

**Business and interaction rule.** Resolution explicit choice > client default > global default; only compatible type/schema/locale. Locale independent of UI; preview does not number or issue. Document locale and explicit selection are the only editable rows. If the client default is incompatible or missing, report it, leave the resolution empty and offer the global default as an explicit choice; do not fall back automatically [ASSUMED, OD-6]. Defaults pin versions [ASSUMED, OD-9].

**Reference scenario (synthetic):** Document type: Invoice; Document locale: Italian (it-IT); Explicit selection: Not set; Client default: Standard invoice v3; Global default: Standard invoice v2; Resolved selection: Standard invoice v3 · client default; Schema compatibility: Compatible.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Document type | C29 · read-only | Full-width row, 44–52 pt | From the parent document. |
| Document locale | C18 · editable choice | Min 144 pt | Per-document override; independent of UI language. |
| Explicit selection | C63 · editable selector | Min 220 pt | Only compatible published versions; Not set allowed. |
| Client default | C29 · read-only | Full-width row, 44–52 pt | Value, or reason it is unusable. |
| Global default | C29 · read-only | Full-width row, 44–52 pt | For type and locale. |
| Resolved selection | C29 · read-only | Full-width row, 44–52 pt | Value with source; empty when unresolved. |
| Schema compatibility | C43 · read-only status | Min 100 pt | Names the incompatibility. |
| Use global default | C10 · secondary button | 36 pt | Only when the client default is unusable; sets the explicit selection. |

**Actions.** Cancel (default) / Use template. Cancel retains the parent draft.

| English | Italiano |
|---|---|
| Document type | Tipo di documento |
| Document locale | Lingua del documento |
| Explicit selection | Scelta per questo documento |
| Client default | Predefinito del cliente |
| Global default | Predefinito generale |
| Resolved selection | Modello applicato |
| Schema compatibility | Compatibilità dello schema |
| Use global default ({template}) | Usa il predefinito generale ({template}) |
| The default template is no longer available. Choose another. | Il modello predefinito non è più disponibile. Scegline un altro. |
| This default is not compatible with {locale} or this document schema. | Questo predefinito non è compatibile con {locale} o con lo schema del documento. |
| No compatible template. Add or publish one in Templates. | Nessun modello compatibile. Aggiungine o pubblicane uno in Modelli. |
| Cancel | Annulla |
| Use template | Usa modello |

**States and acceptance.** Ready, loading, not set, inherited, incompatible client default, missing default, validation pending, no compatible template (Use template unavailable, link to V28), load failure. Changing locale re-resolves. Preview does not number or issue.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V120-choose-document-template-light.png) · [Dark](mockups/V120-choose-document-template-dark.png).

**Light theme**

![V120-choose-document-template — light](mockups/V120-choose-document-template-light.png)

**Dark theme**

![V120-choose-document-template — dark](mockups/V120-choose-document-template-dark.png)

### V121 — PDF archival validation

**Purpose:** Resolve failed or unavailable PDF/A validation.  
**Navigation context:** Invoices · `reconciled` · **Primary action:** Retry validation  
**Source mapping:** TPL-12; TPL-20; TPL-T08 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Default PDF/A-2u for finalized finance. Compile failure blocks all issue; failed/unavailable independent validation blocks verified PDF/A. Retry or explicitly select ordinary PDF for this document; record actual format and decision, no silent downgrade. MCP cannot issue/override.

**Reference scenario (synthetic):** Requested format: PDF/A-2u (default); Compilation: Passed; Independent validator: Unavailable; PDF/A conformance: Unverified — issuance blocked; Alternative: Ordinary PDF · explicit document-specific choice; Issue status: Not issued.

**Action sequence:** Choose ordinary PDF… / Retry validation. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Requested format | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Compilation | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Independent validator | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| PDF/A conformance | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Alternative | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Issue status | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V121-pdf-archival-validation-light.png) · [Dark](mockups/V121-pdf-archival-validation-dark.png).

**Light theme**

![V121-pdf-archival-validation — light](mockups/V121-pdf-archival-validation-light.png)

**Dark theme**

![V121-pdf-archival-validation — dark](mockups/V121-pdf-archival-validation-dark.png)

### V122 — Confirm ordinary PDF

**Purpose:** Explicitly choose ordinary PDF for this issuance.  
**Navigation context:** Invoices · `reconciled` · **Primary action:** Confirm ordinary PDF  
**Source mapping:** TPL-12; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Show actual format, reason, consequence and decision provenance. Continue only to generate/validate ordinary PDF and review issuance; do not imply PDF/A or legal compliance; cancellation keeps prior draft.

**Reference scenario (synthetic):** Original request: PDF/A-2u; Selected alternative: Ordinary PDF; Reason: Independent validator unavailable; Conformance claim: No PDF/A claim; Output status: Not generated yet; Decision scope: This document only.

**Action sequence:** Cancel / Confirm ordinary PDF. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Original request | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Selected alternative | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Reason | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Conformance claim | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Output status | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Decision scope | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V122-confirm-ordinary-pdf-light.png) · [Dark](mockups/V122-confirm-ordinary-pdf-dark.png).

**Light theme**

![V122-confirm-ordinary-pdf — light](mockups/V122-confirm-ordinary-pdf-light.png)

**Dark theme**

![V122-confirm-ordinary-pdf — dark](mockups/V122-confirm-ordinary-pdf-dark.png)

### V123 — Issued document archive

**Purpose:** Inspect immutable PDF and reproduction evidence.  
**Navigation context:** Invoices · `reconciled` · **Primary action:** Open original  
**Source mapping:** TPL-13; TPL-14; TPL-18; TPL-19; TPL-20 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Open stored original via OS; print via OS. Export source/data/actual PDF with manifests and licensing gaps. Regeneration is a distinct rendition with new provenance; cannot replace original.

**Reference scenario (synthetic):** Issued document: INV-2026-042; Actual format: PDF/A-2u · independently passed (fixture); Template version: invoice-standard v3; Snapshot schema / locale: 1 · it-IT; Original PDF hash: Recorded · verified (fixture); Compiler / fonts: Pinned manifest; Reconstruction bundle: Available · licence notices included.

**Action sequence:** Export source bundle / Open original. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Issued document | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Actual format | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Template version | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Snapshot schema / locale | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Original PDF hash | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Compiler / fonts | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Reconstruction bundle | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V123-issued-document-archive-light.png) · [Dark](mockups/V123-issued-document-archive-dark.png).

**Light theme**

![V123-issued-document-archive — light](mockups/V123-issued-document-archive-light.png)

**Dark theme**

![V123-issued-document-archive — dark](mockups/V123-issued-document-archive-dark.png)

### V124 — Backup onboarding

**Purpose:** Guide first destination and separate recovery key setup.  
**Navigation context:** Settings · `reconciled` · **Primary action:** Configure destination  
**Source mapping:** BAK-05; BAK-06; BAK-07; BAK-08; BAK-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C15–C16, C27, C29, C34, C43, C50, C88.

**Layout.** Step group (C88): destination → encryption and recovery identity → confirmation; contextual warning and fixed action bar; single column below 1040 pt.

**Business and interaction rule.** May defer; persistent warning until first verified archive. Default encryption for local and cloud; automatic 24h after setup; 14 daily/8 weekly/12 monthly; stale 48h. Never plaintext fallback. With encryption on, create a new identity file or enter an existing public key; passphrase setup is not offered [ASSUMED, OD-7]. Creating the file happens before confirmation. Reject an identity location inside a backup destination or the Business root, and never overwrite an existing file. “Configure destination” needs the separate-storage confirmation. Scheduled backups need only the public key. Turning encryption off keeps the explicit confidentiality warning and needs no identity.

**Reference scenario (synthetic):** Backup status: No verified backup; Destination: Choose local, external or synced folder; Archive encryption: Enabled (default); Recovery identity: Not configured · keep separately; Schedule / retention: 24h · 14 daily / 8 weekly / 12 monthly; Stale warning: 48h.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Backup status | C43 · read-only status | Full-width row, 44–52 pt | No verified backup until one is verified. |
| Destination | C34 · editable path | Full row; browse 36 pt | Outside the active data directory. |
| Archive encryption | C15 · editable checkbox | Min 32 hit target | Default on; disabling needs explicit warning. |
| Recovery identity method | C16 · editable radio pair | 44 pt rows | New identity file / existing public key. |
| New identity file | C10 button + C34 save location | Full row | Native save dialog; contents never shown. |
| Existing public key | C27 · editable text | Full width | Public recipient only; reject a private key. |
| Recovery identity | C43 · read-only status | Full-width row, 44–52 pt | Not configured / created / configured. |
| Stored separately confirmation | C15 · editable checkbox | Min 32 hit target | Unchecked by default. |
| Schedule / retention | C29 · read-only | Full-width row, 44–52 pt | Defaults; edited in V85. |
| Stale warning | C29 · read-only | Full-width row, 44–52 pt | 48 h default. |

**Actions.** Set up later (default) / Configure destination.

| English | Italiano |
|---|---|
| Set up later | Configura più tardi |
| Configure destination | Configura destinazione |
| Recovery identity | Identità di recupero |
| Create identity file | Crea file di identità |
| Use an existing public key | Usa una chiave pubblica esistente |
| Public key | Chiave pubblica |
| Keep the identity file away from your backups. Without it, encrypted backups cannot be recovered. | Conserva il file di identità separato dai backup. Senza di esso, i backup cifrati non sono recuperabili. |
| I have stored the identity file separately. | Ho conservato il file di identità in un luogo separato. |
| Choose a location outside backup destinations and the Business folder. | Scegli una posizione esterna alle destinazioni di backup e alla cartella aziendale. |
| This is not a valid public key. | Questa non è una chiave pubblica valida. |
| No backup was written because the recovery identity is missing. | Nessun backup è stato scritto perché manca l'identità di recupero. |
| Create a new identity file | Crea un nuovo file di identità |
| Not configured / Created / Configured | Non configurata / Creata / Configurata |

**States and acceptance.** Not configured, creating identity, created but unconfirmed, configured, save failed, invalid key or location, destination set but identity missing (no backup written, never plaintext). Deferral keeps the persistent warning.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V124-backup-onboarding-light.png) · [Dark](mockups/V124-backup-onboarding-dark.png).

**Light theme**

![V124-backup-onboarding — light](mockups/V124-backup-onboarding-light.png)

**Dark theme**

![V124-backup-onboarding — dark](mockups/V124-backup-onboarding-dark.png)

### V125 — Archive recovery drill

**Purpose:** Prove independent recovery without replacing active dataset.  
**Navigation context:** Settings · `reconciled` · **Primary action:** Verify recovery  
**Source mapping:** BAK-09; BAK-10; BAK-11; DATA-03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C29, C34, C43, C48, C50, C92.

**Layout.** Labelled rows, contextual notice and fixed action bar; two-column readouts stack at compact width.

**Business and interaction rule.** Distinguish local/ciphertext integrity from decrypt/restore verification. Select separate recovery identity without logging; isolated non-active data cannot become selectable business. Export recovery instructions. The secret is entered again for each drill. Ciphertext integrity and decryption are separate results. Verify recovery is unavailable until a required secret is provided.

**Reference scenario (synthetic):** Archive: WordLedger-2026-12-06.zip.age; Ciphertext integrity: Passed (fixture); Independent decryption: Not run; Manifest / SQLite / files: Not run; Recovery target: Isolated non-active drill; Active business: Unchanged.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Archive | C34 · editable path | Full row; browse 36 pt | Changing it resets results and clears the secret. |
| Protection | C29 · read-only | Full-width row, 44–52 pt | Detected by backend. |
| Identity file or passphrase | C92 · editable secret | 36 pt control | Only when encrypted [ASSUMED, OD-7]. |
| Ciphertext integrity | C43 · read-only status | Full-width row, 44–52 pt | Never labelled a restore test. |
| Independent decryption | C43 · read-only status | Full-width row, 44–52 pt | Own result. |
| Manifest / SQLite / files | C43 · read-only status | Full-width row, 44–52 pt | Own result. |
| Recovery target | C29 · read-only | Full-width row, 44–52 pt | Isolated, non-active. |
| Active business | C29 · read-only | Full-width row, 44–52 pt | Unchanged. |

**Actions.** Cancel (default) / Recovery instructions / Verify recovery.

| English | Italiano |
|---|---|
| Ciphertext integrity | Integrità del testo cifrato |
| Independent decryption | Decifratura indipendente |
| Recovery instructions | Istruzioni di recupero |
| Verify recovery | Verifica il recupero |
| Cancel | Annulla |

**States and acceptance.** Ready, secret required, verifying, passed, failed (per result row; secret field focused), not run. Export of recovery instructions reports success only after the file is written.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V125-archive-recovery-drill-light.png) · [Dark](mockups/V125-archive-recovery-drill-dark.png).

**Light theme**

![V125-archive-recovery-drill — light](mockups/V125-archive-recovery-drill-light.png)

**Dark theme**

![V125-archive-recovery-drill — dark](mockups/V125-archive-recovery-drill-dark.png)

### V126 — Pre-operation backup blocked

**Purpose:** Block change to existing dataset until backup verified.  
**Navigation context:** Settings · `reconciled` (also from the startup check) · **Primary action:** Retry backup  
**Source mapping:** BAK-12; DATA-01; MIG-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, amended in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C29, C43, C48, C50.

**Layout.** Labelled rows, contextual notice and fixed action bar. For a schema upgrade it is a full window without sidebar, reached from the startup check.

**Business and interaction rule.** Migration/restore/schema upgrade cannot activate if pre-operation backup fails. Preserve active business/source; first empty import does not require existing-data backup. Report reason and safe retry. For a schema upgrade, the safe action is “Close WordLedger” and “Choose backup destination” opens V124, so a user who deferred onboarding is not trapped. A destination chosen there is used for this backup without writing to the not-yet-upgraded database, and is saved after the upgrade.

**Reference scenario (synthetic):** Requested operation: Restore existing business; Active dataset: Present; Pre-operation backup: Failed · destination unavailable; Activation: Blocked; Existing dataset and source: Unchanged.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Requested operation | C29 · read-only | Full-width row, 44–52 pt | Migration, restore or schema upgrade. |
| Active dataset | C29 · read-only | Full-width row, 44–52 pt | Present / not confirmed. |
| Pre-operation backup | C43 · read-only status | Full-width row, 44–52 pt | Failure reason, sanitized. |
| Activation | C43 · read-only status | Full-width row, 44–52 pt | Blocked. |
| Existing dataset and source | C29 · read-only | Full-width row, 44–52 pt | “Unchanged” only when the backend confirms it. |

**Actions.** Restore/migration: Cancel (default) / Retry backup. Schema upgrade: Close WordLedger (default) / Choose backup destination / Retry backup.

| English | Italiano |
|---|---|
| Schema upgrade | Aggiornamento dello schema |
| Cancel | Annulla |
| Close WordLedger | Chiudi WordLedger |
| Choose backup destination | Scegli la destinazione del backup |
| Retry backup | Riprova il backup |

**States and acceptance.** Blocked, retrying, retry failed, backup verified (continue the requested operation), destination not configured. No state permits the operation without a verified backup.

**Reference images (ratified 0.5; stale for this amendment, replacement outstanding):** [Light](mockups/V126-pre-operation-backup-blocked-light.png) · [Dark](mockups/V126-pre-operation-backup-blocked-dark.png).

**Light theme**

![V126-pre-operation-backup-blocked — light](mockups/V126-pre-operation-backup-blocked-light.png)

**Dark theme**

![V126-pre-operation-backup-blocked — dark](mockups/V126-pre-operation-backup-blocked-dark.png)

### V127 — Reconcile external file changes

**Purpose:** Non-destructive scan result with explicit user decisions.  
**Navigation context:** Files · `reconciled` · **Primary action:** Review selected change  
**Source mapping:** FILE-02; FILE-03; FILE-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Classify new/modified/missing/possible moved; retain associations, uncertain matches require review; archived hash change is integrity incident not new version. Respect granted paths; no attachment indexing.

**Reference scenario (synthetic):** source.docx: Modified · managed; reference.pdf: Missing · retain linked association; delivery-v2.docx: Possible rename · review match; notes.txt: Newly discovered · review association; INV-2026-042.pdf: Integrity incident · expected hash retained.

**Action sequence:** Rescan / Review selected change. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| source.docx | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| reference.pdf | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| delivery-v2.docx | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| notes.txt | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| INV-2026-042.pdf | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V127-reconcile-external-file-changes-light.png) · [Dark](mockups/V127-reconcile-external-file-changes-dark.png).

**Light theme**

![V127-reconcile-external-file-changes — light](mockups/V127-reconcile-external-file-changes-light.png)

**Dark theme**

![V127-reconcile-external-file-changes — dark](mockups/V127-reconcile-external-file-changes-dark.png)

### V128 — Associate or adopt files

**Purpose:** Make copy, move, link and adopt consequences explicit.  
**Navigation context:** Files · `reconciled` · **Primary action:** Review association  
**Source mapping:** FILE-01; FILE-02; FILE-03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Drag/drop defaults to copy. Move/link explicit; adopt existing folder without relocation; outside Business root linked unless explicit managed configuration. Verify conflicts; no overwrite. Linked content backup opt-in.

**Reference scenario (synthetic):** Selected source: /external/reference.pdf; Default action: Copy into managed storage; Alternative actions: Move · Link · Adopt existing folder; Target association: J-1042; Collision check: No collision (fixture); Backup policy: Managed included; linked content explicit opt-in.

**Action sequence:** Cancel / Review association. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Selected source | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Default action | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Alternative actions | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Target association | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Collision check | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Backup policy | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V128-associate-or-adopt-files-light.png) · [Dark](mockups/V128-associate-or-adopt-files-dark.png).

**Light theme**

![V128-associate-or-adopt-files — light](mockups/V128-associate-or-adopt-files-light.png)

**Dark theme**

![V128-associate-or-adopt-files — dark](mockups/V128-associate-or-adopt-files-dark.png)

### V129 — Remove file reference

**Purpose:** Separate unlink from deleting original.  
**Navigation context:** Files · `reconciled` · **Primary action:** Remove reference  
**Source mapping:** FILE-03; FILE-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Unlink leaves original; file deletion separately confirmed, trash when supported, permanent warning if not. Finalized financial artifacts cannot be overwritten/deleted by generic operations.

**Reference scenario (synthetic):** Selected item: reference.pdf; Storage: Linked outside Business root; Action: Remove association only; External original: Will remain unchanged; Delete original: Separate action; never implicit.

**Action sequence:** Cancel / Remove reference. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Selected item | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Storage | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Action | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| External original | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Delete original | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V129-remove-file-reference-light.png) · [Dark](mockups/V129-remove-file-reference-dark.png).

**Light theme**

![V129-remove-file-reference — light](mockups/V129-remove-file-reference-light.png)

**Dark theme**

![V129-remove-file-reference — dark](mockups/V129-remove-file-reference-dark.png)

### V130 — Time entry correction

**Purpose:** Correct tracked duration and preserve audit.  
**Navigation context:** Jobs · `reconciled` · **Primary action:** Review correction  
**Source mapping:** OTHER-14; CAP-03 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Show recorded and proposed interval/duration, reason and affected job; persist sessions after crash/restart; explicitly confirm application to billable hourly quantity separately. No automatic invoicing.

**Reference scenario (synthetic):** Job: J-1042; Recorded session: 09:00–10:30 · 1 h 30 min; Proposed duration: 1 h 15 min; Reason: Break not recorded; Billable quantity: Unchanged until explicit transfer; Audit: Prior value retained.

**Action sequence:** Cancel / Review correction. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Job | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Recorded session | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Proposed duration | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Reason | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Billable quantity | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Audit | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V130-time-entry-correction-light.png) · [Dark](mockups/V130-time-entry-correction-dark.png).

**Light theme**

![V130-time-entry-correction — light](mockups/V130-time-entry-correction-light.png)

**Dark theme**

![V130-time-entry-correction — dark](mockups/V130-time-entry-correction-dark.png)

### V131 — Dashboard configuration

**Purpose:** Configure predefined widgets only.  
**Navigation context:** Overview · `reconciled` · **Primary action:** Save layout  
**Source mapping:** OTHER-12; UX-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Visibility and keyboard ordering of predefined due jobs, invoices, projects and FX metrics; no free-form dashboard designer. Persist separately from business data.

**Reference scenario (synthetic):** Due jobs: Visible · position 1; Overdue / unpaid invoices: Visible · position 2; Projects: Visible · position 3; Realized FX: Visible · position 4; Potential FX exposure: Visible · position 5; Custom widgets: Not supported.

**Action sequence:** Reset defaults / Save layout. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Due jobs | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Overdue / unpaid invoices | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Projects | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Realized FX | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Potential FX exposure | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Custom widgets | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V131-dashboard-configuration-light.png) · [Dark](mockups/V131-dashboard-configuration-dark.png).

**Light theme**

![V131-dashboard-configuration — light](mockups/V131-dashboard-configuration-light.png)

**Dark theme**

![V131-dashboard-configuration — dark](mockups/V131-dashboard-configuration-dark.png)

### V132 — Client account statement

**Purpose:** Prepare printable authoritative client statement.  
**Navigation context:** Clients · `reconciled` · **Primary action:** Generate statement  
**Source mapping:** OTHER-19; TPL-06; TPL-07; FIN-03; FIN-06; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Scope client/period and currency basis; include invoices, credits, settlements, fees and balances as applicable; choose Italian or English independent of UI. Typst output from snapshot, no arbitrary report designer.

**Reference scenario (synthetic):** Client: Aster Languages; Period: December 2026; Document locale: Italian (it-IT); Template: Client account statement · v1; Opening balance: EUR 0.00; Invoice / payment: EUR 285.00 / EUR 190.00; Closing balance: EUR 95.00.

**Action sequence:** Preview / Generate statement. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Client | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Period | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Document locale | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Template | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Opening balance | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Invoice / payment | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Closing balance | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V132-client-account-statement-light.png) · [Dark](mockups/V132-client-account-statement-dark.png).

**Light theme**

![V132-client-account-statement — light](mockups/V132-client-account-statement-light.png)

**Dark theme**

![V132-client-account-statement — dark](mockups/V132-client-account-statement-dark.png)

### V133 — Structured import scenario

**Purpose:** Configure reusable CSV/XLSX mapping.  
**Navigation context:** Settings · `reconciled` · **Primary action:** Preview import  
**Source mapping:** OTHER-15; MIG-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Choose CSV or XLSX, worksheet if applicable, encoding for CSV, typed field mapping, duplicate/insert/update policy and preview; report row errors; no mutation before commit. Preserve unsupported legacy format data separately.

**Reference scenario (synthetic):** Input format: XLSX; Worksheet: Jobs; Scenario: Client jobs · v2; Matching key: Client + legacy job code; Duplicate policy: Review / skip / explicit update; Preview: 24 valid · 2 rows need review.

**Action sequence:** Cancel / Preview import. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Input format | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Worksheet | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Scenario | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Matching key | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Duplicate policy | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Preview | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V133-structured-import-scenario-light.png) · [Dark](mockups/V133-structured-import-scenario-dark.png).

**Light theme**

![V133-structured-import-scenario — light](mockups/V133-structured-import-scenario-light.png)

**Dark theme**

![V133-structured-import-scenario — dark](mockups/V133-structured-import-scenario-dark.png)

### V134 — Structured export options

**Purpose:** Export scoped CSV, JSON or XLSX.  
**Navigation context:** Jobs · `reconciled` · **Primary action:** Export records  
**Source mapping:** OTHER-18; UX-05; CAP-02 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Explicit fields, filters, locale vs canonical formats, currency semantics and external destination; respect permissions. CLI allowed external export; MCP bulk export unavailable. Portable archive separate.

**Reference scenario (synthetic):** Format: XLSX; Scope: Current filters · 24 jobs; Columns: Visible columns; Numbers / dates: Typed spreadsheet values; Currency: ISO code retained; Destination: Choose external file.

**Action sequence:** Cancel / Export records. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Format | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Scope | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Columns | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Numbers / dates | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Currency | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Destination | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V134-structured-export-options-light.png) · [Dark](mockups/V134-structured-export-options-dark.png).

**Light theme**

![V134-structured-export-options — light](mockups/V134-structured-export-options-light.png)

**Dark theme**

![V134-structured-export-options — dark](mockups/V134-structured-export-options-dark.png)

### V135 — Proposal execution result

**Purpose:** Explain executed or failed proposal with audit.  
**Navigation context:** Overview · `reconciled` · **Primary action:** View audit  
**Source mapping:** PROP-02; PROP-03; PROP-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Pending→Approved→Executed/Failed/Stale. Exactly-once execution, revalidate revisions/expiry/source grant, no silent retry. Imported/restored proposals inert. Show resulting IDs and audit evidence only after commit.

**Reference scenario (synthetic):** Proposal: AP-0042; Action: Register EUR 1,200 payment; Review: Approved exact immutable payload; Execution: Executed (fixture); Allocation result: EUR 1,000 + EUR 200; Audit / receipt: Recorded · PAY-2026-031.

**Action sequence:** Back / View audit. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Proposal | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Action | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Review | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Execution | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Allocation result | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Audit / receipt | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V135-proposal-execution-result-light.png) · [Dark](mockups/V135-proposal-execution-result-dark.png).

**Light theme**

![V135-proposal-execution-result — light](mockups/V135-proposal-execution-result-light.png)

**Dark theme**

![V135-proposal-execution-result — dark](mockups/V135-proposal-execution-result-dark.png)

### V136 — Knowledgebase external edit conflict

**Purpose:** Reconcile Markdown edited outside the app.  
**Navigation context:** Knowledgebase · `reconciled` · **Primary action:** Review changes  
**Source mapping:** OTHER-13; FILE-04; UX-04 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Retain both drafts and source associations; detect modified/missing/ambiguous path, reload or compare explicitly; no overwrite. Search article text, not attachments.

**Reference scenario (synthetic):** Article: Client style notes.md; Category: Clients / Aster; External change: Detected; Local draft: Unsaved changes retained; Resolution: Compare versions before saving.

**Action sequence:** Keep editing / Review changes. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Article | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Category | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| External change | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Local draft | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Resolution | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V136-knowledgebase-external-edit-conflict-light.png) · [Dark](mockups/V136-knowledgebase-external-edit-conflict-dark.png).

**Light theme**

![V136-knowledgebase-external-edit-conflict — light](mockups/V136-knowledgebase-external-edit-conflict-light.png)

**Dark theme**

![V136-knowledgebase-external-edit-conflict — dark](mockups/V136-knowledgebase-external-edit-conflict-dark.png)

### V137 — Flags and special statuses

**Purpose:** Configure names and colors for supplementary statuses.  
**Navigation context:** Settings · `reconciled` · **Primary action:** Save status  
**Source mapping:** OTHER-10; OTHER-11; UX-05 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** Color never sole signal. Custom status cannot change domain lifecycle, billing or settlement state. Preserve stable IDs and historical references.

**Reference scenario (synthetic):** Name: Awaiting terminology; Color: Amber; Applies to: Jobs / projects; Structural status: Unchanged; Existing references: Retained.

**Action sequence:** Cancel / Save status. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Name | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Color | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Applies to | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Structural status | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Existing references | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V137-flags-and-special-statuses-light.png) · [Dark](mockups/V137-flags-and-special-statuses-dark.png).

**Light theme**

![V137-flags-and-special-statuses — light](mockups/V137-flags-and-special-statuses-light.png)

**Dark theme**

![V137-flags-and-special-statuses — dark](mockups/V137-flags-and-special-statuses-dark.png)

### V138 — Local diagnostics export

**Purpose:** Review local redacted diagnostics and renderer information.  
**Navigation context:** Settings · `reconciled` · **Primary action:** Export diagnostics  
**Source mapping:** DIST-02; GUI-TECH-01; ARCH-09 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design; implementation and acceptance not verified.  
**Components:** C10–C12, C21, C29, C30–C32, C43, C50–C54, C75–C91 as applicable.

**Layout.** Task-specific review or configuration page: exact labelled rows, contextual notice and fixed action bar; wide 2-column readouts may stack at compact width. Editable fields use typed controls, not generic text readouts; action eligibility from backend. See synthetic example and view rule.

**Business and interaction rule.** No telemetry/account/automatic crash upload. Explicit manual export; omit secrets and business data; show actual adapter/backend, app version and platform when available. Device loss reports recoverable error; no assumed fallback.

**Reference scenario (synthetic):** Application: WordLedger · local build; Graphics backend: Vulkan (fixture); Telemetry / crash uploads: Disabled · none; Diagnostic content: Redacted local report; Destination: Choose external file.

**Action sequence:** Cancel / Export diagnostics. Cancel/back retains the parent draft; success only after backend confirmation.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Application | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Graphics backend | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Telemetry / crash uploads | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Diagnostic content | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |
| Destination | Typed control or readout per view rule; C81–C91 | Full-width labelled row, 44–52pt; amount right-aligned | Use exact backend values; editable inputs only for explicitly selected draft/setting; no inferred success or unsupported actions. |

**States and acceptance.** Ready, unavailable/empty, loading and error states as applicable; no fabricated data. Preserve navigation context; keyboard and accessible text alternatives for any painted region. Verify action eligibility and theme/density scaling.

**Reference images:** [Light](mockups/V138-local-diagnostics-export-light.png) · [Dark](mockups/V138-local-diagnostics-export-dark.png).

**Light theme**

![V138-local-diagnostics-export — light](mockups/V138-local-diagnostics-export-light.png)

**Dark theme**

![V138-local-diagnostics-export — dark](mockups/V138-local-diagnostics-export-dark.png)


### V139 — Database cannot be opened

**Purpose:** Protect data when the database needs an upgrade or cannot be opened, and say what to do.  
**Navigation context:** Startup · `state` · **Primary action:** Close WordLedger  
**Source mapping:** DATA-01; BAK-12 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, added in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C01, C10–C11, C29, C48, C70, C74.

**Layout.** Full window in the native frame: no sidebar, global search, footer status or business data. One centred column, max 600 pt, 24 pt padding, 16 pt section gaps; title 24, body 14. The column scrolls; the action bar stays visible.

```text
+-- native title bar ------------------------------------+
|        [icon] Heading (focus target)                   |
|        Explanation                                     |
|        Versions / stage / reason / backup (read-only)  |
|                  [secondary] [other] [safe default]    |
+--------------------------------------------------------+
```

| Window width | Behavior |
|---:|---|
| ≥ 1280 | Centred 600 pt column |
| 1040–1279 | Same |
| 900–1039 | Same column; actions may wrap to stacked full width, safe action first in Tab order |

**Business and interaction rule.** The check runs before any business view. Writes are refused in every state shown here. A newer schema is blocked entirely, with no read-only browsing [ASSUMED, OD-1] and no restore offer [ASSUMED, OD-3]. An upgrade runs only after one explicit confirmation [ASSUMED, OD-2], and only after a verified pre-upgrade backup; a failed backup goes to V126. **Restore from this view [ASSUMED, OD-11]:** V70 still requires BAK-12's verified backup of the existing dataset. The verified pre-upgrade backup satisfies it only if the backend confirms that no business write has occurred since; otherwise activation stays blocked. The current database files are never deleted. Interface language comes from a locally readable preference, otherwise Italian. CLI/MCP refusal is backend behavior.

| State | Content | Actions (first = safe default) |
|---|---|---|
| Upgrade required | Explanation and forward-only warning | Close WordLedger / Back up and upgrade |
| Backing up | Named stage, indeterminate progress (C70) | Cancel and close (before the commit boundary only) |
| Upgrading | Named stage, indeterminate progress | None; a close request shows why to wait |
| Newer schema | Both schema versions and app version | Close WordLedger / Copy diagnostics |
| Upgrade failed, rollback confirmed | Data unchanged; backup location | Close WordLedger / Retry upgrade / Copy diagnostics |
| Upgrade failed, state not confirmed | No “unchanged” claim | Close WordLedger / Restore a backup (V70) / Copy diagnostics |
| Integrity check failed (damaged) | Reason; last verified backup if known | Close WordLedger / Restore a backup (V70) / Copy diagnostics |
| Cannot access (permissions, lock, disk) | Reason | Close WordLedger / Retry / Copy diagnostics |

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Database schema version | C29 · read-only | Full-width row, 44–52 pt | “Not available” if unreadable. |
| Highest supported schema version | C29 · read-only | Full-width row, 44–52 pt | Backend value. |
| App version | C29 · read-only | Full-width row, 44–52 pt | Build value. |
| Failed stage | C29 · read-only | Full-width row, 44–52 pt | Failure states only. |
| Reason | C29 · read-only | Full-width row, 44–52 pt | Sanitized; no business data or secrets. |
| Pre-upgrade backup | C29 · read-only | Wraps | Location and verification time, or “Not available”. |
| Progress | C48 / C70 · read-only | Full width | Stage text; no invented percentage. |
| Actions | C10–C11 · buttons | 36 pt | No editable fields on this view. |

| English | Italiano |
|---|---|
| Database upgrade required | È necessario aggiornare il database |
| WordLedger will first create and verify a backup. After the upgrade, earlier versions cannot use this database. | WordLedger creerà e verificherà prima un backup. Dopo l'aggiornamento, le versioni precedenti non potranno usare questo database. |
| Creating and verifying the backup… | Creazione e verifica del backup in corso… |
| Upgrading the database… | Aggiornamento del database in corso… |
| The upgrade is being applied. Wait for it to finish before closing WordLedger. | L'aggiornamento è in corso. Attendi il completamento prima di chiudere WordLedger. |
| This database needs a newer WordLedger | Questo database richiede una versione più recente di WordLedger |
| A newer version of WordLedger saved this data. This version will not change it. Install a newer version to open it. | Questi dati sono stati salvati da una versione più recente di WordLedger. Questa versione non li modificherà. Installa una versione più recente per aprirli. |
| Database cannot be opened | Impossibile aprire il database |
| The upgrade failed. Your data has not been changed. | Aggiornamento non riuscito. I tuoi dati non sono stati modificati. |
| The upgrade failed and the database state could not be confirmed. Restore the verified backup. | Aggiornamento non riuscito e non è stato possibile verificare lo stato del database. Ripristina il backup verificato. |
| The database failed its integrity checks. WordLedger will not write to it. Restore a verified backup. | Il database non ha superato i controlli di integrità. WordLedger non vi scriverà. Ripristina un backup verificato. |
| WordLedger cannot access the database. Check permissions, free disk space and other programs using it, then retry. | WordLedger non riesce ad accedere al database. Controlla i permessi, lo spazio su disco e gli altri programmi che lo usano, poi riprova. |
| Database schema version | Versione dello schema del database |
| Highest supported schema version | Versione massima dello schema supportata |
| App version | Versione dell'app |
| Failed stage | Fase non riuscita |
| Reason | Motivo |
| Pre-upgrade backup | Backup precedente all'aggiornamento |
| Not available | Non disponibile |
| Close WordLedger | Chiudi WordLedger |
| Back up and upgrade | Esegui backup e aggiorna |
| Cancel and close | Annulla e chiudi |
| Retry upgrade | Riprova l'aggiornamento |
| Retry | Riprova |
| Restore a backup | Ripristina un backup |
| Copy diagnostics | Copia diagnostica |

**States and acceptance.** All rows of the state table, plus “Upgrade succeeded” (continue to normal startup) and diagnostics copied or failed. On a full-page state initial focus is the heading; Tab order follows visual order; Enter never starts an upgrade or restore. State is text plus icon. Verify with newer-schema, failed-migration, disk-full, denied-permission and corrupted-file fixtures; none is run.

**Reference images:** outstanding. No light or dark mockup exists for this view.

### V140 — Payment details

**Purpose:** See what a recorded receipt settled, at which rates.  
**Navigation context:** Payments · `detail` · **Primary action:** Back  
**Source mapping:** FIN-03; FIN-06–07; FIN-09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, added in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10, C29, C32, C38, C40, C43, C74, C77, C84.

**Layout.** Read page: header (identity) → money and FX groups → allocations grid → totals and provenance. Actions in the header; no commit bar.

| Window width | Behavior |
|---:|---|
| ≥ 1280 | Header; money and FX groups side by side; links grid and totals full width |
| 1040–1279 | Two columns only if measured fields fit, otherwise one |
| 900–1039 | One column; actions overflow menu; grid keeps the order and linked-identifier columns frozen and scrolls horizontally |

**Business and interaction rule.** Shared by V140–V142: everything is read-only; all amounts, totals and eligibility come from the backend; nothing is recalculated in the UI; signs are written (“+”, “−”) together with the gain/loss word; “Not available” is never zero; there is no edit, delete or void action. Actions appear only when the backend reports them eligible. Allocations are listed in persistent registration order (FIN-07). A corrected allocation shows its audited before/after values. Needs-review values use the C29/C40 variant [ASSUMED, OD-4]. Enter on a grid row opens the linked record; Alt+Left returns. FX differences are operational indicators and are not added to cash totals.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Payment code | C29 · read-only | Full-width row, 44–52 pt | Copyable. |
| Client | C29 · read-only link | Full-width row, 44–52 pt | Opens V06. |
| Received date | C29 · read-only | Full-width row, 44–52 pt | Localized. |
| Method | C29 · read-only | Full-width row, 44–52 pt | Needs-review variant if unrecognized. |
| Reference | C29 · read-only | Full-width row, 44–52 pt | Copyable. |
| Currency | C29 · read-only | Full-width row, 44–52 pt | ISO code. |
| Notes | C29 · read-only | Full-width row, 44–52 pt | Wraps. |
| Gross received | C84 / C32 · read-only | Read-only row; amount right-aligned | Actual recorded value. |
| Bank fee | C84 / C32 · read-only | Read-only row; amount right-aligned | Amount, currency, base value, rate and date (FIN-11). |
| Net received | C84 / C32 · read-only | Read-only row; amount right-aligned | Observed value. |
| Unallocated | C32 · read-only | Read-only row; amount right-aligned | Native and base. |
| Payment rate | C77 · read-only | Full-width row, 44–52 pt | Rate, direction, effective date, source, base value. |

**Invoice allocations grid** (C38/C40, all read-only): order, invoice, invoice-currency amount, payment-currency amount, implied cross rate, invoice rate, historical base value, gross settlement base value, realized FX, allocation date, origin (posted, imported, derived from legacy data, corrected).

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| FX gains, losses and net | C32 · read-only | Read-only row; amount right-aligned | Three separate backend totals. |
| Calculation policy and import source | C29 · read-only | Full-width row, 44–52 pt | Policy version and provenance. |
| Back | C10 · secondary button | 36 pt | Default action. |
| Review correction | C10 · secondary button | 36 pt | Opens V111 when eligible. |

| English | Italiano |
|---|---|
| Payment details | Dettagli pagamento |
| Payment code | Codice pagamento |
| Client | Cliente |
| Received date | Data di incasso |
| Method | Metodo di pagamento |
| Reference | Riferimento |
| Currency | Valuta |
| Notes | Note |
| Gross received | Importo lordo incassato |
| Bank fee | Commissione bancaria |
| Net received | Netto incassato |
| Unallocated | Non allocato |
| Payment rate | Cambio del pagamento |
| Invoice allocations | Allocazioni alle fatture |
| Order | Ordine |
| Invoice | Fattura |
| Invoice-currency amount | Importo in valuta fattura |
| Payment-currency amount | Importo in valuta pagamento |
| Implied cross rate | Tasso incrociato implicito |
| Invoice rate | Cambio della fattura |
| Historical base value | Controvalore storico |
| Gross settlement base value | Controvalore lordo del regolamento |
| Realized FX | Differenza cambio realizzata |
| Allocation date | Data di allocazione |
| Origin | Origine |
| Posted | Registrata |
| Imported | Importata |
| Derived from legacy data | Derivata dai dati precedenti |
| Corrected | Rettificata |
| Before correction / After correction | Prima della rettifica / Dopo la rettifica |
| Realized exchange gain | Utile su cambi realizzato |
| Realized exchange loss | Perdita su cambi realizzata |
| Realized exchange net | Netto su cambi realizzato |
| Calculation policy | Criterio di calcolo |
| Import source | Origine dell'importazione |
| No allocations. The full amount is unallocated. | Nessuna allocazione. L'intero importo è non allocato. |
| Exchange difference not available: the imported evidence is incomplete. | Differenza cambio non disponibile: i dati importati sono incompleti. |
| Gross amount and fee are not available. Only the net amount was recorded. | Importo lordo e commissione non disponibili. È stato registrato solo l'importo netto. |
| This record was not found. | Record non trovato. |
| Back | Indietro |
| Review correction | Rivedi la rettifica |

**States and acceptance.** Loading; load failed with Retry (C74, never an empty success); not found; incomplete legacy evidence (FX and dependent totals “Not available”); needs review; corrected allocations; action unavailable with reason; refreshed after a change elsewhere. No allocations; gross/fee split unknown (net shown, gross and fee not invented). Verify FIN-FX-T01–05, T13–15 display.

**Reference images:** outstanding. No light or dark mockup exists for this view.

### V141 — Refund details

**Purpose:** See what a refund settled, at which rates.  
**Navigation context:** Refunds · `detail` · **Primary action:** Back  
**Source mapping:** FIN-03; FIN-07–09; FIN-11 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, added in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10, C29, C32, C38, C40, C43, C74, C77, C84.

**Layout.** As V140, with credit note allocations.

| Window width | Behavior |
|---:|---|
| ≥ 1280 | Header; money and FX groups side by side; links grid and totals full width |
| 1040–1279 | Two columns only if measured fields fit, otherwise one |
| 900–1039 | One column; actions overflow menu; grid keeps the order and linked-identifier columns frozen and scrolls horizontally |

**Business and interaction rule.** Shared V140 rules apply. A refund is actual outgoing money; net outflow is gross plus fee. Refund FX is historical credit base value less gross refund base value. Prior payment FX on the original invoice is shown alongside, separately labelled; each is reported once and the UI never adds them together (FIN-08).

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Refund code | C29 · read-only | Full-width row, 44–52 pt | Copyable. |
| Client | C29 · read-only link | Full-width row, 44–52 pt | Opens V06. |
| Refund date | C29 · read-only | Full-width row, 44–52 pt | Localized. |
| Method | C29 · read-only | Full-width row, 44–52 pt | Needs-review variant if unrecognized. |
| Reference | C29 · read-only | Full-width row, 44–52 pt | Copyable. |
| Currency | C29 · read-only | Full-width row, 44–52 pt | ISO code. |
| Notes | C29 · read-only | Full-width row, 44–52 pt | Wraps. |
| Gross refunded | C84 / C32 · read-only | Read-only row; amount right-aligned | Actual recorded value. |
| Bank fee | C84 / C32 · read-only | Read-only row; amount right-aligned | Amount, currency, base value, rate, date. |
| Net outflow | C84 / C32 · read-only | Read-only row; amount right-aligned | Gross plus fee. |
| Unallocated | C32 · read-only | Read-only row; amount right-aligned | Native and base. |
| Refund rate | C77 · read-only | Full-width row, 44–52 pt | Rate, direction, effective date, source, base value. |

**Credit note allocations grid** (read-only): order, credit note, credit-currency amount, refund-currency amount, implied cross rate, refund rate, historical base value, refund base value, realized FX, date, origin.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Refund FX gains, losses and net | C32 · read-only | Read-only row; amount right-aligned | Backend totals. |
| Payment FX on original invoices | C32 · read-only | Read-only row; amount right-aligned | Reference only; labelled separately. |
| Calculation policy and import source | C29 · read-only | Full-width row, 44–52 pt | Provenance. |
| Back | C10 · secondary button | 36 pt | Default action. |
| Review correction | C10 · secondary button | 36 pt | Opens V111 when eligible. |

| English | Italiano |
|---|---|
| Refund details | Dettagli rimborso |
| Refund code | Codice rimborso |
| Refund date | Data del rimborso |
| Gross refunded | Importo lordo rimborsato |
| Net outflow | Uscita netta |
| Refund rate | Cambio del rimborso |
| Credit note allocations | Allocazioni alle note di credito |
| Credit note | Nota di credito |
| Credit-currency amount | Importo in valuta della nota di credito |
| Refund-currency amount | Importo in valuta del rimborso |
| Refund base value | Controvalore del rimborso |
| Refund exchange difference | Differenza cambio sui rimborsi |
| Payment exchange difference on original invoices | Differenza cambio sui pagamenti delle fatture originali |
| Date | Data |

**States and acceptance.** Loading; load failed with Retry (C74, never an empty success); not found; incomplete legacy evidence (FX and dependent totals “Not available”); needs review; corrected allocations; action unavailable with reason; refreshed after a change elsewhere. No allocations; gross/fee split unknown. Verify FIN-FX-T10–12, T14, T20 display.

**Reference images:** outstanding. No light or dark mockup exists for this view.

### V142 — Credit note details

**Purpose:** Follow a credit from its invoice to its refunds.  
**Navigation context:** Credit notes · `detail` · **Primary action:** Open original  
**Source mapping:** FIN-03; FIN-07–09; TPL-13 (v0.18; see traceability matrix).  
**Scope:** MVP — approved design, added in UI-CANON-0.6; implementation and acceptance not verified.  
**Components:** C10–C11, C29, C32, C38, C40, C43, C74, C77, C87.

**Layout.** Header → amounts and credit split → historical FX → original invoice link and refund allocations → totals, provenance and immutable document.

| Window width | Behavior |
|---:|---|
| ≥ 1280 | Header; money and FX groups side by side; links grid and totals full width |
| 1040–1279 | Two columns only if measured fields fit, otherwise one |
| 900–1039 | One column; actions overflow menu; grid keeps the order and linked-identifier columns frozen and scrolls horizontally |

**Business and interaction rule.** Shared V140 rules apply. For issued credit notes; a draft opens V22. The credit inherits the invoice's historical rate. Show the part that reduces the unpaid balance separately from the refundable part. Issuing a credit realizes no FX; refund FX appears from the allocations, alongside the invoice's payment FX, each reported once (FIN-08).

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Credit note number | C29 · read-only | Full-width row, 44–52 pt | Copyable. |
| Client | C29 · read-only link | Full-width row, 44–52 pt | Opens V06. |
| Issue date | C29 · read-only | Full-width row, 44–52 pt | Localized. |
| Reason | C29 · read-only | Full-width row, 44–52 pt | Wraps. |
| Status | C43 · read-only | Full-width row, 44–52 pt | Domain enum. |
| Currency | C29 · read-only | Full-width row, 44–52 pt | ISO code. |
| Total | C32 · read-only | Read-only row; amount right-aligned | Posted value. |
| Tax basis | C29 · read-only | Full-width row, 44–52 pt | Original snapshot. |
| Reduces unpaid balance | C32 · read-only | Read-only row; amount right-aligned | Backend split. |
| Refundable | C32 · read-only | Read-only row; amount right-aligned | Zero is a real value here. |
| Refunded | C32 · read-only | Read-only row; amount right-aligned | Backend total. |
| Remaining refundable | C32 · read-only | Read-only row; amount right-aligned | Backend value. |
| Historical rate and base value | C77 · read-only | Full-width row, 44–52 pt | Inherited from the invoice. |
| Original invoice | C29 · read-only link | Full-width row, 44–52 pt | Opens V20. |

**Refund allocations grid** (read-only): order, refund, date, credit-currency amount, refund-currency amount, implied cross rate, refund rate, historical base value, refund base value, realized FX, origin.

| Visible field / region | Component / type | Geometry / alignment | Behavior and constraints |
|---|---|---|---|
| Refund FX gains, losses and net | C32 · read-only | Read-only row; amount right-aligned | From refund links; “No realized FX on credit issue”. |
| Payment FX on original invoice | C32 · read-only | Read-only row; amount right-aligned | Reference only. |
| Calculation policy, import source and document | C87 · read-only | Full-width row, 44–52 pt | Provenance and archived original. |
| Back | C10 · secondary button | 36 pt | Default action. |
| Open original | C10 · secondary button | 36 pt | Opens V123; explains when no original exists. |
| Record refund | C10 · secondary button | 36 pt | Opens V26 when a refundable amount remains. |

| English | Italiano |
|---|---|
| Credit note details | Dettagli nota di credito |
| Credit note number | Numero nota di credito |
| Issue date | Data di emissione |
| Status | Stato |
| Total | Totale |
| Tax basis | Base fiscale |
| Reduces unpaid balance | Riduce il saldo da incassare |
| Refundable | Rimborsabile |
| Refunded | Rimborsato |
| Remaining refundable | Residuo rimborsabile |
| Historical rate | Cambio storico |
| Original invoice | Fattura originale |
| Refund allocations | Allocazioni dei rimborsi |
| No refunds recorded against this credit note. | Nessun rimborso registrato per questa nota di credito. |
| No refundable amount. | Nessun importo rimborsabile. |
| No realized exchange difference on credit issue. | Nessuna differenza cambio realizzata all'emissione della nota di credito. |
| The original document is not available. | Il documento originale non è disponibile. |
| Open original | Apri originale |
| Record refund | Registra rimborso |
| Refund | Rimborso |
| Reason | Motivo |

**States and acceptance.** Loading; load failed with Retry (C74, never an empty success); not found; incomplete legacy evidence (FX and dependent totals “Not available”); needs review; corrected allocations; action unavailable with reason; refreshed after a change elsewhere. No linked refunds; fully non-refundable credit; original document unavailable. Verify FIN-FX-T10–12 display.

**Reference images:** outstanding. No light or dark mockup exists for this view.

## 12. Visual and interaction acceptance

### 12.1 Required evidence before release

| Test ID | Requirement | Evidence / pass criterion |
|---|---|---|
| DS-T01 | Token conformance | All production view styles read DS semantic roles; palette, type and spacing lint or review; screenshot golden comparisons by theme and scale. |
| DS-T02 | Window geometry | 1440×900, 1280×720, 1040×768, 900×640, 100/125/150/200% OS scaling; no clipped critical controls; form scroll and sticky commit. |
| DS-T03 | Primary job editor | Annotated essentials and Work notes on priority surface; fast keyboard creation and completion in all three modes; explicit rate lookup. |
| DS-T04 | Grid virtualization | Large fixture (proposal: 100k rows), bounded queries and visible-row rendering; stable IDs; sorted entire match set; loaded vs all matches clear. |
| DS-T05 | Draft isolation | Open two jobs, edit both, switch/back/close; independent draft and scroll; stale results ignored; save failure retains raw input. |
| DS-T06 | Exact values | Decimal parsing in Italian/English; zero/null/error distinct; rates with >2 decimals; varied currency scales; money matches domain and snapshots. |
| DS-T07 | Financial workflow | Eligibility, draft/issue, allocation, credit/refund, void, batch preview and retry; confirm once, no duplicate commits. |
| DS-T08 | Authorization | All nine CLI/MCP combinations; GUI-only mode administration; increase review, effective downgrade; concurrent commands, invalid/missing policy fail closed. |
| DS-T09 | Backup/restore | Partial destination failure, last verified protection, remote unknown, encrypted archive vs unencrypted DB, safe staged restore and policy boundary. |
| DS-T10 | Migration | Read-only source, mapping, reconciliation, unknown/deferred preservation, discrepancy blocking and explicit activation. |
| DS-T11 | Accessibility | Keyboard-only complete critical workflows; modal focus/restore; screen-reader roles/names/values, status announcements; Windows and Linux independent evidence. |
| DS-T12 | Localization | Every app-owned screen in Italian and English; native Italian terminology review; long labels and Unicode IME; locale/currency/timezone independence. |
| DS-T13 | Native integration | OS title bar, clipboard, file dialogs, portals, drag/drop alternatives, open/print, Flatpak permissions; no assumed cross-platform parity. |
| DS-T14 | WGPU runtime | Startup, GPU/device loss, suspend/resume, monitor/DPI change, no idle busy loop; explicit failure; Windows primary and Flatpak secondary. |
| DS-T15 | Service-ready facade | GUI never directly mutates SQL; typed local adapter; future service-required error cannot silently fall back; no future controls in MVP. |
| DS-T16 | Error/empty/state gallery | No successful empty view on failure; persistent blocking messages; status and action accessible; recoverable error retains draft/filter. |
| DS-T17 | Content fidelity | Mockup field/route coverage reconciled to exact v0.18; all deviations documented; deferred features absent from production nav. |

The screenshot pack proves only file generation and static visual design examples at reference size; all actual implementation tests are **NOT RUN**. Numerical performance budgets must be approved on representative hardware. Initial engineering targets (proposed, not product claims): input feedback within next rendered frame, no blocking update, bounded table memory, stable idle CPU/GPU, no continuous animations. Capture measured frame time, peak memory, search response latency and keyboard test outcomes in prototype and real app. Do not report unrun checks as PASS.

### 12.2 Visual review checklist

Review a representative image per archetype, both themes, plus all financial/security views. Check action hierarchy, exact token role usage, essential contrast, geometry, label/field association, ellipsis, currency alignment, independent states, no fake empty/loading or remote-verification status. Inspect every image after future automated renders for missing glyphs, overlaps and truncated controls. Use static snapshots for regression only; do not assume handcrafted mockup labels are implementation strings or domain fixtures.


## 13. Localization and accessibility language

Italian default, English fully supported; user-selected UI language persists independently from document language, client locale, regional formatting, currency and timezone. User-authored/imported text stays unchanged. Use stable localization keys and plural/named placeholders; never concatenate sentence fragments. CLI/MCP machine identifiers, JSON keys, exit codes and schema stay language-neutral. Examples shown in English are design fixtures. Proposed glossary for native review:

| English | Italian proposal |
|---|---|
| Overview | Panoramica |
| Client | Cliente |
| Prospect | Potenziale cliente |
| Contact / PM | Referente / PM |
| Project | Progetto |
| Job | Incarico |
| Quote | Preventivo |
| Invoice | Fattura |
| Credit note | Nota di credito |
| Payment / Refund | Pagamento / Rimborso |
| Expense | Spesa |
| Price / Rate | Tariffa |
| Unit price | Tariffa unitaria |
| Work notes | Note di lavoro |
| Assigned / Deadline | Assegnato / Scadenza |
| Completed | Completato |
| Billing / Unbilled | Fatturazione / Da fatturare |
| Outstanding | Importo residuo |
| External access | Accesso esterno |
| Disabled / Read-only / Read & write | Disabilitato / Sola lettura / Lettura e scrittura |
| Last verified backup | Ultimo backup verificato |
| Database unencrypted | Database non cifrato |
| Save changes / Cancel | Salva modifiche / Annulla |
| Choose rate | Scegli tariffa |
| Needs review (0.6) | Da verificare |
| Recovery identity (0.6) | Identità di recupero |

Avoid “job” as untranslated internal identifier in Italian UI unless owner terminology review prefers it. Use date formatting locale, decimal separators, currency ISO code for unambiguous amounts, and explicit time zone when needed. Test accents, RTL and complex scripts in user data as supported by font/text engine; do not promise shaping/bidi behavior without pinned-toolkit evidence. Text and controls maintain contrast and accessible focus; semantic labels for painted charts, calendars, grid cells and icon buttons. Provide keyboard equivalents for all pointer-only interactions.


## 14. Ratification, change control and implementation gates

### 14.1 Approval and precedence

On 12 December 2026 the product owner explicitly approved the reconciled v0.5 design system and requested this UI design bible. The [ratification record](#18-formal-ratification-record) binds the reviewed draft, this editorial consolidation and the unchanged Product Specification v0.18 to SHA-256 digests. The approved visual design, component identities and route/state identities are retained. The historical checksums in Section 18 and the package manifest record the corresponding delivered bytes; it is not a cryptographic signature or a claim that the owner separately inspected those exact bytes after editorial consolidation.

UI-CANON-0.6 is the ratified revision (§14.5, §18.4). It supersedes UI-CANON-0.5, which superseded the older GTK/Libadwaita canon and design drafts. It is the normative UI authority for subsequent design and implementation work, subordinate to Product Specification v0.18 and later explicit owner-approved product decisions. Neither the old canon, derived images, generated inventories, implementation plans nor prototypes may override it. No new product feature or independent business rule is created by a generic component or illustrative fixture.

### 14.2 Change control

1. Record each proposed change with the affected requirement IDs, component IDs and view/state IDs; identify whether it changes product scope, visual tokens, interaction behavior or only a derived artifact.
2. Reconcile against the current product baseline before modifying the canon. Scope, security, financial, or data-preservation changes require explicit product-owner approval under the product specification; visual/interaction changes that depart from this approved canon require approval of the updated design revision.
3. Edit this Markdown master first. Synchronize its machine-readable inventory appendices, mockups, traceability and tests with it. Preserve stable IDs; if an ID must be retired, record the replacement and rationale. Do not silently drop mandatory workflows, introduce new active business selectors, or reintroduce deferred controls.
4. Review the changed views in both themes and required responsive states, and check Italian/English text, keyboard paths, focus semantics and financial/security consequences. Re-run the static package checks; retain evidence for actual runtime acceptance separately.
5. Record the new approval and checksums in a versioned decision/ratification record. Preserve older approved revisions as historical evidence. A regenerated draft is not an approved replacement.

### 14.3 Remaining implementation and release gates

Ratification authorizes implementation of the UI design; it does not waive Product Specification v0.18 acceptance. Before MVP release:

- Implement and validate the egui/wgpu shell, virtualized grid, priority job form, independent editor state, authorization controls, and all required business workflows with the typed backend. Measure responsiveness, idle behavior, DPI, keyboard paths and large-grid performance on representative hardware. Retain the platform-specific evidence required by §12 of the product specification.
- Complete Italian and English catalogs, native Italian terminology review, accessible naming/focus and essential-control usability. A single translated visual fixture is not localization acceptance. Final brand asset selection remains separate from the temporary mockup mark.
- Validate exact money and financial fixtures, operation and field-level registry, Action Proposal lifecycle and revocation, actual 5D migration/reconciliation, archive recovery, file reconciliation, worker restrictions, Typst preview and independently verified PDF/A output. The source-code licence, detailed source mapping, exact wire schemas, expiry/retention parameters and validator packaging are not settled by design approval.
- Run all applicable automated and manual acceptance tests, including the final physical Windows 11 release gate. Record blocked, failed, deferred and not-run checks accurately; never count static images or walking-skeleton tests as acceptance of these new workflows.

### 14.4 Known limitations of this delivery

- Full v0.18 text is reproduced verbatim in Section 21; the design mapping is a design-level traceability artifact, not proof of implementation completeness. The previous source-access blocker is closed. No new product scope, token values, component behavior or mockup pixels were intentionally changed during ratification.
- PNGs are static, synthetic examples. They are not native runtime screenshots, tests of wgpu, accessibility, domain arithmetic, localization, keyboard behavior or performance. Images depict representative states; textual contracts govern all required states, and product rules prevail over an inconsistent image.
- No application or repository code was changed. The historical Python generators remain in the preceding ratified ZIP, isolated from the canon. They reproduce the draft, not this approved editorial consolidation; they are not needed to read the unified document.


### 14.5 Revision UI-CANON-0.6: change record

**Status: approved by the product owner on 12 December 2026** (§18.4). Source: the canon-gap-closure interaction proposal (desk analysis, no user research), checked against v0.18.

**Change type.** Interaction behavior and component contracts, with new view/state and component IDs. No new visual token. No intended product-scope change.

| Gap | Requirements | Amended views | New views | Amended components | New components |
|---|---|---|---|---|---|
| Database cannot be opened | DATA-01; BAK-12 | V70, V126 | V139 | C74 | — |
| Needs-review legacy values | MIG-03; FIN-06 | V77, V99 | — | C29, C40, C43 | — |
| Payment, refund, credit note details | FIN-03; FIN-06–09; FIN-11 | V21, V23, V25 | V140, V141, V142 | — | — |
| Change workflow mode | WF-01 | V35, V75 | — | C81 | — |
| Default templates | TPL-06 | V07, V28, V120 | — | C63 | — |
| Recovery identity | BAK-06; BAK-11 | V70, V124, V125 | — | — | C92 |
| Provider disclosure | MCP-04 | V38, V87 | — | C57 | — |

**Amended IDs:** views V07, V21, V23, V25, V28, V35, V38, V70, V75, V77, V87, V99, V120, V124, V125, V126; components C29, C40, C43, C57, C63, C74, C81. **New IDs:** views V139–V142; component C92. Also amended: header, §9 introduction and §9.1, §10 map and route rules, §11 introduction and index, §13 glossary, §14, §16–17, §19 and §20.

**Decisions.** The recommended defaults below were approved with the revision; `[ASSUMED, OD-n]` marks in the text record their origin.

| ID | Question | Default applied | Where |
|---|---|---|---|
| OD-1 | Newer schema: block, or allow read-only browsing? | Block entirely | V139 |
| OD-2 | Upgrade automatically or after confirmation? | Confirm once; forward-only | V139 |
| OD-3 | Offer restore on the newer-schema screen? | No | V139 |
| OD-4 | Ratify the needs-review treatment of unknown legacy values? | Yes: raw, flagged, read-only, never coerced | C29, C40, C43, V77, V99 |
| OD-5 | Which actions does an unrecognized currency, fee kind or status block? | Any whose result depends on it; the backend lists them | Below |
| OD-6 | Incompatible client default: fall back to global automatically? | No; report and ask | V120 |
| OD-7 | Passphrase archives in MVP; create identities in-app? | Restore accepts both; setup creates or reuses an identity; no passphrase creation | C92, V70, V124, V125 |
| OD-8 | Default granularity | Global per type and locale; client per type | V07, V28 |
| OD-9 | Pin a version or follow the latest? | Pin; show when a newer version exists | C63, V07, V28, V120 |
| OD-10 | Built-ins preset as global defaults? | Yes, Italian and English | V28 |
| OD-11 | How does restore from an unopenable database satisfy BAK-12? (added in this revision) | Pre-upgrade backup counts only with no later business write; otherwise activation stays blocked. Damaged-database recovery with no qualifying backup therefore has no path and needs an owner rule | V139, V70 |

**Needs-review behavior [ASSUMED, OD-4; OD-5].** The wording “needs review” does not come from v0.18: MIG-03 requires preservation, and FIN-06 flags missing or conflicting evidence. The rule rests on FR-DOM-03 in the MVP specification, which is still assumed (OQ-10). An action is disabled only when the backend says so, with the reason beside it; affected totals show “Not available”; aggregates state how many records they exclude. Strings: “Not available because a value needs review.” / “Non disponibile perché un valore è da verificare.”; “Records excluded because a value needs review: {count}” / “Record esclusi perché un valore è da verificare: {count}”.

**Outstanding.**

- Mockups: none exist for V139–V142; the light and dark images of all 16 amended views predate the amendment (for V21, V23 and V25 the change is row activation, not verified against the images). The component atlas does not show C92 or the needs-review variants.
- Review in both themes and required widths, native Italian terminology review, keyboard and screen-reader checks: not done (§14.2 step 4).
- No entry point exists for generating payment or refund summary documents (TPL-06 types); not addressed here.
- V85 still types “Archive encryption” as a path chooser, among other field-type errors in views this revision does not touch.
- V57 has no default-template rows; a new client inherits global defaults until edited in V07.
- §14.2 step 5 requires older approved revisions to be preserved. This file was amended in place, so the ratified 0.5 text of amended items is no longer in it; it is kept in `ui-design-bible-v0.5-ratified.md`.


## 15. Sources and traceability

### Project sources inspected

- [Owner-supplied Product Specification v0.18](#21-original-product-specification-v018), 6 December 2026: normative product baseline. [Traceability](#17-requirement-traceability) maps UI-facing requirements to routes and tests.

- [STATUS.yaml at inspected HEAD](https://github.com/paolo-santucci/wordledger/blob/70437173b8c2c55e2d958f92d0e8499806a7730b/STATUS.yaml): latest named product baseline v0.18, seven milestones, scope changes and owner gates.
- [Cargo.toml](https://github.com/paolo-santucci/wordledger/blob/70437173b8c2c55e2d958f92d0e8499806a7730b/Cargo.toml), [ARCHITECTURE.md](https://github.com/paolo-santucci/wordledger/blob/70437173b8c2c55e2d958f92d0e8499806a7730b/docs/ARCHITECTURE.md), [PHASE-0-VALIDATION.md](https://github.com/paolo-santucci/wordledger/blob/70437173b8c2c55e2d958f92d0e8499806a7730b/docs/PHASE-0-VALIDATION.md): exact walking-skeleton dependencies, boundaries, and retained historical validation status.
- [v0.18 reconciliation notes](#16-reconciliation-with-product-specification-v018): reconciled design changes, acceptance and open requirements.

- Repository [product specification v0.6](https://github.com/paolo-santucci/wordledger/blob/b1af706c8639b8c0e739690a947e34237591337e/docs/wordledger-product-spec-v0.6.md), §§ 1–13: inherited business scope, fields, finance, localization, persistence and backup, future exclusions; historical only; v0.18 supersedes conflicts.
- Repository [ratified UI canon v0.2](https://github.com/paolo-santucci/wordledger/blob/b1af706c8639b8c0e739690a947e34237591337e/docs/canon/ui-design-bible.md): C01–C56, V01–V73 inventory and inherited interaction patterns. Toolkit-specific GTK/Adwaita rules replaced; prior database encryption UI not carried forward.
- Project conversation on 2 Dec 2026: v0.8/v0.9 delta confirmed by prior conversation retrieval, historical context superseded by supplied v0.18. Current user request confirms egui + wgpu and GNOME HIG only as usability/interaction reference.
- `Most important fields for the user.png` (owner-provided annotated TO3000 job dialog): highlighted context, PO, job/service, quantity/unit/rate/total/price lookup, assigned/deadline/completion; Work notes priority inherited from canon.
- TO3000 Workflow Modes Guide, pp. 3–5: project and independent workflows, invoice/payment and quote conversion. Folder Automation Guide, pp. 5–9: managed folders, file navigation and related folders. TO3000 Help, contents pp. 2–10: original client, project, financial, calendar, settings and import/report coverage. RTF Templates Guide, pp. 4–8 and 22–23: original printing/template and job variables; historical reference only, no claim of native RTF compatibility. Custom Queries/Reports guides are legacy preservation context; no current authoring features inferred.

### External technical and usability references (consulted 2 Dec 2026)

- [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/index.html), [Design principles](https://developer.gnome.org/hig/principles.html), [Navigation](https://developer.gnome.org/hig/guidelines/navigation.html), [Accessibility](https://developer.gnome.org/hig/guidelines/accessibility.html). Use interaction principles only, not visual specification.
- [egui upstream architecture](https://github.com/emilk/egui/blob/main/ARCHITECTURE.md), [egui upstream repository](https://github.com/emilk/egui), [egui documentation](https://docs.rs/egui/latest/egui/). eframe, egui-wgpu, optional accessibility and testing are implementation candidates; versions and platform behavior must be pinned and validated.

### Coverage policy

Section 11 links approved UI designs to the supplied v0.18 source. The integrated traceability matrix maps UI-facing requirements and related acceptance fixtures; implementation-only requirements remain backend/build gates rather than invented screens. Historical TO3000 never overrides the current spec. V46–V50 remain deferred. SQLCipher and Option B are post-MVP; fiscal and multiple-business features excluded, not deferred.

## 16. Reconciliation with Product Specification v0.18

**UI revision:** UI-CANON-0.6-20261212 · 2026-12-12  
**Product baseline:** [Owner-supplied complete specification v0.18](#21-original-product-specification-v018), dated 6 December 2026. **Status:** ratified on 12 December 2026; implementation validation pending.

The 0.6 amendments were approved the same day; see §18.4.

The full source is now available. The v0.4 source-access blocker is closed by the user's upload, not by guessing missing requirements. The earlier repository status and walking-skeleton evidence remain historical implementation references (commit `70437173b8c2c55e2d958f92d0e8499806a7730b`); the supplied Markdown governs product scope. See [traceability](#17-requirement-traceability) for the UI-facing requirement map and acceptance references.

| Area | v0.18 correction | Revised surfaces |
|---|---|---|
| Workflow | Mixed first-launch default; Project and Independent remain available; historical projects/jobs and eligible billing visible in all modes; explicit membership changes without folder moves | V03–04, V06, V12, V35, V74–75, V109; C81 |
| Finance | Exact historical and gross settlement amounts, cumulative residuals, cross-currency explicit dual amounts, credit/refund FX, non-destructive as-of valuation, bank fees separate | V20–26, V53, V64–66, V89, V103, V110–116; C82–84 |
| Documents | All TPL-01–20 MVP; both editing modes, versions/portable bundles, template resolution, CPU preview, default verified PDF/A-2u and explicit ordinary PDF alternative, immutable snapshot | V28–30, V63, V65, V91, V104–105, V117–123; C85–87 |
| Files | Copy default; explicit move/link/adopt; managed backup inventory and linked-content opt-in; non-destructive external reconciliation, unlink/delete distinction | V27, V35, V76, V106, V127–129; C79, C89 |
| Backup | 24h schedule after setup, overdue startup retry, encryption on for local and cloud, 14 daily/8 weekly/12 monthly, stale 48h, first-run deferral warning, separate decrypt/restore drill, verified pre-operation backup | V37, V70, V85–86, V124–126; C59, C88 |
| Authorization | Independent GUI-only access policies; exact CLI/MCP operation/field asymmetry, read-only MCP no export/backup, no direct sensitive posting or attachment access; GUI review exact immutable proposals, source revocation and terminal status | V38, V87–88, V100–102, V108, V135; C57–58, C75–76, C80, C90 |
| Migration | 5D primary source; structural evidence but no record-level dataset; read-only stage and reconcile native/base, FX/fees, hashes and legacy payloads; signoff before activation | V36, V67–69, V77, V99, V107, V126 |
| Ancillary | Dashboard predefined widget visibility/order, audited time corrections, Markdown external edits, custom supplementary status, CSV/XLSX import, CSV/JSON/XLSX export, printable account statement, local reminders | V39, V44–45, V53, V82–84, V89, V130–134, V136–137; C91 |
| Product limits | No multiple business selection, no SDI/FatturaPA/fiscal compliance, no telemetry/accounts or crash uploads, SQLCipher/Option B post-MVP, CAT/counting/custom fields/report authoring/sync deferred | V32, V37–38, V55, V70, V138; V46–50 deferred |

### 16.1 Approved decisions and remaining implementation gates

- Approved visual design: petrol-teal accent, Inter, logical points, 216pt navigation sidebar, 36pt standard row and adaptive two-column job editor. The owner explicitly approved the v0.5 design system; see [ratification record](#18-formal-ratification-record). GNOME HIG is interaction guidance only, not a component-aesthetics specification.
- 30 new view/state IDs V109–V138 and 11 new component IDs C81–C91 extend the previous 108/80 inventory. Existing identifiers retained; several existing contracts and representative images corrected. Views may be consolidated in implementation without deleting required behavior, subject to owner approval.
- Static paired mockups represent a selected state, not every possible control condition, locale or window size. Many review/configuration surfaces intentionally share a compact task-page archetype. New images use illustrative English UI; the product must ship Italian first and complete English. Complete localized visual and runtime testing remains required.
- Exact operation/field registry schemas, proposal expiry/retention, PDF/A validation dependency packaging, actual template/preview behavior, source-to-target mapping, real 5D reconciliation, source licence, brand/icon approval and physical Windows acceptance remain implementation or owner gates. No database or application tests were executed in this delivery. Existing Phase 0 results do not prove these designs.
- No GitHub writes. All data in mockups synthetic. The original source Markdown is reproduced verbatim in Section 21 for verification.

## 17. Requirement traceability

**Status:** design-level mapping ratified with UI-CANON-0.5-20261212 and extended to V139–V142, C92 and the amended contracts with UI-CANON-0.6. Not evidence of implementation or passed acceptance. Source: [owner-supplied v0.18](#21-original-product-specification-v018). The route decomposition and component IDs are design choices, not product requirement IDs. Grouped ranges include each clause in that range. Backend/build-only requirements are mapped as constraints, not fabricated user-facing functionality. Individual source clauses remain authoritative.

### 17.1 Requirement matrix

| Requirement | Source | Views/states | Components | Design obligation | Acceptance reference |
|---|---|---|---|---|---|
| EXCL-FISCAL; EXCL-MULTIBUSINESS | §1.1 | V32, V55, V70, V126 | C01, C54, C65 | No SDI/FatturaPA/statutory accounting/legal archive claims; one active business; no selector; isolated restore staging only. | EXCL-MULTIBUSINESS; DIST-T01 |
| PLAT-01–03; ARCH-01–05; GUI-TECH-01 | §2 | All MVP views; V138 | C01–C09, C70, C74 | Pinned egui/eframe/wgpu; platform native chrome/portals; asynchronous backend; GPU failure, DPI and idle checks. Build and platform constraints, not extra product screens. | §12.3; TEST-01–06 |
| UX-01–05 | §3 | V01, V02, V03, V04, V39, V40, V42, V43, V54, V71, V72, V73 | C01–C56, C66, C70–C74 | Independent visual language, priority fields and Work Notes, adaptive editor, independent drafts and virtualized grids. | §12; 100k-job and keyboard/IME/DPI scenarios |
| I18N-01–05 | §3.1 | V31, V55, V120, V132, V134; all MVP views | C01–C92 | Italian first, complete English, independent locale and document language; exact values remain canonical; no untranslated application-owned strings. | I18N-05 |
| CRM-01 | §4 | V05, V06, V07, V08, V09, V10, V11, V52, V57, V58, V59, V78, V92, V94 | C19–C34, C38–C43 | Clients/prospects, contacts, defaults, pricing, marketing, archival with identity/history. | §12 E2E; OTHER-T01 |
| WF-01; WF-03 | §4 | V03, V04, V06, V12, V13, V14, V35, V60, V74, V75, V109 | C19, C51, C81 | Mixed default; project/independent constraints; history remains visible; explicit reassignment and separate folder preview. | WF-T01–03 |
| WF-02; PRICE-01 | §4 | V01, V02, V03, V04, V10, V11, V15, V16, V17, V33, V34, V41, V59, V61, V62, V74 | C19–C22, C31–C33 | Agreed values and source rate; idempotent accepted conversion; exact units, rate, total, status; no deferred counting controls. | WF-T01–03; §12 E2E |
| FIN-01; FIN-02 | §5 | V18, V19, V20, V32, V63, V79, V90, V104, V121, V123 | C32, C33, C51, C62, C63, C78, C86, C87 | Review eligibility, atomic numbering and immutable originals; void preserves number/reason/history; no draft/preview numbering. | FIN-T09A/B; TPL-T14 |
| FIN-03 | §5 | V20, V21, V22, V23, V24, V25, V26, V53, V64, V65, V66, V80, V110, V112, V140, V141, V142 | C61, C62, C82, C84 | Many-to-many allocations, actual cash vs noncash, residuals, linked credit/refund. | FIN-T06–08; FIN-FX-T03–05, T12–14 |
| FIN-04 | §5 | V11, V16, V19, V22, V63, V81, V95, V96, V97, V98, V103 | C21, C32, C62, C77 | Exact currency scale, ordered discount/tax/common bases, historic rates and amounts; no UI arithmetic. | FIN-T01–05B; FIN-FX-T09 |
| FIN-05 | §5 | V44, V51, V53, V79, V80, V81, V89, V132 | C41, C44, C60–C62 | Batch dry-run and explicit actual payment, transactional eligibility; built-in summaries and expenses. | §12 E2E |
| FIN-06 | §5 | V20, V24, V53, V64, V89, V103, V110, V114, V140, V141, V142 | C77, C82, C84 | Actual allocated gross minus historic allocated carrying value; realized gain/loss/net by settlement date, not cash or turnover; missing evidence unavailable. | FIN-FX-T01–06, T13–15, T20 |
| FIN-07 | §5 | V24, V26, V64, V66, V110, V111, V112, V140, V141, V142 | C61, C77, C82 | Cumulative residual, immutable append, exact per-side conservation, audited correction; half-up symmetric about zero. Backend rule only. | FIN-FX-T05, T07–09 |
| FIN-08 | §5 | V21, V22, V25, V26, V65, V66, V112, V114, V141, V142 | C61, C62, C77, C82 | Credit historical rate; unpaid reduction vs refundable; refund FX historical less gross; retain prior realized FX. | FIN-FX-T10–12, T20 |
| FIN-09 | §5 | V24, V26, V64, V66, V110, V112, V140, V141 | C82 | Two explicit native amounts, two rates/base snapshots, implied cross rate; check both bounds and same client. | FIN-FX-T13–14 |
| FIN-10 | §5 | V44, V53, V89, V95, V96, V115, V116 | C83 | Dated valuation from actual as-of residuals; exclude settled/void; liability sign reversed; no posting; incomplete coverage. | FIN-FX-T16–19 |
| FIN-11 | §5 | V24, V26, V44, V53, V64, V66, V89, V113, V114, V115, V140, V141 | C84 | Bank fee separate from gross/net and FX; net-only data cannot fabricate split. | FIN-FX-T15, T20 |
| FIN-T01–09; FIN-FX-T01–20; §5.2–5.4 | §5 | V19, V20, V24, V26, V63, V64, V65, V66, V90, V103, V107, V110, V111, V112, V113, V114, V115, V116, V140, V141, V142 | C21, C32, C61, C62, C77, C82–C84 | Source compatibility examples separate from approved WordLedger policy. Test each authoritative fixture in relevant view and export; never label static images as test evidence. | All listed finance fixtures |
| FILE-01–02 | §6 | V27, V35, V76, V106, V127, V128 | C34, C35, C60, C79, C89 | Root and relative paths, naming, copy default, explicit move/link/adopt, safe collision/rename/relocation, journal and recovery. | FILE-T01–03 |
| FILE-03–04 | §6 | V27, V106, V127, V128, V129, V136 | C79, C89 | Managed vs linked, backup opt-in for linked content, unlink vs delete, missing association retained, archive integrity incident. | FILE-T02–03 |
| TPL-01 | §7 | V28, V29, V30, V123 | C36, C37, C87 | Native Typst/JSON portable contract; compiler worker version pinned. | TPL-T01–02 |
| TPL-02 | §7 | V29, V104, V105 | C48, C78 | Bounded internal worker; async progress/error, no direct worker privilege. | TPL-T01, T11, T14 |
| TPL-03 | §7 | V28, V118, V119 | C63, C85, C87 | Portable ZIP manifest and immutable versions; validate before activation. | TPL-T02 |
| TPL-04 | §7 | V29, V30, V120, V123 | C37, C63, C87 | Versioned typed JSON, canonical/display values and variables, no SQL or secrets. | TPL-T03–04 |
| TPL-05 | §7 | V19, V29, V30, V104 | C32, C36, C62 | Authoritative backend money; Typst presentation; preview golden data. | TPL-T04 |
| TPL-06 | §7 | V07, V28, V120, V132 | C63, C72 | Compatible document types and explicit > client > global default, account statement. | TPL-T03 |
| TPL-07 | §7 | V28, V120, V132 | C63 | Built-ins Italian/English, A4; document language independent of UI. | TPL-T03 |
| TPL-08 | §7 | V117 | C85 | Declared parameters, reset, new draft/version; no WYSIWYG. | TPL-T05 |
| TPL-09 | §7 | V30, V118 | C37, C53, C87 | Advanced local-file Typst editor, draft, external edits, validation and immutable publish. | TPL-T06 |
| TPL-10 | §7 | V30, V119 | C37, C30 | Searchable schema variables, optionality, sample and sanitized diagnostics. | TPL-T06 |
| TPL-11 | §7 | V29, V104, V105, V117 | C36, C48, C78 | CPU preview lazy/cache/cancel/debounce, stale last-valid preview, no issuance. | TPL-T07 |
| TPL-12 | §7 | V104, V105, V121, V122 | C78, C86 | Default PDF/A-2u, independent validation, explicit ordinary PDF alternative only; compile failure blocks. | TPL-T08 |
| TPL-13 | §7 | V20, V118, V123 | C87 | Immutable original PDF/snapshot/provenance; separate rendition and bundle. | TPL-T09, T13 |
| TPL-14 | §7 | V28, V118, V119, V123 | C63, C87 | Version history, safe import/export and rollback by selection; retain dependencies. | TPL-T02, T05, T09 |
| TPL-15 | §7 | V30, V105, V119 | C30, C48, C78 | Restricted resource bundle and budgets, denial/sanitized failure; backend security gate. | TPL-T10–11 |
| TPL-16 | §7 | V30, V118, V119, V123 | C87 | Pinned offline fonts/packages, missing glyphs/licence notices; preserve original. | TPL-T02, T15 |
| TPL-17 | §7 | V91, V119 | C60, C67 | Assisted RTF mapping/recreation, compare output, preserve originals and flag unsupported. | TPL-T12 |
| TPL-18 | §7 | V29, V123 | C36, C87 | OS viewer and print/export; no full integrated PDF viewer. | TPL-T15 |
| TPL-19 | §7 | V123 | C87 | Standalone source/data/PDF bundle with manifest/checksums/compiler instructions and licence limitations. | TPL-T13 |
| TPL-20 | §7 | V63, V65, V104, V105, V121, V122, V123 | C78, C86, C87 | Separate preview/draft/issue/regen/print, revision/policy recheck and recoverable publication. | TPL-T14, T16 |
| MIG-01–03; DATA-01–03 | §8 | V36, V67, V68, V69, V70, V77, V99, V107, V126, V133, V139 | C54, C60, C67, C88, C29, C40, C43, C74, C92 | Read-only 5D primary source; preserve original payloads, stage, reconcile counts/links/FX/fees/hashes, signoff; consistent lossless archive and verified recovery. | BAK-T04–05, T11; §12 E2E |
| SEC-00 | §8.1 | V37, V38 | C65 | Unencrypted SQLite, OS filesystem permissions, no database unlock/key management or OS isolation claim. | SEC-T00 |
| SEC-01–07; SVC-01–08 | §8.1; §10.8 | None in MVP | Future backend contract only | First post-MVP protected local service + SQLCipher; no fake controls or fallback. | SEC-T01–06; SVC-T01–09 (future) |
| BAK-01–04 | §8.2 | V37, V85, V86, V124 | C59, C88 | Independent local/external/synced-folder destinations; no provider API; per-destination verification; active data local. | BAK-T01–02 |
| BAK-05–08 | §8.2 | V37, V85, V86, V124 | C59, C88 | 24h after setup; overdue startup; encryption all destinations default; 14/8/12 retention; 48h stale; remote unknown; last verified protected. | BAK-T03, T06–07, T09–10 |
| BAK-09–12 | §8.2 | V37, V70, V86, V124, V125, V126, V139 | C54, C59, C88, C92 | Stage/verify archive; independent decrypt/restore drill, deferred onboarding warning, verified backup before replacing active data. | BAK-T04–05, T08–11 |
| OTHER-01–05 | §9 | V05, V06, V10, V33, V34, V52, V78, V92, V94 | C19–C22, C38 | Prospects, marketing, service pricing and units. | OTHER-T01 |
| OTHER-06–11; OTHER-20 | §9 | V01, V39, V40, V54, V137 | C23–C25, C38–C43, C66, C71, C73 | Saved compound filters, grouped grids, record/notes/Markdown search, independent drafts; status flags supplementary; no attachment indexing. | OTHER-T01 |
| OTHER-12 | §9 | V44, V89, V114, V115, V131 | C44, C45, C83, C91 | Predefined widget visibility/order only; financial indicators separately labelled. | OTHER-T01 |
| OTHER-13–14 | §9 | V82, V83, V130, V136 | C64, C69, C89 | Hierarchical Markdown and reconciliation; timer persistence/recovery, audited correction and explicit billable transfer. | OTHER-T02–03 |
| OTHER-15–16 | §9 | V84, V93, V133 | C54, C56, C67 | Reusable CSV/XLSX imports, guides and contextual help. | OTHER-T04 |
| OTHER-17 | §9 | V45, V92, V94 | C46, C68 | Day/week/month/timeline, accessible agenda, local in-app/desktop reminders; no sync. | OTHER-T03 |
| OTHER-18–19 | §9 | V53, V56, V89, V132, V134 | C32, C63, C73 | CSV/JSON/XLSX scoped exports and printable bilingual authoritative statements. | OTHER-T04 |
| ACCESS-01–07; AUTH-01–05 | §10.1–3; §10.7 | V38, V87, V88, V108 | C57, C58, C74, C80 | Independent modes, default Disabled, GUI-only changes, confirmation on increase, effective revocation ack, fail closed; no same-user security claim. | ACCESS-T01–10; AUTH-T01–08 |
| ARCH-06–09 | §10.7 | All MVP views; V71, V72, V73, V88, V138 | C48, C53, C74 | Typed backend and separate policy admin, no raw DB/filesystem mutation in GUI, revisions/progress/cancel/idem; conformance tests. | AUTH-T07; §12 |
| CLI-01–04; MCP-01–06; CAP-01–04 | §10.4–5; §10.10–12 | V38, V87, V88, V100, V101, V102, V108 | C57, C58, C75, C76, C80 | Registry operation/field allowlists and current mode; CLI confirmed sensitive actions, no MCP direct definitive operations/export/attachment contents; unknown deny. Catalogue read-only. | CAP-T01–04; CLI-T01–03; MCP-T01–04 |
| PROP-01 | §10.13 | V100, V101 | C75, C76, C90 | Immutable allowlisted sensitive intent, source/grant/revision/expiry; pending no effects or numbering, read-only simulation only. | PROP-T01 |
| PROP-02 | §10.13 | V101 | C76, C90 | GUI-only review, exact amounts and consequence, verify real event; no external approval/execute. | PROP-T02 |
| PROP-03 | §10.13 | V102, V135 | C76, C90 | Revalidate immutable payload, expiry, dataset, revision and grant; invalidation on revocation, no revival on enable. | PROP-T03 |
| PROP-04 | §10.13 | V70, V100, V101, V102, V135 | C90 | Exactly-once commit/audit, recoverable output, failed/stale explicit, restored proposals inert. | PROP-T04–06 |
| CAT; COUNT; CUSTOM; REP; SYNC; CLOUD | §11 | V46, V47, V48, V49, V50 (deferred; no mockups) | None in MVP | Preserve legacy content but no authoring/runner/counting/sync, no fake features. | MIG-03; release scope review |
| BUILD-01–06; TEST-01–06; DIST-01–02 | §12.1–3 | V55, V93, V138; all MVP views | C01, C56, C74 | Per-user Inno Setup/manual Windows update, Flatpak, no telemetry/account, offline, manual diagnostic export. Platform/CI acceptance separate. | DIST-T01–02; §12.3 |

### 17.2 Finance fixture display checklist

The following exact examples are taken from §5.4, not computed by the UI. Each must be exercised through the backend and authorized exports; static illustrations do not establish numerical correctness.

| Fixture | Required display or state | View |
|---|---|---|
| FIN-FX-T01 | 920 historical / 950 receipt / +30 realized / zero native remaining | V110, V114, V140 |
| FIN-FX-T02 | 900 receipt / −20 realized; equal-rate zero subject to residual | V64, V114 |
| FIN-FX-T03 | 368/380/+12; residual USD600; subsequent 552/540/−12; net zero | V110, V111, V115, V140 |
| FIN-FX-T04 | +18 and −4; net +14, allocated receipt EUR950 | V64, V111, V114, V140 |
| FIN-FX-T05 | Residual conservation, advance/non-cash excluded, correction audited, rate edits immutable | V111 |
| FIN-FX-T06 | Legacy supported derived values; missing/conflicting evidence unavailable | V107, V113, V116 |
| FIN-FX-T07 | USD0.33/0.33/0.34 → EUR0.30/0.31/0.31; all four sides and scales | V111 |
| FIN-FX-T08 | Middle correction: audited before/after, no duplicate realization | V111 |
| FIN-FX-T09 | +1.005→1.01, −1.005→−1.01; exact scales and overflow rejection | V64, V111 |
| FIN-FX-T10 | Historical EUR920, refund EUR900, realized +20 | V112, V141, V142 |
| FIN-FX-T11 | Historical EUR920, refund EUR950, realized −30 | V112, V141, V142 |
| FIN-FX-T12 | Credit USD400: unpaid reduction 300, refundable 100; +0.80 and −1.80 on refunds | V112, V141, V142 |
| FIN-FX-T13 | USD1000 / GBP800 / 920 historical / 950 gross / +30 / 1.25 USD/GBP | V110, V140 |
| FIN-FX-T14 | GBP400 each / EUR475 each; +15 and −5, net +10; reject cross-client/over-allocation | V110, V111, V140, V141 |
| FIN-FX-T15 | 920 historical, 950 gross, 5 fee, 945 net, +30 FX; net-only unknown split | V113, V140 |
| FIN-FX-T16 | 920 historical, 980 valuation, +60 potential; refundable USD100 gives −6 | V115 |
| FIN-FX-T17 | +12 realized, 552 historical residual, 588 current, +36 potential | V115 |
| FIN-FX-T18 | Missing dated rate → unavailable and incomplete coverage | V116 |
| FIN-FX-T19 | Rate catalogue update only affects potential; historical values untouched | V95, V96, V115 |
| FIN-FX-T20 | Net turnover 0, gross receipt 950, refund 900, FX +30/+20/net +50, no balances | V114, V141 |

### 17.3 Remaining acceptance

All runtime acceptance is NOT RUN in this delivery. Test the actual egui implementation at native Linux/Flatpak and final physical Windows 11; hosted CI and Wine are development gates, not physical acceptance. Review every view in Italian and English, every critical keyboard/focus path, text expansion and accessibility; validate real sanitized 5D record mapping, independent PDF/A validation and recovery. Product-owner ratification of this UI revision and its visual/layout decisions was recorded on 12 December 2026 (Section 18); implementation and release acceptance remain outstanding.

## 18. Formal ratification record

This record retains the historical approval and artifact digests from the original ratified package. The unified edition is an editorial consolidation; its bytes differ from the historical Markdown files. The digests below identify those original artifacts, not the new unified document. The consolidated ZIP includes a new external integrity manifest; no digest is a digital signature.

| Field | Value |
|---|---|
| Canon | `UI-CANON-0.5-20261212` |
| Product baseline | WordLedger Product Specification v0.18, 6 December 2026 |
| Approval date | 2026-12-12 |
| Status | RATIFIED (UI design); runtime and release acceptance NOT RUN for this delivery |
| Supersedes | UI-CANON-0.2 (GTK/Libadwaita); design system drafts v0.3–v0.5 |
| Approval source | Product owner's explicit project-conversation message following the v0.5 ZIP delivery |

### 18.1 Approval evidence

Owner message: “approved write a reconciliated ui-design-bible”.

The preceding deliverable was `WordLedger-Design-System-v0.5-spec-v0.18.zip` with 91 components, 138 view/state IDs, 133 MVP view/state entries, five deferred IDs and 282 static mockups. The approval is applied to that design. This ratification edition changes approval metadata, canon precedence, change-control wording and packaging of historical generators. It does not claim that the owner separately reviewed or signed the final editorial bytes, nor does it approve implementation results, a release, a new product scope or the pending implementation plan.

### 18.2 Binding digests (SHA-256)

| Artifact | Digest |
|---|---|
| Approved original v0.5 ZIP | `24a28a80d3028d99e2c133e335fd608350626e6432065ebb66e2c029f8975eb3` |
| Approved original UI design bible (draft) | `11095a79679c15dbe08c9cd4297576448fe48abb93b071fef648f1733062bb14` |
| Original view inventory (draft) | `c1bf91961103a0522ca94bee22a85119f47b366e461d8c145b6792313b442928` |
| Unchanged supplied product specification | `c4ec4fddce5e6b0f13a5bc40ea629917c2f695282854ff07579eb8210fb92bfc` |
| Original ratified UI design bible (before consolidation) | `fb8e5d667847e9d377c3ce553aac9dfefb809274d69c53c1e7a2e76a02d8157b` |
| [Design tokens](#201-design-tokens-json) (unchanged) | `74edab6e951b490e487c2b8cf4342407e11ab2443411b45fe91a78367612db4e` |
| [Component inventory](#202-component-inventory-json) (unchanged) | `48673ed36273a45862440de02b8d1dc9e47a928c5f21870adca958e33910538a` |
| [View inventory](#203-view-inventory-json) (approval metadata updated) | `ec47bcdd9ee51cd1d0d21eb85741344721a6301530fbe30dcddf50135546c77f` |
| Original requirement traceability (approval metadata updated) | `3957075e4d430d43c37ce9f7974fcadff6bc68c6b1914bda9aa9e4f7a381d2c8` |

The original ratified package has a `SHA256SUMS.txt` manifest. The hashes identify reviewed and delivered artifacts; they are not digital signatures. All 282 PNG files retain the approved draft bytes. Product Specification v0.18 remains unchanged and takes precedence over any UI rule. Repository installation is not part of this delivery.

### 18.3 Outstanding gates

Actual egui/wgpu rendering, accessibility, full Italian/English localization, finance and document tests, migration reconciliation, recovery, authorization and final Windows 11 acceptance remain governed by v0.18. No new runtime tests were run for ratification. See [static verification](#19-verification-and-acceptance-status) and [design bible §14](#14-ratification-change-control-and-implementation-gates).

### 18.4 UI-CANON-0.6 approval

| Field | Value |
|---|---|
| Canon | `UI-CANON-0.6-20261212` |
| Approval date | 2026-12-12 |
| Approval source | Product owner's message “approve” in the project conversation, answering a request to approve or reject v0.6 including its assumed defaults (§14.5) |
| Supersedes | UI-CANON-0.5-20261212 |
| Reviewed draft (SHA-256) | `81b9b5ea464b2e7b9595b4f0d761428be51141c1c6d1a7fedd097f8edf806603` |
| Component inventory after ratification (SHA-256) | `215c3cd804e7e453a421a93031f403d2a093986aeafff097974eb8f32fc71977` |
| View inventory after ratification (SHA-256) | `4e53e1890eecb556d70ebcf413e9925b3fc9acbe8b9e177fa226c85c119ea13c` |

After approval only status wording, inventory status values and this record were changed. Sections 18.1–18.3 remain the historical 0.5 record. The approval does not cover implementation, mockups not yet produced, or a release. Damaged-database recovery with no qualifying backup remains without a path (§14.5, OD-11).

## 19. Verification and acceptance status

The following report records the original ratified v0.5 delivery. Section 19.3 records checks performed for this unified edition; the historical 991-link count is not a claim about the consolidated Markdown.

- 91 unique component IDs; 138 unique view/state IDs; 133 MVP design entries and 5 explicitly deferred entries.
- 266 primary route/theme PNGs exist, plus 16 supplementary images (282 total). All decoded and expected dimensions checked.
- Relative Markdown links are rechecked in the ratified package; see the ratification verification below.
- Source SHA-256: `c4ec4fddce5e6b0f13a5bc40ea629917c2f695282854ff07579eb8210fb92bfc`; bundled source is the unchanged supplied v0.18 Markdown.
- Requirement-level design traceability provided; not an implementation/test result. Existing and new images are static illustrative snapshots, not native runtime screenshots. Selected images inspected, not every image individually reviewed.
- Actual egui/wgpu application, full localization/accessibility, finance execution, independent PDF/A validation, migration and platform tests: **NOT RUN**. UI design approved 2026-12-12; runtime acceptance remains separate.
- Existing token palette unchanged; retained contrast calculations below. These are token calculations, not a rendered contrast or accessibility audit.

### 19.1 Selected token-pair contrast calculations

WCAG-style relative luminance ratios for the selected hex pairs only; not a certification of accessibility or all possible rendered states.

| Pair | Threshold | Light | Dark |
|---|---:|---:|---:|
| text / canvas | 4.5:1 | 14.64:1 | 15.25:1 |
| text / surface | 4.5:1 | 15.69:1 | 12.63:1 |
| text / sidebar | 4.5:1 | 13.72:1 | 13.79:1 |
| muted / canvas | 4.5:1 | 5.68:1 | 9.56:1 |
| muted / surface | 4.5:1 | 6.09:1 | 7.91:1 |
| muted / sidebar | 4.5:1 | 5.32:1 | 8.64:1 |
| faint / surface | 4.5:1 | 4.77:1 | 6.26:1 |
| on_accent / accent | 4.5:1 | 6.20:1 | 9.21:1 |
| on_accent / accent_hover | 4.5:1 | 8.00:1 | 11.03:1 |
| focus / surface | 3.0:1 | 6.20:1 | 8.48:1 |
| control_border / surface | 3.0:1 | 3.26:1 | 3.98:1 |
| success / success_bg | 4.5:1 | 5.99:1 | 6.76:1 |
| warning / warning_bg | 4.5:1 | 5.75:1 | 6.82:1 |
| danger / danger_bg | 4.5:1 | 5.88:1 | 6.23:1 |
| info / info_bg | 4.5:1 | 5.92:1 | 6.26:1 |
| text / selection | 4.5:1 | 13.19:1 | 8.42:1 |

### 19.2 Ratification verification — 12 December 2026

- PASS: approved draft archive was readable and its ZIP CRC checks passed.
- PASS: supplied product specification matches bundled source byte-for-byte; source hash unchanged.
- PASS: 91 unique component IDs and 138 unique view/state IDs; 133 approved MVP, five deferred.
- PASS: design tokens and component inventory unchanged byte-for-byte; view inventory differs only in the approval-status field.
- PASS: 282 PNGs unchanged byte-for-byte; decoded and dimensions checked.
- PASS: 991 relative Markdown link occurrences resolve (historical product source links excluded).
- PASS: historic draft generators isolated from ratified files.
- NOT RUN: application/runtime tests or release acceptance.

The approval is recorded in [ratification.md](#18-formal-ratification-record). The deliverable is not a software build, and the final hashes do not constitute a digital signature.

### 19.3 Unified edition verification and editorial change record

- Consolidation: all UI canon chapters, the ratification record, reconciliation, requirement matrix, finance fixture checklist, static verification, integrated gallery and exact JSON inventories are in this one Markdown document. The original product specification is included verbatim as a reference appendix; it is not a new UI design rule.
- Visual preservation: all 282 PNGs copied byte-for-byte from the original ratified ZIP; 133 MVP views have both themes embedded and 16 supplemental images are embedded in their relevant sections. Five deferred views remain documented without MVP mockups.
- Editorial alignment: clarify all three operating modes in job-editor fast path and acceptance; specify the optional/required project field by mode; clarify that activation of a verified replacement dataset is an exclusive recovery/migration operation, not a profile selector; remove the stale pending-ratification sentence in traceability. These changes restate already approved v0.18 product rules and do not alter approved visual design or add scope.
- Supporting files: the original draft Python generators remain available in the prior ratified ZIP and are not part of this consolidated documentation package. JSON inventories are reproduced as exact fenced payloads; the old standalone inventory files are not needed to read the new document.
- Static verification: **PASS** for original ZIP CRC, 91 unique component IDs, 138 unique view/state IDs, all 282 decoded PNGs and their byte hashes, complete image references, internal section links and exact source/inventory payload recovery. Runtime and release checks: **NOT RUN**. No repository files changed.
- The new external `SHA256SUMS.txt` records the consolidated document and image hashes without attempting a self-referential digest. The owner approved the underlying design; this edition is editorial, not a claim of separate owner approval of its exact bytes.

### 19.4 UI-CANON-0.6 static checks — 12 December 2026

These checks cover document consistency only. They are not design review or acceptance.

- PASS: the three JSON blocks in §20 parse; the token block is identical to 0.5; the digests stated in §20.2 and §20.3 for the 0.6 payloads match them (re-run after ratification).
- PASS: 92 component IDs and 142 view/state IDs, unique and without gaps; one section per ID, with matching view titles.
- PASS: relative links and internal anchors outside the Section 21 source snapshot resolve.
- PASS: §18 and §21 are byte-identical to the 0.5 file.
- NOT RUN: mockup rendering, visual or contrast review, Italian native review, accessibility, runtime or release tests.

## 20. Machine-readable inventories

The token inventory (20.1) is a verbatim copy of the one delivered with the ratified v0.5 ZIP. The component and view inventories (20.2, 20.3) started as such copies and have been modified by UI-CANON-0.6: 92 components and 142 view/state IDs (137 MVP, 5 deferred). Component entries it adds or changes carry an `approved-UI-CANON-0.6` revision status. They are derived references, not competing sources of requirements. The preceding sections govern any inconsistency. Extract each fenced payload to its original filename if machine-readable files are required by implementation tooling.

### 20.1 Design tokens JSON

Original filename: `tokens.json`. SHA-256: `74edab6e951b490e487c2b8cf4342407e11ab2443411b45fe91a78367612db4e`.

```json
{
  "light": {
    "canvas": "#F6F7F9",
    "sidebar": "#EDF0F3",
    "surface": "#FFFFFF",
    "subtle": "#F1F4F6",
    "line": "#D3D9E1",
    "text": "#172434",
    "muted": "#526477",
    "faint": "#657487",
    "accent": "#176B73",
    "accent_hover": "#125960",
    "on_accent": "#FFFFFF",
    "selection": "#DCEFF0",
    "focus": "#176B73",
    "success": "#236647",
    "success_bg": "#E5F3EA",
    "warning": "#87530D",
    "warning_bg": "#FFF1D8",
    "danger": "#A82A3C",
    "danger_bg": "#FCE9EC",
    "info": "#315B91",
    "info_bg": "#E6EEF9",
    "disabled": "#E6E9ED",
    "disabled_text": "#687584",
    "control_border": "#82909E"
  },
  "dark": {
    "canvas": "#151B23",
    "sidebar": "#1B2430",
    "surface": "#212B37",
    "subtle": "#293542",
    "line": "#465362",
    "text": "#EDF1F5",
    "muted": "#B5C2D0",
    "faint": "#9FADBC",
    "accent": "#83D5D4",
    "accent_hover": "#A3E5E4",
    "on_accent": "#12272A",
    "selection": "#244B50",
    "focus": "#83D5D4",
    "success": "#8DDBAF",
    "success_bg": "#244235",
    "warning": "#F1C477",
    "warning_bg": "#493921",
    "danger": "#FFA2AE",
    "danger_bg": "#502D37",
    "info": "#A9C9FF",
    "info_bg": "#2B405D",
    "disabled": "#303C48",
    "disabled_text": "#9AA7B5",
    "control_border": "#77899A"
  },
  "spacing": [
    2,
    4,
    8,
    12,
    16,
    20,
    24,
    32,
    40,
    48,
    64
  ],
  "sizes": {
    "window_min": [
      900,
      640
    ],
    "wide": 1280,
    "compact": 1040,
    "sidebar": 216,
    "sidebar_rail": 56,
    "inspector": 320,
    "header": 56,
    "status_bar": 28,
    "control": 36,
    "compact_control": 32,
    "row": 36,
    "compact_row": 30,
    "comfortable_row": 44,
    "grid_header": 36,
    "icon": 16,
    "focus_stroke": 2,
    "radius_control": 6,
    "radius_panel": 8,
    "radius_dialog": 12,
    "form_max": 1200
  },
  "typography": {
    "font": "Inter; Noto Sans fallback; platform fallback verified",
    "monospace": "Noto Sans Mono",
    "title": 24,
    "section": 17,
    "body": 14,
    "label": 13,
    "caption": 12,
    "kpi": 28,
    "code": 13
  },
  "animation_ms": {
    "hover": 80,
    "transition": 120,
    "toast": 5000
  },
  "note": "All dimensions are egui logical points, not device pixels."
}
```

### 20.2 Component inventory JSON

Original filename: `components.json`. **Modified by UI-CANON-0.6.** SHA-256 of the ratified 0.5 payload: `48673ed36273a45862440de02b8d1dc9e47a928c5f21870adca958e33910538a` (does not match this block). SHA-256 of this 0.6 payload, trailing newline included: `215c3cd804e7e453a421a93031f403d2a093986aeafff097974eb8f32fc71977`.

```json
[
  {
    "id": "C01",
    "name": "Application window",
    "geometry": "Min 900×640; normal 1440×900; native frame",
    "visual": "Canvas + native chrome; no app-specific title buttons",
    "behavior": "One active business dataset; OS maximize/close; dirty guard, restore geometry clamped to available monitor.",
    "implementation": "eframe NativeOptions + ViewportBuilder; native decorations",
    "test": "Reopen after monitor/DPI change; close dirty draft safely."
  },
  {
    "id": "C02",
    "name": "Toolbar container",
    "geometry": "56 header; optional 44 filter row; 28 status footer",
    "visual": "Surface and 1pt line; no heavy shadow",
    "behavior": "Fixed chrome; only content scrolls; one primary action per context.",
    "implementation": "TopBottomPanel + shared horizontal layout",
    "test": "Resize to minimum; buttons accessible without scrolling chrome."
  },
  {
    "id": "C03",
    "name": "Header bar",
    "geometry": "24 padding; title 24; actions 36",
    "visual": "Title left; search/actions right; native controls outside app surface",
    "behavior": "Back preserves route state; search Ctrl+Shift+F; overflow for secondary commands.",
    "implementation": "Ui::horizontal + button wrappers; reserve title width",
    "test": "Long Italian title truncates with accessible full name."
  },
  {
    "id": "C04",
    "name": "Module navigation",
    "geometry": "216 wide / 56 rail; rows 36; groups 12",
    "visual": "Sidebar; selected tint and 3pt accent marker; line icons",
    "behavior": "Single current route; group labels not selectable; rail opens labeled drawer at compact widths.",
    "implementation": "SidePanel + selectable widgets; stable route IDs",
    "test": "Arrow/Tab and Enter; pointer and keyboard select identical routes."
  },
  {
    "id": "C05",
    "name": "Navigation page",
    "geometry": "24 content inset; 16 section gaps",
    "visual": "Title + optional breadcrumb; no repeated outer card",
    "behavior": "Push route; Back restores grid selection, scroll and filters; guard dirty draft.",
    "implementation": "Typed route stack per open record",
    "test": "Navigate away and return without losing state."
  },
  {
    "id": "C06",
    "name": "Local tabs",
    "geometry": "36 high; 12 horizontal padding; 2 underline",
    "visual": "Unselected muted text; selected accent underline + text",
    "behavior": "2–5 peers; longer related areas use menu or nav list; keyboard arrows when focus on tab list.",
    "implementation": "Selectable labels in horizontal ScrollArea if required",
    "test": "Long translated label and keyboard focus remain reachable."
  },
  {
    "id": "C07",
    "name": "Inspector",
    "geometry": "320 wide, 280–400 resize; 16 padding",
    "visual": "Surface; divider; section headings, no nested cards",
    "behavior": "Optional single-record read-only; toggle; narrow hides panel, detail remains accessible.",
    "implementation": "SidePanel::right with explicit width state",
    "test": "Selection changes update summary, never overwrite open draft."
  },
  {
    "id": "C08",
    "name": "Menu / popover",
    "geometry": "Min 192; row 32–36; 8 inset; radius 8",
    "visual": "Surface + line; destructive commands last",
    "behavior": "Escape restores focus; arrow/Enter navigation; anchored to invoker and viewport clamped.",
    "implementation": "Popup/menu APIs via DS wrapper",
    "test": "Disabled menu item has reason; no clipping near monitor edge."
  },
  {
    "id": "C09",
    "name": "Breadcrumb",
    "geometry": "28 high; 8 gaps",
    "visual": "Muted separator; link accent; last current text",
    "behavior": "Context jumps to related record with dirty guard; not sole Back mechanism.",
    "implementation": "Small text buttons + semantic labels",
    "test": "Archived parent visible and accessible."
  },
  {
    "id": "C10",
    "name": "Secondary button",
    "geometry": "36 high; min 72 width; 12 horizontal",
    "visual": "Surface + line; text; 6 radius",
    "behavior": "Verb label; hover and press distinct; disable pending; Space/Enter when focused.",
    "implementation": "egui Button with token style and stable Id",
    "test": "No duplicate command on held pointer/Enter."
  },
  {
    "id": "C11",
    "name": "Primary button",
    "geometry": "36 high; min 96 width; 12 horizontal",
    "visual": "Accent fill / on_accent; 6 radius",
    "behavior": "One per cluster; explicit action labels; disable with nearby reason. Enter only if safe.",
    "implementation": "Button wrapper with ActionRole::Primary",
    "test": "Submit once; retains focus on validation error."
  },
  {
    "id": "C12",
    "name": "Destructive button",
    "geometry": "36 high; 12 padding",
    "visual": "Danger solid + appropriate contrasting on-danger or danger outline; no default emphasis before review",
    "behavior": "Delete/void/discard explicit; confirmation consequence; Cancel safe default.",
    "implementation": "ActionRole::Destructive with domain command guard",
    "test": "Escape never performs destructive action; reason required when applicable."
  },
  {
    "id": "C13",
    "name": "Icon button",
    "geometry": "36×36; 16 icon; compact min 32",
    "visual": "Neutral background; focus ring; active selection tint",
    "behavior": "Accessible label and tooltip; no icon-only primary financial action.",
    "implementation": "ImageButton or custom painter with WidgetInfo semantics",
    "test": "Screen reader announces purpose; touch/pointer target test."
  },
  {
    "id": "C14",
    "name": "Split action",
    "geometry": "36 high; 32 chevron segment",
    "visual": "Joined border; divider; independent focus",
    "behavior": "Primary action and closely related alternatives only; use menu if unclear.",
    "implementation": "Two separately interactive buttons, shared frame",
    "test": "Both controls independently tabbable, no accidental primary action."
  },
  {
    "id": "C15",
    "name": "Checkbox",
    "geometry": "18 glyph; min 32 hit height; 8 label gap",
    "visual": "Border, checkmark; disabled/indeterminate distinct",
    "behavior": "Space toggles; tri-state only for aggregate selection.",
    "implementation": "egui Checkbox wrapper",
    "test": "Click label toggles, state announced, partial selection not persisted as boolean."
  },
  {
    "id": "C16",
    "name": "Radio option",
    "geometry": "18 glyph; 36 row; 8 gap",
    "visual": "Accent dot + outline; disabled muted",
    "behavior": "Exclusive choices; arrow navigation in group; not for independent options.",
    "implementation": "RadioValue wrapper",
    "test": "Exactly one option selected where required."
  },
  {
    "id": "C17",
    "name": "Switch",
    "geometry": "36×20 track; 36 row",
    "visual": "Accent active, border inactive; text label",
    "behavior": "Immediate reversible preference only; completion and authority changes use explicit semantics.",
    "implementation": "Custom accessible toggle or checkbox representation",
    "test": "Keyboard activation and announced on/off; no color-only cue."
  },
  {
    "id": "C18",
    "name": "Combo box",
    "geometry": "36 high; min 144; menu ≤320 height",
    "visual": "Surface border + chevron; selected value visible",
    "behavior": "Finite typed choices; optional Not set; archived current value visible but unavailable for new records.",
    "implementation": "ComboBox with stable salt and typed values",
    "test": "Reorder options without changing stored identity."
  },
  {
    "id": "C19",
    "name": "Searchable entity picker",
    "geometry": "560×480 dialog; search 36; rows 40",
    "visual": "Search + list + metadata; selection tint",
    "behavior": "Search large datasets; Up/Down/Enter; disambiguate by code/client; validate dependent parent changes.",
    "implementation": "Modal + TextEdit + bounded virtual list",
    "test": "Stale requests rejected; cancel preserves original field."
  },
  {
    "id": "C20",
    "name": "Date/time control",
    "geometry": "Date min 152; time 100; 36 high",
    "visual": "Labeled text fields + calendar icon; timezone/help below",
    "behavior": "Locale-aware parse; calendar optional; explicit Now/Assigned/Deadline shortcuts; date-only distinct from timestamp.",
    "implementation": "TextEdit + custom date popup or vetted crate; typed domain adapter",
    "test": "Ambiguous date/time and DST transitions handled without silent coercion."
  },
  {
    "id": "C21",
    "name": "Numeric / money field",
    "geometry": "Min 104; 36 high; suffix 48–64",
    "visual": "Right-aligned digits; separate currency/unit; error text",
    "behavior": "Keep raw input until parse; accept locale decimal; exact scale validation; no float authoritative arithmetic.",
    "implementation": "TextEdit + decimal parse; no DragValue for money",
    "test": "0, blank, invalid and unavailable distinct; decimal precision round-trip."
  },
  {
    "id": "C22",
    "name": "Rate lookup",
    "geometry": "36 button adjacent to rate",
    "visual": "Text Choose rate; source caption below",
    "behavior": "User explicitly applies client rate or fallback; no silent overwrite; show currency/unit.",
    "implementation": "C19 picker + domain pricing query",
    "test": "Override retained after unrelated changes."
  },
  {
    "id": "C23",
    "name": "Search entry",
    "geometry": "36 high; 220–360 width",
    "visual": "Search icon, persistent accessible label, clear x",
    "behavior": "Ctrl+F local; Ctrl+Shift+F global; debounce 250ms proposal; cancel stale generations.",
    "implementation": "TextEdit::singleline + clear button + query worker",
    "test": "Out-of-order query responses cannot replace current results."
  },
  {
    "id": "C24",
    "name": "Filter builder",
    "geometry": "Rows 36; gap 8; dialog width 720",
    "visual": "Field/operator/value controls; AND/OR groups",
    "behavior": "Apply/Reset/Clear; typed operators; saved presets; draft until apply.",
    "implementation": "Custom filter expression UI using ComboBox/TextEdit",
    "test": "Round-trip persisted filter; invalid predicate blocked with reason."
  },
  {
    "id": "C25",
    "name": "Filter summary",
    "geometry": "28 high; chips radius 5; 8 gap",
    "visual": "Tint chips with remove label; count muted",
    "behavior": "Show active predicates outside popover; remove individual or all; total actual matches.",
    "implementation": "Small buttons and Labels",
    "test": "Clear filters restores full list; count accurately matches query."
  },
  {
    "id": "C26",
    "name": "Form container",
    "geometry": "Max 1200; two cols >=960 workspace; gap 24; vertical 12",
    "visual": "Flat sections and dividers; labels above fields",
    "behavior": "Logical order context/work/pricing/timeline/notes; single column below breakpoint; commit fixed.",
    "implementation": "Grid / horizontal layout with width-aware branch; ScrollArea",
    "test": "At 900×640 and 150% scaling all fields reachable and no horizontal form scroll."
  },
  {
    "id": "C27",
    "name": "Single-line text input",
    "geometry": "36 high; min 120; label 13",
    "visual": "Surface 1pt border; focused 2pt ring; invalid danger",
    "behavior": "Persistent label; required meaning explicit; hint not label; no auto commit on Enter in picker.",
    "implementation": "TextEdit with label relation and stable ID",
    "test": "Unicode IME and clipboard; error preserves exact text."
  },
  {
    "id": "C28",
    "name": "Multiline / notes",
    "geometry": "Min 96; job notes 116; resize/scroll if long",
    "visual": "Surface + border; label above; optional Markdown preview separate",
    "behavior": "Wrap prose; retain line breaks; Ctrl+A local; explicit Save.",
    "implementation": "TextEdit::multiline + scroll",
    "test": "Long notes, non-Latin text, switching records and save failure."
  },
  {
    "id": "C29",
    "name": "Read-only field",
    "geometry": "Label 12–13, value 14, min row 32",
    "visual": "No disabled input imitation; text selectable",
    "behavior": "Copy value; indicate derived/locked/imported reason; long text wraps. 0.6: Needs-review variant for an unrecognized imported value [ASSUMED, OD-4]: original value, warning icon and “Needs review” label, reason, and a “View source” link to V99 filtered to the record. It replaces the combo or input in editors and is never editable; saving other fields never rewrites or clears the value. Sub-cases: not displayable as text (show type and encoding, keep preserved); no original value (“Not available”, no needs-review marker); source record unavailable (label stays, link explains). Accessible name “{field}: {value}, needs review”, reason as description.",
    "implementation": "Label::selectable or readonly TextEdit only if semantics verified",
    "test": "Can copy without modifying; screen reader identifies label/value.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C30",
    "name": "Validation message",
    "geometry": "12 caption; 4 gap after field; 2 border",
    "visual": "Danger/error text + icon; warning amber",
    "behavior": "Inline message + top summary when multiple; first invalid focus on submit; preserve draft.",
    "implementation": "Widget response + validation model; accessible description",
    "test": "Message actionable; no color-only error or lost input."
  },
  {
    "id": "C31",
    "name": "Commit bar",
    "geometry": "56 high; 24 padding; 8 action gap",
    "visual": "Surface divider; Save primary, Cancel secondary; dirty text left",
    "behavior": "Ctrl+S current draft; pending disables repeated submit; failures remain in view.",
    "implementation": "Bottom panel or sticky frame + typed command",
    "test": "Navigation during pending commit cannot lose data."
  },
  {
    "id": "C32",
    "name": "Derived amount",
    "geometry": "Total 28, labels 13–14; min width 120",
    "visual": "Tabular right-aligned, text; currency adjacent",
    "behavior": "Domain-derived values only; unavailable rather than false zero; explicit breakdown.",
    "implementation": "Formatted decimal DTO + Label",
    "test": "Exact amount snapshot compared with domain result."
  },
  {
    "id": "C33",
    "name": "Line-item editor",
    "geometry": "Grid row 36; controls 36; min 180 height",
    "visual": "Grid + Add/Edit/Remove; total footer",
    "behavior": "Local draft lines; eligible/excluded reasons; keyboard reorder if meaningful; no posted changes until commit.",
    "implementation": "C38 table + nested draft model",
    "test": "Cancel child retains parent; edit amounts recalculated by core."
  },
  {
    "id": "C34",
    "name": "Path chooser",
    "geometry": "Field 36; Choose 36; full path tooltip",
    "visual": "Read-only path + explicit Browse/Open; warning on missing",
    "behavior": "Native picker/portal; validate access; no implicit file move; distinguish external link.",
    "implementation": "Platform adapter async; result tagged with route generation",
    "test": "Portal cancel, missing path and permission denial safe."
  },
  {
    "id": "C35",
    "name": "File browser",
    "geometry": "Tree 220; file rows 36; path 36",
    "visual": "Folder tree + list, file type and availability text",
    "behavior": "Open/reveal/copy path; add/drop with keyboard alternative; no silent overwrite; related folders.",
    "implementation": "C38 + tree widget; platform adapter",
    "test": "Unsafe traversal and duplicate names rejected before mutation."
  },
  {
    "id": "C36",
    "name": "Document preview",
    "geometry": "Toolbar 44; centered page; zoom 25–200% proposal",
    "visual": "Light paper on neutral canvas even dark theme; document not app-themed",
    "behavior": "Real generated page; print/export, fit/page navigation; stale flag; accessible textual counterpart.",
    "implementation": "ScrollArea + texture cache; renderer worker",
    "test": "Output pagination and text alternative; failure never blank success."
  },
  {
    "id": "C37",
    "name": "Code editor",
    "geometry": "13 mono; line spacing 20; pane min 400",
    "visual": "Surface + subtle gutter; syntax roles with contrast; diagnostics list",
    "behavior": "Typst source; explicit validate/preview/save version; variable picker; no network/file escape.",
    "implementation": "TextEdit::multiline with layouter; bounded syntax worker",
    "test": "Cursor/undo/IME, errors line/column, cancel stale compile."
  },
  {
    "id": "C38",
    "name": "Data grid",
    "geometry": "Header 36; normal 36, compact 30, comfortable 44; cell inset 10",
    "visual": "Surface, horizontal separators, selected tint; no vertical grid by default",
    "behavior": "Sticky header, sortable/filterable/resizable/reorderable columns, virtualized rows, stable selection, server/core sorting across matches.",
    "implementation": "egui_extras TableBuilder::body.rows; custom grouping/column controls; bounded queries",
    "test": "100k-row fixture, sorting complete matches, selection stable after refresh."
  },
  {
    "id": "C39",
    "name": "Grid header",
    "geometry": "36 high; resizer hit 8; min widths per column",
    "visual": "Muted label, sort arrow and direction; hover subtle",
    "behavior": "Click sort, Shift multi-sort if supported; drag resize; menu for keyboard alternatives.",
    "implementation": "TableBuilder header + column state",
    "test": "No sorting by visible subset; localized headers and widths."
  },
  {
    "id": "C40",
    "name": "Grid row/cell",
    "geometry": "36 row; 10 x padding; 14 text",
    "visual": "Text left, numbers right; status text + small dot; hover/selection distinct",
    "behavior": "Single click selects, double/Enter opens; Copy full value; ellipsis with accessible full content. 0.6: Needs-review cell [ASSUMED, OD-4]: original value, warning icon, “Needs review”. The label is never truncated; the value ellipsizes with full value and reason available on keyboard focus and hover. Column minimum widens to fit icon and label.",
    "implementation": "Stable row ID and cell semantics; response per row",
    "test": "Row recycling does not mix record IDs or selection.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C41",
    "name": "Bulk selection",
    "geometry": "Checkbox 18; bar 44",
    "visual": "Selected count + eligible actions; disabled reasons",
    "behavior": "Ctrl/Shift; select loaded vs all matches explicit; review eligibility before mutation.",
    "implementation": "Selection set by IDs + query scope token",
    "test": "Filter change invalidates all-matches token; no unintended records changed."
  },
  {
    "id": "C42",
    "name": "Grid footer",
    "geometry": "36 high; 12 padding",
    "visual": "Muted count, range and scoped total",
    "behavior": "Show actual count and loaded range; pagination or bounded lazy load; currency scope explicit.",
    "implementation": "Label + page controls",
    "test": "No 500-row false full count; total not sum of incompatible currencies."
  },
  {
    "id": "C43",
    "name": "Status label",
    "geometry": "12–13; dot 7; optional small tint 24",
    "visual": "Semantic text; tint only for salient warning/error; no status rainbow",
    "behavior": "Use domain status, independent work/billing/payment; tooltip explanation; no color-only labels. 0.6: Needs-review status [ASSUMED, OD-4]: warning text on warning_bg with icon and words, never colour alone. Filterable through C24 and sorts as its own group. Distinct from the legitimate quote status “unknown” (WF-02) and from “Not available”.",
    "implementation": "Label and optional small painted dot",
    "test": "Grayscale meaning remains; archived and unknown distinct.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C44",
    "name": "KPI metric",
    "geometry": "Min 180×104; 16 padding; value 28",
    "visual": "Surface, thin border; label, value, period",
    "behavior": "Click only if exact filtered destination exists; no invented trend.",
    "implementation": "Frame + typed metric DTO",
    "test": "Click count matches destination filter; scope accessible."
  },
  {
    "id": "C45",
    "name": "Chart",
    "geometry": "Min 320×200; labels 12; 1–2px stroke",
    "visual": "Neutral chart palette, no gradient; semantic axes, legend and table",
    "behavior": "Only actual fixed report data; zero baseline for bars; distinguish currencies/period.",
    "implementation": "egui_plot or custom painter + accessible table",
    "test": "Data table equal to plotted data; no color-only series."
  },
  {
    "id": "C46",
    "name": "Calendar / timeline",
    "geometry": "Toolbar 44; month cell min 96×80; agenda 280",
    "visual": "Grid, today accent outline, events text with status",
    "behavior": "Day/week/month/timeline; keyboard day navigation; event opens detail; explicit timezone and local reminders.",
    "implementation": "Custom date layout and agenda list; typed times",
    "test": "DST, all-day vs timed event, narrow width agenda fallback."
  },
  {
    "id": "C47",
    "name": "Empty state",
    "geometry": "Center within content; max 420 text width",
    "visual": "Minimal icon, heading, explanation and one action",
    "behavior": "Distinguish no data, no matches, no selection and unauthorized; retain search for no matches.",
    "implementation": "Reusable StatePanel enum",
    "test": "No generic empty state on database error."
  },
  {
    "id": "C48",
    "name": "Loading / progress",
    "geometry": "Indeterminate 20 spinner or 6 progress bar",
    "visual": "Muted label, accent progress; stage and cancel if safe",
    "behavior": "Do not invent percent; existing safe rows may remain on refresh; worker results generation-tagged.",
    "implementation": "Spinner/ProgressBar + async job snapshot",
    "test": "Cancel, stale completion and error produce correct state."
  },
  {
    "id": "C49",
    "name": "Toast",
    "geometry": "Max 380; bottom right; 12 padding; 5s proposed",
    "visual": "Surface + line; success icon; close",
    "behavior": "Nonblocking confirmation; Undo only real reversible command; never sole critical warning.",
    "implementation": "Toast queue with expiration; accessibility live announcement where supported",
    "test": "No notification flooding; important warning persists."
  },
  {
    "id": "C50",
    "name": "Persistent banner",
    "geometry": "Min 44; 12 padding; 8 gap",
    "visual": "Semantic tint and text + action",
    "behavior": "Missing path, stale data, policy denied; dismissal only if safe; no secrets.",
    "implementation": "Frame + action button; live announcement validated",
    "test": "Critical unresolved warning survives navigation where relevant."
  },
  {
    "id": "C51",
    "name": "Confirmation dialog",
    "geometry": "Width 480–600; 24 padding; 12 gap",
    "visual": "Scrim, surface, explicit title and consequences",
    "behavior": "Focus trap; safe default; Esc cancel; destructive not default; no nested modal stack.",
    "implementation": "egui Modal or equivalent DS modal controller",
    "test": "Keyboard and screen reader cannot interact with underlying view."
  },
  {
    "id": "C52",
    "name": "Task dialog",
    "geometry": "560–760 wide; max 80% height",
    "visual": "Same form styling; persistent footer",
    "behavior": "Short pickers and review tasks; long flows page-based; preserve parent draft.",
    "implementation": "Modal + ScrollArea + commit bar",
    "test": "At small viewport scroll body and keep footer visible."
  },
  {
    "id": "C53",
    "name": "Conflict resolver",
    "geometry": "Comparison table; columns field/draft/current/resolution",
    "visual": "Changed fields highlighted with labels; no red-only difference",
    "behavior": "Reload / keep draft / merge explicitly; revalidate before retry; no unsafe Force Save.",
    "implementation": "Typed revision conflict DTO and draft resolution model",
    "test": "Concurrent GUI/CLI/MCP edit cannot overwrite silently."
  },
  {
    "id": "C54",
    "name": "Wizard / operation flow",
    "geometry": "Left steps 200 or horizontal compact; body 24",
    "visual": "Numbered stages, current accent, completed check",
    "behavior": "Source→mapping→preview→commit→result; back preserves data; cancel until safe boundary; result explicit.",
    "implementation": "Typed wizard state machine + progress worker",
    "test": "Restart/interruption and idempotent retry demonstrated."
  },
  {
    "id": "C55",
    "name": "Settings group",
    "geometry": "Max 900; rows 56–64; section spacing 24",
    "visual": "Label + explanation left, control right; divider",
    "behavior": "Personal settings immediate; material business/policy changes explicit transaction; searchable labels.",
    "implementation": "Shared settings row + typed settings commands",
    "test": "No policy write outside designated GUI route."
  },
  {
    "id": "C56",
    "name": "Help / about",
    "geometry": "600–800 dialog or full route",
    "visual": "Text hierarchy, shortcuts table, version/links",
    "behavior": "F1 context help; disclose what diagnostics include; copy with consent.",
    "implementation": "Modal or route + link via OS adapter",
    "test": "No secrets in copied diagnostics."
  },
  {
    "id": "C57",
    "name": "Authorization mode group",
    "geometry": "Three radio rows 48; interface group min 220",
    "visual": "CLI/MCP separate surface groups; current mode textual",
    "behavior": "Disabled default; increases confirmation, decreases effective before acknowledgement; no service toggle or DB encryption UI. 0.6: The MCP group carries a read-only provider disclosure (C29 helper) below its radio rows, visible in every mode including Disabled; it is the group's accessible description. The CLI group has none. No acknowledgement control.",
    "implementation": "GUI-only authorization command; never call SQLite from widget",
    "test": "All nine combinations; failed policy update leaves current mode explicit.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C58",
    "name": "Authorization state summary",
    "geometry": "48 banner + 12 detail",
    "visual": "Neutral/warning; explicit scope and limitations",
    "behavior": "Fail closed invalid policy; state committed vs pending; session state only when observable.",
    "implementation": "Typed authorization snapshot; backend facade",
    "test": "No fabricated active session or security claim."
  },
  {
    "id": "C59",
    "name": "Backup destination row",
    "geometry": "64–80 row; path wrap; 36 Retry",
    "visual": "Name, path, local verification, remote status text",
    "behavior": "Independent destination status; cloud sync unknown absent evidence; retry only failed copy if safe.",
    "implementation": "Backup health DTO + platform path adapter",
    "test": "One failed destination does not invalidate good copies."
  },
  {
    "id": "C60",
    "name": "Reconciliation grid",
    "geometry": "36 row; frozen key; difference column",
    "visual": "Exact numeric text; discrepancy warning + reason",
    "behavior": "Compare source/imported counts and financial totals by currency; explicit acknowledgement and blockers.",
    "implementation": "C38 + reconciliation DTO",
    "test": "No activation when unresolved discrepancies remain."
  },
  {
    "id": "C61",
    "name": "Allocation editor",
    "geometry": "Grid + 3 amount totals; footer",
    "visual": "Received/allocated/unallocated separately; warning for over-allocation",
    "behavior": "Same client; same-currency amounts equal; cross-currency explicitly confirm both native amounts, historical and actual base values. Reject over-allocation on either side.",
    "implementation": "C33 + decimal command; no float",
    "test": "One payment multi-invoice and partial payment test."
  },
  {
    "id": "C62",
    "name": "Financial review summary",
    "geometry": "Max 760; 32 total; 36 action",
    "visual": "Readable ordered breakdown and immutable consequence",
    "behavior": "Confirm actual cash or issue action; distinguish draft/posted; no fake tax compliance.",
    "implementation": "Review DTO from domain; typed confirm command",
    "test": "Review matches committed totals, failed commit leaves draft."
  },
  {
    "id": "C63",
    "name": "Document/version selector",
    "geometry": "36 combo + 12 snapshot caption",
    "visual": "Template/version and locale shown; archived snapshot label",
    "behavior": "Select version and preview; issued output immutable; export copy, not replace original. 0.6: Default-template variant: chooses a published, validated, compatible, pinned version [ASSUMED, OD-9]. First option is “Use global default” (client scope) or “Not set” (global scope). A saved default that became invalid stays visible with its reason and is never silently replaced.",
    "implementation": "Typed template and document IDs",
    "test": "Changing current template does not alter historical document.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C64",
    "name": "Timer control",
    "geometry": "Elapsed 32 mono; 36 controls",
    "visual": "Text state, Start/Pause/Resume/Stop",
    "behavior": "Persist session; resume after restart through explicit recovery; apply time to volume only by confirm.",
    "implementation": "Timer state from backend, monotonic display",
    "test": "Clock changes/restart do not fabricate elapsed work."
  },
  {
    "id": "C65",
    "name": "Profile and protection indicator",
    "geometry": "28 status row; 12 text",
    "visual": "Active business, DB unencrypted, backup verification separate",
    "behavior": "Never imply permission means encryption; do not surface future SQLCipher configuration.",
    "implementation": "Profile snapshot from backend",
    "test": "Restored profile without policy is Disabled; security wording reviewed."
  },
  {
    "id": "C66",
    "name": "Open-record strip",
    "geometry": "36 high; tab min 120 max 240",
    "visual": "Tab title and dirty dot plus accessible unsaved state",
    "behavior": "Independent drafts; close button and Ctrl+W; preserve focus/scroll per route.",
    "implementation": "Stable ViewId map; typed draft store outside egui memory",
    "test": "Multiple same-type records edited concurrently without ID collision."
  },
  {
    "id": "C67",
    "name": "Import mapping row",
    "geometry": "36 height; select source/target, sample",
    "visual": "Unmapped warning with preserve/skip reason",
    "behavior": "Typed transforms, encoding and locale; unmapped preserved, explicit exclusions only.",
    "implementation": "C38 + mapping editor",
    "test": "Retry mapping reproducible; original data intact."
  },
  {
    "id": "C68",
    "name": "Reminder / date shortcut",
    "geometry": "32–36 high; labeled icon",
    "visual": "Explicit local date/time and status",
    "behavior": "Set/clear/snooze only if supported; no remote sync or silent date change.",
    "implementation": "Date control + local reminder command",
    "test": "Timezone change and overdue reminder semantics verified."
  },
  {
    "id": "C69",
    "name": "Markdown article editor",
    "geometry": "Two panes ≥1100; single tab fallback",
    "visual": "Source mono or body type; preview separate",
    "behavior": "Save explicit; safe local links; preserve original content; no remote fetch on preview.",
    "implementation": "TextEdit + sanitized Markdown rendering",
    "test": "Long content and missing attachment safe."
  },
  {
    "id": "C70",
    "name": "Accessible progress announcement",
    "geometry": "No fixed visual dimensions; attaches to C48/C50",
    "visual": "Visible text always primary",
    "behavior": "Meaningful state changes announced once; no frame-by-frame screen-reader spam.",
    "implementation": "AccessKit semantics via pinned supported integration; platform tests required",
    "test": "Narrator and Linux AT independently tested; fallback status still visible."
  },
  {
    "id": "C71",
    "name": "Keyboard reorder / resize",
    "geometry": "32 action controls in column settings",
    "visual": "Move up/down, width input, reset",
    "behavior": "Equivalent to pointer drag, stable column IDs, persist per view/profile.",
    "implementation": "Typed grid settings actions",
    "test": "No drag-only functionality; restore defaults undoable where supported."
  },
  {
    "id": "C72",
    "name": "Disclosure section",
    "geometry": "36 header; 12 indent",
    "visual": "Chevron + label, open/closed state",
    "behavior": "Progressive disclosure; advanced fields not removed; validation opens collapsed error section.",
    "implementation": "CollapsingHeader wrapper with explicit IDs",
    "test": "Keyboard activation and accessible expanded state."
  },
  {
    "id": "C73",
    "name": "Global date range",
    "geometry": "36 range selector; 2 date fields",
    "visual": "Date preset and explicit scope text",
    "behavior": "All time / custom; applies only declared date fields; independent local filters; never silently exclude detail records.",
    "implementation": "Typed date range in query state",
    "test": "Date filter scope documented per route; clear restores matching set."
  },
  {
    "id": "C74",
    "name": "Connection / backend error",
    "geometry": "Banner or blocking state, 44–72",
    "visual": "Actionable local operation error; no generic network illustration",
    "behavior": "MVP direct SQLite adapter, future service adapter; no fallback to direct access when protected service is required. 0.6: Additional blocking classes, shown by V139: upgrade required, upgrade failed, newer incompatible schema, integrity failure, database inaccessible. None offers a write path or renders business data.",
    "implementation": "Backend error enum mapped to localized message",
    "test": "No authorization bypass; distinguish busy, denied and unavailable.",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C75",
    "name": "Action proposal row",
    "geometry": "40–48pt; status and target columns",
    "visual": "Text status, origin and target; no decorative urgency",
    "behavior": "Selecting a proposal does not execute it. Eligibility and status are backend-provided; keyboard opens review.",
    "implementation": "Typed proposal DTO + virtual grid",
    "test": "Selection and keyboard never mutate records; unknown state is not actionable."
  },
  {
    "id": "C76",
    "name": "Proposal diff and review",
    "geometry": "2 columns at wide sizes; stacked at compact",
    "visual": "Current and proposed values with field labels, reason and consequence",
    "behavior": "Show authoritative before/after, revision and validation; explicit approve/reject only if supported; stale proposal blocked.",
    "implementation": "Typed review state + explicit command",
    "test": "Stale/revoked/failed proposal cannot be approved by stale UI; no duplicate apply."
  },
  {
    "id": "C77",
    "name": "FX provenance summary",
    "geometry": "Full row; 36pt amount rows",
    "visual": "Native and base amounts, source, direction, effective date",
    "behavior": "Display exact backend-provided rate and converted amount. Never calculate posted amounts in UI; no silent substitution.",
    "implementation": "Read-only exact decimal DTO; typed rate picker",
    "test": "Invalid/missing rate shown; historical snapshot unaffected by rate edits."
  },
  {
    "id": "C78",
    "name": "Issuance stage summary",
    "geometry": "Full-width list; 44pt stages",
    "visual": "Stage name, text outcome, timestamp or unavailable",
    "behavior": "Preview, validation, render, archival and issuance are distinct outcomes; only backend evidence marks a stage complete.",
    "implementation": "Operation result DTO + C48/C50",
    "test": "Preview cannot show issued; PDF/A not run is not pass; retry respects operation identity."
  },
  {
    "id": "C79",
    "name": "File ownership indicator",
    "geometry": "Grid cell 96–160pt",
    "visual": "Managed / Linked text plus optional icon",
    "behavior": "Expose location and availability separately; backup inclusion only if authoritative.",
    "implementation": "Typed file association DTO",
    "test": "Missing external link is not deleted; no silent source move."
  },
  {
    "id": "C80",
    "name": "Capability availability row",
    "geometry": "36–44pt; title and explicit status",
    "visual": "Available / denied / unavailable with reason",
    "behavior": "Render backend catalogue, no inference from mode alone; separate action availability from policy administration.",
    "implementation": "Capability DTO and effective policy revision",
    "test": "Mode changes invalidate stale capabilities; absent tool is not presented as runnable."
  },
  {
    "id": "C81",
    "name": "Workflow mode selector",
    "geometry": "3 radio rows, 44pt each",
    "visual": "Name, creation consequences, Mixed default",
    "behavior": "Never hides historical records; change only new creation rules. 0.6: In V75 the selection is a draft until Apply; it starts at the current mode. Arrows move within the group; consequence rows update without moving focus and are announced once. Mixed stays marked as default.",
    "implementation": "Radio value typed enum; backend command",
    "test": "WF-T01–03",
    "revision_status": "approved-UI-CANON-0.6-amendment"
  },
  {
    "id": "C82",
    "name": "Dual-currency allocation editor",
    "geometry": "Two explicit exact decimal fields, ≥160pt each",
    "visual": "ISO codes, historical/actual rates, implied cross rate, residuals",
    "behavior": "Both amounts explicitly confirmed; no silent settlement.",
    "implementation": "Typed backend draft and C21",
    "test": "FIN-FX-T13–14"
  },
  {
    "id": "C83",
    "name": "FX valuation coverage",
    "geometry": "4 metric rows plus coverage label",
    "visual": "As-of, historical, current, potential, missing rate",
    "behavior": "Incomplete aggregates marked, no posting.",
    "implementation": "Read-only valuation DTO",
    "test": "FIN-FX-T16–19"
  },
  {
    "id": "C84",
    "name": "Cash reconciliation breakdown",
    "geometry": "5 right-aligned rows, 36pt each",
    "visual": "Gross, fee, net, historical, realized",
    "behavior": "Unknown gross/fee distinct from zero; FX from gross.",
    "implementation": "Exact backend DTO",
    "test": "FIN-FX-T15"
  },
  {
    "id": "C85",
    "name": "Declared template parameter editor",
    "geometry": "Label + typed field, 36pt controls",
    "visual": "Schema controls for color/logo/font/margin/text/section",
    "behavior": "Only declared fields; reset/draft/version; no source rewrite.",
    "implementation": "Typed parameter enum, C18/C21/C34",
    "test": "TPL-T05"
  },
  {
    "id": "C86",
    "name": "Archival format and validation choice",
    "geometry": "Two radio options, persistent status",
    "visual": "PDF/A-2u default, ordinary PDF explicit exception",
    "behavior": "Failed compile blocks; failed/unavailable validation no verified label; record choice.",
    "implementation": "Typed issuance options and validation DTO",
    "test": "TPL-T08"
  },
  {
    "id": "C87",
    "name": "Immutable document provenance",
    "geometry": "Read-only rows and linked hashes",
    "visual": "Actual format, validation, compiler, snapshot and template",
    "behavior": "Open original, export bundle, distinct rendition only.",
    "implementation": "Snapshot DTO, platform open",
    "test": "TPL-T09/T13/T15"
  },
  {
    "id": "C88",
    "name": "Backup onboarding and drill status",
    "geometry": "Full-width step group and warning",
    "visual": "Destination, encryption, key custody, integrity vs recovery",
    "behavior": "Deferral warning until verified, no plaintext fallback.",
    "implementation": "Typed wizard, no secret in UI state persistence",
    "test": "BAK-T09–11"
  },
  {
    "id": "C89",
    "name": "File reconciliation row",
    "geometry": "44pt grid row",
    "visual": "New/modified/missing/possible moved/integrity incident",
    "behavior": "Retain association; explicit resolution, no inferred delete.",
    "implementation": "Reconciliation DTO; C38",
    "test": "FILE-T01–03"
  },
  {
    "id": "C90",
    "name": "Proposal lifecycle and audit",
    "geometry": "Status and immutable result section",
    "visual": "Source, expiry, revision, review, execution, audit",
    "behavior": "Terminal/inert cannot execute; revalidate at backend; exactly once.",
    "implementation": "Typed state DTO + C75–76",
    "test": "PROP-T01–05"
  },
  {
    "id": "C91",
    "name": "Predefined widget ordering",
    "geometry": "36pt rows with toggles and up/down",
    "visual": "Visible/order, named widget",
    "behavior": "No arbitrary designer, keyboard reorder; display preference only.",
    "implementation": "C15/C71 + typed widget ID",
    "test": "OTHER-T01"
  },
  {
    "id": "C92",
    "name": "Recovery secret input",
    "geometry": "36 field; Choose and Show controls ≥32 hit target; label 13",
    "visual": "Variant set by detected archive protection: identity file (filename only) or masked passphrase; inline error with icon",
    "behavior": "Secret is never persisted, remembered, logged or echoed; cleared on leaving the flow. Identity file contents are never displayed. Paste allowed; passphrase masked until the labelled toggle is used.",
    "implementation": "C34 for the identity file; TextEdit password mode for the passphrase (candidate; verify on the pinned version)",
    "test": "AccessKit must not expose the masked value; widget undo/memory state cleared on leaving; BAK-T03, BAK-T08",
    "revision_status": "approved-UI-CANON-0.6-new"
  }
]
```

### 20.3 View inventory JSON

Original filename: `views.json`. **Modified by UI-CANON-0.6.** SHA-256 of the ratified 0.5 payload: `ec47bcdd9ee51cd1d0d21eb85741344721a6301530fbe30dcddf50135546c77f` (does not match this block). SHA-256 of this 0.6 payload, trailing newline included: `4e53e1890eecb556d70ebcf413e9925b3fc9acbe8b9e177fa226c85c119ea13c`.

```json
[
  {
    "id": "V01",
    "title": "Jobs",
    "nav": "Jobs",
    "kind": "grid",
    "action": "New job",
    "fields": [
      "Code",
      "Job",
      "Client",
      "Deadline",
      "Work status",
      "Billing",
      "Total"
    ],
    "purpose": "Find and act on translation work.",
    "rule": "Default deadline ascending; client/project/status/billing/date filters; select multiple for eligible completion or invoice preview. Work status and billing are independent. Double-click or Enter opens V02; New opens V03.",
    "ref": "UX-02–05; WF-01–02; FIN-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V02",
    "title": "Job details",
    "nav": "Jobs",
    "kind": "job",
    "action": "Edit job",
    "fields": [
      "Client",
      "Project",
      "Contact / PM",
      "Client PO",
      "Job name",
      "Service group",
      "Service / language pair",
      "Volume",
      "Unit",
      "Unit price",
      "Fee type",
      "Assigned",
      "Deadline",
      "Completed",
      "Completion date / time",
      "Work notes"
    ],
    "purpose": "Review one job and linked records.",
    "rule": "Read-only values with copy actions; completion, invoicing and folder actions separately enabled by domain; Edit opens V04.",
    "ref": "UX-02–04; WF-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V03",
    "title": "New job",
    "nav": "Jobs",
    "kind": "job",
    "action": "Create job",
    "fields": [
      "Client",
      "Project",
      "Contact / PM",
      "Client PO",
      "Job name",
      "Service group",
      "Service / language pair",
      "Volume",
      "Unit",
      "Unit price",
      "Fee type",
      "Assigned",
      "Deadline",
      "Completed",
      "Completion date / time",
      "Work notes"
    ],
    "purpose": "Create a new independent or project job.",
    "rule": "Mixed default: optional same-client project; Project requires project; Independent creates client-only job. Existing project work remains visible. Client first, scoped project/contact, clone new identity. Membership changes use V109.",
    "ref": "UX-02–04; WF-01–03; PRICE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V04",
    "title": "Edit job",
    "nav": "Jobs",
    "kind": "job",
    "action": "Save changes",
    "fields": [
      "Client",
      "Project",
      "Contact / PM",
      "Client PO",
      "Job name",
      "Service group",
      "Service / language pair",
      "Volume",
      "Unit",
      "Unit price",
      "Fee type",
      "Assigned",
      "Deadline",
      "Completed",
      "Completion date / time",
      "Work notes"
    ],
    "purpose": "Edit job efficiently with priority fields visible.",
    "rule": "Load stored agreed rate, not current catalog price; explicit Choose rate; preserve draft on conflict or save error; completion timestamp only when marked. Billed fields obey domain lock. Project association/detachment is explicit V109, constrained by mode, same-client and accounting locks; no implicit folder move.",
    "ref": "UX-02–04; WF-01–03; PRICE-01; FIN-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V05",
    "title": "Clients",
    "nav": "Clients",
    "kind": "grid",
    "action": "New client",
    "fields": [
      "Code",
      "Client",
      "Country",
      "Currency",
      "Payment terms",
      "Open balance",
      "Status"
    ],
    "purpose": "Find customers and their account context.",
    "rule": "Search name/code; archive referenced records; open V06, New V57; balance scoped by currency.",
    "ref": "CRM-01; UX-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V06",
    "title": "Aster Languages",
    "nav": "Clients",
    "kind": "detail",
    "action": "Edit client",
    "fields": [
      "Client code",
      "Company",
      "Country",
      "VAT / tax ID",
      "Website",
      "Currency",
      "Payment terms",
      "Minimum fee",
      "Invoice policy",
      "Contacts",
      "Prices",
      "Quotes",
      "Projects",
      "Jobs",
      "Invoices",
      "Credit notes",
      "Payments",
      "Refunds",
      "Account",
      "Files",
      "Marketing history",
      "Notes"
    ],
    "purpose": "Client overview and related records.",
    "rule": "Scoped lists reuse global grid contracts; Projects and historical jobs remain consultable in all modes; hide or disable prohibited creation only. Account statement V132. No mail client.",
    "ref": "CRM-01; WF-01–03; FIN-05; OTHER-19; FILE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V07",
    "title": "Edit client",
    "nav": "Clients",
    "kind": "form",
    "action": "Save changes",
    "fields": [
      "Company name",
      "Client code",
      "Street address 1",
      "Street address 2",
      "City",
      "Region",
      "Postal code",
      "Country",
      "VAT / tax ID",
      "Website",
      "Email",
      "Phone",
      "Currency",
      "Document locale",
      "Payment terms",
      "Minimum fee",
      "Invoice threshold",
      "Invoice period",
      "Category",
      "Notes",
      "Template for each document type",
      "Inherited global default",
      "Compatibility"
    ],
    "purpose": "Edit company and business defaults, including default document templates.",
    "rule": "Validate unique code and typed money/locale; changes affect new records only; archive referenced client rather than cascade delete. Each client default is stored per document type (the nine types listed with their strings in V28) [ASSUMED, OD-8] and pins a version [ASSUMED, OD-9]. “Use global default” shows the inherited global default for this client's document locale. Changing the draft locale re-evaluates compatibility. An incompatible or missing default is kept, explained and reported; it is not replaced.",
    "ref": "CRM-01; PRICE-01; FIN-02; TPL-06",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V08",
    "title": "Contacts",
    "nav": "Clients",
    "kind": "grid",
    "action": "New contact",
    "fields": [
      "Name",
      "Role / title",
      "Client",
      "Email",
      "Phone",
      "Status"
    ],
    "purpose": "Manage client contacts.",
    "rule": "Scope to client if entered from client; allow alternate emails and phones in editor, no integrated sending; PM selection uses contact identity.",
    "ref": "CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V09",
    "title": "Edit contact",
    "nav": "Clients",
    "kind": "form",
    "action": "Save changes",
    "fields": [
      "Client",
      "Salutation",
      "Full name",
      "Title / role",
      "Email",
      "Alternate email",
      "Phone",
      "Alternate phone",
      "Notes"
    ],
    "purpose": "Maintain contact details.",
    "rule": "Client association required; email syntax warning without altering imported content; archive when referenced.",
    "ref": "CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V10",
    "title": "Prices",
    "nav": "Prices",
    "kind": "grid",
    "action": "New price",
    "fields": [
      "Service group",
      "Service",
      "Unit",
      "Rate",
      "Currency",
      "Source",
      "Client"
    ],
    "purpose": "Compare general and client-specific rates.",
    "rule": "Scope selector General / Client; copy from general with preview; indicate override/fallback; historic jobs do not reprice.",
    "ref": "PRICE-01; CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V11",
    "title": "Edit price",
    "nav": "Prices",
    "kind": "form",
    "action": "Save changes",
    "fields": [
      "Scope",
      "Client",
      "Service group",
      "Service",
      "Unit",
      "Currency",
      "Rate",
      "Effective date",
      "Notes"
    ],
    "purpose": "Edit a price entry.",
    "rule": "Typed exact rate, unit and currency; prevent ambiguous duplicate active key; archive rather than modify history.",
    "ref": "PRICE-01; FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V12",
    "title": "Projects",
    "nav": "Projects",
    "kind": "grid",
    "action": "New project",
    "fields": [
      "Code",
      "Project",
      "Client",
      "Started",
      "Deadline",
      "Status",
      "Jobs"
    ],
    "purpose": "Find projects in every mode.",
    "rule": "Projects remain visible and historical records consultable/billable in all modes. Independent prohibits New project and new project-associated jobs; Mixed default allows both.",
    "ref": "WF-01–02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V13",
    "title": "Project details",
    "nav": "Projects",
    "kind": "detail",
    "action": "Edit project",
    "fields": [
      "Project code",
      "Project name",
      "Client",
      "Contact / PM",
      "Start",
      "Deadline",
      "Completed",
      "Description",
      "Jobs",
      "Files",
      "Notes",
      "Calendar"
    ],
    "purpose": "Review project and related jobs.",
    "rule": "Completion distinct from job completion; show pending jobs and let domain decide transition; related folders, calendar and client jumps.",
    "ref": "WF-01–02; FILE-01; OTHER-17",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V14",
    "title": "Edit project",
    "nav": "Projects",
    "kind": "form",
    "action": "Save changes",
    "fields": [
      "Project name",
      "Client",
      "Project code",
      "Contact / PM",
      "Start",
      "Deadline",
      "Completed",
      "Special status",
      "Description"
    ],
    "purpose": "Edit project metadata.",
    "rule": "Require client; protect ownership when jobs exist; dates validated; changes to folder naming previewed.",
    "ref": "WF-01–02; FILE-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V15",
    "title": "Quotes",
    "nav": "Quotes",
    "kind": "grid",
    "action": "New quote",
    "fields": [
      "Code",
      "Quote",
      "Client",
      "Sent",
      "Deadline",
      "Status",
      "Total"
    ],
    "purpose": "Manage quotations.",
    "rule": "Filter lifecycle and client; clone as new quote; accepted quote opens conversion review, duplicate conversion blocked.",
    "ref": "WF-02; PRICE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V16",
    "title": "Edit quote",
    "nav": "Quotes",
    "kind": "lines",
    "action": "Save quote",
    "fields": [
      "Client",
      "Quote name",
      "Status",
      "Sent date",
      "Estimated start",
      "Deadline",
      "Currency",
      "Request",
      "Answer",
      "Draft jobs",
      "Tax / discount components"
    ],
    "purpose": "Edit quotation and its draft jobs.",
    "rule": "Add/edit/remove lines V17/V62; totals domain-derived; accepted conversion retains agreed values, requires explicit review V74.",
    "ref": "WF-02; PRICE-01; FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V17",
    "title": "Edit quote item",
    "nav": "Quotes",
    "kind": "form",
    "action": "Save item",
    "fields": [
      "Job name",
      "Service group",
      "Service / language pair",
      "Fee type",
      "Volume",
      "Unit",
      "Rate",
      "Currency",
      "Notes"
    ],
    "purpose": "Edit one quotation line.",
    "rule": "Same pricing components as job, no completion/invoice status; parent quote draft only, cancel leaves original unchanged.",
    "ref": "WF-02; PRICE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V18",
    "title": "Invoices",
    "nav": "Invoices",
    "kind": "grid",
    "action": "New invoice",
    "fields": [
      "Invoice",
      "Client",
      "Issue date",
      "Due date",
      "Status",
      "Total",
      "Outstanding"
    ],
    "purpose": "Track bills and collections.",
    "rule": "Filter draft/issued/overdue/settled/void; show amount and balance separately; no mixed-currency totals.",
    "ref": "FIN-01–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V19",
    "title": "New invoice",
    "nav": "Invoices",
    "kind": "lines",
    "action": "Review invoice",
    "fields": [
      "Client",
      "Currency",
      "Issue date",
      "Due date",
      "Payment method",
      "Reference",
      "Eligible jobs",
      "Tax / discount",
      "Expenses / adjustments",
      "Notes"
    ],
    "purpose": "Build draft invoice from eligible jobs.",
    "rule": "Show rejected jobs with reason; same client/currency; no duplicate billing; issue number only at confirmed issuance; proceed V63.",
    "ref": "FIN-01–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V20",
    "title": "Invoice details",
    "nav": "Invoices",
    "kind": "invoice",
    "action": "Preview document",
    "fields": [
      "Invoice number",
      "Client",
      "Issue date",
      "Due date",
      "Status",
      "Currency",
      "Lines",
      "Tax / discount",
      "Total",
      "Paid / credited",
      "Outstanding",
      "Allocations",
      "Documents"
    ],
    "purpose": "Review an issued or draft invoice.",
    "rule": "Issued financial fields immutable; original rendered PDF preserved; corrections via explicit void/credit; never mark paid without payment evidence. Show historical rate/base, allocation provenance and realized FX, separate non-cash adjustments; view archived original via V123; never revalue posted invoice.",
    "ref": "FIN-01–04; FIN-06–11; TPL-13",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V21",
    "title": "Credit notes",
    "nav": "Credit notes",
    "kind": "grid",
    "action": "New credit note",
    "fields": [
      "Credit note",
      "Invoice",
      "Client",
      "Date",
      "Status",
      "Credit total",
      "Remaining"
    ],
    "purpose": "Track credits.",
    "rule": "Linked original invoice and signed display conventions; scope outstanding refundable amount. The Invoice cell link opens the original invoice (V20). A draft row opens the V22 editor instead of V142. Enter or double click on a row opens V142 (read-only). Cells are read-only.",
    "ref": "FIN-03–04; FIN-08",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V22",
    "title": "New credit note",
    "nav": "Credit notes",
    "kind": "lines",
    "action": "Review credit note",
    "fields": [
      "Original invoice",
      "Client",
      "Currency",
      "Credit date",
      "Reason",
      "Credit components",
      "Tax basis",
      "Notes"
    ],
    "purpose": "Compose a credit against original invoice.",
    "rule": "Use original invoice tax and historical FX snapshots; show credit limits and split of unpaid receivable reduction vs refundable credit. Credit issue realizes no FX. V112 and V65.",
    "ref": "FIN-03–04; FIN-07–08; TPL-12; TPL-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V23",
    "title": "Payments",
    "nav": "Payments",
    "kind": "grid",
    "action": "Record payment",
    "fields": [
      "Payment",
      "Client",
      "Received date",
      "Method",
      "Received",
      "Allocated",
      "Unallocated"
    ],
    "purpose": "Track actual receipts.",
    "rule": "Positive exact amounts; distinguish cash vs non-cash adjustments; filter allocation status. “Record payment” opens V24. Enter or double click on a row opens V140 (read-only). Cells are read-only.",
    "ref": "FIN-03; FIN-05; FIN-06",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V24",
    "title": "Record payment",
    "nav": "Payments",
    "kind": "lines",
    "action": "Review payment",
    "fields": [
      "Client",
      "Received date",
      "Cash currency",
      "Gross receipt",
      "Actual FX rate and date",
      "Payment method",
      "Reference",
      "Invoice allocations (both native amounts)",
      "Bank fee and currency",
      "Net cash impact",
      "Unallocated cash",
      "Realized FX",
      "Non-cash settlement separately",
      "Notes"
    ],
    "purpose": "Record a receipt and allocate it.",
    "rule": "Same-client many-to-many; cross-currency explicitly confirm both positive native amounts and enforce both residuals; gross actual rate vs historical value. Bank fee separately; missing evidence unavailable; V110–111, V113 then V64.",
    "ref": "FIN-03; FIN-06–07; FIN-09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V25",
    "title": "Refunds",
    "nav": "Refunds",
    "kind": "grid",
    "action": "Record refund",
    "fields": [
      "Refund",
      "Client",
      "Date",
      "Method",
      "Amount",
      "Allocated",
      "Unallocated"
    ],
    "purpose": "Review refunded money.",
    "rule": "Filter client/date/linked credit; distinguish refund from credit issuance. “Record refund” opens V26. Enter or double click on a row opens V141 (read-only). Cells are read-only.",
    "ref": "FIN-03; FIN-05; FIN-08",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V26",
    "title": "Record refund",
    "nav": "Refunds",
    "kind": "lines",
    "action": "Review refund",
    "fields": [
      "Client",
      "Refund date",
      "Cash currency",
      "Gross refund",
      "Actual FX rate and date",
      "Credit allocations (both native amounts)",
      "Bank fee and currency",
      "Net cash outflow",
      "Unallocated refund",
      "Realized FX",
      "Notes"
    ],
    "purpose": "Record actual refund against credit.",
    "rule": "Many-to-many eligible refundable credit, same client; cross-currency dual amounts. Historical refundable-credit base less gross refund base. Distinguish receivable reduction and refundable credit; fees separate. V112 then V66.",
    "ref": "FIN-03; FIN-07–09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V27",
    "title": "Files",
    "nav": "Files",
    "kind": "files",
    "action": "Add files",
    "fields": [
      "Folder tree",
      "Path",
      "Name",
      "Type",
      "Size",
      "Modified",
      "Availability",
      "Related folders"
    ],
    "purpose": "Browse managed and linked local files.",
    "rule": "Managed files included in backup inventory; linked content explicit opt-in. Drop copies by default; move/link/adopt explicit V128; rescan V127; unlink V129; archived artifacts immutable.",
    "ref": "FILE-01–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V28",
    "title": "Templates",
    "nav": "Templates",
    "kind": "grid",
    "action": "New template",
    "fields": [
      "Template",
      "Document type",
      "Language",
      "Version",
      "Validation",
      "Modified",
      "Defaults: document type",
      "Defaults: locale",
      "Defaults: global default template and version",
      "Defaults: compatibility"
    ],
    "purpose": "Manage versioned Typst templates and the global default templates.",
    "rule": "Multiple compatible templates per type incl account statements; built-ins immutable; Basic customization V117, Advanced V30, versions V118, portable import V119; choose locale/version V120. The global default is stored per document type and locale [ASSUMED, OD-8] and pins a version [ASSUMED, OD-9]; publishing a newer version never changes it, and the row says a newer version is available. Built-in templates are preset as the global defaults for Italian and English [ASSUMED, OD-10]. The list marks current defaults with the text “Global default”; “Set as global default” opens the Defaults tab with the value staged, not saved.",
    "ref": "TPL-03; TPL-06–10; TPL-14",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V29",
    "title": "Document preview",
    "nav": "Invoices",
    "kind": "preview",
    "action": "Export PDF",
    "fields": [
      "Template",
      "Document language",
      "Page",
      "Zoom",
      "Fit",
      "Print",
      "Export",
      "Snapshot status"
    ],
    "purpose": "Preview rendered printable output.",
    "rule": "CPU-rendered paginated draft preview and final output share pinned compiler/layout inputs. Debounce, cancel, bounded lazy cache, ignore stale results and retain last valid with stale label. Issued original opens OS viewer V123; draft never reserves number.",
    "ref": "TPL-11; TPL-13; TPL-18; TPL-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V30",
    "title": "Edit template",
    "nav": "Templates",
    "kind": "code",
    "action": "Save version",
    "fields": [
      "Template name",
      "Document type",
      "Language",
      "Source",
      "Variables",
      "Diagnostics",
      "Preview"
    ],
    "purpose": "Edit Typst text with variables and diagnostics.",
    "rule": "Advanced Typst source: local file navigation, syntax highlighting, variable reference incl canonical/display/optional/schema, synthetic default; explicit real-record preview, sanitized diagnostics with line/column, external edit reload/conflict; publish immutable new version only after validation.",
    "ref": "TPL-09–11; TPL-14–16",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V31",
    "title": "Preferences",
    "nav": "Settings",
    "kind": "settings",
    "action": "Done",
    "fields": [
      "Appearance",
      "Theme",
      "Density",
      "Text scale",
      "Interface language",
      "Regional format",
      "Date format",
      "Notifications",
      "Keyboard shortcuts"
    ],
    "purpose": "Set personal appearance and usability preferences.",
    "rule": "Italian default; English independent of formatting and document language; immediate safe preference changes; preserve drafts on restart.",
    "ref": "I18N-01–05; UX-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V32",
    "title": "Business settings",
    "nav": "Settings",
    "kind": "settings",
    "action": "Save changes",
    "fields": [
      "Business name",
      "Business address",
      "VAT / tax ID",
      "Base currency",
      "Document numbering",
      "Payment methods",
      "Taxes",
      "Discounts / markups",
      "Countries",
      "Categories"
    ],
    "purpose": "Configure business profile and references.",
    "rule": "Business changes transactional; material accounting defaults never mutate issued records; numbering uniqueness enforced.",
    "ref": "CRM-01; FIN-02–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V33",
    "title": "Service catalog",
    "nav": "Settings",
    "kind": "grid",
    "action": "New entry",
    "fields": [
      "Group",
      "Service",
      "Language pair",
      "Default unit",
      "Status"
    ],
    "purpose": "Manage groups, services and units.",
    "rule": "Tabs Groups / Services / Units / Unit ratios; archive referenced; preserve old values.",
    "ref": "PRICE-01; OTHER-03–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V34",
    "title": "Edit catalog entry",
    "nav": "Settings",
    "kind": "form",
    "action": "Save entry",
    "fields": [
      "Entry type",
      "Name",
      "Parent group",
      "Source language",
      "Target language",
      "Unit",
      "Conversion ratio",
      "Status"
    ],
    "purpose": "Create or edit reference data.",
    "rule": "Only show applicable fields per entry type; positive exact conversion ratio; detect cycles/duplicate names.",
    "ref": "PRICE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V35",
    "title": "Workflow and folders",
    "nav": "Settings",
    "kind": "settings",
    "action": "Review changes",
    "fields": [
      "Workflow mode",
      "Change mode",
      "Business root",
      "Client folder pattern",
      "Project folder pattern",
      "Independent job folder pattern",
      "Incoming / Work / Outgoing",
      "Create automatically",
      "Preview folder changes"
    ],
    "purpose": "Show the workflow mode and configure managed storage.",
    "rule": "The workflow mode is read-only here; “Change mode” (C10) opens V75, the only place it changes. Mixed first-launch default; Project requires membership, Independent blocks new projects/project jobs. All historical records remain visible and billable. Mode changes do not create/reassign/move/delete data. Folder change dry-run separately.",
    "ref": "WF-01–03; FILE-01–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V36",
    "title": "Import TO3000",
    "nav": "Settings",
    "kind": "wizard",
    "action": "Choose source",
    "fields": [
      "Source selection",
      "Inventory",
      "Mapping",
      "Reconciliation",
      "Activation"
    ],
    "purpose": "Stage legacy migration.",
    "rule": "Read-only source; no live overwrite; staged import and explicit discrepancy approval; preserve deferred payloads and originals; V67–69/V77.",
    "ref": "MIG-01–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V37",
    "title": "Data protection",
    "nav": "Settings",
    "kind": "backup",
    "action": "Back up now",
    "fields": [
      "Active data location",
      "Database format",
      "Last verified backup",
      "Destinations",
      "Schedule",
      "Retention",
      "Archive encryption",
      "Restore drill"
    ],
    "purpose": "Monitor data durability and backup health.",
    "rule": "Standard unencrypted SQLite only; archive age encryption default for local and cloud. Automatic 24h after setup; overdue startup retry, stale 48h, retention 14 daily/8 weekly/12 monthly; last verified copy protected. Distinguish local/ciphertext verification from full recovery drill. V124–126.",
    "ref": "SEC-00; DATA-02–03; BAK-01–12",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V38",
    "title": "External access",
    "nav": "Settings",
    "kind": "access",
    "action": "Done",
    "fields": [
      "CLI access mode",
      "MCP access mode",
      "MCP provider disclosure",
      "Effective policy",
      "Active session status",
      "Authorization scope",
      "Database protection"
    ],
    "purpose": "GUI-only external authorization, with the MCP provider disclosure.",
    "rule": "GUI-only independent Disabled/Read-only/Read & write. Confirm increase, restriction acknowledged only after commit; show pending/failure. CLI permits authorized external export/backup, MCP does not; MCP never definitive financial/destructive/maintenance actions. No attachment contents; external client may transmit authorized data; same-user filesystem access not isolated. V108. The disclosure is shown in every MCP mode including Disabled.",
    "ref": "ACCESS-01–07; AUTH-01–05; CAP-01–04; MCP-04–06",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V39",
    "title": "Find records",
    "nav": "Search",
    "kind": "grid",
    "action": "Search",
    "fields": [
      "Type",
      "Code",
      "Record",
      "Client",
      "Matching field",
      "Status"
    ],
    "purpose": "Search across supported entities.",
    "rule": "Search structured records, notes, Work Notes and Markdown article text; no attachment contents/OCR. Scope/filter and record jump preserve drafts.",
    "ref": "UX-05; OTHER-06–09; OTHER-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V40",
    "title": "Filter jobs",
    "nav": "Jobs",
    "kind": "filter",
    "action": "Apply filters",
    "fields": [
      "Match all / any",
      "Field",
      "Operator",
      "Value",
      "Saved filter name"
    ],
    "purpose": "Build compound filters.",
    "rule": "Typed operators and values; preserve working set until Apply; reset and save preset; show active chips and count.",
    "ref": "UX-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V41",
    "title": "Choose client rate",
    "nav": "Jobs",
    "kind": "grid",
    "action": "Apply rate",
    "fields": [
      "Service",
      "Unit",
      "Rate",
      "Currency",
      "Source",
      "Client"
    ],
    "purpose": "Pick an applicable rate explicitly.",
    "rule": "Show client-specific match and general fallback, selection preview; incompatible currency/unit disabled with reason; no implicit repricing.",
    "ref": "PRICE-01; UX-02–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V42",
    "title": "No matching jobs",
    "nav": "Jobs",
    "kind": "state",
    "action": "Clear filters",
    "fields": [
      "No matching jobs",
      "Try a different search or clear the current filters."
    ],
    "purpose": "Explain filtered empty state.",
    "rule": "Retain filters and search; clear them explicitly; different from new empty database.",
    "ref": "UX-04–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V43",
    "title": "Unsaved changes",
    "nav": "Jobs",
    "kind": "dialog",
    "action": "Save changes",
    "fields": [
      "Save changes before leaving?",
      "Your edits to J-1042 have not been saved.",
      "Keep editing",
      "Discard changes"
    ],
    "purpose": "Guard dirty navigation.",
    "rule": "Safe default Keep editing; Save commits then navigates on success; Discard requires deliberate selection; preserve draft on failed save.",
    "ref": "UX-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V44",
    "title": "Overview",
    "nav": "Overview",
    "kind": "dashboard",
    "action": "New job",
    "fields": [
      "Due today",
      "Due this week",
      "Overdue invoices",
      "Unbilled work",
      "Upcoming deadlines",
      "Outstanding invoices"
    ],
    "purpose": "Daily operational dashboard.",
    "rule": "Predefined due jobs, invoices, projects, realized and potential FX widgets; visibility/order configurable V131; separate turnover, gross cash, refunds, fees and FX. No custom designer.",
    "ref": "OTHER-12; FIN-06–11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V45",
    "title": "Calendar",
    "nav": "Calendar",
    "kind": "calendar",
    "action": "Today",
    "fields": [
      "Day",
      "Week",
      "Month",
      "Timeline",
      "Client filter",
      "Status filter",
      "Time zone",
      "Agenda"
    ],
    "purpose": "Review local job/project schedule.",
    "rule": "Event opens detail; accessible agenda equivalent; day/week/month/timeline; no remote Google sync; explicit deadline reminders.",
    "ref": "OTHER-17",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V46",
    "title": "CAT analysis",
    "nav": "Settings",
    "kind": "deferred",
    "action": "",
    "fields": [],
    "purpose": "Deferred legacy capability; preserve imported payload where applicable.",
    "rule": "No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes.",
    "ref": "CAT",
    "scope_verification": "deferred-v0.18"
  },
  {
    "id": "V47",
    "title": "Count files",
    "nav": "Settings",
    "kind": "deferred",
    "action": "",
    "fields": [],
    "purpose": "Deferred legacy capability; preserve imported payload where applicable.",
    "rule": "No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes.",
    "ref": "COUNT",
    "scope_verification": "deferred-v0.18"
  },
  {
    "id": "V48",
    "title": "Custom fields",
    "nav": "Settings",
    "kind": "deferred",
    "action": "",
    "fields": [],
    "purpose": "Deferred legacy capability; preserve imported payload where applicable.",
    "rule": "No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes.",
    "ref": "CUSTOM",
    "scope_verification": "deferred-v0.18"
  },
  {
    "id": "V49",
    "title": "Custom reports",
    "nav": "Settings",
    "kind": "deferred",
    "action": "",
    "fields": [],
    "purpose": "Deferred legacy capability; preserve imported payload where applicable.",
    "rule": "No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes.",
    "ref": "REP",
    "scope_verification": "deferred-v0.18"
  },
  {
    "id": "V50",
    "title": "Custom query",
    "nav": "Settings",
    "kind": "deferred",
    "action": "",
    "fields": [],
    "purpose": "Deferred legacy capability; preserve imported payload where applicable.",
    "rule": "No production MVP navigation, placeholder button, editor or runner; no mockup unless product scope changes.",
    "ref": "REP",
    "scope_verification": "deferred-v0.18"
  },
  {
    "id": "V51",
    "title": "Expenses",
    "nav": "Expenses",
    "kind": "grid",
    "action": "New expense",
    "fields": [
      "Date",
      "Description",
      "Category",
      "Amount",
      "Currency",
      "Attachment"
    ],
    "purpose": "Record business costs.",
    "rule": "Expense amount and currency explicit; supporting documents linked; cash/invoice adjustments not silently conflated.",
    "ref": "FIN-04–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V52",
    "title": "Prospects",
    "nav": "Clients",
    "kind": "grid",
    "action": "New prospect",
    "fields": [
      "Code",
      "Company",
      "Country",
      "Contact",
      "Stage",
      "Next follow-up"
    ],
    "purpose": "Maintain potential clients.",
    "rule": "Convert retaining identity/history via review V78; marketing notes and follow-ups; no built-in mail.",
    "ref": "CRM-01; OTHER-01/02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V53",
    "title": "Client account",
    "nav": "Clients",
    "kind": "account",
    "action": "Export statement",
    "fields": [
      "Client",
      "Currency",
      "Invoices",
      "Credit notes",
      "Payments",
      "Refunds",
      "Adjustments",
      "Outstanding"
    ],
    "purpose": "Reconcile account activity.",
    "rule": "Show native balances and explicit base amounts, gross receipts/refunds, bank fees, non-cash, realized/potential FX separate. Print authoritative account statement V132; no mixed-currency sums.",
    "ref": "FIN-03–11; OTHER-19",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V54",
    "title": "Choose columns",
    "nav": "Jobs",
    "kind": "columns",
    "action": "Apply columns",
    "fields": [
      "Visible columns",
      "Available columns",
      "Move up",
      "Move down",
      "Reset defaults"
    ],
    "purpose": "Customize grid columns.",
    "rule": "Stable column IDs; keyboard reorder alternative; persist per view/profile; essential identifying column cannot be hidden if no alternate.",
    "ref": "UX-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V55",
    "title": "Welcome to WordLedger",
    "nav": "Overview",
    "kind": "welcome",
    "action": "Create business",
    "fields": [
      "Create a new business",
      "Import TO3000 data",
      "Restore a backup",
      "Interface language"
    ],
    "purpose": "First-run entry.",
    "rule": "One active business only; fresh create/import/restore, never a business selector. Italian default, Mixed default. Route to backup onboarding V124; deferral persistent warning.",
    "ref": "EXCL-MULTIBUSINESS; WF-01; I18N-01; BAK-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V56",
    "title": "Export records",
    "nav": "Jobs",
    "kind": "form",
    "action": "Export",
    "fields": [
      "Scope",
      "Format",
      "Selected rows / all matches",
      "Columns",
      "Delimiter",
      "Encoding",
      "Destination"
    ],
    "purpose": "Export grid data.",
    "rule": "CSV, JSON and XLSX exports with applicable filters, type/currency/locale semantics. Select external destination; no arbitrary MCP export; V134.",
    "ref": "OTHER-18; CAP-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V57",
    "title": "New client",
    "nav": "Clients",
    "kind": "form",
    "action": "Create client",
    "fields": [
      "Company name",
      "Client code",
      "Street address 1",
      "Street address 2",
      "City",
      "Region",
      "Postal code",
      "Country",
      "VAT / tax ID",
      "Website",
      "Email",
      "Phone",
      "Currency",
      "Document locale",
      "Payment terms",
      "Minimum fee",
      "Invoice threshold",
      "Invoice period",
      "Category",
      "Notes"
    ],
    "purpose": "Create company and business defaults.",
    "rule": "Reuse V07 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Validate unique code and typed money/locale; changes affect new records only; archive referenced client rather than cascade delete.",
    "ref": "CRM-01; PRICE-01; FIN-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V58",
    "title": "New contact",
    "nav": "Clients",
    "kind": "form",
    "action": "Create contact",
    "fields": [
      "Client",
      "Salutation",
      "Full name",
      "Title / role",
      "Email",
      "Alternate email",
      "Phone",
      "Alternate phone",
      "Notes"
    ],
    "purpose": "Maintain contact details.",
    "rule": "Reuse V09 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Client association required; email syntax warning without altering imported content; archive when referenced.",
    "ref": "CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V59",
    "title": "New price",
    "nav": "Prices",
    "kind": "form",
    "action": "Create price",
    "fields": [
      "Scope",
      "Client",
      "Service group",
      "Service",
      "Unit",
      "Currency",
      "Rate",
      "Effective date",
      "Notes"
    ],
    "purpose": "Create a price entry.",
    "rule": "Reuse V11 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Typed exact rate, unit and currency; prevent ambiguous duplicate active key; archive rather than modify history.",
    "ref": "PRICE-01; FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V60",
    "title": "New project",
    "nav": "Projects",
    "kind": "form",
    "action": "Create project",
    "fields": [
      "Project name",
      "Client",
      "Project code",
      "Contact / PM",
      "Start",
      "Deadline",
      "Completed",
      "Special status",
      "Description"
    ],
    "purpose": "Create project metadata.",
    "rule": "Reuse V14 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Require client; protect ownership when jobs exist; dates validated; changes to folder naming previewed.",
    "ref": "WF-01–02; FILE-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V61",
    "title": "New quote",
    "nav": "Quotes",
    "kind": "lines",
    "action": "Create quote",
    "fields": [
      "Client",
      "Quote name",
      "Status",
      "Sent date",
      "Estimated start",
      "Deadline",
      "Currency",
      "Request",
      "Answer",
      "Draft jobs",
      "Tax / discount components"
    ],
    "purpose": "Create quotation and its draft jobs.",
    "rule": "Reuse V16 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Add/edit/remove lines V17/V62; totals domain-derived; accepted conversion retains agreed values, requires explicit review V74.",
    "ref": "WF-02; PRICE-01; FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V62",
    "title": "New quote item",
    "nav": "Quotes",
    "kind": "form",
    "action": "Add item",
    "fields": [
      "Job name",
      "Service group",
      "Service / language pair",
      "Fee type",
      "Volume",
      "Unit",
      "Rate",
      "Currency",
      "Notes"
    ],
    "purpose": "Create one quotation line.",
    "rule": "Reuse V17 component order and validation; start clean, apply explicit defaults, allocate new identity only on successful creation. Same pricing components as job, no completion/invoice status; parent quote draft only, cancel leaves original unchanged.",
    "ref": "WF-02; PRICE-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V63",
    "title": "Review invoice",
    "nav": "Invoices",
    "kind": "review",
    "action": "Issue invoice",
    "fields": [
      "Client",
      "Invoice number preview",
      "Issue date",
      "Jobs",
      "Taxes / discounts",
      "Total",
      "Due date"
    ],
    "purpose": "Confirm a financially consequential operation.",
    "rule": "Review exact invoice totals/eligibility; V104 issuance review, V121/V122 format exception, V123 archived output. No preview numbering; immutable issuance journal, retry idempotency.",
    "ref": "FIN-01–04; TPL-12–13; TPL-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V64",
    "title": "Review payment",
    "nav": "Payments",
    "kind": "review",
    "action": "Record payment",
    "fields": [
      "Client",
      "Actual received amount",
      "Allocated",
      "Unallocated",
      "Received date",
      "Reference"
    ],
    "purpose": "Confirm a financially consequential operation.",
    "rule": "Confirm actual receipt and exact per-side native allocation, gross/net/fee, historical and actual FX with realized gain/loss, unallocated residual and non-cash distinction. No guessed amounts.",
    "ref": "FIN-03; FIN-06–07; FIN-09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V65",
    "title": "Review credit note",
    "nav": "Credit notes",
    "kind": "review",
    "action": "Issue credit note",
    "fields": [
      "Original invoice",
      "Credit amount",
      "Remaining creditable",
      "Tax basis",
      "Reason"
    ],
    "purpose": "Confirm a financially consequential operation.",
    "rule": "Confirm historical rate and split between receivable reduction and refundable credit; no realized FX on credit issue; PDF/A default or explicit ordinary PDF; immutable snapshot.",
    "ref": "FIN-07–08; TPL-12; TPL-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V66",
    "title": "Review refund",
    "nav": "Refunds",
    "kind": "review",
    "action": "Record refund",
    "fields": [
      "Client",
      "Actual refund",
      "Allocated",
      "Unallocated",
      "Credit notes"
    ],
    "purpose": "Confirm a financially consequential operation.",
    "rule": "Review actual gross refund, fee, net outflow, historical refundable credit, actual FX and both native allocations; enforce remaining credit; no duplicate refund.",
    "ref": "FIN-03; FIN-07–09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V67",
    "title": "Import source",
    "nav": "Settings",
    "kind": "wizard",
    "action": "Inspect source",
    "fields": [
      "Source type",
      "CSV directory / export",
      "Source database copy",
      "Business folder",
      "Templates",
      "Encoding",
      "Source checksum"
    ],
    "purpose": "Select and inspect migration input.",
    "rule": "Do not parse MDF/BAK as SQLite; source unchanged; show available adapters and source validation.",
    "ref": "MIG-01–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V68",
    "title": "Map import fields",
    "nav": "Settings",
    "kind": "mapping",
    "action": "Preview import",
    "fields": [
      "Source field",
      "Destination field",
      "Transform",
      "Sample",
      "Result",
      "Preserve unmapped"
    ],
    "purpose": "Map and preview data.",
    "rule": "Explicit null, locale, encoding and key mapping; archive unknown fields; validate duplicate handling.",
    "ref": "MIG-02–03; OTHER-15",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V69",
    "title": "Import result",
    "nav": "Settings",
    "kind": "review",
    "action": "Review reconciliation",
    "fields": [
      "Imported",
      "Preserved",
      "Warnings",
      "Skipped",
      "Error report",
      "Staging profile",
      "Source untouched"
    ],
    "purpose": "Review staging import outcome.",
    "rule": "Never claim activation on staging success; unresolved discrepancies block activation, export report and retry safely.",
    "ref": "MIG-02–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V70",
    "title": "Restore backup",
    "nav": "Settings",
    "kind": "wizard",
    "action": "Verify archive",
    "fields": [
      "Archive",
      "Protection (age recipient, passphrase, none)",
      "Identity file or passphrase",
      "Restore target",
      "Manifest",
      "Integrity",
      "Decryption",
      "Schema compatibility",
      "Data reconciliation",
      "Retained previous copy",
      "Activation status"
    ],
    "purpose": "Restore verified data safely.",
    "rule": "Verify archive, isolated staged restore, pre-operation verified backup if active dataset exists (V126), reconcile and exclusively activate replacement; prior copy recovery only, no profile switch. Imported policy and proposals inert. The only target is the current business, staged first; there is no destination-profile chooser. An archive with a newer schema fails verification and cannot be activated. When the current database cannot be opened, V139's restore rule applies [ASSUMED, OD-11].",
    "ref": "DATA-01; DATA-03; BAK-10–12; EXCL-MULTIBUSINESS; PROP-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V71",
    "title": "Could not load jobs",
    "nav": "Jobs",
    "kind": "state",
    "action": "Retry",
    "fields": [
      "Could not load jobs",
      "The database is temporarily unavailable. Your changes are safe."
    ],
    "purpose": "Recover from failed loading.",
    "rule": "No silent empty grid; retain filters/selection; actionable safe diagnostic, retry.",
    "ref": "UX-04; DATA-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V72",
    "title": "Loading jobs",
    "nav": "Jobs",
    "kind": "loading",
    "action": "Cancel",
    "fields": [
      "Loading jobs",
      "Fetching matching records…"
    ],
    "purpose": "Communicate pending query.",
    "rule": "Indeterminate progress unless measured; retain safe previous rows on refresh; cancel or discard stale requests.",
    "ref": "UX-04–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V73",
    "title": "Job changed elsewhere",
    "nav": "Jobs",
    "kind": "conflict",
    "action": "Review changes",
    "fields": [
      "Field",
      "Your draft",
      "Current saved value",
      "Resolution"
    ],
    "purpose": "Resolve concurrent revision conflicts.",
    "rule": "Compare only changed fields, keep draft, choose values, reload/revalidate; never force overwrite silently.",
    "ref": "UX-04; DATA-01; v0.9 delta",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V74",
    "title": "Convert accepted quote",
    "nav": "Quotes",
    "kind": "review",
    "action": "Create jobs",
    "fields": [
      "Quote",
      "Workflow mode",
      "Target project",
      "Draft jobs",
      "Agreed amount",
      "Existing conversion"
    ],
    "purpose": "Preview quote conversion.",
    "rule": "Project: project + jobs only; Independent: independent jobs only; Mixed: user chooses either. Explicit preview, immutable agreed values, origin links and idempotent conversion. No duplicate conversion.",
    "ref": "WF-01–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V75",
    "title": "Change workflow mode",
    "nav": "Settings",
    "kind": "review",
    "action": "Apply mode",
    "fields": [
      "Current mode",
      "New mode",
      "New jobs",
      "New projects",
      "Existing projects and jobs",
      "Records and folders changed"
    ],
    "purpose": "Choose a workflow mode and preview what it changes.",
    "rule": "Project / Independent / Mixed (default). Preserve all historical relationships, folders and billing; mode only governs creation/presentation. No implicit default-project creation or relocation. The new mode starts at the current one; Apply mode stays unavailable until it differs. An open job draft that no longer fits keeps its input and is validated on save.",
    "ref": "WF-01–03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V76",
    "title": "Relocate managed folders",
    "nav": "Settings",
    "kind": "mapping",
    "action": "Start relocation",
    "fields": [
      "Current path",
      "Proposed path",
      "Action",
      "Collision / validation",
      "Rollback status"
    ],
    "purpose": "Review journaled relocation or bulk rename.",
    "rule": "Block invalid paths, symlink escape, collisions; preserve source until verified; recover interrupted operation.",
    "ref": "FILE-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V77",
    "title": "Migration reconciliation",
    "nav": "Settings",
    "kind": "mapping",
    "action": "Approve and activate",
    "fields": [
      "Entity",
      "Source count",
      "Imported count",
      "Difference",
      "Needs review",
      "Reconciliation status"
    ],
    "purpose": "Reconcile staged profile before activation.",
    "rule": "Reconcile source counts, IDs, financial totals, independent rates, both native/base allocations, FX/fee evidence, hashes and unknown payloads; incomplete values marked unavailable, owner discrepancy signoff; pre-operation backup V126. Each entity row also shows the backend count of needs-review values [ASSUMED, OD-4] before approval. The count is information, not by itself a blocker; blockers remain those the backend reports.",
    "ref": "MIG-01–03; FIN-06–11; BAK-12",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V78",
    "title": "Convert prospect",
    "nav": "Clients",
    "kind": "review",
    "action": "Convert to client",
    "fields": [
      "Prospect",
      "Target client identity",
      "Contacts",
      "Quotes",
      "History",
      "Follow-ups"
    ],
    "purpose": "Convert prospect without losing history.",
    "rule": "Keep identity and linked history; no duplicate active client; show any merge concern separately.",
    "ref": "CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V79",
    "title": "Batch invoicing",
    "nav": "Invoices",
    "kind": "mapping",
    "action": "Review batch",
    "fields": [
      "Client",
      "Currency",
      "Eligible jobs",
      "Excluded jobs",
      "Estimated total",
      "Reason"
    ],
    "purpose": "Dry-run mass invoicing.",
    "rule": "Group by client/currency; review exact eligibility and IDs; transactional policy; retry without duplicate issuance.",
    "ref": "FIN-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V80",
    "title": "Batch payments",
    "nav": "Payments",
    "kind": "mapping",
    "action": "Review batch",
    "fields": [
      "Client",
      "Invoice",
      "Received amount",
      "Allocation",
      "Remaining",
      "Eligibility"
    ],
    "purpose": "Preview actual receipts and batch allocations.",
    "rule": "No automatic cash recognition; input actual amounts, show exclusion reasons, confirm and reconcile results.",
    "ref": "FIN-03; FIN-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V81",
    "title": "New expense",
    "nav": "Expenses",
    "kind": "form",
    "action": "Save expense",
    "fields": [
      "Date",
      "Description",
      "Category",
      "Amount",
      "Currency",
      "Exchange rate",
      "Supporting file",
      "Notes"
    ],
    "purpose": "Create or edit a business expense.",
    "rule": "Exact amount/scale; explicit currency and FX; choose file with safe association; no duplicate attachment overwrite.",
    "ref": "FIN-04–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V82",
    "title": "Knowledgebase",
    "nav": "Knowledgebase",
    "kind": "knowledge",
    "action": "New article",
    "fields": [
      "Topic tree",
      "Article title",
      "Markdown content",
      "Associated files",
      "Modified"
    ],
    "purpose": "Find and edit local knowledge articles.",
    "rule": "Hierarchical Markdown categories/articles under Business root; article text indexed, attachments metadata only; external edit conflict V136; retain formatting, safe file association.",
    "ref": "OTHER-13; OTHER-20; FILE-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V83",
    "title": "Time tracking",
    "nav": "Jobs",
    "kind": "timer",
    "action": "Start timer",
    "fields": [
      "Job",
      "Session state",
      "Elapsed",
      "Started",
      "Paused",
      "Recorded sessions",
      "Apply to volume"
    ],
    "purpose": "Record time against a job.",
    "rule": "Persist start/pause/resume/stop sessions and per-job totals; recover after exit/crash, audited corrections V130; explicit application to billable hourly volume; no automatic invoicing.",
    "ref": "OTHER-14",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V84",
    "title": "Import records",
    "nav": "Settings",
    "kind": "wizard",
    "action": "Choose file",
    "fields": [
      "Saved scenario",
      "Source file",
      "Format",
      "Encoding",
      "Field mapping",
      "Insert / update policy",
      "Duplicate policy",
      "Preview"
    ],
    "purpose": "Reusable structured data import.",
    "rule": "Reusable CSV and XLSX import scenarios with mapping, encoding/formats, insert/update, duplicate preview and error report. Legacy TXT/DBF/XML catalog only; V133.",
    "ref": "OTHER-15",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V85",
    "title": "Backup destinations",
    "nav": "Settings",
    "kind": "settings",
    "action": "Save destinations",
    "fields": [
      "Destination name",
      "Folder",
      "Enabled",
      "Archive encryption (default on)",
      "Schedule (24h)",
      "Retention (14 daily / 8 weekly / 12 monthly)",
      "Stale warning (48h)",
      "Last local verification",
      "Remote status"
    ],
    "purpose": "Configure independent backup destinations.",
    "rule": "Local/external/synced destinations independently verified. Encryption default on for all; disable only explicit warning/choice. Schedule enabled after key/destination setup; startup missed-run retry; last verified copy protected. Remote unknown absent independent proof.",
    "ref": "BAK-01–12",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V86",
    "title": "Backup progress",
    "nav": "Settings",
    "kind": "progress",
    "action": "Done",
    "fields": [
      "Create snapshot",
      "Build archive",
      "Verify manifest",
      "Publish destinations",
      "Verify local copies"
    ],
    "purpose": "Report backup stages and partial outcomes.",
    "rule": "Measured progress only; per-destination failure/retry; archive encryption failures must not downgrade silently; protect last good copy.",
    "ref": "DATA-03; BAK-01–08",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V87",
    "title": "Change access mode",
    "nav": "Settings",
    "kind": "dialog",
    "action": "Confirm access",
    "fields": [
      "Title",
      "Current and new mode",
      "Capabilities",
      "MCP provider disclosure",
      "Cancel",
      "Confirm access"
    ],
    "purpose": "Confirm an increase in external authority.",
    "rule": "GUI only; show old/new mode and capabilities; policy write confirmation only after effective commit; restrict immediately without unnecessary prompt. Every MCP increase repeats the provider disclosure, including Disabled → Read-only, which has its own title and body. CLI increases carry no disclosure. Restricting access needs no dialog.",
    "ref": "AUTH-01–05; ACCESS-04; ACCESS-06; MCP-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V88",
    "title": "Authorization unavailable",
    "nav": "Settings",
    "kind": "state",
    "action": "Review settings",
    "fields": [
      "External access disabled",
      "Local authorization could not be verified. Business requests from CLI and MCP are blocked."
    ],
    "purpose": "Communicate fail-closed authorization state.",
    "rule": "No override/reset through CLI/MCP; explain current profile; recover using supported GUI workflow. No secrets in diagnostics.",
    "ref": "v0.9 AUTH-01–05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V89",
    "title": "Fixed summaries",
    "nav": "Overview",
    "kind": "account",
    "action": "Export CSV",
    "fields": [
      "Period",
      "Client filter",
      "Invoiced revenue",
      "Cash receipts",
      "Outstanding",
      "Expenses",
      "Currency basis"
    ],
    "purpose": "Review built-in operational summaries.",
    "rule": "Built-in summaries only: net turnover, gross receipts, refunds, fees, realized gains/losses/net and potential exposure separately; native/base currencies, period and coverage; V114–116.",
    "ref": "FIN-05–11; OTHER-12; OTHER-18",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V90",
    "title": "Void invoice",
    "nav": "Invoices",
    "kind": "dialog",
    "action": "Void invoice",
    "fields": [
      "Void invoice INV-2026-042?",
      "The original invoice and document remain in history. Enter a reason and resolve incompatible allocations first.",
      "Cancel",
      "Void invoice"
    ],
    "purpose": "Request controlled invoice voiding.",
    "rule": "Destructive confirmation, reason required, allocation blockers explicit; preserve original and never reuse number.",
    "ref": "FIN-01–02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V91",
    "title": "Legacy template migration",
    "nav": "Templates",
    "kind": "mapping",
    "action": "Review mapping",
    "fields": [
      "Legacy variable",
      "Typst field",
      "Mapping status",
      "Sample output",
      "Preserve original"
    ],
    "purpose": "Map and review legacy RTF template.",
    "rule": "Unknown placeholders and original bytes preserved; compare representative outputs; no promise of automatic lossless conversion.",
    "ref": "TPL-05",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V92",
    "title": "Marketing and follow-ups",
    "nav": "Clients",
    "kind": "grid",
    "action": "New follow-up",
    "fields": [
      "Date",
      "Client / prospect",
      "Subject",
      "Next follow-up",
      "Status",
      "Notes"
    ],
    "purpose": "Manage local CRM history and reminders.",
    "rule": "No email client; preserve historical notes and schedule local reminder, complete explicitly.",
    "ref": "CRM-01; OTHER-01/02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V93",
    "title": "Help and shortcuts",
    "nav": "Settings",
    "kind": "settings",
    "action": "Close",
    "fields": [
      "Getting started",
      "Context-sensitive help",
      "Keyboard shortcuts",
      "Version and license",
      "Copy diagnostics"
    ],
    "purpose": "Provide discoverable assistance.",
    "rule": "F1 opens contextual topic; no secret payload in diagnostics; show version and supported platform information.",
    "ref": "OTHER-16; UX-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V94",
    "title": "New follow-up",
    "nav": "Clients",
    "kind": "form",
    "action": "Save follow-up",
    "fields": [
      "Client / prospect",
      "Subject",
      "Event date",
      "Next follow-up",
      "Reminder",
      "Status",
      "Notes"
    ],
    "purpose": "Create or update a follow-up.",
    "rule": "Date/time and reminder explicit; no send or remote sync.",
    "ref": "CRM-01; OTHER-01/02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V95",
    "title": "Exchange rates",
    "nav": "Settings",
    "kind": "grid",
    "action": "New rate",
    "fields": [
      "Source currency",
      "Target currency",
      "Rate",
      "Effective date",
      "Status"
    ],
    "purpose": "Review exchange-rate catalog.",
    "rule": "Direction explicit; never update historical snapshots; no auto FX network dependency.",
    "ref": "FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V96",
    "title": "Edit exchange rate",
    "nav": "Settings",
    "kind": "form",
    "action": "Save rate",
    "fields": [
      "Source currency",
      "Target currency",
      "Rate",
      "Effective date",
      "Notes"
    ],
    "purpose": "Edit an exchange rate.",
    "rule": "Positive exact rate and distinct currencies; direction preview, no retrospective recalc.",
    "ref": "FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V97",
    "title": "Payment methods and taxes",
    "nav": "Settings",
    "kind": "grid",
    "action": "New entry",
    "fields": [
      "Type",
      "Name",
      "Value / rate",
      "Basis",
      "Status"
    ],
    "purpose": "Maintain financial reference catalog.",
    "rule": "Tabs payment methods, taxes, discounts and markups; archive references; no tax compliance claim.",
    "ref": "FIN-04; CRM-01",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V98",
    "title": "Edit financial reference",
    "nav": "Settings",
    "kind": "form",
    "action": "Save entry",
    "fields": [
      "Type",
      "Name",
      "Rate / value",
      "Tax basis",
      "Order",
      "Description",
      "Status"
    ],
    "purpose": "Edit a financial reference entry.",
    "rule": "Type-specific controls, validate exact rate/order; affects new transactions only.",
    "ref": "FIN-04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V99",
    "title": "Review imported legacy data",
    "nav": "Settings",
    "kind": "detail",
    "action": "Export inventory",
    "fields": [
      "Source identity",
      "Original file",
      "Legacy custom fields",
      "Legacy queries / reports",
      "Counting notes",
      "Import manifest",
      "Preserved payload",
      "Record type",
      "Record",
      "Field",
      "Original value",
      "Type / encoding",
      "Source identity (per value)"
    ],
    "purpose": "Inspect preserved data, including values needing review, without activating deferred features.",
    "rule": "Read-only original metadata, no runner, editor or count engine. Export safely; credentials excluded. Needs-review values [ASSUMED, OD-4] offer no mapping, correction or “mark as reviewed” action.",
    "ref": "MIG-03",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V100",
    "title": "Action proposals",
    "nav": "Overview",
    "kind": "proposal_list",
    "action": "Review proposal",
    "fields": [
      "Proposal",
      "Action",
      "Target",
      "Origin",
      "Created",
      "Review state"
    ],
    "purpose": "Inspect pending externally proposed actions.",
    "rule": "List persisted sensitive allowlisted proposals with source, creation, expiration, status, target and review eligibility. Pending has no business effect, no numbering. Read-only external simulation cannot persist. Imported/restored proposals inert.",
    "ref": "PROP-01–04; CAP-02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V101",
    "title": "Review action proposal",
    "nav": "Overview",
    "kind": "proposal",
    "action": "Approve and execute",
    "fields": [
      "Proposal ID",
      "Origin",
      "Action",
      "Exact immutable payload",
      "Affected records and revisions",
      "Amounts and currencies",
      "Expiry",
      "Source policy revision",
      "Validation",
      "Consequences",
      "Approval / rejection"
    ],
    "purpose": "Review an externally proposed operation before any authoritative change.",
    "rule": "Only GUI reviews, approves/rejects and initiates exact execution. Confirm real receipt occurred, exact amounts and allocations. No lock during review; revalidate payload, revisions, expiry, dataset and source grant at execution. No external approval; changed payload requires new review.",
    "ref": "PROP-01–04; CAP-02–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V102",
    "title": "Proposal no longer applicable",
    "nav": "Overview",
    "kind": "proposal",
    "action": "Review current record",
    "fields": [
      "Proposal ID",
      "Target record",
      "Expected revision",
      "Current revision",
      "Reason",
      "Next action"
    ],
    "purpose": "Explain why a proposed action cannot be applied.",
    "rule": "Expired/invalidated/stale proposals cannot execute; permission revocation invalidates pending proposals even if status cleanup lags. Re-enable cannot revive; new proposal and review required. No silent rebase.",
    "ref": "PROP-03–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V103",
    "title": "Exchange rate review",
    "nav": "Invoices",
    "kind": "fx",
    "action": "Use selected rate",
    "fields": [
      "Transaction currency",
      "Base currency",
      "Rate direction",
      "Exact rate",
      "Effective date",
      "Rate source",
      "Native total",
      "Base equivalent"
    ],
    "purpose": "Inspect the conversion applicable to a financial operation.",
    "rule": "Show native/base amounts, direction, dated provenance and applied immutable rate. Missing rate/evidence unavailable not zero; distinguish actual historical settlement rate from valuation catalogue. No GUI arithmetic.",
    "ref": "FIN-04; FIN-06–11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V104",
    "title": "Document issuance review",
    "nav": "Invoices",
    "kind": "issuance",
    "action": "Confirm issuance",
    "fields": [
      "Draft document",
      "Template version",
      "Locale",
      "Data snapshot",
      "Financial validation",
      "Render result",
      "Archive result"
    ],
    "purpose": "Review the issuance boundary and versioned document artefacts.",
    "rule": "Preview is not issuance. Explicit document type, language, template version, PDF/A-2u default, exact amounts and revision; independent validation required; explicit ordinary PDF via V121–122. Backend owns numbering and publication.",
    "ref": "TPL-11–13; TPL-20; FIN-01–02",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V105",
    "title": "Document generation result",
    "nav": "Invoices",
    "kind": "issuance",
    "action": "View result",
    "fields": [
      "Document ID",
      "Issuance state",
      "PDF generation",
      "PDF/A verification",
      "Archive status",
      "Diagnostic",
      "Next action"
    ],
    "purpose": "Expose the actual result of a generation or archival operation.",
    "rule": "Render/validation/publication/issuance outcomes separate. Compilation failure blocks all issue; failed PDF/A may retry or explicit ordinary PDF; recover journal/reservation without duplicate issue. Prior valid output retained.",
    "ref": "TPL-12; TPL-20",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V106",
    "title": "Managed and linked files",
    "nav": "Files",
    "kind": "filelinks",
    "action": "Add file",
    "fields": [
      "Name",
      "Association",
      "Storage kind",
      "Location",
      "Availability",
      "Checksum"
    ],
    "purpose": "Distinguish managed and linked files and their availability.",
    "rule": "Managed included in backup inventory, linked references retained and content only explicit opt-in. Missing association retained; relink/reconcile V127. Copy default, explicit move/link/adopt V128; immutable archived output protected.",
    "ref": "FILE-01–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V107",
    "title": "TO3000 5D source reconciliation",
    "nav": "Settings",
    "kind": "migration5d",
    "action": "Review discrepancies",
    "fields": [
      "Source identity",
      "Dataset type",
      "Imported records",
      "Unmapped records",
      "Financial reconciliation",
      "Owner sign-off"
    ],
    "purpose": "Review source reconciliation and activation readiness.",
    "rule": "5D primary migration target; structural evidence 125 tables, 1190 columns, 111 procedures, 168 triggers; no representative record fixture. Read-only source, stage and reconcile exact posted values/rates/allocations/fees; owner signoff and verified pre-operation backup before activation.",
    "ref": "MIG-01–03; BAK-12; FIN-06–11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V108",
    "title": "Capability catalogue",
    "nav": "Settings",
    "kind": "capabilities",
    "action": "Inspect capability",
    "fields": [
      "Capability",
      "Interface",
      "Mode",
      "Availability",
      "Reason"
    ],
    "purpose": "Expose available CLI/MCP capabilities without inventing unsupported actions.",
    "rule": "Read-only registry view: operation ID, capability, CLI/MCP allowlist, allowed fields, confirmation, implemented and effective state; unknown deny. Not a policy editor; no generic dispatch. Direct MCP sensitive operations never exposed, even Read & write.",
    "ref": "CAP-01–04; ACCESS-01–07; MCP-03–06; CLI-02–04",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V109",
    "title": "Workflow membership review",
    "nav": "Jobs",
    "kind": "reconciled",
    "action": "Review reassignment",
    "fields": [
      "Job",
      "Current membership",
      "Proposed membership",
      "Folder effect",
      "Validation"
    ],
    "purpose": "Review a move between independent and project-associated work.",
    "rule": "Mixed allows both directions; Project forbids detach; Independent forbids new association. Validate same client, posted locks and revision. Folder changes require separate preview and consent.",
    "ref": "WF-01; WF-03",
    "example_rows": [
      [
        "Job",
        "J-1042 · November bulletin"
      ],
      [
        "Current membership",
        "Independent"
      ],
      [
        "Proposed membership",
        "P-1275 · Aster Languages"
      ],
      [
        "Folder effect",
        "None until separately approved"
      ],
      [
        "Validation",
        "Same client; eligible"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Apply reassignment"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V110",
    "title": "Cross-currency payment allocation",
    "nav": "Payments",
    "kind": "reconciled",
    "action": "Review settlement",
    "fields": [
      "Invoice amount extinguished",
      "Cash allocated",
      "Historical rate",
      "Actual cash rate",
      "Implied cross rate",
      "Historical / actual base",
      "Realized gain",
      "Remaining invoice / cash"
    ],
    "purpose": "Review two explicitly agreed settlement amounts.",
    "rule": "Confirm both native amounts, historical and actual rate direction/date, implied cross rate, allocated gross base amounts and residuals. Same client and both allocation limits. No third rate required; use authoritative exact backend values.",
    "ref": "FIN-06; FIN-07; FIN-09; FIN-11",
    "example_rows": [
      [
        "Invoice amount extinguished",
        "USD 1,000.00"
      ],
      [
        "Cash allocated",
        "GBP 800.00"
      ],
      [
        "Historical rate",
        "0.92 EUR/USD · 1 Dec 2026"
      ],
      [
        "Actual cash rate",
        "1.1875 EUR/GBP · 6 Dec 2026"
      ],
      [
        "Implied cross rate",
        "1.25 USD/GBP"
      ],
      [
        "Historical / actual base",
        "EUR 920.00 / EUR 950.00"
      ],
      [
        "Realized gain",
        "EUR +30.00"
      ],
      [
        "Remaining invoice / cash",
        "USD 0.00 / GBP 0.00"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Confirm amounts"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V111",
    "title": "Allocation reconciliation",
    "nav": "Payments",
    "kind": "reconciled",
    "action": "Review correction",
    "fields": [
      "Posted invoice",
      "Allocation 1",
      "Allocation 2",
      "Allocation 3",
      "Remaining",
      "Calculation policy"
    ],
    "purpose": "Inspect cumulative residuals and corrections.",
    "rule": "Show ordered per-side native/base allocations, unallocated residual and policy version. Append never alters earlier allocations; reversal/correction requires atomic before/after audited recalculation. Residual is not cash or fee.",
    "ref": "FIN-03; FIN-06; FIN-07; FIN-09",
    "example_rows": [
      [
        "Posted invoice",
        "USD 1.00 · EUR 0.92"
      ],
      [
        "Allocation 1",
        "USD 0.33 → EUR 0.30"
      ],
      [
        "Allocation 2",
        "USD 0.33 → EUR 0.31"
      ],
      [
        "Allocation 3",
        "USD 0.34 → EUR 0.31"
      ],
      [
        "Remaining",
        "USD 0.00 · EUR 0.00"
      ],
      [
        "Calculation policy",
        "Cumulative half-up; stable registration order"
      ]
    ],
    "example_actions": [
      "Back",
      "Review correction"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V112",
    "title": "Credit and refund allocation",
    "nav": "Refunds",
    "kind": "reconciled",
    "action": "Review refund",
    "fields": [
      "Original invoice",
      "Already paid",
      "Credit note",
      "Receivable reduction",
      "Refundable credit",
      "Refund now",
      "Historical / refund base",
      "Realized gain / credit remaining"
    ],
    "purpose": "Separate reduction of receivables from refundable credit.",
    "rule": "Credit inherits historical invoice rate; unpaid reduction generates no realized FX. Refund uses actual gross rate with historical credit minus gross refund sign; cross-currency requires both native amounts.",
    "ref": "FIN-07; FIN-08; FIN-09",
    "example_rows": [
      [
        "Original invoice",
        "USD 1,000.00"
      ],
      [
        "Already paid",
        "USD 700.00"
      ],
      [
        "Credit note",
        "USD 400.00 @ 0.92 EUR/USD"
      ],
      [
        "Receivable reduction",
        "USD 300.00 · no FX"
      ],
      [
        "Refundable credit",
        "USD 100.00"
      ],
      [
        "Refund now",
        "USD 40.00 @ 0.90 EUR/USD"
      ],
      [
        "Historical / refund base",
        "EUR 36.80 / EUR 36.00"
      ],
      [
        "Realized gain / credit remaining",
        "EUR +0.80 / USD 60.00"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Review refund"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V113",
    "title": "Bank fee reconciliation",
    "nav": "Payments",
    "kind": "reconciled",
    "action": "Review receipt",
    "fields": [
      "Historical invoice base",
      "Gross receipt",
      "Bank fee",
      "Net cash received",
      "Realized exchange gain",
      "Fee date / source",
      "Completeness"
    ],
    "purpose": "Separate fee, gross receipt and actual net cash.",
    "rule": "FX calculated from gross not net. Store fee currency/rate/date/link/provenance; net-only import shows unknown gross and fee, dependent FX unavailable. Do not invent amounts.",
    "ref": "FIN-06; FIN-11",
    "example_rows": [
      [
        "Historical invoice base",
        "EUR 920.00"
      ],
      [
        "Gross receipt",
        "EUR 950.00"
      ],
      [
        "Bank fee",
        "EUR 5.00"
      ],
      [
        "Net cash received",
        "EUR 945.00"
      ],
      [
        "Realized exchange gain",
        "EUR +30.00"
      ],
      [
        "Fee date / source",
        "6 Dec 2026 · Bank statement"
      ],
      [
        "Completeness",
        "Gross and fee verified in this fixture"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Review receipt"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V114",
    "title": "Realized FX summary",
    "nav": "Overview",
    "kind": "reconciled",
    "action": "Export summary",
    "fields": [
      "Period",
      "Payment gains",
      "Refund gains",
      "Realized losses",
      "Net realized FX",
      "Net turnover",
      "Gross receipt / refund",
      "Incomplete evidence"
    ],
    "purpose": "Analyze realized FX by effective settlement date.",
    "rule": "Group gains/losses/net separately from cash and turnover; include payment and refund FX once, exclude advances/non-cash. Coverage flag for incomplete legacy evidence. Export scope and policy provenance.",
    "ref": "FIN-06; FIN-08; FIN-11; OTHER-12; OTHER-18",
    "example_rows": [
      [
        "Period",
        "December 2026 · settlement date"
      ],
      [
        "Payment gains",
        "EUR +30.00"
      ],
      [
        "Refund gains",
        "EUR +20.00"
      ],
      [
        "Realized losses",
        "EUR 0.00"
      ],
      [
        "Net realized FX",
        "EUR +50.00"
      ],
      [
        "Net turnover",
        "EUR 0.00"
      ],
      [
        "Gross receipt / refund",
        "EUR 950.00 / EUR 900.00"
      ],
      [
        "Incomplete evidence",
        "0 allocations in this fixture"
      ]
    ],
    "example_actions": [
      "Open allocations",
      "Export summary"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V115",
    "title": "Potential FX exposure",
    "nav": "Overview",
    "kind": "reconciled",
    "action": "Refresh valuation",
    "fields": [
      "Valuation as of",
      "USD receivable remaining",
      "Historical carrying value",
      "Dated valuation rate",
      "Current equivalent",
      "Potential gain",
      "Realized gain (separate)",
      "Coverage"
    ],
    "purpose": "Inspect non-destructive dated valuation.",
    "rule": "Select as-of date and dated rate; historical effective balances only. Receivable current less historical; refundable liability historical less current. Missing rate = unavailable with coverage count; no posted changes. Export inputs/results.",
    "ref": "FIN-10; FIN-11; OTHER-12; OTHER-18",
    "example_rows": [
      [
        "Valuation as of",
        "6 Dec 2026"
      ],
      [
        "USD receivable remaining",
        "USD 600.00"
      ],
      [
        "Historical carrying value",
        "EUR 552.00"
      ],
      [
        "Dated valuation rate",
        "0.98 EUR/USD"
      ],
      [
        "Current equivalent",
        "EUR 588.00"
      ],
      [
        "Potential gain",
        "EUR +36.00"
      ],
      [
        "Realized gain (separate)",
        "EUR +12.00"
      ],
      [
        "Coverage",
        "1 valued · 0 missing rates"
      ]
    ],
    "example_actions": [
      "Export valuation",
      "Refresh valuation"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V116",
    "title": "Valuation rate unavailable",
    "nav": "Overview",
    "kind": "reconciled",
    "action": "Open exchange rates",
    "fields": [
      "As-of date",
      "GBP outstanding",
      "Historical base",
      "Required dated rate",
      "Potential FX",
      "Coverage"
    ],
    "purpose": "Make incomplete valuation visible.",
    "rule": "Missing dated rate cannot be counted as zero. Show affected currency, date and native exposure; aggregate marked incomplete. Adding a rate affects potential valuation only.",
    "ref": "FIN-10; FIN-FX-T18",
    "example_rows": [
      [
        "As-of date",
        "6 Dec 2026"
      ],
      [
        "GBP outstanding",
        "GBP 400.00"
      ],
      [
        "Historical base",
        "EUR 460.00"
      ],
      [
        "Required dated rate",
        "Unavailable"
      ],
      [
        "Potential FX",
        "Unavailable"
      ],
      [
        "Coverage",
        "1 of 2 exposures valued · incomplete"
      ]
    ],
    "example_actions": [
      "Back",
      "Open exchange rates"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V117",
    "title": "Basic template customization",
    "nav": "Templates",
    "kind": "reconciled",
    "action": "Save new draft",
    "fields": [
      "Template",
      "Logo",
      "Accent",
      "Font",
      "Margins",
      "Header text",
      "Footer text",
      "Show optional terms"
    ],
    "purpose": "Customize only declared template parameters.",
    "rule": "Use typed schema-declared controls; validate ranges, allowed font and asset IDs, reset defaults, CPU preview and new draft/version. No arbitrary source rewrite, no WYSIWYG.",
    "ref": "TPL-03; TPL-08; TPL-11; TPL-14",
    "example_rows": [
      [
        "Template",
        "Standard invoice · draft v4"
      ],
      [
        "Logo",
        "studio-logo.svg"
      ],
      [
        "Accent",
        "#176B73"
      ],
      [
        "Font",
        "Inter · approved font"
      ],
      [
        "Margins",
        "20 mm"
      ],
      [
        "Header text",
        "Example Translation Studio"
      ],
      [
        "Footer text",
        "Payment instructions"
      ],
      [
        "Show optional terms",
        "Yes"
      ]
    ],
    "example_actions": [
      "Reset defaults",
      "Save new draft"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V118",
    "title": "Template version history",
    "nav": "Templates",
    "kind": "reconciled",
    "action": "Select version",
    "fields": [
      "Template",
      "Draft v4",
      "Published v3",
      "Published v2",
      "Built-in v1",
      "Document schema / locale"
    ],
    "purpose": "Inspect immutable and draft template versions.",
    "rule": "Built-ins immutable. Clone a draft, validate before publication/activation, select prior compatible version for new documents; never delete historical dependencies. Show source hash, locale, schema, asset/font/package manifest.",
    "ref": "TPL-03; TPL-06; TPL-07; TPL-14; TPL-16",
    "example_rows": [
      [
        "Template",
        "invoice-standard"
      ],
      [
        "Draft v4",
        "Not published · editable"
      ],
      [
        "Published v3",
        "Active · immutable"
      ],
      [
        "Published v2",
        "Retained · 12 documents"
      ],
      [
        "Built-in v1",
        "Original · immutable"
      ],
      [
        "Document schema / locale",
        "1 · it / en"
      ]
    ],
    "example_actions": [
      "Clone draft",
      "Select version"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V119",
    "title": "Import portable template",
    "nav": "Templates",
    "kind": "reconciled",
    "action": "Validate bundle",
    "fields": [
      "Bundle",
      "Manifest",
      "Entrypoint",
      "Paths and resource limits",
      "Font / package licences",
      "Validation"
    ],
    "purpose": "Stage a portable template ZIP.",
    "rule": "Validate manifest, compatibility, paths, duplicates, links, sizes, fonts/licenses, packages and allowed entrypoint before activation. Unsafe bundle rejected without changing library.",
    "ref": "TPL-03; TPL-10; TPL-14; TPL-15; TPL-16",
    "example_rows": [
      [
        "Bundle",
        "invoice-standard.zip"
      ],
      [
        "Manifest",
        "schema 1 · invoice · it/en"
      ],
      [
        "Entrypoint",
        "main.typ"
      ],
      [
        "Paths and resource limits",
        "Passed (fixture)"
      ],
      [
        "Font / package licences",
        "Review notices"
      ],
      [
        "Validation",
        "Pending compile with synthetic data"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Validate bundle"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V120",
    "title": "Choose document template",
    "nav": "Invoices",
    "kind": "reconciled",
    "action": "Use template",
    "fields": [
      "Document type",
      "Document locale",
      "Explicit selection",
      "Client default",
      "Global default",
      "Resolved selection",
      "Schema compatibility",
      "Use global default"
    ],
    "purpose": "Select compatible template, version and document locale.",
    "rule": "Resolution explicit choice > client default > global default; only compatible type/schema/locale. Locale independent of UI; preview does not number or issue. Document locale and explicit selection are the only editable rows. If the client default is incompatible or missing, report it, leave the resolution empty and offer the global default as an explicit choice; do not fall back automatically [ASSUMED, OD-6]. Defaults pin versions [ASSUMED, OD-9].",
    "ref": "TPL-04; TPL-06; TPL-07; TPL-11",
    "example_rows": [
      [
        "Document type",
        "Invoice"
      ],
      [
        "Document locale",
        "Italian (it-IT)"
      ],
      [
        "Explicit selection",
        "Not set"
      ],
      [
        "Client default",
        "Standard invoice v3"
      ],
      [
        "Global default",
        "Standard invoice v2"
      ],
      [
        "Resolved selection",
        "Standard invoice v3 · client default"
      ],
      [
        "Schema compatibility",
        "Compatible"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Use template"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V121",
    "title": "PDF archival validation",
    "nav": "Invoices",
    "kind": "reconciled",
    "action": "Retry validation",
    "fields": [
      "Requested format",
      "Compilation",
      "Independent validator",
      "PDF/A conformance",
      "Alternative",
      "Issue status"
    ],
    "purpose": "Resolve failed or unavailable PDF/A validation.",
    "rule": "Default PDF/A-2u for finalized finance. Compile failure blocks all issue; failed/unavailable independent validation blocks verified PDF/A. Retry or explicitly select ordinary PDF for this document; record actual format and decision, no silent downgrade. MCP cannot issue/override.",
    "ref": "TPL-12; TPL-20; TPL-T08",
    "example_rows": [
      [
        "Requested format",
        "PDF/A-2u (default)"
      ],
      [
        "Compilation",
        "Passed"
      ],
      [
        "Independent validator",
        "Unavailable"
      ],
      [
        "PDF/A conformance",
        "Unverified — issuance blocked"
      ],
      [
        "Alternative",
        "Ordinary PDF · explicit document-specific choice"
      ],
      [
        "Issue status",
        "Not issued"
      ]
    ],
    "example_actions": [
      "Choose ordinary PDF…",
      "Retry validation"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V122",
    "title": "Confirm ordinary PDF",
    "nav": "Invoices",
    "kind": "reconciled",
    "action": "Confirm ordinary PDF",
    "fields": [
      "Original request",
      "Selected alternative",
      "Reason",
      "Conformance claim",
      "Output status",
      "Decision scope"
    ],
    "purpose": "Explicitly choose ordinary PDF for this issuance.",
    "rule": "Show actual format, reason, consequence and decision provenance. Continue only to generate/validate ordinary PDF and review issuance; do not imply PDF/A or legal compliance; cancellation keeps prior draft.",
    "ref": "TPL-12; TPL-20",
    "example_rows": [
      [
        "Original request",
        "PDF/A-2u"
      ],
      [
        "Selected alternative",
        "Ordinary PDF"
      ],
      [
        "Reason",
        "Independent validator unavailable"
      ],
      [
        "Conformance claim",
        "No PDF/A claim"
      ],
      [
        "Output status",
        "Not generated yet"
      ],
      [
        "Decision scope",
        "This document only"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Confirm ordinary PDF"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V123",
    "title": "Issued document archive",
    "nav": "Invoices",
    "kind": "reconciled",
    "action": "Open original",
    "fields": [
      "Issued document",
      "Actual format",
      "Template version",
      "Snapshot schema / locale",
      "Original PDF hash",
      "Compiler / fonts",
      "Reconstruction bundle"
    ],
    "purpose": "Inspect immutable PDF and reproduction evidence.",
    "rule": "Open stored original via OS; print via OS. Export source/data/actual PDF with manifests and licensing gaps. Regeneration is a distinct rendition with new provenance; cannot replace original.",
    "ref": "TPL-13; TPL-14; TPL-18; TPL-19; TPL-20",
    "example_rows": [
      [
        "Issued document",
        "INV-2026-042"
      ],
      [
        "Actual format",
        "PDF/A-2u · independently passed (fixture)"
      ],
      [
        "Template version",
        "invoice-standard v3"
      ],
      [
        "Snapshot schema / locale",
        "1 · it-IT"
      ],
      [
        "Original PDF hash",
        "Recorded · verified (fixture)"
      ],
      [
        "Compiler / fonts",
        "Pinned manifest"
      ],
      [
        "Reconstruction bundle",
        "Available · licence notices included"
      ]
    ],
    "example_actions": [
      "Export source bundle",
      "Open original"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V124",
    "title": "Backup onboarding",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Configure destination",
    "fields": [
      "Backup status",
      "Destination",
      "Archive encryption",
      "Recovery identity method",
      "New identity file",
      "Existing public key",
      "Recovery identity",
      "Stored separately confirmation",
      "Schedule / retention",
      "Stale warning"
    ],
    "purpose": "Guide first destination and separate recovery key setup.",
    "rule": "May defer; persistent warning until first verified archive. Default encryption for local and cloud; automatic 24h after setup; 14 daily/8 weekly/12 monthly; stale 48h. Never plaintext fallback. With encryption on, create a new identity file or enter an existing public key; passphrase setup is not offered [ASSUMED, OD-7]. Creating the file happens before confirmation. Reject an identity location inside a backup destination or the Business root, and never overwrite an existing file. “Configure destination” needs the separate-storage confirmation. Scheduled backups need only the public key. Turning encryption off keeps the explicit confidentiality warning and needs no identity.",
    "ref": "BAK-05; BAK-06; BAK-07; BAK-08; BAK-11",
    "example_rows": [
      [
        "Backup status",
        "No verified backup"
      ],
      [
        "Destination",
        "Choose local, external or synced folder"
      ],
      [
        "Archive encryption",
        "Enabled (default)"
      ],
      [
        "Recovery identity",
        "Not configured · keep separately"
      ],
      [
        "Schedule / retention",
        "24h · 14 daily / 8 weekly / 12 monthly"
      ],
      [
        "Stale warning",
        "48h"
      ]
    ],
    "example_actions": [
      "Set up later",
      "Configure destination"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V125",
    "title": "Archive recovery drill",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Verify recovery",
    "fields": [
      "Archive",
      "Protection",
      "Identity file or passphrase",
      "Ciphertext integrity",
      "Independent decryption",
      "Manifest / SQLite / files",
      "Recovery target",
      "Active business"
    ],
    "purpose": "Prove independent recovery without replacing active dataset.",
    "rule": "Distinguish local/ciphertext integrity from decrypt/restore verification. Select separate recovery identity without logging; isolated non-active data cannot become selectable business. Export recovery instructions. The secret is entered again for each drill. Ciphertext integrity and decryption are separate results. Verify recovery is unavailable until a required secret is provided.",
    "ref": "BAK-09; BAK-10; BAK-11; DATA-03",
    "example_rows": [
      [
        "Archive",
        "WordLedger-2026-12-06.zip.age"
      ],
      [
        "Ciphertext integrity",
        "Passed (fixture)"
      ],
      [
        "Independent decryption",
        "Not run"
      ],
      [
        "Manifest / SQLite / files",
        "Not run"
      ],
      [
        "Recovery target",
        "Isolated non-active drill"
      ],
      [
        "Active business",
        "Unchanged"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Recovery instructions",
      "Verify recovery"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V126",
    "title": "Pre-operation backup blocked",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Retry backup",
    "fields": [
      "Requested operation",
      "Active dataset",
      "Pre-operation backup",
      "Activation",
      "Existing dataset and source"
    ],
    "purpose": "Block change to existing dataset until backup verified.",
    "rule": "Migration/restore/schema upgrade cannot activate if pre-operation backup fails. Preserve active business/source; first empty import does not require existing-data backup. Report reason and safe retry. For a schema upgrade, the safe action is “Close WordLedger” and “Choose backup destination” opens V124, so a user who deferred onboarding is not trapped. A destination chosen there is used for this backup without writing to the not-yet-upgraded database, and is saved after the upgrade.",
    "ref": "BAK-12; DATA-01; MIG-02",
    "example_rows": [
      [
        "Requested operation",
        "Restore existing business"
      ],
      [
        "Active dataset",
        "Present"
      ],
      [
        "Pre-operation backup",
        "Failed · destination unavailable"
      ],
      [
        "Activation",
        "Blocked"
      ],
      [
        "Existing dataset and source",
        "Unchanged"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Retry backup"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V127",
    "title": "Reconcile external file changes",
    "nav": "Files",
    "kind": "reconciled",
    "action": "Review selected change",
    "fields": [
      "source.docx",
      "reference.pdf",
      "delivery-v2.docx",
      "notes.txt",
      "INV-2026-042.pdf"
    ],
    "purpose": "Non-destructive scan result with explicit user decisions.",
    "rule": "Classify new/modified/missing/possible moved; retain associations, uncertain matches require review; archived hash change is integrity incident not new version. Respect granted paths; no attachment indexing.",
    "ref": "FILE-02; FILE-03; FILE-04",
    "example_rows": [
      [
        "source.docx",
        "Modified · managed"
      ],
      [
        "reference.pdf",
        "Missing · retain linked association"
      ],
      [
        "delivery-v2.docx",
        "Possible rename · review match"
      ],
      [
        "notes.txt",
        "Newly discovered · review association"
      ],
      [
        "INV-2026-042.pdf",
        "Integrity incident · expected hash retained"
      ]
    ],
    "example_actions": [
      "Rescan",
      "Review selected change"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V128",
    "title": "Associate or adopt files",
    "nav": "Files",
    "kind": "reconciled",
    "action": "Review association",
    "fields": [
      "Selected source",
      "Default action",
      "Alternative actions",
      "Target association",
      "Collision check",
      "Backup policy"
    ],
    "purpose": "Make copy, move, link and adopt consequences explicit.",
    "rule": "Drag/drop defaults to copy. Move/link explicit; adopt existing folder without relocation; outside Business root linked unless explicit managed configuration. Verify conflicts; no overwrite. Linked content backup opt-in.",
    "ref": "FILE-01; FILE-02; FILE-03",
    "example_rows": [
      [
        "Selected source",
        "/external/reference.pdf"
      ],
      [
        "Default action",
        "Copy into managed storage"
      ],
      [
        "Alternative actions",
        "Move · Link · Adopt existing folder"
      ],
      [
        "Target association",
        "J-1042"
      ],
      [
        "Collision check",
        "No collision (fixture)"
      ],
      [
        "Backup policy",
        "Managed included; linked content explicit opt-in"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Review association"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V129",
    "title": "Remove file reference",
    "nav": "Files",
    "kind": "reconciled",
    "action": "Remove reference",
    "fields": [
      "Selected item",
      "Storage",
      "Action",
      "External original",
      "Delete original"
    ],
    "purpose": "Separate unlink from deleting original.",
    "rule": "Unlink leaves original; file deletion separately confirmed, trash when supported, permanent warning if not. Finalized financial artifacts cannot be overwritten/deleted by generic operations.",
    "ref": "FILE-03; FILE-04",
    "example_rows": [
      [
        "Selected item",
        "reference.pdf"
      ],
      [
        "Storage",
        "Linked outside Business root"
      ],
      [
        "Action",
        "Remove association only"
      ],
      [
        "External original",
        "Will remain unchanged"
      ],
      [
        "Delete original",
        "Separate action; never implicit"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Remove reference"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V130",
    "title": "Time entry correction",
    "nav": "Jobs",
    "kind": "reconciled",
    "action": "Review correction",
    "fields": [
      "Job",
      "Recorded session",
      "Proposed duration",
      "Reason",
      "Billable quantity",
      "Audit"
    ],
    "purpose": "Correct tracked duration and preserve audit.",
    "rule": "Show recorded and proposed interval/duration, reason and affected job; persist sessions after crash/restart; explicitly confirm application to billable hourly quantity separately. No automatic invoicing.",
    "ref": "OTHER-14; CAP-03",
    "example_rows": [
      [
        "Job",
        "J-1042"
      ],
      [
        "Recorded session",
        "09:00–10:30 · 1 h 30 min"
      ],
      [
        "Proposed duration",
        "1 h 15 min"
      ],
      [
        "Reason",
        "Break not recorded"
      ],
      [
        "Billable quantity",
        "Unchanged until explicit transfer"
      ],
      [
        "Audit",
        "Prior value retained"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Review correction"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V131",
    "title": "Dashboard configuration",
    "nav": "Overview",
    "kind": "reconciled",
    "action": "Save layout",
    "fields": [
      "Due jobs",
      "Overdue / unpaid invoices",
      "Projects",
      "Realized FX",
      "Potential FX exposure",
      "Custom widgets"
    ],
    "purpose": "Configure predefined widgets only.",
    "rule": "Visibility and keyboard ordering of predefined due jobs, invoices, projects and FX metrics; no free-form dashboard designer. Persist separately from business data.",
    "ref": "OTHER-12; UX-05",
    "example_rows": [
      [
        "Due jobs",
        "Visible · position 1"
      ],
      [
        "Overdue / unpaid invoices",
        "Visible · position 2"
      ],
      [
        "Projects",
        "Visible · position 3"
      ],
      [
        "Realized FX",
        "Visible · position 4"
      ],
      [
        "Potential FX exposure",
        "Visible · position 5"
      ],
      [
        "Custom widgets",
        "Not supported"
      ]
    ],
    "example_actions": [
      "Reset defaults",
      "Save layout"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V132",
    "title": "Client account statement",
    "nav": "Clients",
    "kind": "reconciled",
    "action": "Generate statement",
    "fields": [
      "Client",
      "Period",
      "Document locale",
      "Template",
      "Opening balance",
      "Invoice / payment",
      "Closing balance"
    ],
    "purpose": "Prepare printable authoritative client statement.",
    "rule": "Scope client/period and currency basis; include invoices, credits, settlements, fees and balances as applicable; choose Italian or English independent of UI. Typst output from snapshot, no arbitrary report designer.",
    "ref": "OTHER-19; TPL-06; TPL-07; FIN-03; FIN-06; FIN-11",
    "example_rows": [
      [
        "Client",
        "Aster Languages"
      ],
      [
        "Period",
        "December 2026"
      ],
      [
        "Document locale",
        "Italian (it-IT)"
      ],
      [
        "Template",
        "Client account statement · v1"
      ],
      [
        "Opening balance",
        "EUR 0.00"
      ],
      [
        "Invoice / payment",
        "EUR 285.00 / EUR 190.00"
      ],
      [
        "Closing balance",
        "EUR 95.00"
      ]
    ],
    "example_actions": [
      "Preview",
      "Generate statement"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V133",
    "title": "Structured import scenario",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Preview import",
    "fields": [
      "Input format",
      "Worksheet",
      "Scenario",
      "Matching key",
      "Duplicate policy",
      "Preview"
    ],
    "purpose": "Configure reusable CSV/XLSX mapping.",
    "rule": "Choose CSV or XLSX, worksheet if applicable, encoding for CSV, typed field mapping, duplicate/insert/update policy and preview; report row errors; no mutation before commit. Preserve unsupported legacy format data separately.",
    "ref": "OTHER-15; MIG-02",
    "example_rows": [
      [
        "Input format",
        "XLSX"
      ],
      [
        "Worksheet",
        "Jobs"
      ],
      [
        "Scenario",
        "Client jobs · v2"
      ],
      [
        "Matching key",
        "Client + legacy job code"
      ],
      [
        "Duplicate policy",
        "Review / skip / explicit update"
      ],
      [
        "Preview",
        "24 valid · 2 rows need review"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Preview import"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V134",
    "title": "Structured export options",
    "nav": "Jobs",
    "kind": "reconciled",
    "action": "Export records",
    "fields": [
      "Format",
      "Scope",
      "Columns",
      "Numbers / dates",
      "Currency",
      "Destination"
    ],
    "purpose": "Export scoped CSV, JSON or XLSX.",
    "rule": "Explicit fields, filters, locale vs canonical formats, currency semantics and external destination; respect permissions. CLI allowed external export; MCP bulk export unavailable. Portable archive separate.",
    "ref": "OTHER-18; UX-05; CAP-02",
    "example_rows": [
      [
        "Format",
        "XLSX"
      ],
      [
        "Scope",
        "Current filters · 24 jobs"
      ],
      [
        "Columns",
        "Visible columns"
      ],
      [
        "Numbers / dates",
        "Typed spreadsheet values"
      ],
      [
        "Currency",
        "ISO code retained"
      ],
      [
        "Destination",
        "Choose external file"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Export records"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V135",
    "title": "Proposal execution result",
    "nav": "Overview",
    "kind": "reconciled",
    "action": "View audit",
    "fields": [
      "Proposal",
      "Action",
      "Review",
      "Execution",
      "Allocation result",
      "Audit / receipt"
    ],
    "purpose": "Explain executed or failed proposal with audit.",
    "rule": "Pending→Approved→Executed/Failed/Stale. Exactly-once execution, revalidate revisions/expiry/source grant, no silent retry. Imported/restored proposals inert. Show resulting IDs and audit evidence only after commit.",
    "ref": "PROP-02; PROP-03; PROP-04",
    "example_rows": [
      [
        "Proposal",
        "AP-0042"
      ],
      [
        "Action",
        "Register EUR 1,200 payment"
      ],
      [
        "Review",
        "Approved exact immutable payload"
      ],
      [
        "Execution",
        "Executed (fixture)"
      ],
      [
        "Allocation result",
        "EUR 1,000 + EUR 200"
      ],
      [
        "Audit / receipt",
        "Recorded · PAY-2026-031"
      ]
    ],
    "example_actions": [
      "Back",
      "View audit"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V136",
    "title": "Knowledgebase external edit conflict",
    "nav": "Knowledgebase",
    "kind": "reconciled",
    "action": "Review changes",
    "fields": [
      "Article",
      "Category",
      "External change",
      "Local draft",
      "Resolution"
    ],
    "purpose": "Reconcile Markdown edited outside the app.",
    "rule": "Retain both drafts and source associations; detect modified/missing/ambiguous path, reload or compare explicitly; no overwrite. Search article text, not attachments.",
    "ref": "OTHER-13; FILE-04; UX-04",
    "example_rows": [
      [
        "Article",
        "Client style notes.md"
      ],
      [
        "Category",
        "Clients / Aster"
      ],
      [
        "External change",
        "Detected"
      ],
      [
        "Local draft",
        "Unsaved changes retained"
      ],
      [
        "Resolution",
        "Compare versions before saving"
      ]
    ],
    "example_actions": [
      "Keep editing",
      "Review changes"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V137",
    "title": "Flags and special statuses",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Save status",
    "fields": [
      "Name",
      "Color",
      "Applies to",
      "Structural status",
      "Existing references"
    ],
    "purpose": "Configure names and colors for supplementary statuses.",
    "rule": "Color never sole signal. Custom status cannot change domain lifecycle, billing or settlement state. Preserve stable IDs and historical references.",
    "ref": "OTHER-10; OTHER-11; UX-05",
    "example_rows": [
      [
        "Name",
        "Awaiting terminology"
      ],
      [
        "Color",
        "Amber"
      ],
      [
        "Applies to",
        "Jobs / projects"
      ],
      [
        "Structural status",
        "Unchanged"
      ],
      [
        "Existing references",
        "Retained"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Save status"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V138",
    "title": "Local diagnostics export",
    "nav": "Settings",
    "kind": "reconciled",
    "action": "Export diagnostics",
    "fields": [
      "Application",
      "Graphics backend",
      "Telemetry / crash uploads",
      "Diagnostic content",
      "Destination"
    ],
    "purpose": "Review local redacted diagnostics and renderer information.",
    "rule": "No telemetry/account/automatic crash upload. Explicit manual export; omit secrets and business data; show actual adapter/backend, app version and platform when available. Device loss reports recoverable error; no assumed fallback.",
    "ref": "DIST-02; GUI-TECH-01; ARCH-09",
    "example_rows": [
      [
        "Application",
        "WordLedger · local build"
      ],
      [
        "Graphics backend",
        "Vulkan (fixture)"
      ],
      [
        "Telemetry / crash uploads",
        "Disabled · none"
      ],
      [
        "Diagnostic content",
        "Redacted local report"
      ],
      [
        "Destination",
        "Choose external file"
      ]
    ],
    "example_actions": [
      "Cancel",
      "Export diagnostics"
    ],
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V139",
    "title": "Database cannot be opened",
    "nav": "Startup",
    "kind": "state",
    "action": "Close WordLedger",
    "fields": [
      "Database schema version",
      "Highest supported schema version",
      "App version",
      "Failed stage",
      "Reason",
      "Pre-upgrade backup",
      "Progress",
      "Actions"
    ],
    "purpose": "Protect data when the database needs an upgrade or cannot be opened, and say what to do.",
    "rule": "The check runs before any business view. Writes are refused in every state shown here. A newer schema is blocked entirely, with no read-only browsing [ASSUMED, OD-1] and no restore offer [ASSUMED, OD-3]. An upgrade runs only after one explicit confirmation [ASSUMED, OD-2], and only after a verified pre-upgrade backup; a failed backup goes to V126. **Restore from this view [ASSUMED, OD-11]:** V70 still requires BAK-12's verified backup of the existing dataset. The verified pre-upgrade backup satisfies it only if the backend confirms that no business write has occurred since; otherwise activation stays blocked. The current database files are never deleted. Interface language comes from a locally readable preference, otherwise Italian. CLI/MCP refusal is backend behavior.",
    "ref": "DATA-01; BAK-12",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V140",
    "title": "Payment details",
    "nav": "Payments",
    "kind": "detail",
    "action": "Back",
    "fields": [
      "Payment code",
      "Client",
      "Received date",
      "Method",
      "Reference",
      "Currency",
      "Notes",
      "Gross received",
      "Bank fee",
      "Net received",
      "Unallocated",
      "Payment rate",
      "FX gains, losses and net",
      "Calculation policy and import source",
      "Back",
      "Review correction"
    ],
    "purpose": "See what a recorded receipt settled, at which rates.",
    "rule": "Shared by V140–V142: everything is read-only; all amounts, totals and eligibility come from the backend; nothing is recalculated in the UI; signs are written (“+”, “−”) together with the gain/loss word; “Not available” is never zero; there is no edit, delete or void action. Actions appear only when the backend reports them eligible. Allocations are listed in persistent registration order (FIN-07). A corrected allocation shows its audited before/after values. Needs-review values use the C29/C40 variant [ASSUMED, OD-4]. Enter on a grid row opens the linked record; Alt+Left returns. FX differences are operational indicators and are not added to cash totals.",
    "ref": "FIN-03; FIN-06–07; FIN-09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V141",
    "title": "Refund details",
    "nav": "Refunds",
    "kind": "detail",
    "action": "Back",
    "fields": [
      "Refund code",
      "Client",
      "Refund date",
      "Method",
      "Reference",
      "Currency",
      "Notes",
      "Gross refunded",
      "Bank fee",
      "Net outflow",
      "Unallocated",
      "Refund rate",
      "Refund FX gains, losses and net",
      "Payment FX on original invoices",
      "Calculation policy and import source",
      "Back",
      "Review correction"
    ],
    "purpose": "See what a refund settled, at which rates.",
    "rule": "Shared V140 rules apply. A refund is actual outgoing money; net outflow is gross plus fee. Refund FX is historical credit base value less gross refund base value. Prior payment FX on the original invoice is shown alongside, separately labelled; each is reported once and the UI never adds them together (FIN-08).",
    "ref": "FIN-03; FIN-07–09; FIN-11",
    "scope_verification": "v0.18-mvp-design-approved"
  },
  {
    "id": "V142",
    "title": "Credit note details",
    "nav": "Credit notes",
    "kind": "detail",
    "action": "Open original",
    "fields": [
      "Credit note number",
      "Client",
      "Issue date",
      "Reason",
      "Status",
      "Currency",
      "Total",
      "Tax basis",
      "Reduces unpaid balance",
      "Refundable",
      "Refunded",
      "Remaining refundable",
      "Historical rate and base value",
      "Original invoice",
      "Refund FX gains, losses and net",
      "Payment FX on original invoice",
      "Calculation policy, import source and document",
      "Back",
      "Open original",
      "Record refund"
    ],
    "purpose": "Follow a credit from its invoice to its refunds.",
    "rule": "Shared V140 rules apply. For issued credit notes; a draft opens V22. The credit inherits the invoice's historical rate. Show the part that reduces the unpaid balance separately from the refundable part. Issuing a credit realizes no FX; refund FX appears from the allocations, alongside the invoice's payment FX, each reported once (FIN-08).",
    "ref": "FIN-03; FIN-07–09; TPL-13",
    "scope_verification": "v0.18-mvp-design-approved"
  }
]
```

## 21. Original Product Specification v0.18

This appendix contains the complete owner-supplied source verbatim as a fenced Markdown payload. It remains a separate normative product authority in meaning even though it is packaged in this single document. Do not edit the source snapshot as part of a UI change. Extract the payload to `wordledger-product-spec-v0.18.md` to recover the original file.

SHA-256 of the source payload: `c4ec4fddce5e6b0f13a5bc40ea629917c2f695282854ff07579eb8210fb92bfc`.

````markdown
# WordLedger — Product and technical specification

**Draft v0.18 · 6 December 2026**  
**Status:** egui + wgpu selected by owner; GTK4 + Libadwaita superseded; Libcosmic remains NO-GO. Standard unencrypted SQLite for MVP; SQLCipher and an OS-isolated local service (Option B) prioritized together for the first post-MVP security release. MVP uses a separate SQLite authorization store and service-ready backend contract (§10). Approved Typst/JSON architecture now includes an internal Rust rendering worker, portable templates, basic and advanced editing, CPU previews, PDF/A-2u archival output and immutable document snapshots (§7). Independent GUI-only CLI/MCP policy, age-encrypted local/cloud-folder backups and Italian-first localization remain unchanged. Separate GUI, CLI and MCP executables are selected for simplicity; both external interfaces remain bound to the independent GUI-managed access policies. GNOME HIG is a layout and UX reference, not a component-aesthetics requirement. Approved Windows build/validation strategy (§12.1–12.3): Ubuntu/Podman cross-compilation, cargo-xwin/MSVC, Wine/Vulkan development tests, native Windows GitHub Actions CI and final MVP acceptance on physical Windows 11 only; no Windows VM testing. Italian electronic invoicing and SDI integration are explicitly excluded from the product scope (§1.1, §5). Owner-approved MVP multi-currency financial model (FIN-06–11): realized payment/refund FX, deterministic rounding residuals, cross-currency settlement, non-destructive open-balance valuation and separate bank fees; final owner-reported financial tests and recovered 5D trigger/version metadata incorporated. Owner-approved CLI/MCP operation catalogue, field-level capabilities and GUI-reviewed Action Proposals are mandatory MVP requirements (§10.10–10.14). Multiple independent business profiles are explicitly excluded (EXCL-MULTIBUSINESS); one active business dataset, with internal recovery/staging identities retained. Owner-approved three-mode workflow (Mixed default), managed/linked files and non-destructive reconciliation, explicit ordinary-PDF alternative, backup defaults/onboarding, ancillary MVP feature baseline and distribution policy are incorporated in §§4, 6, 7, 8, 9 and 12. Implementation baseline for review.  
**Historical companion:** `wordledger-libcosmic-prototype-spec-v0.2.md` (superseded for toolkit selection; retain as a record of prior requirements and reusable toolkit-independent test scenarios).

This is a consolidated reconstruction from the project discussions and uploaded TO3000 documentation. The completed original Deep Research report could not be retrieved; this is not a line-by-line edit of that report. Requirements below preserve the agreed direction, while the latest release-scope decision supersedes earlier proposals. The uploaded version 10 database diagram is a historical logical reference, not proof of the 3D physical schema. The main manual covers 3D+, so exact 3D Advanced field coverage must be validated on a lawful copy of the user's own data. No code or compatibility tests were executed as part of this specification revision. Revision v0.18 directly updates v0.17 with the six owner-approved product decisions (workflow, document management, PDF/A, backup, ancillary MVP capabilities and distribution). The source code licence remains undecided. Revision v0.17 directly updates v0.16 with the owner-approved exclusion of multiple business profiles; no other open product decision is adopted by this revision. Revision v0.16 directly updates v0.15 with the owner-approved CLI/MCP catalogue, interface-specific capability enforcement, typed CLI/MCP contracts, GUI-reviewed Action Proposals and acceptance gates; prior unrelated requirements remain unchanged. Revision v0.15 directly updates v0.14 with the owner-approved FIN-06–11 financial improvements and numeric acceptance fixtures. These improvements are WordLedger product decisions, not additional observed TO3000 behavior. Revision v0.14 consolidates FIN-T04B, FIN-T05B and the clarified FIN-T08/09 results, records recovered trigger and version metadata, and introduces owner-approved FIN-06 realized exchange-rate difference visibility in the MVP. Revision v0.13 records the owner-reported TO3000 5D financial tests and the supplied SQL Server schema/inventories as migration evidence; no new unapproved product behavior is introduced. Revision v0.12 directly updates v0.11 to record the owner-approved exclusion of Italian electronic invoicing and SDI integration and clarify the boundary between business management and statutory fiscal compliance. Revision v0.11 directly updated v0.10 with the owner-approved Typst architecture and acceptance requirements. It also reconciles deployment references to the internal rendering worker and records the subsequently requested container-only Wine workflow. Unrelated business requirements remain unchanged. The owner reported a Libcosmic NO-GO without supplying detailed experimental evidence; subsequently selected GTK4 + Libadwaita, then superseded that choice with egui + wgpu. No reason for the latter change is assumed.

## 1. Product vision and scope

WordLedger is a local-first desktop business-management application for freelance translators, written in Rust. It preserves TO3000 3D Advanced's business concepts and workflows rather than replicating its screens or proprietary storage format. Data preservation, independent recoverability and predictable financial calculations take precedence over convenience. The application must operate offline without an AI subscription or service.

### 1.1 Release boundary

| Area | Release | Requirement family |
|---|---|---|
| User-specific workflow, work notes, GNOME HIG-informed UX | MVP | UX |
| Italian-first localization, full English support | MVP | I18N |
| Clients, contacts, prospects, prices, quotations, Project/Independent/Mixed workflows | MVP | CRM, WF, PRICE |
| Invoices, credits, payments, refunds, expenses, account balances, multi-currency settlements and realized/potential exchange-rate differences | MVP | FIN |
| Folder automation and document management | MVP | FILE |
| Typst templates, basic customization, source editing, CPU preview, PDF/A-2u default with explicit ordinary-PDF alternative | MVP | TPL-01–20 |
| Migration, preservation, backup/restore and exports | MVP | MIG, DATA |
| Unencrypted SQLite and local filesystem protection | MVP | SEC-00 |
| Optional SQLCipher database encryption, unlock and key recovery | First post-MVP security release | SEC-01–07 |
| SQLite policy store, service-ready application boundary | MVP | AUTH, ARCH-06–09 |
| Protected local service and authenticated IPC (Option B) | First post-MVP security release | SVC |
| Local and cloud-synchronized-folder backup destinations | MVP | BAK |
| Approved ancillary feature baseline (see §9) | MVP | OTHER |
| CLI and MCP server, operation/field allowlists and GUI-reviewed Action Proposals | MVP | CLI, MCP, CAP, PROP |
| Cross-platform build, CI, packaging and distribution, Windows acceptance strategy | MVP | BUILD, TEST, DIST |
| CATCount | Future | CAT |
| Google Calendar and Google Tasks | Future | SYNC |
| AnyCount | Future | COUNT |
| Custom SQL queries, query builder, custom/static report designer and dynamic pivot reporting | Future | REP |
| User-defined custom fields and extensibility | Future | CUSTOM |
| Direct cloud-provider API integration, if needed | Future | CLOUD |
| Integrated FTP client and integrated mail client | Excluded | EXCL |
| Italian electronic invoicing (FatturaPA XML), SDI integration and electronic-invoice status tracking; statutory accounting, tax declarations and legally compliant digital preservation | Excluded (not deferred) | EXCL-FISCAL |
| Multiple independent businesses, business-profile management and switching | Excluded (not deferred) | EXCL-MULTIBUSINESS |

Built-in account summaries, operational dashboard metrics, grid exports and internal calendars are MVP; the configurable report/query/pivot authoring subsystem is deferred. Preservation of existing custom fields, queries, reports and counting data is MVP even though their interactive functionality is deferred. Preserve contact email addresses, historical documents and non-secret business metadata; do not implement sending/receiving mail, FTP connections, credential import or integrated remote file transfers. Launching files/folders in native applications is in scope.

EXCL-FISCAL: WordLedger is a translation business management application, not a statutory accounting or fiscal compliance platform. Italian electronic invoicing, including generation or submission of FatturaPA XML, SDI transmission/reception, electronic-invoice status tracking and legally compliant digital preservation (conservazione a norma), is outside product scope, not a future-release commitment. Statutory accounting and tax declarations are also outside scope. Generic invoice and credit-note management, configurable taxes and discounts, payment/refund allocation, numbering, historical financial records and PDF/PDF/A generation remain mandatory. Preserve existing legacy documents and financial data without implementing their excluded workflows. No SDI credentials, network integration or fiscal submission is required.

EXCL-MULTIBUSINESS: One active business dataset and one business identity per normal WordLedger installation/user context. Multiple clients, contacts, currencies, projects, jobs and client-specific numbering/preferences remain supported. No multi-business management, company selector, concurrent active businesses, consolidated cross-business reports or user-facing business-profile switching. Existing references to a local profile, profile ID, profile locator or profile policy mean the internal identity of the single active dataset or a non-active isolated test, migration, restoration or rollback dataset; they do not imply a multi-business product feature. Preserve these identities to bind authorization, prevent mistaken cross-dataset operations, support backup restoration, isolate synthetic tests and prepare the service architecture. GUI, CLI and MCP resolve the same canonical active dataset, with no production alternate-profile/path selector. A verified replacement may be activated only through an authorized exclusive migration/restore/recovery workflow; retain the prior copy for explicit recovery, not as a selectable business. Never inherit a permissive policy merely from a path, imported identity or restored archive; unknown or invalid local grants fail closed. Imported proposals remain inert. Existing protection against cross-dataset operations remains mandatory. This scope exclusion supersedes any earlier suggestion of multiple business profiles.

## 2. Platforms and architecture

- PLAT-01: Windows 11 x86-64 primary validation/release platform; self-contained Inno Setup installer, per-user installation without administrator privileges for MVP, standard-user operation, no separate SQL Server, WSL or COSMIC installation. ARM64 is not committed for MVP.
- PLAT-02: Linux secondary, officially distributed as Flatpak. Support GNOME and other Linux desktop sessions, Wayland and applicable X11 environments. Use portals and narrowly scoped filesystem permissions; CLI and MCP entry points via Flatpak. Test clean Linux/Flatpak installations from Phase 0 onward; exercise Windows packaging under Wine where feasible, and validate the clean native Windows 11 installation on the physical machine at final MVP acceptance (§12).
- PLAT-03: Shared Rust source, schemas and business logic; portable backup and restore both directions. Use OS-specific adapters only at the boundary. No business data in registry or GUI toolkit configuration. Normal uninstall leaves business data intact.
- ARCH-01: Cargo workspace, hexagonal architecture, typed commands/queries and transactions. GUI (`egui` + `wgpu` via `eframe`), CLI (`clap`) and MCP (`rmcp`, candidate SDK) invoke a typed backend API backed by shared application services; none may directly mutate records or reimplement financial rules. Do not introduce GTK4, Libadwaita, Libcosmic or Iced as GUI dependencies. Package independent GUI, CLI and MCP executables and the internal rendering worker together as one product, with shared libraries, profile resolution, schema and authorization contract (see §10). Use separate native console executables for the CLI and MCP on Windows; avoid common-binary dispatch and GUI/console subsystem workarounds. On Linux expose the separate binaries within the same Flatpak. All binaries, including the internal worker, are built and released together; incompatible versions or authorization contracts must fail closed rather than bypass policy.
- ARCH-05: Proposed installed executable names: `wordledger.exe` (GUI), `wordledger-cli.exe` (CLI), `wordledger-mcp.exe` (MCP) on Windows; corresponding extensionless binaries on Linux. Install as one Windows product and one Flatpak application; expose CLI/MCP via `flatpak run --command=wordledger-cli <application-id> ...` and `flatpak run --command=wordledger-mcp <application-id> ...`. Use the same profile, data directories and policy namespace in all entry points; do not create independent Flatpak applications or require GPU access for headless operations. The internal rendering worker (provisional name `wordledger-render.exe` / `wordledger-render`) is installed alongside the three user-facing executables but is not a CLI or MCP entry point and has no independent business-data access. Names and application ID are provisional.
- GUI-TECH-01: Use egui with eframe, winit and the wgpu renderer on both platforms. Pin a compatible set of crate versions and Rust toolchain during the initial build experiment; confirm clean-machine compatibility under the validation schedule in §12, including final physical Windows 11 acceptance. Use platform-supported GPU backends (e.g. DX12/Vulkan on Windows, Vulkan on Linux as appropriate); validate adapter selection, driver failures, software adapters where supported, and device-loss recovery; no assumption of universal software fallback. Use an appropriate supported Flatpak runtime/SDK (candidate: Freedesktop Platform/SDK), graphics extensions and Wayland/X11 permissions; do not require GNOME or COSMIC. Validate portals, file dialogs, printing, DPI, fonts, IME, clipboard, accessibility and desktop integration. Run expensive database/import/rendering-of-documents/backup operations outside the UI event loop; publish results via messages and request repaint on state changes. Avoid unnecessary continuous repainting, unbounded allocations and blocking frames.
- ARCH-02: Workspace library crates: `domain`, `application`, `backend-api`, `backend-local`, `authorization`, `persistence`, `documents`, `migration`, `backup`, `platform`, `design-system`; executable crates `gui`, `cli`, `mcp`, `render-worker`. The `documents` crate owns the document service, typed snapshot contracts and worker orchestration; the rendering worker alone hosts the pinned Typst compiler libraries. The worker must not depend on business persistence, policy administration or SQLCipher. Future crates `backend-ipc`, `ipc-protocol` and executable `service` are planned, not shipped in MVP. Reporting and analysis interfaces may be introduced when needed; do not implement deferred subsystems prematurely. Dependency directions point inward; domain has no GUI/database/network dependencies.
- ARCH-03: Standard SQLite + `rusqlite` (bundled SQLite required for the MVP build), `serde`, exact decimal arithmetic (`rust_decimal` candidate with checked bounds), `chrono`/timezone support, `uuid`, `tracing`, `thiserror`, `proptest`. SQLCipher is a future storage implementation, not an MVP dependency or feature flag requirement. Pin tested toolchain and lock dependencies; inventory licenses, fonts and native runtimes. Background workers for expensive operations; cancellation and progress where appropriate. No direct network requirement for core functionality.
- ARCH-04: SQLite selected over PostgreSQL for embedded local deployment, portability and recovery tooling; PostgreSQL is an option for a separately designed future concurrent remote service, not a second MVP database. Do not put a live SQLite/WAL database on a network share or ordinary cloud-sync folder. Support concurrent local GUI/CLI/MCP using short transactions, busy handling and optimistic record revisions. Exclusive maintenance lock for migration/restore. SQLite is not a substitute for backup. MVP uses unencrypted standard SQLite. Preserve a storage abstraction and migration path for future optional SQLCipher; see §8.1 for deferred security requirements and §8.2 for MVP backup encryption. See §10.7–10.8 for the service-ready boundary and protected-service evolution.

## 3. User-centered GUI (MVP)

UX-01: Use GNOME HIG as a reference for layout, information hierarchy, navigation, interaction patterns, progressive disclosure, forms, feedback and usability; apply general UX best practices and adapt to the desktop context and the information density required by translators. GNOME/Adwaita visual fidelity is not a requirement. Use standard egui widgets and egui_extras where they satisfy functional and accessibility needs; do not recreate GNOME components merely for appearance. WordLedger may have its own coherent visual identity. Keep a lightweight `design-system` crate for shared styling, light/dark palettes, spacing, typography, focus, icons and reusable components; customize only when justified by usability, accessibility, consistency or functionality. Do not prescribe header bars, split views, dialog styles or other visual patterns solely because GNOME uses them; choose layouts based on workflow. Do not reproduce the TO3000 ribbon, dense modal tabs or screenshot geometry. Respect Windows desktop behavior and platform window controls. Enable AccessKit integration where supported; validate semantics and focus of custom widgets on both platforms. Acceptance is based on usability, consistency, readability and accessibility, not similarity to Adwaita screenshots.

UX-02: Primary job editing is designed around the annotated `Most important fields for the user.png`. Green-highlighted essentials: client, project when applicable, client PM/contact, client PO, job name, service group, service/language pair, volume and unit, unit price, total, client price lookup, assigned date/time, deadline date/time, completed flag/date/time. **Work notes are explicitly included and must be easy to reach/edit.** Code, reference, instructions, folder access, special status and alerts remain accessible as appropriate; crossed-out tabs indicate lower visual priority, not deletion of documented functionality. Custom fields, CATCount and AnyCount are not MVP controls. Don't include a button that pretends to implement a deferred feature.

UX-03: Use a logical hierarchy: context (client/project/contact/PO), work (name/service), pricing (unit, quantity, rate, fee type, calculated total and price lookup), timeline (assigned/deadline/completed), work notes. Present as an adaptive detail/editor view, not prescribed modal or single fixed screen. Keep critical controls visible at typical desktop resolution; at smaller widths allow logical scrolling. A two-column layout at wide sizes may collapse. Group related controls; display amounts with currency; support date/time keyboard entry and picker; make completion reversible subject to accounting rules. Defaults use selected client's prices, currency and configured preferences. Show the source of suggested price and allow explicit override; no silent repricing of existing jobs.

UX-04: Fast job creation, duplicate/clone as new identity, quick completion, explicit Save/Cancel and dirty-state handling, validation beside the field, preserving unsaved edits on failure. Multiple records can be opened with separate state. Keyboard-only workflows, international text, locale-sensitive display, high DPI, screen-reader support. Meaningful error and empty/loading states; no color-only status information. Avoid unnecessary confirmations for reversible actions; require confirmation for destructive or financially significant actions.

UX-05: Shared virtualized grid, sortable/filterable columns, resizing/reorder/visibility, grouping with expand/collapse, persisted views, global date filter, compound local filters, global search, contextual jumps and multi-selection. Database-backed queries with stable ordering and bounded UI rendering. Persist display preferences separately from business records. Retain toolkit-independent Phase 0 acceptance tests as egui validation criteria; actual owner usability review required. Use egui_extras TableBuilder or a reusable custom grid with visible-row rendering, bounded data windows, stable record IDs and database-backed pagination or lazy loading as needed. Validate grouped rows, column resizing/reordering, editing, scroll stability, keyboard traversal and accessibility rather than assuming a stock widget provides every capability. Preserve edit state across immediate-mode frames and sorting/filtering.

### 3.1 Internationalization and localization (MVP)

I18N-01: Italian (`it-IT`) is WordLedger's primary product language and the default for a fresh installation. English (`en`, with regional formatting selected independently) is the fully supported secondary language. Both languages ship in the MVP on Windows and Linux; neither is a post-release translation. Provide an explicit, persistent GUI language selector; the operating system language must not override an explicit preference. Changing interface language must not modify business records, client locales or financial settings. A restart is acceptable if needed for reliable localization; preserve unsaved work before restarting.

I18N-02: Localize all application-owned user-facing GUI strings, including menus, preferences, dialogs, field labels, status labels, validation and error messages, tooltips, notifications, accessibility labels, migration and recovery guidance, and built-in operational reports. Provide Italian and English installer text where supported, user documentation and independent recovery instructions. Maintain a reviewed Italian business/translation terminology glossary and corresponding English terminology. Avoid exposing untranslated application strings or mixing languages inadvertently. User-entered and imported content, including work notes, is retained verbatim; never translate it automatically.

I18N-03: Use gettext-compatible translation catalogs (proposed implementation for Rust), with stable message contexts, plural forms, named placeholders and translatable egui labels, tooltips and accessibility names. No hard-coded user-facing strings or concatenated sentence fragments. Package both catalogs and required font assets with the Windows installer and Linux Flatpak. Validate runtime loading, Unicode and fallback behavior offline. Keep internal identifiers, database schema, status codes, CLI commands/options, JSON keys, exit codes and MCP tool/resource identifiers language-neutral and stable; human-readable CLI help and diagnostics may use the selected language without affecting machine-readable output. Keep MCP schemas stable and document them in both languages.

I18N-04: Interface language, regional display formats, client/document language, currency and timezone are independent settings. Italian UI defaults to Italian regional presentation; allow regional formatting overrides. Use locale-aware date/time, decimal, grouping and currency formatting and parsing at the UI boundary; never change canonical stored values or machine-readable exports. Preserve per-client document locale and existing source data. Provide Italian and English built-in Typst templates for all MVP document types; select the document language independently of the UI, with client-specific defaults and explicit override. Do not silently change tax, currency, numbering or legal rules based on language.

I18N-05: Acceptance tests on both target platforms: fresh installation defaults to Italian; switch to English and back and retain preference after restart; exercise every MVP screen and primary job/invoice/migration/backup/security workflow in both languages; verify text expansion, layout, mnemonics, plural forms, accessibility labels, accented characters and decimal/date input; generate the same invoice in Italian and English with identical authoritative amounts; confirm language switching never alters saved business data or CLI/MCP machine contracts. Check catalog completeness and placeholder consistency in CI. Native Italian terminology review is required before release. Missing translations in application-owned MVP UI are release defects; system-provided dialogs may follow OS language and must be documented if not controllable.

## 4. Business entities and workflows (MVP)

CRM-01: Clients and prospects, conversion retaining identity/history, contact people and PM assignment, company/address/country, multiple email/phone fields, salutations, VAT/tax identifiers, website/application information, categories, notes/marketing history and follow-ups. Archive rather than silently delete referenced records. General and client-specific price lists; copy general prices and apply explicit overrides. Per-client locale, currency, minimum fee, invoice thresholds/period and payment terms.

WF-01: Support three owner-approved operating modes in the single business dataset. Project mode requires every newly created job to belong to a client-owned project; Independent mode allows new jobs directly under a client and disallows creation of new projects or project-associated jobs; Mixed mode permits both workflows for the same client and is the first-launch default. A nullable project reference on each job, with a same-client invariant, supports all modes without separate schemas. All modes preserve and allow consultation of pre-existing project/job records and their financial workflows; eligible jobs may be invoiced together across projects under the existing financial eligibility and currency rules. Mode changes affect new-record creation and presentation, not existing relationships, financial records or filesystem paths. No implicit default-project creation, reassignment, deletion, or folder relocation. Preserve imported records regardless of the current mode. Enforce mode rules in the shared backend for GUI, CLI and MCP.

WF-03: Permit explicit reassignment of an independent job to an existing eligible project and detachment from a project, subject to the selected workflow's creation/membership constraints, same-client integrity, posted-document protection and applicable business rules. In Project mode a detachment that would violate mandatory project membership requires changing mode first. In Independent mode creating new project-associated work remains prohibited; existing relationships are not erased. In Mixed mode both directions are available. Preview any consequential folder operation separately; record changes in the audit history and do not silently relocate files. Quote conversion offers project-plus-jobs or independent jobs according to the active mode (both choices in Mixed); preserve origin and agreed values as in WF-02. Historical documents and finalized snapshots remain unchanged.

| Workflow mode | Create project | Create project job | Create independent job | Consult historical projects/jobs and invoice eligible existing jobs |
|---|---|---|---|---|
| Project | Yes | Yes | No | Yes |
| Independent | No | No | Yes | Yes |
| Mixed (default) | Yes | Yes | Yes | Yes |

WF-02: Multi-item quotations with draft jobs, pricing, request/answer, dates, statuses (unknown/received/corrected/accepted/rejected or verified equivalent). Convert accepted quote to project plus jobs or independent jobs, with traceable origin and duplicate-conversion prevention. Preserve agreed values, not current rate defaults. Clone quote as a new record. Projects have code, client, name, description, start, deadline, completion and special statuses. Jobs retain client reference and PO, service/group, notes, instructions, assigned/deadline/completed timestamps, quantities and fee details. Completion independent of invoicing/payment state. Additional flags and special statuses (heads-up/on hold/canceled etc.) must be explicit and documented.

PRICE-01: Hierarchical service groups and services including language pairs; arbitrary service types such as DTP and hourly work. Volume units include words, hours, pages, flat/custom units and configured conversion ratios. Price selection by client, service, unit and currency, falling back to general prices. Minimum fee policy applied only at defined scope; verify per-job versus invoice behavior against source fixtures. Per-unit, flat-fee and free pricing. Preserve agreed rate, volume, currency and conversion assumptions on each job/quote item. Do not depend on CATCount or AnyCount for manual quantity entry.

## 5. Financial model (MVP)

The functional reference is TO3000 3D Advanced, except for explicitly approved WordLedger improvements and scope exclusions. The financial model manages business records and settlements; it does not implement Italian electronic invoicing, SDI or statutory fiscal compliance (EXCL-FISCAL). The owner’s upgraded TO3000 5D installation is now the primary migration evidence for that installation; 3D Advanced remains the original functional reference, and its physical schema is not established by the 5D export. Apply verified financial behavior below; investigate residual edge cases.

FIN-01: Invoice eligible jobs, allowing several jobs on one invoice; enforce same client/currency and no duplicate active billing. Explicit issue/finalization, due date from configurable payment terms, payment method, references, totals, notes and original template snapshot. Distinguish draft, issued/outstanding, settled, overdue and void; derive payment status from allocations rather than independent booleans. Issued invoice financial fields immutable except controlled correction workflow; voiding retains full structured history, reason, date and rendered original, and requires resolving incompatible allocations first. Never reuse issued identifiers.

FIN-02: Global and client-specific document numbering; configurable prefix/suffix and annual or other supported reset schedule, separate sequences and uniqueness constraints. Preserve legacy codes and counters; new numbering must not collide. Allocate sequence atomically with transaction, handle retries without duplicate issuance. Credit notes, payments, refunds and quotes have independent codes. Validate configured numbering rules, uniqueness and legacy compatibility; statutory numbering compliance is not certified by WordLedger. See EXCL-FISCAL.

FIN-03: Payment and invoice many-to-many allocation with positive exact amounts, partial settlement, excess unallocated balances and payment dates. One payment can cover multiple invoices, one invoice can receive multiple payments. Credit notes link to the original invoice; refunds allocate against credit notes through amount-bearing many-to-many links, as confirmed by the 5D schema. Prevent over-allocation and cross-client allocation. Explicitly distinguish bank fees (FIN-11) from non-cash settlement adjustments for write-offs, rounding and historic TO3000 phantom payments/invoices; preserve original legacy meaning, never count non-cash settlement as cash received. Support unapplied credit/debit and reconcile accounts. Payment completion is not a checkbox that fabricates receipt. Mass payments require explicit confirmation of actual received amounts and review; no automatic false cash recognition.

FIN-04: Multiple taxes and discounts/markups, minimum fees, invoice-level expenses/adjustments and business expenses. Original documents support up to two taxes and discounts; permit equivalent ordered components, with explicit basis, ordering, rounding and whether adjustments are taxable. TO3000 guide distinguishes adjustments outside tax/discount calculation; retain compatibility for migrated records. Use validated decimal arithmetic, never binary floats for money. Store currency code, currency scale, exact amount/quantity/rate, base-currency amounts and applied FX snapshots (direction, precision, effective date). Use checked conversion and rounding per currency/policy; never sum mixed currencies without explicit conversion. Retain both original and normalized amounts; no retrospective recalculation with current exchange rate. Avoid assuming two decimal places for all currencies.

FIN-05: Batch invoicing by client/project/job and mass payment linking with dry-run, eligibility preview, explicit confirmation, stable identifiers, transactional execution and reconciliation. Retain failure report; avoid duplicates on restart. Account view includes outstanding invoices, credit notes, received payments, refunds, adjustments and balances. Built-in summaries distinguish invoiced revenue from cash receipts, and native/base currencies. Expenses track date, amount, currency, description and supporting files.

FIN-06: Realized exchange-rate differences (owner-approved MVP improvement over observed TO3000 5D behavior). For each posted payment allocation, compare the allocated historical invoice base-currency carrying value with the allocated gross payment base-currency value. The signed difference equals payment value minus historical invoice value; positive is a realized exchange gain, negative a realized exchange loss. Apply FIN-07 to allocate each posted base total independently and FIN-09 when currencies differ. Preserve both native amounts/currencies, base values, applied rates, direction, effective dates, signed difference, calculation-policy version and allocation provenance; expose these in the shared backend. Use the actual recorded payment rate, not today's rate. Never revalue or mutate the original posted invoice. Settlement status and native outstanding balance derive from allocations and explicit non-cash settlements, not FX gains/losses. Unallocated advances do not realize invoice FX until allocated; non-cash settlements do not generate cash or realized FX. Aggregate realized differences by the effective settlement/allocation date in the profile base currency, distinguishing invoice/payment dates; show gains, losses and net separately in invoice/payment/allocation details, client account summaries, built-in financial summaries and authorized exports (Italian and English). Do not count FX as additional cash receipts or invoiced revenue. Preserve historical rates, amounts and allocation links on import; label derived legacy values, flag missing/conflicting evidence rather than assume zero, and retain original posted values. These are operational business indicators, not a statutory accounting ledger.

FIN-07: Deterministic cumulative allocation of rounding residuals (approved MVP). Use exact decimal or exact integer/rational intermediates, checked arithmetic and each currency's minor-unit scale. Round monetary components half-up symmetrically about zero (ties away from zero: +1.005 → +1.01, -1.005 → -1.01 at scale two). Retain verified per-job and per-tax rounding and common discount/tax bases; the negative-tie rule is a WordLedger decision, not a verified TO3000 result. For a posted document or cash movement with positive native magnitude N and stored base magnitude B, and cumulative native allocation S_i in persistent registration order, define allocated base value b_i = R(B × S_i / N) − R(B × S_(i−1) / N), with S_0 = 0 and R rounding to the base currency minor unit. Use the stored B, not a newly converted approximation. Process signs consistently for credit/refund directions; reject allocation against zero or invalid totals and enforce 0 ≤ S_i ≤ N. Calculate independently on invoice, payment, credit-note and refund sides, including non-cash reductions of open balances where relevant. Fully allocated totals must sum exactly to B; partial totals plus unallocated residual must sum to B. Appending a new allocation must not change earlier allocations. Corrections/reversals that affect the distribution require an explicit atomic recalculation/conguaglio of affected allocations with before/after audit and preserved original posted snapshots, never silent historical edits. Rounding residuals are technical reconciliation amounts, not extra cash movements or bank fees. Record the calculation policy/version and stable allocation sequence. Verify checked arithmetic limits, zero amounts and currencies with scales other than two.

FIN-08: Credit notes and realized refund FX (approved MVP). New credit notes linked to an invoice inherit its historical exchange rate, rather than the rate on the credit-note date; use FIN-07 to reconcile partial historical values to the original posted base total. Retain the original currency and distinguish the part applied to reduce unpaid invoice principal from the part representing a refundable credit; the latter cannot exceed the remaining eligible credit. In the approved USD 1,000 invoice / USD 700 payment / USD 400 credit example, USD 300 reduces outstanding principal and USD 100 is refundable. Credit-note issue or non-cash reduction does not realize FX; prior realized payment FX is retained. A refund has its own currency, effective date and actual stored rate. For each refund allocation compute signed realized FX = allocated historical refundable credit base value minus allocated gross refund base value (positive gain, negative loss). Apply FIN-07 independently to both sides, preserve allocation provenance, and support partial/multiple/cumulative refunds, including cross-currency refunds under FIN-09. Credit notes reduce historical turnover, refunds reduce cash; FX does not alter either posted document value. Preserve imported credit-note/refund rates and values even where legacy behavior differs; flag exceptions rather than rewriting the source history. Display refund FX alongside payment FX and report each only once.

FIN-09: Cross-currency payments and refunds (approved MVP). Distinguish the invoice or refundable credit currency, the payment/refund currency and the profile base currency. An allocation stores the exact positive amount in each of the two settlement currencies and their currency codes, the historical and actual base values, both original rate snapshots and the implied effective cross rate (document-currency units extinguished per cash-currency unit allocated). The user explicitly confirms both amounts; suggestions from the rate catalogue are optional and cannot silently settle balances. No third market rate is necessary when the agreed amounts are supplied. Enforce same client, no over-allocation on either side, and correct native outstanding amounts; allow a single payment/refund to cover multiple eligible documents in different currencies, with independent allocation amounts and FIN-07 reconciliation. Same-currency allocations use equal native amounts, except separately recorded non-cash adjustments. For USD 1,000 invoice at 0.92 EUR/USD and GBP 800 receipt at 1.1875 EUR/GBP, an agreed USD 1,000 settlement has implied 1.25 USD/GBP and realized EUR +30, with zero USD outstanding. Preserve unallocated cash in its native currency and base value. Missing conversion/settlement evidence is an explicit incomplete state, not an inferred zero or fabricated conversion.

FIN-10: Non-destructive open-balance valuation (approved MVP). Provide an operational forecast of unrealized/potential FX, not formal accounting revaluation. On request or after a rate-catalogue update, compute the base value of the remaining eligible native receivable at a selected valuation date and rate, less the historical base carrying value remaining after FIN-07 allocations and non-cash reductions. For outstanding refundable credit, reverse the sign (historical liability less current liability). Fully settled and voided invoices are excluded; only the refundable portion of open credits is valued, not credit already used to reduce receivables. No change to historical amounts, posted rates, settlement status, actual cash or turnover. A missing required rate produces an unavailable value and is flagged in aggregate coverage rather than implicitly counted as zero. Use dated catalogue rates, show date, rate and currency, permit export of valuation inputs/results; no compulsory internet sourcing. For historical as-of dates use the balances and effective settlement/correction history at that date; do not present today's residual as a past balance. The projection need not be a persistent accounting entry. Keep realized and potential FX separately labeled, including per-currency exposure and net indicators; when an exposure is settled its potential difference disappears and the applicable realized difference is computed from actual settlement values.

FIN-11: Bank fees and financial reconciliation (approved MVP). Record bank/payment-provider fees separately from gross receipts/refunds, FX, turnover and non-cash settlement adjustments. Preserve fee amount, currency, actual base value/rate, date, linked cash movement and provenance. Distinguish gross cash value, fee and net cash impact (gross receipt minus fee; refund outflow plus fee where applicable). Calculate FX from gross settlement value; e.g. EUR 920 historical invoice, EUR 950 gross receipt and EUR 5 fee yield EUR +30 realized FX, EUR 5 fee and EUR 945 net cash receipt, not EUR +25 FX. If only a net amount is known, retain that observed amount, mark the gross/fee decomposition and dependent FX as unavailable where not determinable, and do not invent a split. Reconcile all native and base allocations, unallocated amounts and fee totals; surface discrepancies before posting or as explicit imported-data exceptions. Built-in summaries and dashboard distinguish net turnover, gross cash receipts, refunds, bank fees, realized gains/losses and potential FX exposure; never add FX again to the cash totals. Expose data and completeness indicators via the backend and authorized exports. No double-entry accounting, formal accounting revaluation, statutory fiscal compliance or mandatory online exchange-rate services.

### 5.1 Proposed relational model (logical, not finalized DDL)

All durable records have stable identifiers, created/updated timestamps, revisions where mutable, provenance on imported records and restrictive foreign keys. Human codes are separate from internal IDs. Use integer minor units for posted money where scale is known, exact scaled integers or canonical decimal strings with explicit scale for rates/quantities; define checked conversion functions. Date-only values remain dates; timed deadlines store instant and original timezone/offset where available; unresolved legacy local time is flagged rather than guessed. Do not use floating-point SQL totals for authoritative money. Final schema must specify nullability, uniqueness, CHECK constraints and indexes in migrations.

| Entity | Principal relationships and fields |
|---|---|
| business_profile, numbering_sequence | base currency, locale, identity, numbering scope/period |
| client, contact, client_note, marketing_event | client 1:N contacts/notes; prospect/client state |
| service_group, service, unit, unit_ratio, currency, exchange_rate | reference catalogs, conversion direction/version |
| general_price, client_price | service/unit/currency rate and client overrides |
| project | client 1:N projects; optional quote origin |
| action_proposal | Typed immutable intent, profile/source, expected revisions, expiration, review and execution audit; no pre-approval business effects (PROP-01–04) |
| quote, quote_item | client 1:N quotes; quote 1:N draft items; agreed values |
| job | client 1:N jobs; project 0/1; quote item origin; contact, service, pricing, work notes, dates, status |
| invoice, invoice_line, invoice_component | client 1:N invoices; immutable line snapshot links job, taxes/discount/adjustment components; active job-billing uniqueness |
| payment, payment_allocation | N:M payments/invoices via amount-bearing links; two native currency amounts, independent FX snapshots, implied cross rate, allocated historical and gross settlement base values, stable sequence, signed realized FX and calculation-policy provenance (FIN-06–07, FIN-09) |
| credit_note, credit_note_component | original invoice 1:N credits, tax and historical FX snapshots, reduction of unpaid balance vs refundable amount (FIN-08) |
| refund, refund_allocation | N:M refunds/credits; native amount on each side, rate snapshots, allocated historical credit and gross refund base values, implied cross rate, stable sequence, realized FX and calculation provenance (FIN-07–09) |
| settlement_adjustment, expense | explicit non-cash classification for settlement adjustments; separate linked bank-fee expenses, native/base amounts, rates, dates, gross/net reconciliation and provenance (FIN-11) |
| folder_template, managed_file, document_version | business owner links, relative path, checksum, immutable outputs |
| template, template_version, document_snapshot | versioned source/assets/data/rendered output |
| knowledge_article, reminder, time_entry, saved_view | MVP supplemental workflows |
| import_batch, legacy_id_map, legacy_payload, audit_event | provenance, raw data, unknown/deferred content, reconciliation |

The version 10 diagram confirms historical `CLIENTS`, `CCONTACTS`, `PROJECTS`, `CJOBS`, `CMULTIQUOTES`, `CMULTIQUOTEITEMS`, `CINVOICES`, `CPAYMENTS`, `CFINLINKS`, pricing and reference entities. Newer 3D+ docs add credits/refunds and richer UI/financial rules. The supplied 5D schema now confirms these core relationships; the logical design above remains independent of source table naming. Actual 3D physical schema, if separately supported, still needs validation.

### 5.2 Verified TO3000 5D financial behavior and compatibility fixtures (6 December 2026)

Evidence: owner-reported interactive tests FIN-T01–09, follow-up tests FIN-T04B and FIN-T05B and clarifications for FIN-T08/09, plus the supplied SQL Server 5D schema, inventories and recovered trigger definitions. The tests were performed by the owner; they have not been independently rerun. Treat observed behavior separately from WordLedger policy and do not infer unspecified edge cases.

| Test | Observed result / regression target | Evidence and limits |
|---|---|---|
| FIN-T01 | Discounts share the original job subtotal; EUR 1,000 minus 10% and 5% yields EUR 850 | `CJOB_TO_INVOICE` independently confirms common basis and signed discount components. |
| FIN-T02 | Taxes share the same basis; EUR 1,000 plus 4% and 22% yields EUR 1,260 | Same procedure confirms non-compounding taxes. |
| FIN-T03 | EUR 1,000 − 100 − 50 + 34 + 187 + 15 = EUR 1,086 | Procedure confirms taxes on discounted net and `CINV_EXP_VALUE` added after taxes. The reported UI adjustment must be mapped to the correct field; distinguish invoice expenses from settlement adjustment (`CINV_ADJUST_TOTAL`). |
| FIN-T04 | Owner reports per-line half-up rounding; three positive EUR 0.125 job amounts imply EUR 0.39 | Stored job totals are NUMERIC(18,2). Tax-stage rounding verified separately in FIN-T04B; negative ties and high-precision percentages not fully verified. |
| FIN-T04B | EUR 10.05 with two 10% taxes yields EUR 12.07 (each tax EUR 1.005 rounded independently half-up to EUR 1.01) | Owner-confirmed; procedure uses two-decimal component variables. |
| FIN-T05 | Historical invoice value remains unchanged after general exchange rate changes | Per-record rate and computed base-currency amount corroborate. Special explicit currency conversion workflows may alter rates and are not the ordinary update case. |
| FIN-T05B | USD 1,000 invoice at 0.92 EUR/USD remains EUR 920; later USD 1,000 payment at 0.95 EUR/USD is EUR 950. TO3000 does not highlight the FX difference in the tested workflow. | Owner-confirmed; CPAYM_RATE and CPAYM_TOTAL_B corroborate independent payment conversion. WordLedger shall explicitly display the EUR +30 realized gain (FIN-06). |
| FIN-T06 | Payment EUR 1,200 allocated EUR 1,000 to invoice A and EUR 200 to B | `CFINLINKS` confirms amount-bearing many-to-many links. |
| FIN-T07 | Owner reports OK for credit note/refund test | `CN.CINV_ID` and `CN_FINLINKS` confirm invoice-to-credit and many-to-many credit/refund model; exact balances and multi-credit/refund scenarios not separately reported. |
| FIN-T08 | EUR 1,000 invoice settled by EUR 997 actual payment plus EUR 3 phantom payment; turnover EUR 1,000; only EUR 997 appears in payments; EUR 3 adjustment not visible in tested invoice details | Functional behavior owner-confirmed. CREATE_CLIENT_PAYMENTS_N has a mass phantom-payment path updating invoice settlement fields rather than creating a normal payment; manual operation storage remains unverified. Preserve non-cash settlement separately (FIN-03). Making adjustment history clearly visible is a proposed UX improvement, not a claim about legacy behavior. |
| FIN-T09A | VOID retains record and number; no reuse; releases jobs for billing; invoice excluded from turnover; irreversible | Owner clarified turnover exclusion. FIN-01 retains the historical record and original number, subject to settlement/correction constraints. |
| FIN-T09B | DELETE removes record and number; number can be reused; releases jobs; invoice excluded from turnover; irreversible. Requires removal of finalization. | Owner clarified both turnover and finalization. Source behavior only; FIN-01 remains authoritative for WordLedger: no reuse of issued identifiers, preserve finalized financial history. Source numbering sequence/counter edge cases remain unverified. |

Default compatible financial calculation: sum rounded job amounts; calculate signed discount/markup components against that same subtotal; sum components to form net; compute taxes independently on net and round each positive tax component half-up to currency scale (verified for EUR); add authorized non-taxable invoice expenses after taxes. Preserve exact decimal values and intermediate components. Verify fractional components and currency scales before generalizing the observed EUR rounding rule. The source procedure uses two-decimal intermediate variables and four-decimal persisted percentage fields; it is one code path, not proof of every UI calculation path. Store the original posted totals during migration, not recalculated replacements.

Source `CINV_VOID_DATE` is a non-persisted computed column using `GETDATE()` (not a reliable historical void date). Do not import its query-time value as the actual event date. Recover an independently supported timestamp from history if available, otherwise mark unknown and preserve provenance. WordLedger shall store a real immutable void event timestamp under FIN-01. Source `CJOB_WORKNOTES`, `CJOB_INSTRUCTION` and `CJOB_COUNTNOTES` are separate text fields; preserve separately.

### 5.3 Physical financial mapping evidence

| 5D table | Key source fields / mapping |
|---|---|
| `CJOBS` | `CJOB_ID`, nullable `CINV_ID`, `CJOB_PRICE`, `CJOB_VOLUME`, `CJOB_TOTAL`, `CJOB_RATE`, `CJOB_TOTAL_B`; preserve work notes and other source text. |
| `CINVOICES` | `CINV_ID`, `CINV_NUMB`, `CINV_GNUMB`, `CINV_FNUMB`, `CINV_IS_FINAL`, `CINV_IS_VOID`, component totals, `CINV_RATE`, `CINV_TOTAL`, `CINV_TOTAL_B`, `CINV_CN_TOTAL`, `CINV_ASSIGN_TOTAL`, `CINV_EXP_VALUE`, `CINV_ADJUST_TOTAL`; separate invoice expense and settlement adjustment. |
| `CPAYMENTS` | `CPAYM_ID`, original total, assigned total, adjustment, record-specific rate and base amounts. |
| `CFINLINKS` | Composite key `(CINV_ID, CPAYM_ID)`, `LINK_SUM`; payment allocation. |
| `CN` | `CN_ID`, `CINV_ID`, total, tax components, assigned total, record-specific FX and status; original invoice foreign key. |
| `CREFUNDS` | `CREF_ID`, total, assigned total, rate and base amounts. |
| `CN_FINLINKS` | Composite key `(CN_ID, CREF_ID)`, `LINK_SUM`; refund allocation. |
| `CURR`, `EXCHRATES` | Currency catalogue and directed currency pair/rate; posted documents retain separate applied rates. |
| `CLIENTS`, `AIT$COMPANY` | Client and company configuration, numbering counters and base currency; inspect actual counter semantics before mapping. |

Source posted monetary amounts are generally NUMERIC(18,2); job quantities, prices, rates and tax/discount percentages use NUMERIC(16,4). Many base-currency totals are computed persisted columns defined as `CONVERT(numeric(18,2), amount * stored_rate)`. Retain extracted values and document rate direction, not merely the current rate table. `CINVOICES` has a unique constraint on `(CINV_NUMB, CLIENT_ID)`; preserve distinct internal, global and formatted identifiers rather than assuming a single counter. Do not copy SQL Server stored procedures wholesale; reimplement validated domain semantics in Rust.

### 5.4 WordLedger multi-currency and FX acceptance fixtures (MVP)

| Test | Scenario and required result |
|---|---|
| FIN-FX-T01 | USD 1,000 invoice at 0.92 EUR/USD, USD 1,000 payment at 0.95: invoice EUR 920, receipt EUR 950, realized gain EUR 30, native outstanding zero. Show separately in GUI and authorized export. |
| FIN-FX-T02 | Same invoice, payment at 0.90: receipt EUR 900, realized loss EUR 20, invoice settled. No FX difference when rates equal, apart from reconciled rounding. |
| FIN-FX-T03 | USD 400 payment at 0.95 against USD 1,000 invoice at 0.92: historical allocated EUR 368, settlement EUR 380, gain EUR 12, USD 600 outstanding; subsequent USD 600 payment at 0.90 yields historical EUR 552, receipt EUR 540, loss EUR 12, net zero and fully settled. |
| FIN-FX-T04 | USD 1,000 payment at 0.95 allocated USD 600 to invoice A at 0.92 and USD 400 to invoice B at 0.96: gains/losses EUR +18 and -4, net +14, allocated base receipt EUR 950, no duplicate recognition. |
| FIN-FX-T05 | Verify rounding residuals for multiple partial allocations, unallocated advances, non-cash settlement, allocation correction/reversal, and later catalogue-rate change; exact reconciliation and no double counting or mutation of original document snapshot. |
| FIN-FX-T06 | Import historical invoice/payment and links with independent rates; calculate traceable legacy FX difference where supported, flag missing/conflicting evidence; verify backup/restore, reporting totals and authorized export. No fabricated zero, no change to imported posted amounts. |


| FIN-FX-T07 | Cumulative residual: USD 1.00 with posted EUR 0.92, allocations USD 0.33, 0.33, 0.34 yield EUR 0.30, 0.31, 0.31; partial sums and remaining values reconcile, earlier allocations unchanged on append. Repeat independently for all four document/movement sides and non-two-decimal currencies. |
| FIN-FX-T08 | Reverse/correct middle allocation of T07, verify atomic recalculation and audited conguagli, exact remaining native/base values and preserved prior history; no duplicate realization. |
| FIN-FX-T09 | At scale two, +1.005 → +1.01 and -1.005 → -1.01; verify exact tie handling, signed reversals and arithmetic overflow rejection. |
| FIN-FX-T10 | USD 1,000 refundable credit with historical EUR 920, gross refund EUR 900 at 0.90: realized gain EUR 20. No change to original invoice/credit totals. |
| FIN-FX-T11 | Same refundable credit, gross refund EUR 950 at 0.95: realized loss EUR 30. |
| FIN-FX-T12 | USD 400 credit against USD 1,000 invoice with USD 700 previously paid: USD 300 reduces unpaid principal and USD 100 is refundable; no FX on reduction. At historical 0.92, refund USD 40 at 0.90 yields EUR +0.80 and USD 60 at 0.95 yields EUR -1.80. Test one refund linked to multiple eligible credits and reconcile each side. |
| FIN-FX-T13 | USD 1,000 invoice at 0.92, GBP 800 receipt at 1.1875, agreed full settlement USD 1,000: EUR 920 historical, EUR 950 receipt, implied 1.25 USD/GBP, EUR +30 realized, no native outstanding. Repeat with cross-currency refund and partial settlement. |
| FIN-FX-T14 | GBP 800 receipt at 1.1875 allocated GBP 400 each to USD 500 invoice at 0.92 and EUR 480 invoice: allocated EUR 475 each, realized EUR +15 and -5, net +10; reject over-allocation in either currency and cross-client links. |
| FIN-FX-T15 | EUR 920 historical invoice, EUR 950 gross receipt, EUR 5 fee: EUR +30 FX, EUR 5 cost and EUR 945 net receipt. Net-only legacy receipt with unknown split remains explicitly incomplete; no invented gross or fee. |
| FIN-FX-T16 | Open USD 1,000 invoice at 0.92, valuation 0.98: historical EUR 920, current EUR 980, potential gain EUR 60, no realized FX or change to turnover. Refundable USD 100 credit at 0.92 valued at 0.98 gives potential loss EUR 6. |
| FIN-FX-T17 | USD 400 paid at 0.95 against USD 1,000 invoice at 0.92, valuation at 0.98: realized +12, residual historical EUR 552, current EUR 588, potential +36. Subsequent full settlement removes potential FX; a historical as-of view uses the residual then outstanding. |
| FIN-FX-T18 | Missing dated valuation rate: unavailable exposure, aggregate coverage flagged; no implicit zero or invented rate. |
| FIN-FX-T19 | Catalogue rate update changes only the relevant potential valuation; prior invoices, credits, payments, refunds, allocations and realized FX remain unchanged. Export valuation date and rates. |
| FIN-FX-T20 | USD 1,000 invoice at 0.92, paid at 0.95, integral credit at historical rate, refunded at 0.90: net turnover EUR 0, gross receipt EUR 950, refund EUR 900, payment FX +30, refund FX +20, net FX +50; no outstanding receivable/refundable credit, no double count. |

Property tests must cover monotonic cumulative allocation, exact conservation of posted native/base amounts at every partial/full settlement, independent currency scales, deterministic ordering, signed corrections, cross-currency over-allocation, no realized FX on unallocated/non-cash amounts, immutability under catalogue updates and reproducible as-of valuation. Compare compatibility fixtures separately from new WordLedger-specific behavior.

## 6. Folders and documents (MVP)

FILE-01: Configurable Business root, client/prospect/project and independent job folders. Default project/job subfolders Incoming, Work, Outgoing; client subfolders Prices, Quotes, Invoices, Credit notes, Payments, Refunds, Projects and Jobs; Business-root Expenses and Knowledgebase folders. This layout is an illustrative, customizable default, not a mandatory physical structure. Customize folder templates and naming; stable internal IDs remain independent of user-visible paths. Create folders idempotently on demand or configured creation. Navigate related folders; open in system file manager and open documents with the OS default application. Associate files by drag/drop (copy into managed storage by default), explicit move or explicit external link. Support adoption of existing folders without mandatory relocation and explicit rename of folders. Keep file manager scope limited to relevant local files; no FTP.

FILE-02: Relative managed paths, Unicode and Windows-compatible names, case-fold collision detection, traversal/symlink escape protection, documented max-path handling, no overwrite without explicit safe resolution. Detect missing or external changes; checksum archival artifacts and verify on copy. Safe folder relocation and bulk rename with dry-run, operation journal, recoverable staging and rollback/reconciliation on interruption. DB and filesystem transactions are not atomic together: use durable intent and recovery state. Never delete originals during migration/relocation before verification and explicit authorization. External links distinguished from managed files and excluded or explicitly included in backup inventory.

FILE-03: Distinguish managed files under the Business root (included in backup and migration inventories) from linked files/folders outside managed storage (references preserved, content included only by explicit selection). Adopt existing folders without mandatory copying or relocation; classify paths outside the Business root as linked unless the managed root/location is explicitly configured or relocated under FILE-02. Allow configurable names and user-requested renaming with stable record associations, collision checks and recoverable changes. Never overwrite an existing file without explicit conflict resolution. A request to remove an external reference is not a request to delete the external original. File deletion requires confirmation and uses the OS trash/recycle bin where supported; if unavailable, disclose the consequence before permanent deletion. Finalized financial PDFs and their generation snapshots are immutable managed artifacts; generic file operations cannot overwrite or delete them.

FILE-04: Reconcile external changes non-destructively: identify newly discovered, modified, missing and possibly renamed/moved files, using filesystem observation and/or rescan. Do not treat a missing file as an intentional deletion; retain the association and provide missing-file status, relink/recovery and explicit reconciliation. Treat uncertain move/rename matches as suggestions rather than silently merging or reassigning records. A changed archived artifact is an integrity incident, not a new authorized version; retain the expected hash and offer recovery. Scanning must respect managed roots, authorized links, Flatpak permissions and path-safety checks. Do not index attachment contents in MVP.

## 7. Advanced document templating (MVP)

**Approved design:** Rust owns authoritative business facts and calculations. Typst owns presentation. All TPL-01–20 requirements are MVP. The compiler runs offline in an internal worker, not a cloud service. The template format remains ordinary Typst source plus a documented JSON data contract and portable assets, with no proprietary template language, office suite dependency or full WYSIWYG designer. RTF is legacy input/archive only. Editable ODT/DOCX output is outside MVP.

### 7.1 Engine and backend integration

TPL-01: Use native Typst (`.typ`) and versioned JSON business snapshots. Pin mutually compatible open-source Rust crates `typst`, `typst-pdf` and `typst-render` (and `typst-syntax` where needed). Pin the complete dependency graph and compiler configuration; support ordinary independent Typst CLI compilation of exported source bundles. The internal worker is the chosen host, not a bundled general-purpose CLI compiler or a compiler embedded in the GUI process. Exact versions and APIs are selected and validated during the build spike. Typst is an open text-based typesetting language, not an ISO-standard office document format; preserve PDF and JSON for independent long-term readability.

TPL-02: Implement a dedicated internal rendering worker executable. GUI, CLI and MCP call the typed backend API; the authorized document service assembles immutable input, chooses template/locale/format, supervises the worker, validates the response, and owns persistent publication. The worker receives only approved source, snapshot, assets, fonts, explicit rendering options and an opaque request ID; it returns bounded diagnostics, page previews or PDF bytes. Do not pass database paths, raw SQL, credentials, policy state or arbitrary host paths. Use a private, versioned, bounded parent-child protocol (framing and transport to be selected), not an MCP server, listener or public command interface. Validate message versions, sizes and output types; reject malformed data and mismatched versions. Start/reuse/terminate workers without blocking the GUI thread. Headless rendering requires no graphical environment or GPU. Package and update the worker with all three user-facing binaries. The same document service and worker contract move behind the Option B service in the first security release (§10.8); clients cannot start a privileged worker or bypass application authorization.

```text
GUI / CLI / MCP -> Backend API -> authorized Rust document service
                                     | immutable JSON + template + assets
                                     v
                              supervised render worker
                              Typst World / paged layout
                                     | PDF / preview / diagnostics
                                     v
                              validation + archival publication
```

### 7.2 Portable templates and data contracts

TPL-03: Templates are ordinary directories of standard Typst files, a WordLedger `template.json` manifest, optional local modules, parameter definitions, licensed fonts, assets and synthetic examples. Catalog imports/exports as ZIP with manifest and integrity checks; validate paths, duplicate names, traversal, links, file sizes and schema before staging and activation. Require stable template ID, immutable version ID, compatible document schema version, document type, localized name, entrypoint, supported languages and paper defaults. Paths are relative to the template root. No mandatory proprietary template editor or binary format. Example (illustrative, not finalized schema):

```text
invoice-standard/
  template.json
  main.typ
  styles.typ
  assets/logo.svg
  fonts/Inter-Regular.ttf
  fonts/Inter-Bold.ttf
  samples/invoice-it.json
  samples/invoice-en.json
```

```json
{
  "id": "invoice-standard",
  "version": "1.0.0",
  "name": {"it": "Fattura standard", "en": "Standard invoice"},
  "document_type": "invoice",
  "schema_version": 1,
  "entrypoint": "main.typ",
  "languages": ["it", "en"],
  "paper": "a4"
}
```

TPL-04: Define versioned, documented JSON schemas per document type; typed Rust DTOs, stable keys, explicit optional fields, units, currency codes, ISO dates and documented migration/compatibility rules. Provide canonical financial decimal strings plus locale-formatted display strings generated by Rust; never represent money, rates or quantities with binary floating-point JSON numbers. Include only needed data, but all facts necessary to reproduce the selected document: issuer/client snapshot, document ID/number/date, references, line items, applicable adjustments/taxes, exchange facts, totals, applicable terms, labels and explicit document locale. The schema and variable reference are generated or checked against the same DTOs and fixtures. No SQL, mutable entities, arbitrary file reads or secrets. Illustrative abbreviated invoice fragment:

```json
{
  "schema_version": 1,
  "document_type": "invoice",
  "locale": "it-IT",
  "number": "2026-0042",
  "issue_date": "2026-12-02",
  "currency": "EUR",
  "items": [{"description": "Traduzione EN-IT", "quantity": "2500", "unit": "words", "unit_price": "0.12", "amount": "300.00", "amount_display": "300,00 €"}],
  "totals": {"net": "300.00", "tax": "66.00", "gross": "366.00", "gross_display": "366,00 €"}
}
```

TPL-05: Domain/application services calculate and validate all money, taxes, discounts, FX, rounding, numbering and totals before rendering; template logic must not determine authoritative accounting values or change records. Typst handles typography, conditional sections, repeated rows, grouping, layout, pagination and display of supplied values. Support empty-table suppression, date/number/address display, declared global presentation variables and repeated headers. A custom template can misrepresent correct input; preview approval and golden-data checks are necessary, and rendered text is not the accounting source of truth. User-defined business fields remain future; preserve their legacy values/placeholders.

TPL-06: Provide a catalog with multiple templates per type: price list, quotation, project confirmation, job confirmation, invoice, credit note, payment summary, refund summary and client account statement. Resolve explicit document choice > client default > global default, restricted to compatible type/schema/locale; make selection visible and report incompatible or missing templates. Built-in operational account summaries and a dedicated printable client-account-statement template are mandatory MVP deliverables (§9). Custom report authoring remains future (§11).

TPL-07: Ship ready-to-use Italian and English templates and synthetic sample snapshots for all required types. Italian is primary, A4 default; document language is independent from interface language and can be overridden per document (§3.1). Test localized dates/amounts, accents, long addresses, multiple currencies and font coverage. No locale-based alteration of accounting values or automatic application of jurisdiction-specific fiscal rules.

### 7.3 Editing and preview

TPL-08: Provide a deliberately simple graphical customization mode for explicitly declared typed template parameters: logo, accent color, font from allowed choices, page margins, headers/footers, standard text and optional section visibility. Validate types/ranges and show preview; reset to defaults and save as a new draft/version. Customization edits parameter data, not arbitrary Typst source. Do not infer styling controls by reverse-engineering source. A custom template with no parameter declarations remains editable in advanced mode. No drag-and-drop page designer or full WYSIWYG desktop publishing.

TPL-09: Provide an advanced integrated Typst text-source editor with syntax highlighting, file navigation for template-local source/assets, editable drafts, save/validate and preview; allow editing with an external editor and explicit reload/revalidation. Prevent path escape, conflicting external edits and overwriting immutable published versions. No full language-server/IDE feature set required. Promote validated drafts to immutable version; keep existing historical documents unaffected.

TPL-10: Provide searchable document-type/schema-specific variable reference, sample values, canonical/display distinctions, optionality and compatible locales. Show compiler warnings/errors with source file, line/column and meaningful messages when available. Diagnostics must be sanitized and not disclose unrelated host paths, secrets or business data in logs. Provide clear errors for unavailable assets/packages/fonts and incompatible schema versions. Use synthetic data by default; preview real selected records only with authorization.

TPL-11: Preview and final export use the same pinned compiler, template revision, snapshot, font/package resolution, page configuration and paginated layout; render pages to raster images with `typst-render` on CPU, export PDF with `typst-pdf`. Provide multipage navigation, zoom, debounced asynchronous compilation, cancellation, bounded page/image caches keyed by all relevant inputs, and lazy page rendering. Ignore stale responses after changes; preserve last valid preview with clear stale/error indicator. Do not require hardware acceleration for document generation or a separate PDF rendering engine solely for Typst previews. Preview must not allocate a final document number or issue a financial document. Validate representative multi-page documents and compare preview layout to final PDF. Opening historical PDFs uses the stored output, not regeneration.

### 7.4 Output, preservation and issuance

TPL-12: Support ordinary PDF for drafts/general documents and default PDF/A-2u for newly finalized financial documents. Use the compiler's explicit standard selection; do not silently downgrade an archival export after an error. Verify PDF/A claims independently using a standards validator (veraPDF candidate), with conformance profile, tool version and result recorded. Built-in templates and representative custom fixtures must pass independent validation before release. Provide an offline per-output validation workflow. Distinguish independently passed, failed and unverified/unavailable states and never label an unverified or failed artifact as independently validated PDF/A. A compilation failure blocks issuance. A failed PDF/A check or unavailable validator blocks issuance as verified PDF/A; the user may correct/retry, or explicitly select ordinary PDF for the specific document and generate a valid ordinary-PDF output. Record the actual format, validation status and explicit choice with issuance provenance. No silent downgrade, automatic override or false PDF/A claim. Apply the same explicit-choice rule to an intentional ordinary-PDF issuance. The existing GUI review and CLI sensitive-operation confirmation paths may carry this choice; MCP cannot issue financial documents or authorize an override. Exact runtime validator packaging and integration remain technical validation items; the ordinary-PDF alternative is owner-approved. PDF/A-2u remains the default. PDF/A-2u alone is not a guarantee of PDF/UA accessibility, tax compliance, electronic-invoice transmission, digital signatures or legally compliant preservation. FatturaPA XML generation, SDI transmission/reception and legally compliant digital preservation are excluded from product scope (EXCL-FISCAL). PNG is an internal preview format; ODT/DOCX/HTML output is not required in MVP.

TPL-13: Preserve every issued document's original PDF bytes and immutable generation snapshot: versioned JSON, resolved parameters, template sources/version, exact assets/fonts/packages (subject to licenses), hashes, compiler/build version and settings, locale, explicit date/time inputs, archival standard and validation result. Internally deduplicate immutable blobs by verified hash, but self-contained exports include the necessary dependencies or explicitly record licensing restrictions and independently obtainable replacements. Retain all referenced versions even if template or client is edited/deleted. Open the archived original; regeneration creates a distinct rendition with new provenance and never replaces an issued original. Correct financial records only through approved FIN workflow. Independent reconstruction is required; byte-identical regeneration with another compiler is not promised. Example logical archive:

```text
invoice-2026-0042/
  document.pdf
  data.json
  manifest.json
  template/main.typ
  template/styles.typ
  assets/
  fonts/
  packages/
  validation.json
```

TPL-14: Template versioning, safe import/export, draft cloning, rollback by selecting a prior version and validation before activation. Built-in originals cannot be overwritten by template updates. Record source/provenance, content hashes, parameter schema and change metadata. Maintain dependency references and prevent garbage collection of historical source/assets. Include versions, manifests, snapshots, validation reports and actual PDFs in the portable business backup (§8); recovery is not dependent on the GUI or original compiler service.

### 7.5 Restricted compilation and portability

TPL-15: Treat all templates, packages and imported assets as untrusted. Implement a restricted `typst::World` backed only by an allowlisted immutable resource bundle with explicit file/font/package IDs. Deny path traversal, absolute paths, symlink/reparse point escapes, arbitrary filesystem discovery, DB access, environment secrets, network downloads, arbitrary shell execution and WebAssembly plugins (including indirect imports) in MVP. Validate/sanitize package and asset entrypoints, enforce file/asset/image/page/request/response/cache limits, wall-clock deadlines and memory/CPU budgets; kill/reap unresponsive workers and clean private staging on cancellation/crash. No data or privileged handles in inherited environment or command arguments. The restricted compiler world is a compiler-level boundary; separate process lifetime isolation is not by itself an OS security sandbox. Document this limit and test denied accesses. Future Option B must run the worker with a reduced OS identity/sandbox, denied access to service-owned databases, keys and unrelated documents; never run untrusted template code with unrestricted service privileges. Exact cross-platform resource limit mechanisms and stronger sandbox design must be verified.

TPL-16: Pin compiler crates, source schemas, local packages and font versions/checksums. Bundle only redistributable fonts/assets and offline approved Typst packages; prohibit automatic resolution/downloads and unintended host-font fallback for reproducible documents. Record font embedding rights and license files. Use explicitly resolved fonts and snapshot-controlled time/locale where compilation can depend on them. Validate missing glyph handling, Windows/Flatpak packaging, compiler upgrades and offline rendering. Ensure an ordinary compatible Typst compiler can reconstruct the source bundle without WordLedger; do not embed proprietary functions that prevent independent compilation. Retain original PDF regardless of tool availability or future changes.

TPL-17: Preserve every original legacy RTF template and generated document. Inventory variable usage and map supported placeholders, scan loops, IF/ELSIF/ELSE/IIF, fnum, dates, SUM/CTN, locale, formatting and custom variables to Typst plus snapshot schema. Provide assisted migration for actual active templates: inspect, map, recreate/convert, preview and compare against representative legacy documents; identify unsupported features and preserve raw source and custom-field payloads. Automatic lossless conversion of arbitrary RTF is not promised. Required active templates must be recreated or explicitly approved for replacement. No native RTF generation or integrated mail sending.

TPL-18: Open/print completed PDF via operating-system viewer and printing facilities (portal on Flatpak as appropriate). Report unavailable handlers/printers and allow PDF export. Preserve stored PDF on opening/printing. No full integrated PDF viewer or print engine required; the built-in Typst preview is for source/template output and document preparation.

TPL-19: Export standalone source/data bundles with documented schema, asset/package/font manifest, compatible compiler version, compilation instructions and checksums; include actual PDF where issued. Verify independent offline CLI compilation and PDF access without WordLedger on both target platforms, using permitted font assets and explicit dependency setup. Preserve original bytes for historical records even where an external resource cannot legally be redistributed; disclose any reconstruction limitation rather than claiming a complete bundle.

TPL-20: Separate preview, draft save, issue/finalization, regeneration and printing. The authorized backend, not the worker, controls eligibility, atomic numbering and document state. Use immutable input revision, idempotency key, private staging, durable operation journal, verified output and recoverable publication to coordinate the DB and filesystem; they are not one atomic transaction. Revalidate business revision and authorization at final publication/commit, handle cancellation/revocation and prevent duplicate financial issuance or overwriting archived bytes. Define the numbering reservation/recovery procedure consistently with FIN-01–02; failed rendering leaves a recoverable draft or explicitly tracked reservation, never a silently issued document with missing output. Preserve prior valid artifacts on failure and reconcile all intermediate states at restart. Protect generated real-data previews, staging and caches with local filesystem protections; exclude them from unnecessary logs and clean them on expiry. Document generation is capability-gated through §10 and does not add a direct rendering-worker privilege path.

### 7.6 Template acceptance tests (MVP)

Run automated contract, golden-data, security and fault-injection tests on native Linux and native Windows CI; exercise Windows cross-build and GUI preview with Wine in the existing Ubuntu container; perform native Windows desktop acceptance only at the final physical MVP gate (§12). Use synthetic or sanitized fixtures. Record compiler, fonts, validator, platform and template revision with evidence. No automatic equivalence between visual preview and verified accounting data.

| ID | Coverage and expected result |
|---|---|
| TPL-T01 | Build/package the internal worker and all pinned Typst crates on Linux, MSVC cross-build and native Windows; worker works offline/headless and fails closed on incompatible protocol. |
| TPL-T02 | Import/export a portable template, reject unsafe paths/links/duplicates and invalid schemas, compile its exported bundle with an independent compatible Typst CLI. |
| TPL-T03 | Generate every required document type in Italian and English, independently of UI language; test global/client/document selection and incompatible templates. |
| TPL-T04 | Verify exact decimals, taxes, rounding, FX, numbering and localized display against domain fixtures, including conditional rows and long descriptions. |
| TPL-T05 | Change basic parameters without rewriting Typst source; reset, validate and publish a new version while retaining old ones. |
| TPL-T06 | Edit advanced source, show syntax errors/locations and variable reference, reload external edits safely; incompatible schema or missing fields/assets yields actionable diagnostics. |
| TPL-T07 | CPU previews for multi-page output: zoom, scrolling, page headers, cancellation, debounce, cache bounds and stale-result suppression; compare layout to exported PDF. |
| TPL-T08 | Generate PDF/A-2u for representative finalized financial fixtures; independently validate, persist report and reject silent downgrade/false conformance claims; simulate failed/unavailable validation and verify that explicit ordinary-PDF selection produces a recorded ordinary PDF, while compilation failure blocks issuance. |
| TPL-T09 | Change client, rates, locale, templates and compiler after issuance; archived PDF hash and frozen snapshot unchanged, regenerated rendition distinct. |
| TPL-T10 | Attempt prohibited local paths, traversal, symlinks, packages/network access, plugins and environment/DB reads; reject without unrelated data disclosure. |
| TPL-T11 | Trigger excessive runtime, memory/output, malformed protocol, crash and cancellation; enforce limits, reap worker, recover UI and preserve existing output. |
| TPL-T12 | Recreate required active legacy RTF templates, reconcile sample content and flag unmapped constructs; preserve originals and existing generated PDFs. |
| TPL-T13 | Restore complete archives across Windows/Linux; validate hashes, pinned dependencies and independent recovery with WordLedger absent. |
| TPL-T14 | Simulate failure/revocation at rendering, validation, numbering and publication boundaries; no unauthorized publication, duplicate issue or unrecoverable record/artifact divergence. |
| TPL-T15 | Open/print stored PDF through OS integration; verify offline operation, font licensing, Unicode coverage and clean installation. |
| TPL-T16 | Verify document actions use the backend capability boundary; Disabled/Read-only interfaces cannot issue documents or mutate templates; external authorized exports/preview follow §10 and the worker cannot change policy or business records. |

## 8. Migration and preservation (MVP)

MIG-01: Source discovery for TO3000 3D and the owner’s upgraded TO3000 5D SQL Server LocalDB/MDF and native BAK restoration using compatible source environment, and Advanced custom-query CSV exports. A BAK/MDF is not parsed as SQLite. Use read-only access to a verified source snapshot/clone (restore BAK to separate instance; avoid modifying originals), enumerate tables, columns, constraints and version metadata. CSV fallback supports explicit mapping, encoding, locale dates/decimals, nulls, stable IDs and linked records; explain coverage limits. Older version support via separately validated converter/export if desired, not guaranteed.

The supplied database is `TO30005D`, SQL Server 2022 Express 16.0.1000.6, compatibility level 120, `SQL_Latin1_General_CP1_CI_AS`. Inventories show 125 dbo tables, 1,190 columns, 111 SQL stored procedures, 168 SQL triggers and one scalar function. The DDL export (despite its 3D filename) includes 125 table definitions, 111 procedure definitions and one function, but no trigger definitions. Supplemental DB-04 Trigger.csv supplies all 168 trigger definitions across 98 parent tables, none disabled; reassembly of hex chunks in sequence and UTF-16LE decoding verified against the declared byte counts. DB-05 Application Version.csv records the AIT$VERSIONS tuple ID=-1, MAJOR=243, MINOR=0, CLIENT=135, ADMIN=53; treat as internal schema identification, not commercial product version. The supplied structural evidence is now sufficient to proceed to mapping; data-level coverage remains to validate. Preserve source numbering/audit evidence where available, including relevant financial triggers, without blindly porting trigger bodies. 5D is the primary migration target for the owner’s upgraded installation; exact 3D compatibility is separately unverified. Preserve source-specific IDs, typed values, computed fields, Unicode and case/collation semantics; inspect credential-bearing fields and redact/exclude secrets under existing policy. Do not execute the exported CREATE DATABASE or other legacy DDL against production.

MIG-02: Dry-run inventory, mapping report, import into new staging database and filesystem, preserve source IDs and original record payloads, trace original-to-new mappings. Reconcile clients/contacts/projects/jobs/quotes, prices, invoice lines, tax/discount, credits/payments/refunds, allocations, document numbers, base-currency totals, outstanding balances, independently stored invoice/payment/credit/refund rates and native/base allocations, derived realized FX and fee evidence where supported (FIN-06–11); preserve original values and flag incomplete cross-currency, fee or dated valuation evidence, and file hashes. Require explicit signoff of discrepancies before activation; idempotent retry or clean re-run, no silent truncation or deduplication. Preserve source file checksums and mapping/version manifest. Never mutate source or overwrite active profile by default.

MIG-03: Collect separate Business folder, templates, CAT schemes, AnyCount/CATCount notes/raw values, custom query/report `.PX15` files, custom field definitions and values, saved filters, knowledgebase, application settings and relevant external documents. Preserve deferred functionality as typed mapped values where known or losslessly archived opaque payloads with source identity and original type/encoding; no custom-field editor, query runner or CAT engine required. Restore/import must keep these payloads for future rehydration. Explicit exclusions are mail/FTP functionality and credentials; identify any skipped data and preserve non-secret business history. Never silently omit unmapped fields.

DATA-01: SQLite transactions, foreign keys enabled on every connection, `journal_mode=WAL` where supported, `synchronous=FULL`, bounded busy timeout and optimistic revisions. Use online Backup API or equivalent consistent snapshots, not copying a live main DB alone. Crash tests after acknowledged commit and uncommitted transaction; integrity and foreign-key checks on restore. Schema migrations versioned, transactional where feasible, with pre-migration verified backup, forward-only safe upgrade and rollback via restore; no destructive migration without plan. Detect newer incompatible schema and refuse writes. Test disk full, denied permissions, corrupted file, interrupted backup, concurrent interfaces and recovery of staged filesystem operations.

DATA-02: Portable archive format (versioned ZIP, optionally wrapped with age encryption), manifest, SQLite snapshot, schema and data dictionary, complete lossless relational exports (JSON and CSV with types/relationships), documents (original PDFs and immutable generation snapshots), templates/assets/fonts/packages and validation reports, original legacy payloads, relevant settings and SHA-256 checksums. Store consistent DB and file inventory at a known checkpoint; coordinate writes while snapshotting files or use immutable versions and a manifest. Include all tables and attachment references, not just sample exports. Secrets excluded; local CLI/MCP authorization settings must not be applied from portable business archives or overwritten by restore/import (see §10); archive encryption optional with documented key recovery and enabled by default for local and cloud-synchronized destinations; no vendor account required for local recovery. See §8.1–8.2. Export format and schema documentation sufficient for independent recovery. Portable archives verify manifest, hash, schema, counts and relationships; never trust paths from archives.

DATA-03: Automatic scheduled backups to configured local and cloud-synchronized directories when running or through documented CLI/OS scheduler, subject to CLI access mode and the backup command classification in §10; configurable retention and locations, manual backup, verification and restore drill into a non-active isolated recovery dataset. Notify failure, last verified timestamp, stale backups and low disk. Recommend off-device copies and 3-2-1 strategy; don't delete last verified copy on failure. Restore is exclusive, previewed, verified before activation and retains prior profile. Cross-platform restore Windows↔Linux mandatory. Archive testing includes Unicode, exact financial reconciliation, unknown deferred payloads, documents and templates. Database corruption recovery uses verified backups first, salvage on copies with explicit reconciliation. Audit writes, numbering, migration, recovery and financial correction without leaking sensitive contents to logs.

### 8.1 Local database protection (MVP) and deferred encryption (Future)

SEC-00 (MVP): The active database and its WAL/SHM are ordinary unencrypted SQLite. Use per-user filesystem permissions, local non-synchronized storage, limited temporary-file exposure, redacted logs and independent authorization for CLI/MCP. Recommend OS disk encryption (BitLocker/LUKS) as complementary protection. Clearly document that other processes with file access can read or change the database, and that GUI-only interface policy does not provide file encryption. Do not ship SQLCipher, database unlock, password or database-key management in MVP; do not expose nonfunctional controls. Keep the persistence connection factory, schema migration and verified backup/export paths suitable for future conversion. Archive encryption and archive identity recovery remain MVP (§8.2).

The following SEC-01–07 requirements are retained from the previously approved architecture as **future-release** requirements, not MVP release gates. Their design must be verified before implementation. Existing MVP databases must be safely convertible without loss of data or numbering.

SEC-01: Use SQLCipher Community Edition through `rusqlite` for transparent AES-256 at-rest database encryption. Pin and test a compatible SQLCipher build on Windows 11 and Linux/Flatpak; document its version, cipher compatibility settings, license and independent recovery procedure. Support standard SQLite databases when encryption is disabled. SQLite/SQLCipher is the planned embedded storage engine for that future release; no proprietary encryption format or database server is required.

SEC-02: Database encryption is optional and user-configurable. The GUI indicates whether the active dataset is encrypted and unlocked. Encryption protects database content at rest, including encrypted database pages in journal/WAL under the supported configuration; it is not authorization, protection against malware or an administrator with access to an unlocked session, or encryption of external documents. Avoid plaintext temporary data, logs and intermediate exports wherever practical; verify actual behavior on both platforms. Recommend BitLocker or LUKS for complementary protection of external documents and local temporary files.

SEC-03: Only a dedicated GUI settings workflow may enable/disable database encryption, change unlock method, rotate keys or change recovery configuration. Require explicit confirmation and a verified recovery path before any protection-changing operation. CLI, MCP, flags, environment variables, imports and restored business settings cannot change or bypass this policy. Restoring an encrypted archive does not silently alter the active profile's encryption or interface access policies.

SEC-04: Generate database keys with a cryptographically secure random generator. Support two GUI-configured unlock methods: (a) convenient unlocking through OS-protected key storage, using Windows DPAPI or Linux Secret Service where available; (b) master-password-required unlock, using a reviewed password-based key derivation and authenticated key-wrapping scheme. Never store the raw key or master password in ordinary configuration, CLI arguments, environment variables, logs, portable business archives or crash reports. If a secure OS key store is unavailable, offer password-based unlocking rather than plaintext fallback. Minimize secret lifetime in memory. Document limitations of OS credentials and same-user processes.

SEC-05: Provide an independently recoverable database key, protected by a master password, with a documented, versioned key-recovery procedure usable on another OS or installation. Key export must be an explicit GUI action to a separately selected destination; do not include secret keys in normal backups. Provide instructions for recovering a database with standard SQLCipher tools, including how to obtain the required key from its protected recovery material without depending on WordLedger. Test recovery from a clean machine before treating encryption setup as complete; warn that loss of all usable recovery material can make encrypted data irrecoverable. Do not equate the database recovery key with the separate archive encryption identity.

SEC-06: Encrypt/decrypt/rotate via exclusive, crash-recoverable maintenance operations. Create a verified backup and staged target, preserve the original until the new database opens and passes integrity, foreign-key, count and financial reconciliation checks; activate only after successful verification and retain a clearly identified rollback path. Never overwrite the only valid copy, or invalidate the only key capable of opening retained backups. Handle power loss, disk full, bad password and interruption; no silent downgrade to unencrypted mode. Warn about residual plaintext copies and SSD/filesystem secure-deletion limitations when transitioning an existing unencrypted profile.

SEC-07: Both CLI and MCP must satisfy their independently configured access mode (ACCESS-01–07) **and** the database unlock state. An encrypted locked profile exposes no business reads, writes, plaintext exports or business-data backups requiring access to decrypted contents. No interface may accept a raw secret on the command line or remotely bypass GUI-controlled protection. Recheck authorization and unlock state at the trusted boundary, revoke sessions or drain/abort operations safely on lock, and fail closed on missing key/policy. The protected local service specified in §10.8 shall own unlocked database sessions and key material; clients must never receive the raw database key. The precise platform authentication and packaging mechanisms require validation before the security release. No requirement to make ordinary SQLite/SQLCipher files inaccessible to an authorized OS administrator who possesses the necessary key.

### 8.2 Local and cloud-folder backup (approved, MVP)

BAK-01: Support multiple simultaneous independently configured destinations, including local disks, external drives and synchronized folders. Maintain a local verified staging snapshot, then publish the same immutable archive to each enabled destination. One destination failing must not invalidate successful copies or silently reduce protection. Provide an explicit manual backup operation and per-destination status.

BAK-02: Support a user-selected OneDrive-synchronized directory as a backup destination through the installed provider's filesystem synchronization client. No OneDrive API, OAuth or provider credentials are required by WordLedger for MVP.

BAK-03: Support a user-selected Dropbox-synchronized directory using the same filesystem adapter and publication procedure. No Dropbox API integration is required by WordLedger for MVP.

BAK-04: Generic filesystem destinations shall support other provider-managed synchronized directories (e.g. Nextcloud, Google Drive, Syncthing), subject to real filesystem access and compatible provider software. The active database, WAL/SHM and maintenance working files must stay on a suitable local non-synchronized filesystem. Do not directly synchronize the live database, treat a cloud folder as a multi-user database, or treat a backup destination as a live workspace. Validate paths and avoid destinations inside the active data directory or paths that cause recursive archive inclusion. Linux Flatpak uses explicit permissions/portals; provider installation and actual sync are outside WordLedger.

BAK-05: Automatic scheduled backups enabled by default after destination/key setup, with a configurable schedule defaulting to every 24 hours, manual trigger, last success, missed-run indication and retry. If the application was closed and no authorized external scheduler completed the due backup, attempt the overdue backup at next startup when legitimate access is available. In-app scheduling runs when the application is running and database access is available; an external scheduler may invoke the supported backup CLI command only when its configured mode allows it (and unlock state allows it in a future encrypted release). Never bypass interface restrictions. Future encrypted profiles must not silently persist an unlock secret to enable unattended backups. If unavailable, report the backup as missed and retry after legitimate access is restored. Schedule, destinations and retention are GUI-managed settings, not writable through CLI/MCP; read-only CLI external backup remains permitted under §10.

BAK-06: Use a documented ZIP container with a SHA-256 manifest and optional age encryption through the native Rust `age` library. Encrypt the entire archive locally before publishing when enabled, including DB snapshot, relational exports, documents and templates. Use interoperable age recipient-based encryption as preferred for automation (public key available to backup process; private identity stored separately); support passphrase-based archives when practical, with secure handling and no unattended plaintext secret. Local and cloud-destination encryption enabled by default; disabling it requires a clear confidentiality warning and explicit GUI choice. Never silently write plaintext while an encryption key/recipient is unavailable. In a future SQLCipher release, when an encrypted database is included in an unencrypted backup, explicitly warn that exports and other files can expose plaintext; never silently downgrade an encrypted archive on error. Keep private age identities/passphrases separate from archives and any future database keys, document independent key custody/recovery, and test recovery using `age` or `rage` plus standard archive/SQLite tools. MVP archives contain standard SQLite snapshots; the backup manifest identifies the inner database format without disclosing secrets. Future SQLCipher release must define whether encrypted DB snapshots retain SQLCipher encryption or use standard SQLite inside the encrypted archive; either choice must preserve independent recoverability and minimize plaintext staging exposure. Age recipient encryption alone does not establish sender identity; hashes detect corruption, not an attacker replacing an entire unencrypted archive.

BAK-07: Configurable retention with independent destination health checks; default 14 daily, 8 weekly and 12 monthly backup copies (overlapping retention classes may share a verified archive). Never delete the last verified usable backup, or prune successful backups merely because a new archive failed. Retention must not rely on provider file-version history as the only historical copy; warn that provider-synchronized deletion may propagate. Keep an independent off-device copy and support restore drills consistent with DATA-03.

BAK-08: Expose per-destination status: pending, locally published/verified, failed, and remote verified only when independent evidence exists. Filesystem publication is **not proof of cloud upload or remote availability**; without direct provider verification report remote status as unknown. Report errors (e.g. missing path, access denied, disk full, sync folder unavailable, database busy or inaccessible), last local verification and stale backups (default warning after 48 hours without a locally verified successful backup; show per-destination status); support manual retry and user-facing diagnostic information without secrets. Do not require direct provider API for MVP.

BAK-09: Obtain a consistent database snapshot via SQLite Backup API or tested equivalent (SQLCipher compatibility in a future release); coordinate documents and snapshots as in DATA-02. Create unique timestamped archives (e.g. `WordLedger-2026-11-26-090000.zip.age`), stage locally, finish and verify before publication, then copy to a temporary file in the destination and atomically rename where supported. Verify copied bytes; never overwrite a previously verified archive by default. Recover or clean interrupted staging safely; partial artifacts are not valid backups. For recipient-only encrypted backups, verify source archive and ciphertext copy integrity without requiring the private key online; periodically perform a full independent decrypt/restore drill with the private identity. Do not claim a successful restore test when only ciphertext checks have been performed.

BAK-10: Independent recovery without WordLedger: document age/rage decryption, ZIP extraction, manifest/hash validation, standard SQLite access (SQLCipher access for future encrypted profiles), schema/data dictionary, JSON/CSV reconstruction and restoration of documents/templates. Archive keys and future database keys (when the inner DB is encrypted) must be independently available. Verify Windows-to-Linux and Linux-to-Windows restore from a clean machine; no provider login needed once a complete archive is locally available. A restore never grants CLI/MCP permissions, applies secret settings or silently replaces a valid working profile.

BAK-11: First-run backup onboarding guides the user through selecting at least one destination and setting up a separately recoverable age identity/passphrase as applicable. Permit deferral of setup; show a persistent actionable warning until at least one backup is verified. Do not treat a missing destination or encryption setup as permission to write an unencrypted archive. Support a manual verification/recovery drill and distinguish archive integrity checks from successful decrypt/restore verification.

BAK-12: Require a verified pre-operation backup of any existing active business dataset before migration or restore that may replace or change it (also retain DATA-01 pre-schema-migration protection). If the backup cannot be created or verified, block the potentially destructive operation and report the reason. A first import into an empty/nonexistent dataset has no existing active data to back up; source originals must still remain intact and checksummed. Keep the prior verified backup and source until successful reconciliation. All defaults are configurable in the GUI subject to the existing mandatory recovery and last-copy safeguards.

### 8.3 Database protection and backup acceptance tests

SEC-T00 and BAK-T01–11 are MVP release gates. SEC-T01–06 are preserved for the future SQLCipher release only.

| ID | Scenario | Required result |
|---|---|---|
| SEC-T00 | Open MVP database on both OSes with standard SQLite tools; inspect permissions and UI | Unencrypted standard SQLite; no misleading encryption controls; per-user data location; interface policies still enforced. |
| SEC-T01 | Create encrypted and unencrypted profiles on both OSes | Correct engine mode; encrypted DB cannot be read with ordinary SQLite or wrong SQLCipher key; no business plaintext in inspected journal/WAL/log artifacts under supported configuration. |
| SEC-T02 | OS-key and password unlock, unavailable key store, wrong password | Legitimate access works; fail closed, no plaintext fallback or leaked secrets. |
| SEC-T03 | Recover on a fresh machine with documented protected key and standard tools | Full data access and reconciled totals without the original OS account or WordLedger. |
| SEC-T04 | Enable/disable/rotate encryption; simulate crash or disk-full during each stage | At least one verified recoverable original/target remains, key availability preserved, no partial activation. |
| SEC-T05 | All nine CLI/MCP combinations with locked/unlocked profile; lock during active requests | Access and unlock checks both enforced; no unauthorized commit or secret bypass. |
| SEC-T06 | Attempt encryption/policy changes from CLI, MCP, imports and restored settings | Denied; GUI-only settings remain unchanged. |
| BAK-T01 | Scheduled and manual backup to local, OneDrive and Dropbox directories | Complete uniquely named archive with matching checksums at every available destination; independent status. |
| BAK-T02 | Provider offline, permission denied, partial copy, disk full or process termination | No corrupt archive accepted, no last verified copy removed, retry/error visible. |
| BAK-T03 | Encrypted archive (recipient and supported passphrase modes) | Independent age/rage decryption and hash verification; wrong identity fails; no plaintext archive published when encryption enabled. |
| BAK-T04 | Backup of active DB with concurrent permitted operations and changing documents | Snapshot and document inventory consistent at defined checkpoint; exact financial reconciliation. |
| BAK-T05 | Restore encrypted and unencrypted archives across operating systems | Records, documents and deferred payloads recovered; original profile retained; no implicit interface permission grants. |
| BAK-T06 | Retention and failed backup, sync folder unavailable or upload status unknown | Last verified copy protected; remote upload not falsely reported. |
| BAK-T07 | External scheduled backup while CLI disabled or database unavailable | No permission bypass; missed backup reported and legitimate retry possible. In-app GUI scheduler remains independent of CLI mode. |
| BAK-T08 | Recovery with only archive, separately held keys and documented standard tools | Data readable without WordLedger or cloud account; tampered/truncated archives rejected or reported. |
| BAK-T09 | Fresh installation, defer onboarding, configure first destination and key, create first backup | Default 24-hour schedule and encryption for local/cloud; persistent warning until verified backup; no plaintext fallback. |
| BAK-T10 | Miss scheduled run with application closed; advance test clock beyond 48 hours; populate 14/8/12 retention classes | Overdue backup runs on next authorized startup; stale warning and per-destination status; retention preserves required history and last verified copy. |
| BAK-T11 | Attempt migration/restore of existing active data with failed pre-operation backup | Destructive activation blocked; verified prior data retained; first import without existing active data preserves source originals. |

## 9. Other documented capabilities (MVP)

The owner approved the following concrete MVP baseline. These requirements constrain the depth of ancillary features; full custom reporting, attachment-content search, external calendar/task synchronization and other deferred subsystems remain outside MVP.

| ID | Minimum deliverable |
|---|---|
| OTHER-01/02 | Prospects, conversion, client marketing history and follow-up notes/reminders |
| OTHER-03/04/05 | Service hierarchy, general/client pricing, volume units and unit ratios (see §4) |
| OTHER-06/07/08/09 | Saved combinable compound filters, global search across structured records, notes, Work Notes and knowledgebase article text; grouping and persistent grid layout (see §3); no attachment-content indexing/search in MVP |
| OTHER-10/11 | Independent open record state, context jumps, user-defined flags and special statuses with configurable name and color; custom statuses do not redefine structural domain/financial states |
| OTHER-12 | Predefined operational dashboard widgets (due jobs, overdue/unpaid invoices, projects, approved FX summaries); configurable visibility and ordering, built-in summaries, no free-form dashboard/report designer |
| OTHER-13 | Local knowledgebase with hierarchical categories and standard Markdown articles stored under the Business root, attachments, search/indexing of article text and safe external-editor access/reconciliation; preserve existing formatting/content on migration |
| OTHER-14 | Native time tracking: start/pause/resume/stop, persisted sessions and totals per job, recovery after normal exit or crash, manual corrections with audit, explicit confirmation before applying recorded duration to billable quantity; no ExactSpent dependency or automatic invoicing |
| OTHER-15 | Reusable CSV and XLSX import scenarios, field mapping, encoding and data formats; preview, insert/update rules, duplicate handling and error report; catalog legacy TXT/DBF/XML for preservation/compatibility assessment, not mandatory new native import formats |
| OTHER-16 | Context-sensitive help and guided creation flows for client, contact, service, quote, job and invoice |
| OTHER-17 | Internal client/project/job calendar with day/week/month and timeline views; status filters, local deadline reminders (in-app and desktop notifications) and open-record navigation; Google sync deferred |
| OTHER-18 | User-facing structured exports in CSV, JSON and XLSX, preserving applicable filters, data types, currency/locale semantics and existing authorization; lossless portable archive remains JSON/CSV plus SQLite and files (DATA-02) |
| OTHER-19 | Dedicated printable client account statement generated by Typst from authoritative financial summaries, including applicable invoices, credits, settlements and balances; Italian and English |
| OTHER-20 | Global search across structured records, notes, Work Notes and Markdown knowledgebase articles; attached-file contents, OCR and full-text attachment search deferred |

## 10. CLI and MCP (MVP)

### 10.1 Independent access modes (approved requirement)

ACCESS-01: The production CLI and MCP server shall each have exactly three access modes, independently configurable. No setting for one interface changes the other. The GUI retains its ordinary business capabilities and remains subject to normal validation and confirmation rules.

| Mode | CLI | MCP |
|---|---|---|
| Disabled (`disabled`) | No business-data or maintenance commands; help/version may remain available without opening a profile. | No MCP session or business tool/resource access. The server refuses startup or initialization and terminates existing sessions on revocation. |
| Read-only (`read_only`) | Allowlisted read operations, search, list, diagnostics and non-mutating exports/backup to explicitly selected external destinations; no change to business records, managed documents, templates or application settings. | Allowlisted read-only tools and resources; no business-data or managed-file mutations, no arbitrary SQL or unrestricted filesystem access. |
| Read & write (`read_write`) | Read and authorized typed write/maintenance operations, subject to validation, transaction, audit and confirmation rules. | Read and explicitly allowlisted typed write operations, subject to validation, authorization, audit and confirmation rules. |

ACCESS-02: **Only the graphical user interface may change these two access modes.** No CLI command, MCP tool/resource, command-line flag, environment variable, imported data, restored business backup, public application API or remotely supplied setting may change, reset or bypass them. This restriction applies in all three modes, including Read & write. Neither interface may enable itself or the other. The dedicated GUI settings workflow is the only supported policy-writing path.

ACCESS-03: Approved secure default: both interfaces Disabled on fresh installations and for profiles without a valid local policy. Existing upgrades without an explicit setting also default to Disabled. Missing, malformed, inaccessible or unknown policy must fail closed, with an actionable GUI error. Persist both modes independently in a local authorization store separate from transferable business data. Scope policy to the local user/profile identity; activating a verified replacement dataset must not inherit a more permissive grant merely from its path or imported identity. Backup/import/restore may preserve historical configuration as inert metadata if needed, but cannot apply it to the active policy. A restored profile with no local policy defaults to Disabled. The settings are never silently reset by application update or business-data recovery.

The owner explicitly approved the default Disabled modes, local per-profile authorization store, independent launch entry points, read-only external backup/export (but not restore/repair), and explicit GUI confirmation for permission increases. Backup settings are governed by §8.2; future SQLCipher profile access additionally requires an unlocked database (§8.1).

### 10.2 GUI settings

ACCESS-04: Preferences > Integrations / External access (proposed label) provides a separate group for CLI and MCP, each with a three-option selector: Disabled, Read-only, Read & write. Show current mode, its consequences, and any active-session status available. Explicitly confirm increases in access, especially Read & write; allow restriction or disabling immediately without an unnecessary confirmation. Persist changes atomically; display success only after persistence. Log mode transitions (interface, previous/new mode, timestamp, GUI origin) without secrets or business payloads. Do not allow preference changes to be triggered through an exposed automation command or remote MCP method.

### 10.3 Enforcement and concurrency

ACCESS-05: Implement authorization in shared application services at a trusted local boundary, not merely in widget visibility, CLI parsing, tool discovery or MCP startup. Classify every operation using the central capability registry and interface/field allowlists (CAP-01–04, §10.10); unspecified operations are denied. Treat import, restore, database repair, migrations initiated by an interface, document generation into managed folders, record edits, and all other persistent business changes as mutations. Read-only backup/export may create explicitly requested external output without changing business data or managed state; diagnostic/audit logs and SQLite internal bookkeeping are not business mutations. Do not expose arbitrary SQL writes, generic filesystem writes or policy-file editing. Read-only connections should use read-only database access where feasible, as defense in depth. GUI-only policy administration is not granted by Read & write.

All three executables must resolve the same authoritative local per-profile policy. Link the same enforcement implementation into the supported entry points; the CLI and MCP binaries must not expose or invoke the GUI-only policy mutation path. Separate processes must not use separate settings, permissive fallback defaults or stale grants. This is a supported-application boundary, not OS-level isolation against a user with equivalent filesystem privileges.

ACCESS-06: Re-evaluate effective permissions for each operation, including requests on already running MCP sessions and long-lived CLI processes. Coordinate policy updates and mutating transaction commit using the MVP rollback-journal authorization guard in §10.7; the future protected service replaces this with equivalent service-side coordination (§10.8). No mutation may commit after a restrictive mode change has been acknowledged if the new mode denies that operation. An in-flight operation must either finish before revocation becomes effective or be canceled/rolled back; acknowledge the change only when the new boundary is effective. On MCP disable, reject further calls and terminate sessions; on downgrade, revoke write capabilities, refresh advertised tools if supported or require reconnect. Startup checks alone and stale cached permissions are insufficient. CLI returns a stable nonzero access-denied exit code and structured error; MCP rejects initialization or returns a structured permission error as appropriate. Avoid leaking record contents in denial messages.

ACCESS-07: These modes constrain supported WordLedger interfaces, not a hostile OS user with direct access to the SQLite file or executable/configuration. Protect the local policy with OS permissions and architecture-level separation; do not claim the mode prevents an administrator or another process running with equivalent OS privileges from manipulating files. Keep independent recovery through documented standard tools and portable exports. No hidden privileged CLI override, reset switch or recovery backdoor is permitted; changing CLI policy for WordLedger recovery requires the GUI. If CLI is already authorized, it can perform allowed recovery without the GUI. If GUI is unavailable and CLI is disabled, independent offline recovery from verified archives remains possible outside WordLedger, using documented SQLite/standard archive tools and working on copies.

### 10.4 CLI

CLI-01: Dedicated headless CLI executable and Flatpak command entry point, installed and updated together with the GUI. Resolve the same local user/profile and authorization store as the GUI; no independent CLI permission configuration. Do not initialize GUI or GPU resources. The GUI need not be running for authorized CLI operations. Typed operations for clients, quotes, projects, jobs, invoices, payments, credits/refunds, expenses, pricing, documents, import/export, backup/restore/check, and supported internal calendar/notes operations, subject to ACCESS-01–07. Stable machine-readable JSON/CSV, human output, structured errors/exit codes, shell completion, noninteractive explicit confirmation flags, dry-run, transactional bulk commands. No raw arbitrary write SQL. Diagnostic/maintenance commands use same services and locks. `help` and `version` can be available in Disabled mode without access to business data. Read-only mode permits pure validation/dry-run and explicitly requested external backup/export; restore and repair require Read & write. Confirmation flags never override access mode or GUI-only policy management.

### 10.5 MCP

MCP-01: Native optional local stdio MCP server via shared application services, subject to ACCESS-01–07. Deploy a dedicated headless MCP executable installed and updated together with the GUI (provisional name `wordledger-mcp.exe` on Windows, `flatpak run --command=wordledger-mcp <application-id> --transport stdio` on Linux). Resolve the same local user/profile and authorization store as the GUI; no independent MCP permission configuration. MCP has an independent launch route, so it can operate when CLI is disabled and vice versa. The MCP executable evaluates MCP policy independently and never exposes CLI business commands. Explicit allowlisted writes, sensitive-data minimization, authorization and audit, schema validation, cancellation and stable IDs. Expose read/list/search/scheduling/pricing and draft creation/updates only within capability scope. Direct definitive financial operations, maintenance mutations and destructive actions listed as unavailable in §10.10 are prohibited even with explicit client confirmation; permitted simulations, drafts and Action Proposals follow MCP-03–06 and PROP-01–04. Do not bypass business invariants or interface policy. No arbitrary SQL or unrestricted file access; do not auto-send confidential files to models. Optional authenticated Streamable HTTP is outside MVP, a separately validated future extension subject to the same access mode. No model/provider API key required by WordLedger. CLI and MCP can run concurrently with GUI on the same local profile when permitted. Expose deferred tools only once implemented; return explicit unsupported feature otherwise.

MCP-02: A standard MCP client launches the dedicated installed headless executable; GUI need not be running. The server does not initialize GUI/winit/wgpu. Use rmcp/Tokio stdio with stdin/stdout reserved for protocol messages, logs to stderr or file, no console prompts and no accidental GUI launch. Exit on transport closure, preserve transaction consistency, and enforce independent MCP authorization before serving business data and at every operation. Do not route through CLI permission checks merely because startup uses arguments. Validate Windows console-subsystem redirected standard handles, protocol stream integrity and client launch behavior; preserve inherited pipes, never replace them with a console handle. Test Flatpak launch, sandbox access, stdout cleanliness and exit behavior. Do not open a localhost listener in stdio mode. Optional HTTP remains future/independently evaluated.

### 10.6 Acceptance tests

| ID | Test | Required result |
|---|---|---|
| ACCESS-T01 | All nine CLI/MCP mode combinations | Independent enforcement; GUI remains usable. |
| ACCESS-T02 | Disabled startup/commands, including direct calls and stale sessions | No business access; no side effects. |
| ACCESS-T03 | Read-only reads, write attempts, backup/export and restore/repair | Allowlisted reads and permitted CLI external exports/backup succeed; MCP exports/backup creation excluded; managed-state writes denied. |
| ACCESS-T04 | Read & write operations and invalid financial actions | Authorized writes succeed; domain checks and confirmations remain mandatory. |
| ACCESS-T05 | Attempt to change either mode from each interface, including read/write, flags, environment variables, API or imported settings | All denied; policy unchanged. |
| ACCESS-T06 | GUI mode changes and restart, missing/corrupt policy | Both modes persist independently; invalid policy fails closed. |
| ACCESS-T07 | Downgrade/disable while a session or mutation is active | No unauthorized commit after effective change; sessions revoked or refreshed; no partial business write. |
| ACCESS-T08 | Backup/restore, migration and active-dataset replacement | No activation of imported access policy or implicit inheritance; unknown profile disabled. |
| ACCESS-T09 | Windows and Flatpak CLI/MCP entry points | Same policy enforcement, separate enablement, structured access errors. |
| MCP-T01 | Launch the dedicated stdio MCP executable with GUI closed; test both platforms | No GPU initialization or GUI window; correct JSON-RPC, clean stdout, independent MCP policy, session closes cleanly. |
| MCP-T02 | Concurrent GUI, CLI and dedicated MCP executable; disable MCP while active | Independent policy, no unauthorized commits after effective revocation, no GUI termination. |
| CLI-T01 | Dedicated CLI executable in Windows PowerShell/cmd and Flatpak, redirected streams, exit status and shell waiting | Correct synchronous scripting behavior and machine-readable output, no GUI initialization; policy enforced with GUI closed. |
| ACCESS-T10 | Install/update all three executables; launch each against the same profile, including with GUI closed; simulate incompatible binary/policy versions and missing policy | Shared local policy and consistent profile resolution; both external interfaces fail closed on invalid/incompatible policy, cannot change access modes and observe GUI permission changes. |

EXCL-MULTIBUSINESS acceptance: normal GUI, CLI and MCP expose only the same active business dataset, without a company/profile selector. An isolated restore drill or migration dry-run cannot become externally accessible as a second business; activating a verified replacement requires the authorized maintenance workflow and valid local policy. Test that unknown dataset IDs and production alternate-path arguments are rejected, and that backup/restore does not silently transfer grants.

Any Phase 0 validation diagnostic CLI is test-only and uses isolated synthetic profiles; its existing test commands are not production access-policy exceptions. Production MCP/CLI security enforcement is implemented and tested in MVP, not in the GUI-toolkit selection spike.

### 10.7 MVP authorization implementation and service-ready backend (approved direction)

**Threat model:** The MVP protects supported interfaces from unauthorized tool calls and accidental policy bypass, not from malicious code with the same OS identity and direct filesystem access. An AI agent with unrestricted terminal access under the owner account may alter the unencrypted database or policy store. Document this conspicuously; recommend an agent sandbox that denies direct access to the profile, policy, backups and GUI automation. No hardcoded secret, checksum, obscurity or same-user file permission is claimed to prevent this. Do not ship a daemon or IPC listener in MVP.

AUTH-01: Maintain a separate local `access.sqlite` with `journal_mode=DELETE`, `synchronous=FULL` and a versioned schema. Business database remains in WAL mode. Policy rows are keyed by stable local profile ID and interface (`cli`, `mcp`); mode is `disabled`, `read_only` or `read_write`; include monotonically increasing revision and UTC update timestamp. Enforce enums/uniqueness with constraints. Keep transition history (old/new mode, profile, interface, revision, timestamp) in the same transaction. Use a protected per-user application data directory, never a cloud-synchronized directory or portable business archive. Missing, invalid, incompatible or inaccessible policy denies external access. GUI initializes a new profile with both modes disabled, never silently repairs a permissive policy. CLI/MCP open this store read-only, with no create flags. GUI-exclusive administration is a separate internal path, not a public business request. Per-user access is not a same-user security boundary.

AUTH-02: The executable establishes interface identity internally; never accept it from a user request, MCP payload, flag or environment variable. Classify each operation into an explicit capability; unknown capabilities deny. Read-only business connections use SQLite read-only open flags where compatible with WAL; validate startup/recovery of WAL/SHM and fail closed rather than silently reopen read/write. Read-only operations may export to explicitly selected external destinations or create permitted backup outputs, not write managed state. MCP remains additionally allowlisted at operation and field level; direct sensitive operations prohibited by §10.10 are never granted by confirmation. GUI-reviewed Action Proposals follow PROP-01–04. Audit external mutations and policy changes, omitting secrets and unnecessary business content. No arbitrary SQL, generic filesystem operations, or policy editing through external interfaces.

AUTH-03: For each external operation, open a read-only authorization connection, begin a read transaction and actually read the policy to acquire a SHARED rollback-journal lock. Validate the mode and required capabilities. Keep a non-forgeable-in-safe-Rust, operation-scoped guard alive until business effects commit or roll back and authorized output is prepared/published at a defined boundary. Release on error/crash. GUI updates policy and audit in a single `BEGIN EXCLUSIVE` transaction on a worker; acknowledge only after successful commit. A restrictive change cannot be acknowledged while an operation denied by the new policy can still commit. GUI shows pending/failed changes, never claims a change succeeded early. SQLite locks coordinate conforming processes only. Validate DELETE journaling and real read-lock behavior with separate processes. Avoid caching policy grants as an enforcement mechanism.

AUTH-04: Lock ordering is authorization guard, profile maintenance lock, business transaction; never acquire in reverse order. No user confirmation wait, slow external I/O or unbounded output stream while holding a guard. Stage computation and files privately; reauthorize before each bounded side-effect/commit/publication, including file operations and backup publication. For large reads, authorize bounded batches, cancel future batches on revocation and discard unpublished staged outputs as appropriate; already delivered bytes cannot be recalled. Do not expose partial final archive/export files. Use bounded operation durations, cancellation and lock timeouts; if a restrictive update cannot complete, report pending/failure, do not report new mode effective. Test starvation under sustained calls; add a writer-priority admission mechanism only if validation requires it. Restore/repair use exclusive recoverable maintenance workflow and existing capability/confirmation rules.

AUTH-05: MCP checks effective policy on every call, including cached tool invocations. A proposed 500 ms polling interval for active sessions observes revisions and terminates disabled sessions or refreshes tool capabilities on downgrade/upgrade (otherwise require reconnect); polling is not the enforcement mechanism. Reject new operations as soon as the committed mode denies them; cancel or drain bounded work safely. CLI uses stable access-denied errors/exit status. An idle GUI is not required for authorized operations. No administrative command, fallback to direct data access or permissive reset path.

ARCH-06: All UI, CLI and MCP adapters invoke a versionable typed `Backend` contract defined in `backend-api`, using domain-level requests/responses, stable error codes, opaque entity/profile IDs, explicit capability requirements, pagination, optimistic revisions, cancellation, progress and idempotency keys for retryable mutations. DTOs are serialization-ready and free of SQL, OS handles, filesystem internals, repository references, secret material and UI objects. Large document transfers use bounded streams or scoped transfer handles, not unrestricted path parameters. Distinguish business operations from GUI-only policy/security administration; no generic execute-SQL or execute-command endpoint. No arbitrary deserialization of executable objects. In-process caller context is constructed internally, not passed as an asserted role in serialized requests.

ARCH-07: MVP `backend-local` implements the contract, constructs trusted application-service contexts, resolves the canonical profile, enforces policy and owns persistence/transaction and managed-file orchestration. GUI, CLI and MCP depend on the API and composition wiring, never directly on rusqlite, repositories, authorization-store internals or managed-storage mutation APIs. Only the GUI composition includes policy administration capability. Enforce dependency boundaries through CI (cargo metadata and architecture tests), including transitive exposure of administrative APIs. Domain and application do not depend on transport or UI. Implement one set of business rules, capabilities and contract tests; no fourth production binary, fake network layer or premature RPC implementation in MVP.

ARCH-08: Application services own transaction lifetimes and authorization checkpoints; clients cannot hold a DB connection/transaction across UI actions or remote calls. Database paths, connection factories, SQL dialect/storage configuration and backup snapshots remain backend implementation details. Managed file reads/writes, template generation, migration, audit, numbering, backup and recovery use the same boundary. Path resolution, traversal protection, symlink/reparse point handling and file publication are backend responsibilities. User-selected external documents and exports are explicit grants, not implicit unrestricted access; note that files already exported into user-accessible directories are no longer protected by the service.

ARCH-09: Define backend conformance tests independent of deployment: identical functional results, errors, permission checks, concurrency/revocation and cancellation semantics for local and future IPC implementations. Include a small mock backend for GUI/CLI/MCP tests. Transport negotiation, peer authentication, credential management and service deployment are deferred implementations, but no feature may require clients to bypass this contract. Do not create two independently evolving business APIs.

### 10.8 First post-MVP security release: isolated local service (Option B) + SQLCipher

**Approved roadmap:** Move application services, authorization, managed storage and database connections into a dedicated local service and add optional SQLCipher together in the first planned post-MVP security release, before other major deferred feature releases. No service is required for MVP. Existing GUI/CLI/MCP executable names and user-facing modes remain. The service is the exclusive business backend in protected mode, even when the profile uses unencrypted SQLite.

SVC-01: Add `backend-ipc`, `ipc-protocol` and `wordledger-service`. Reuse `backend-api`, domain/application logic, persistence and authorization rules. Replace `backend-local` composition in all client executables with `backend-ipc` for protected installations; never fall back to embedded database access if service unavailable, version incompatible or authentication fails. Do not ship a legacy direct-access executable able to reach protected storage. Local MCP remains stdio-facing; the MCP process is a service client, not the service. No network listener or remote SQL interface in this security release. Service starts/stops independently of GUI; CLI/MCP continue working when GUI closed if authorized and profile unlocked. Explicit lock/revoke operations override session state.

SVC-02: Service runs under a dedicated least-privilege OS identity, distinct from untrusted client/agent identities; no broad administrator/root service privileges in normal operation. It owns protected DB, policy, keys, WAL/SHM, managed documents, temporary files, logs and staging. Its Typst document service supervises a separately restricted rendering worker (TPL-02, TPL-15); that worker must not inherit unrestricted access to the service-owned storage or keys. Parent directories and service binaries/configuration must resist unauthorized write, replacement, rename, links and permission changes. Clients do not receive SQLCipher raw keys, arbitrary handles or raw DB paths. Distinguish protected managed data from externally accessible exports, provider-sync folders and user-selected external files. Protect archive confidentiality with existing age encryption; do not promise protection of already exposed data or external copies. Minimize service privileges for backup destinations via explicit grants or client-mediated publication of encrypted immutable artifacts, with integrity/status verification; never let untrusted callers select arbitrary service-privileged paths.

SVC-03: A separate service account alone does NOT distinguish GUI, CLI and MCP callers that share the same OS user. Authenticated IPC identity must derive from OS-enforced peer credentials, not binary name, PID alone, a self-declared interface field, embedded token or a secret accessible to the untrusted user. Define a deployment trust model before implementation: preferred trusted interactive GUI under a distinct protected principal/session and agents under restricted principal(s) or OS-enforced sandboxes; alternatively validate an independently protected user-presence/approval mechanism for privileged GUI operations (including ordinary business writes that would bypass external mode restrictions). Policy increases, security changes and sensitive approvals (including PROP-02 Action Proposal review/execution) must be initiated by GUI and authenticated via a trusted OS-mediated flow; a normal same-user RPC call cannot administer policy. Never elevate the full main GUI unnecessarily. A standard-user agent must not impersonate a GUI or use its credentials/session, nor automate its privileged approvals. If CLI and MCP share an indistinguishable caller identity, the service cannot enforce stronger per-interface isolation than the privileges available to that identity; provision distinct verified principals/capabilities or explicitly limit the common identity to the intersection of policies (requires owner approval if it changes independent-mode semantics). In particular, an agent allowed to invoke a legitimately enabled CLI can perform its authorized CLI operations even if MCP is disabled. Preserve all nine combinations for properly separated channels; do not claim hardened per-agent restrictions absent this isolation. This is a mandatory security design gate, not a claim that same-user IPC can solve it.

SVC-04: Windows candidate: SCM-managed service with dedicated service SID/restricted identity, service-owned directory DACLs, local named pipes with explicit restrictive DACLs and remote clients rejected, OS peer token verification and appropriate impersonation level, and authenticated administration via an independently trusted GUI workflow (candidate OS credential/elevation consent on secure desktop for policy administration; elevation by itself is not a same-user malware boundary). Restrict service installation/update ACLs, verify server identity, reject spoofed endpoints, do not run ordinary service as LocalSystem. Test standard-user vs administrator, service restart, multiple logon sessions and agent isolation. Linux candidate: host systemd system service under dedicated UID, system D-Bus with narrow policy or Unix sockets with peer credentials, polkit with explicit authentication for administrative actions. A Flatpak package alone cannot provision a privileged host service or protect data against a host process of the same UID. Keep GUI/CLI/MCP as one Flatpak; an independently installed, version-matched host companion (distribution package or equivalent reviewed installer) is expected for protected mode; allow only narrowly scoped IPC access, no broad host filesystem/system bus permissions. Validate install/update/remove and authorization on target distributions. If secure host integration cannot be supported, do not silently downgrade protected profiles or claim equivalent Linux security; resolve with owner before shipping.

SVC-05: IPC protocol is versioned, bounded, authenticated and local; use typed DTOs, explicit handshake, compatible version range, request ID, deadline, cancellation, bounded message/stream size, backpressure, structured errors and replay/idempotency controls where side effects could be duplicated. Server resolves verified caller identity/profile and capability per call. Client cannot assert GUI role. Separate administrative endpoint from external business operations, with distinct OS access controls and fresh user authorization for increases/security changes. Validate service identity before sending confidential data. Protect against malicious payloads, stale versions, confused deputy, spoofed endpoint, path traversal and denial of service; no arbitrary commands, SQL or unsafe deserialization. Specific IPC crate and encoding are implementation decisions, not approved mandates.

SVC-06: Keep independent per-profile CLI/MCP modes in service-owned policy storage. Serialize or coordinate policy changes, lock/unlock and operation publication at the service; authorization evaluated per request and at bounded commit points, no stale cached grants. Drain/abort revoked operations before acknowledging restrictions. Close disabled MCP sessions; no data from locked encrypted profiles. Store keys within service only, never on client IPC/stdio/logs; use service-identity-compatible protected key storage and GUI-mediated unlock; desktop user's Secret Service/DPAPI context cannot be assumed accessible from a separate service identity. Validate secure unlock transfer and independent recovery as in SEC-01–07. Existing age backup identity remains distinct; service-held key material is not part of portable business backups.

SVC-07: Upgrade through exclusive, recoverable migration: inventory and verify pre-upgrade backup; stop all old writers; copy/stage DB, managed files and metadata under service-owned directory with restrictive ACLs; optionally convert to SQLCipher with verified key recovery; reconcile all rows, numbering, relationships and document hashes; test service access and denial; atomically activate a versioned profile locator only after verification. Default external modes Disabled on migration to a new trust boundary until owner reauthorizes through GUI (proposed security default; requires owner acceptance if preserving grants was expected). Preserve old copies for explicit recovery, warn that plaintext remnants/old user-accessible backups cannot retroactively be secured. Never automatically fall back to old unprotected profile. Provide standard-tool offline recovery with independent keys and verified archives; document that recovery exports are intentionally outside runtime authorization, and can be accessed by whoever possesses their keys/permissions. Uninstall preserves data, with explicit secure export/recovery workflow.

SVC-08: No claim of defense against administrator/root, kernel compromise, compromised trusted GUI principal, or approved malicious actions. An agent restricted to authorized MCP tools cannot access data beyond allowed capabilities; an agent with OS privileges equal to the trusted principal may still bypass protections. Threat model and deployment isolation are release gates. The user must be told what is protected and what is not, particularly accessible documents/exports and an enabled CLI. No custom encryption format or secret obfuscation used as a security boundary.

### 10.9 Additional acceptance gates

| ID | Stage | Test and required outcome |
|---|---|---|
| AUTH-T01 | MVP | All nine modes and capability classifications; no direct policy API or dependency from external adapters; missing/corrupt/unknown policy denies. |
| AUTH-T02 | MVP | Separate processes: guard read lock blocks policy exclusive commit until allowed business commit/rollback; restrictive acknowledgment precedes no denied commit, including managed files. |
| AUTH-T03 | MVP | Crash or kill guard holder and policy writer; release locks, consistent old/new policy/audit; no partial business effects; read-only store hot-journal behavior fails closed. |
| AUTH-T04 | MVP | Stress concurrent requests and revocation, bounded timeouts, responsive GUI, no false success or starvation; repeat on Windows and Flatpak. |
| AUTH-T05 | MVP | Read-only SQLite connection cannot mutate business DB; WAL/SHM and database recovery behavior verified; backup/export classification correct. |
| AUTH-T06 | MVP | Large exports, backup, batch edits and file operations interrupted by downgrade; no unauthorized post-acknowledgment publication; stale MCP tool invocation rejected, sessions close. |
| AUTH-T07 | MVP | Backend API conformance, dependency-boundary check and mock backend; no GUI needed for authorized headless calls. |
| AUTH-T08 | MVP | Policy excluded from portable restore and active-dataset replacement; independent recovery; document same-user bypass limitation. |
| SVC-T01 | Security release | Run an adversarial test client under untrusted OS identity; direct DB, policy, key, WAL, managed-file, log and staging access denied; cannot replace protected paths or service binaries. |
| SVC-T02 | Security release | Spoofed GUI role, CLI/MCP role, PID, endpoint and protocol messages denied; verify OS peer/server identity; GUI privileged operations protected from untrusted agent, including ordinary business writes. |
| SVC-T03 | Security release | All nine interface combinations using properly isolated caller identities; test cross-interface attempts, stale grants and cached tool lists; no silent direct backend fallback. |
| SVC-T04 | Security release | Authenticated policy increases/lock/unlock, revocation during active operations, service restart/crash, client disconnect and retry; no duplicate mutation or unauthorized post-acknowledgment commit. |
| SVC-T05 | Security release | Windows service and Linux host companion + Flatpak install, upgrade, IPC and removal; least privilege and no broad permissions; explicit failure when companion absent/incompatible. |
| SVC-T06 | Security release | SQLCipher upgrade, independent key recovery, locked-state rejection, key rotation and cross-platform restoration; no raw key leaked to clients. |
| SVC-T07 | Security release | Interrupted migration, wrong key, disk full, restore; preserve verified recovery path and fail closed; no automatic downgrade to old plaintext profile. |
| SVC-T08 | Security release | Malformed/oversized IPC, path traversal, confused deputy, replay, unapproved destinations and symlinks/reparse points; bound resources and deny unauthorized access. |
| SVC-T09 | Security release | Contract conformance between local and IPC backends on equivalent fixtures, including exact financial results, revisions and errors; independent recovery works without running service. |

### 10.10 Approved operation catalogue and capability model (MVP)

The owner approved this catalogue and Action Proposals on 6 December 2026. CLI is an extensive automation interface; MCP is a deliberately narrower interface for analysis, ordinary business edits and preparation. The catalogue below is normative for supported MVP operations; exact command/tool grouping and DTO schemas remain implementation work. The availability of ancillary operations follows the ultimately approved scope in §9, not the mere presence of a tool name here. Deferred features are not accelerated by this catalogue.

CAP-01: Maintain a single backend operation registry containing stable operation ID, typed input/output, required capability, interface allowlist, field allowlist, confirmation requirement, side effects, concurrency/revision requirements and audit policy. Capabilities are internal classifications, not additional user-configurable access modes: `READ`, `EXPORT`, `WRITE`, `DRAFT`, `FINANCIAL`, `DESTRUCTIVE`, `MAINTENANCE`, `ADMIN`. Separate pure simulation from persistent preparation and execution even when exposed by a common command family. All adapters use the same domain/application services and authoritative calculations; no duplicate finance engine. Check registry completeness in CI.

CAP-02: Apply the independent CLI and MCP allowlists below in addition to ACCESS-01–07 and AUTH-01–05. Disabled denies all business operations; Read-only permits only allowlisted reads, pure computations and explicitly allowed external outputs; Read & write permits additionally allowlisted mutations with required confirmations. GUI retains full supported business capabilities subject to domain validation and normal confirmation. A user confirmation or tool argument cannot expand the allowlist. No arbitrary SQL, generic filesystem operations, raw repository access or dispatch to arbitrary backend operation IDs.

CAP-03: Authorize at the operation and field level inside the trusted backend. MCP ordinary edits may change authorized contact, scheduling, work and draft fields but not master financial settings (e.g. client currency, payment terms, economic conditions or price lists), posted financial data, numbering, security, templates or administrative settings. Draft amounts and unbilled job pricing may be edited only under their dedicated typed domain rules; do not allow generic patches to change lifecycle states, bypass billing locks, reset sequences, allocate payments or set derived totals. Field allowlists apply to creation, update, conversion, cloning and bulk operations, including nested payloads. Validate same-profile and same-client relations, current state, revisions and business invariants.

CAP-04: Deny unknown/unclassified operations and fields by default, including new tools, aliases, indirect requests and operations not explicitly allowlisted. Both runtime authorization and advertised capabilities must derive from the registry; stale advertised tools do not grant rights. Authorization is enforced on every call and at protected commit/publication boundaries. External mutations carry provenance and an audit record. No security claim against same-OS-user direct file access in MVP; future service must enforce the same registry using authenticated peer identity, including protected approval paths (§10.8).

**Catalogue notation:** R = available in Read-only and Read & write (read or pure simulation; external output only where specified); W = Read & write; C = Read & write with explicit operation-specific confirmation; — = not exposed. CLI confirmation is explicit human/automation acknowledgement, not an OS identity or proof of human presence. GUI review of an Action Proposal is distinct from CLI confirmation. All operations remain subject to record-state constraints and §5 financial integrity rules. Grouped rows apply to every named operation.

| Domain / operation | CLI | MCP |
|---|---|---|
| CRM: list/search/get clients and prospects, contacts/PMs, commercial history | R | R |
| CRM: create/update client/prospect and authorized contacts, prospect conversion, notes/follow-ups | W | W |
| CRM: change master client financial settings | W (normal validation/confirmation as applicable) | — |
| CRM: archive/delete client (referential constraints) | C | — |
| Pricing: read service groups/services, general/client prices, units; resolve applicable rate; calculate quote | R | R |
| Pricing: create/update services | W | — |
| Pricing: modify lists, units and conversion ratios | C | — |
| Quotes/projects/jobs: list/search/get, including deadlines and status | R | R |
| Quotes: create/update drafts | W | W |
| Quotes: accept/reject | W | — |
| Quotes: convert already accepted quote (idempotent) | W | W |
| Work: create project/job; modify project and unbilled job; update Work Notes, deadlines and ordinary work status; complete or clone eligible records | W | W |
| Work: cancel project/job or delete record | C | — |
| Finance: read invoices, payments, credits, refunds, expenses, historical rates; list billable jobs | R | R |
| Finance: calculate taxes/totals; simulate settlement and bulk billing eligibility | R | R |
| Finance: create/update invoice drafts; prepare bulk invoice drafts; prepare credit-note draft | W | W |
| Finance: issue/finalize invoice or credit note; VOID invoice; register actual payment/refund/expense; confirm allocation; settlement adjustment; update exchange-rate catalogue | C | — |
| Finance: compute realized FX and non-destructive open-balance valuation | R | R |
| Documents: list associated document metadata and templates; validate existing template | R | R |
| Documents: transient draft PDF/preview computation without managed-state mutation | R | R (no confidential attachment or arbitrary path access) |
| Documents: generate/associate persistent draft PDF | W | W |
| Documents: export archived PDF to explicitly selected external destination | R | — |
| Documents: import/edit Typst template or change template defaults; move/rename/delete managed files | C | — |
| Calendar: consult dates, calendar and workload | R | R |
| Calendar: create/update reminder | W | W |
| Time tracking: consult work sessions | R | R |
| Time tracking: start/pause/resume/stop timer | W | W |
| Time tracking: correct recorded time | C | — |
| Knowledgebase: search/read Markdown articles | R | R |
| Knowledgebase: create/update Markdown articles | W | W |
| Knowledgebase: delete article | C | — |
| Analysis: revenue by period/client; receipts/refunds; outstanding/overdue invoices; client account balance; realized FX; potential FX exposure; workload/volume; applied rates; typed filters and built-in aggregations | R | R |
| Analysis: CSV/JSON/XLSX report export to external destination | R | — |
| Maintenance: backup status (MCP redacted summary only) | R | R |
| Maintenance: create/verify backup; SQLite integrity check; simulate TO3000 migration; portable archive export | R | — |
| Maintenance: restore/repair; execute TO3000 migration; CSV/XLSX data import | C | — |
| Action Proposals: simulate permitted proposal operations without persistence | R | R |
| Action Proposals: create persistent proposal; get its status | W (status R) | W (status R) |
| Action Proposals: approve/reject/execute as reviewer | — | — |
| Admin: backup destinations/retention, external access modes, future encryption/unlock/recovery configuration | — | — |
| Arbitrary SQL queries, generic filesystem access and unclassified operations | — | — |

Read-only export and backup are non-mutating only when they create an explicitly selected or already configured authorized external output; no change to managed documents, business data or preferences. Pure preview and simulation must not allocate document numbers or persist drafts/proposals. An integrity check or migration simulation that needs to repair/write is not a read operation. MCP may return structured analysis results, not bulk file exports or full portable archives. Knowledgebase and Work Notes are authorized structured content; attached files remain excluded from MCP content access even when referenced by these records. All ordinary operations are constrained by the existing workflow, pricing, financial, file and template requirements; destructive operations are never implicit in an update or clone.

### 10.11 CLI contract (approved, MVP)

CLI-02: Use hierarchical `wordledger-cli <entity> <action> [options]` syntax; stable English command/option identifiers, structured JSON and CSV where suitable, table output for humans, and localized human diagnostics independently of stable error identifiers. Support `--format json|csv|table`, `--input`, `--quiet`, `--help`, `--expected-revision`, `--idempotency-key` where applicable. Resolve only the canonical active dataset in production; no `--profile` or arbitrary database-path selector. Isolated test wiring may select synthetic datasets outside the production interface. Authorized maintenance inputs identify source/staging archives, not an alternate active business. Input files are explicit user-selected typed inputs, not executable scripts. Machine-readable output is clean stdout; diagnostics/progress go to stderr. Example commands (names illustrative): `clients list`, `clients show <id>`, `jobs list --status completed`, `invoices list --status overdue`, `jobs create --input job.json`, `finance revenue --year 2026`, `finance fx --year 2026`, `finance exposure --as-of 2026-12-06`, `backup create`, `backup verify <archive>`.

CLI-03: Sensitive operations require `--dry-run` where applicable and explicit `--confirm` or equivalent operation-specific acknowledgement. A dry-run is read-only and produces a typed plan including affected IDs, exact amounts, expected revisions and consequences; it does not reserve numbers, commit records or change settings. For bulk/sensitive plans bind confirmation to the exact plan and revisions, including profile and relevant policy; reject stale plans and require a new confirmation. Idempotency keys protect retries against duplicate financial records or allocations; reject reuse with different payloads. Neither confirmation nor noninteractive mode overrides authorization/domain checks. Restore/repair/migration retain exclusive maintenance and verified recovery requirements. Do not hold authorization guards while waiting for confirmation.

CLI-04: Stable process exit codes and matching structured machine-readable errors: 0 success, 1 application error, 2 invalid arguments, 3 access denied, 4 record not found, 5 business-rule violation, 6 revision conflict, 7 temporarily busy, 8 integrity error, 9 confirmation required, 10 unsupported feature. Map errors consistently in interactive and unattended invocation; document machine-readable fields and per-item outcomes for batches.

### 10.12 MCP contract and initial tool catalogue (approved, MVP)

MCP-03: Expose a typed, domain-oriented tool catalogue over local stdio, not generic CRUD/SQL or a reflection of the complete backend API. Each tool documents input and output schemas, required capability and mode, allowed fields, result bounds/pagination, side effects, revision and retry/idempotency behavior, validation and structured errors. Tool names remain stable English identifiers; descriptions can be localized. Initial names below are approved catalogue direction, not a frozen wire IDL. Split mixed read/write tools where needed for unambiguous enforcement; classification is per operation even if names are grouped. Tools for unimplemented ancillary features must not be advertised as functional.

| Domain | Initial MCP tool names |
|---|---|
| Cross-domain search and CRM | `search_records`, `list_clients`, `get_client`, `create_client`, `update_client`, `list_contacts`, `upsert_contact` |
| Projects/jobs | `list_projects`, `create_project`, `update_project`, `list_jobs`, `get_job`, `create_job`, `update_job`, `update_work_notes` |
| Quotes and prices | `list_quotes`, `create_quote_draft`, `update_quote_draft`, `convert_accepted_quote`, `resolve_price`, `calculate_quote` |
| Invoices and settlements | `list_invoices`, `get_invoice`, `list_billable_jobs`, `create_invoice_draft`, `update_invoice_draft`, `create_credit_note_draft`, `list_financial_transactions`, `get_client_balance`, `simulate_settlement` |
| Analytics | `get_financial_summary`, `get_fx_summary`, `get_fx_exposure` |
| Documents | `list_documents`, `list_templates`, `validate_template`, `generate_draft_document` |
| Calendar/time | `get_calendar`, `get_workload`, `manage_reminder`, `manage_timer` |
| Knowledgebase | `search_knowledgebase`, `get_knowledge_article`, `upsert_knowledge_article` |
| Proposals and backup | `create_action_proposal`, `get_action_proposal`, `get_backup_status` |

Add or split typed tools as necessary to cover the approved operation catalogue, but never expand it implicitly. For example, clone, prospect conversion, bulk draft preparation, note and session reads may need separate typed endpoints. A bulk preparation action cannot issue documents. A persistent proposal creation requires Read & write; a pure simulation does not. No persistent proposal approval/rejection tool.

MCP-04: Minimize structured output and resource disclosure to the requested authorized fields, bounded page sizes, scoped filters, stable pagination, profile restrictions and useful summaries. Do not expose secrets, raw local paths unnecessarily, confidential file content, hidden administrative settings, unrestricted resources, generic filesystem traversal or arbitrary SQL. Apply the same restrictions to tool results, resources, previews, errors and logs. Treat externally supplied notes and tool data as data, not privileged instructions. No automatic transfer to model providers by WordLedger; the external MCP client may transmit authorized tool results to its provider, which must be disclosed to the user.

MCP-05: Direct definitive financial operations, destructive actions and maintenance mutations in §10.10 are not exposed in MCP even in Read & write, including issue/finalize, VOID, actual payment/refund/expense, confirmed allocations, settlement adjustments and restore/repair. An explicit client/model request or confirmation cannot override this. Allow pure simulations and authorized drafts, and permit typed Action Proposals for separately reviewed operations under PROP-01–04. Backend checks must prevent indirect execution through generic update, status changes, document generation, conversion or proposal payloads. CLI remains separately governed by its own mode and allowlist.

MCP-06: Attached-file content access is excluded from MCP in MVP, including client-delivered/source files and associated knowledgebase files; metadata only. Archived PDF export is not exposed. Draft preview/generation is restricted to authorized structured document data and approved stored templates; do not make generation an arbitrary file read/attachment-content retrieval mechanism. Draft generation/association that writes managed state requires Read & write. No automatic extraction, OCR or content indexing of attachments for MCP. Work Notes and authorized Markdown article text are structured records and remain accessible as permitted.

### 10.13 Action Proposals (approved, MVP)

PROP-01: Introduce a persisted, typed `ActionProposal` domain entity for sensitive operations prepared by an agent or CLI but executed only after GUI review. Supported proposal action types are explicit allowlisted intents for invoice/credit-note issuance, payment/refund/expense registration, allocations and settlement adjustments, price-list updates, authorized bulk operations, record archival/cancellation. Not an arbitrary command, SQL statement, file action or administrative-policy change. Maintain stable ID, profile ID, validated immutable action payload, internally assigned source interface, creation and expiration timestamps, expected record revisions, source policy revision or equivalent grant marker, status, review timestamp and execution result/audit reference. Persistent creation is a managed write; Read-only can only simulate. No proposal creation may reserve issued numbers, alter balances, apply list prices, post transactions, or otherwise execute the proposed action. Show unambiguous pending status and source provenance. Approval is not evidence that a suggested payment actually occurred; reviewer must check the actual event.

PROP-02: Only the GUI may review, approve or reject a proposal and initiate its approved execution. Show the exact proposed action, affected records, amounts/currencies, consequences, source, expiration and validation results before explicit approval. Approval covers only that immutable payload and profile; no delegation of privileges to the agent. MCP and CLI cannot approve their own or other proposals, mutate an approved payload, or invoke its execution via an alternate endpoint. Revisions or changes require a newly reviewed proposal. The same normal domain validations, financial lifecycle restrictions and confirmation rules apply to GUI execution. Under Option B protect the review/approval endpoint with independently authenticated GUI identity/user presence as in SVC-03; ordinary same-user IPC must not impersonate review.

PROP-03: Lifecycle: Pending → Rejected/Expired/Invalidated, or Pending → Approved → Executed/Failed/Stale. Revalidate exact payload, expiry, profile, relevant record revisions, proposal state and source authorization/grant before execution. If any relevant state changed, do not silently adapt an approved operation; mark stale/invalidated and require a new review. When MCP write permission is revoked, all its pending proposals are invalidated; re-enabling does not revive them. Enforce invalidation at review/execution even if materialized status cleanup has not yet run (e.g. crash between policy commit and business DB update); coordinate through the policy guard and persisted revocation/grant revision. Pending proposals may not authorize a write after source revocation. Do not hold a lock across the interactive review; re-acquire authorization and transaction coordination at execution. Expiration defaults and retention of terminal proposals are implementation parameters to document and test.

PROP-04: Execute through the same typed application service as the corresponding GUI business operation. Make state transition, business mutation and audit/result linkage atomic for DB operations; use recoverable staged publication for documents/files under existing TPL and FILE invariants. Guarantee idempotent approval/execution retries and concurrent review; crash recovery must distinguish executed from unexecuted without duplicate issuance, payment or refund. On failure expose a structured result and do not silently retry changed or expired payloads. Preserve proposal provenance, review and terminal outcome in the profile's audit/portable business data, while imported/restored proposals are inert historical records, not authorization grants; review must not revive obsolete pending actions. Do not include live local authorization policy or credentials in the business archive. Audit ordinary external mutations as well as approved proposal execution.

### 10.14 Catalogue and proposal acceptance gates (MVP)

| ID | Scenario | Required outcome |
|---|---|---|
| CAP-T01 | Registry coverage and all nine policy combinations for every allowed/denied operation | No unclassified operation, field or alias bypasses registry; independent CLI/MCP enforcement. |
| CAP-T02 | MCP update/create/clone/convert includes nested forbidden financial/master/admin fields | Reject unauthorized fields with no unintended partial change; valid ordinary edits still work. |
| CAP-T03 | Attempt finalization, payment posting, allocation, VOID, destructive/maintenance actions from MCP with Read & write or explicit confirmation | Denied, including indirect calls; GUI and permitted confirmed CLI operations work. |
| CAP-T04 | Read-only simulation, draft generation, export and backup | Only permitted pure simulations/external CLI outputs succeed; managed-state/draft/proposal mutations denied. |
| CLI-T02 | Hierarchical commands, locale switches, JSON/CSV and stderr separation, all defined exit codes | Stable identifiers and machine-readable contract; no sensitive data in denied output. |
| CLI-T03 | Confirm exact plan, concurrent changes, retry with same/different idempotency key | Stale plan rejected; exact plan executes once; different payload rejected; no numbering gap caused by simulation. |
| MCP-T03 | Tool discovery, pagination, bounds, invalid inputs, stale tools and mixed read/write tool invocation | Accurate exposure; backend denies stale or unauthorized operation; structured errors and bounded output. |
| MCP-T04 | Attempt attached-file content retrieval through tools/resources, preview, article association and arbitrary paths | No protected file content or arbitrary path access; authorized structured text and metadata available. |
| PROP-T01 | Create/simulate proposal for EUR 1,200 payment with allocations EUR 1,000 + EUR 200 | Simulation has no persistent effects; persisted pending proposal has no financial effects or reserved numbers; Read-only creation denied. |
| PROP-T02 | GUI review exact proposal, reject or approve; try external self-approval and changed payload | Only explicit GUI approval can execute exact action; rejected or modified proposal cannot execute. |
| PROP-T03 | Expiry, changed invoice balance/revision, profile mismatch, source permission revocation and later re-enable | No stale/expired/revoked proposal executes; re-enable never revives it; new review required. |
| PROP-T04 | Concurrent approval/retry, crash before/after commit and staged document publication | At most one business action, recoverable audit/result and no duplicate financial records. |
| PROP-T05 | Backup/import/restore with pending and approved proposals | Preserve historical evidence without reactivating stale execution authority or imported policy. |
| PROP-T06 | Same catalogue and proposal tests on local backend and future IPC backend | Identical allowed domain results; in protected mode spoofed GUI approval rejected using authenticated identity. |


## 11. Future releases (not MVP)

CAT: Native weighted-count calculator with exact decimal weights/quantities, manual entry, reusable versioned global/client/service schemes, import modern Trados Studio/memoQ/Phrase and generic CSV/TSV after real fixtures verify formats; legacy logs where feasible. Preserve original analysis, categories, applied percentages, raw/weighted counts, rounding, overrides and linkage to quotes/jobs. Updating a scheme never changes issued amounts. No external original CATCount executable dependency. Provide GUI/CLI/MCP later. Any GUI validation exercise of CATCount is limited to the interactive matrix and reactive calculations on synthetic data.

SYNC: Independent Google Calendar and Tasks adapters, optional OAuth with secure token storage, dedicated calendar/task list, selective data disclosure and durable sync mapping/outbox, retries/deduplication/conflict handling. WordLedger remains authoritative; start one-way, optional completion feedback later. Calendar supports timed deadlines and work periods; conventional Google Tasks API due field is date-only. Remote deletion must not delete local business record. No Google login/network dependency in MVP. Preserve local deadline data from day one.

COUNT: AnyCount replacement for raw words/characters/lines/pages and custom units, multi-file and per-file results, consistent documented counting policies, local parsing of common documents, OCR later where useful. Distinguish weighted CAT analysis from raw document counting.

REP: Read-only SQL against versioned reporting views, visual query builder, saved queries with parameters, pivot and custom report designer, printable templates and portable report definitions. Execution limits and authorizer safeguards, never arbitrary SQL through MCP. Migrate/translate legacy SQL dialects and `.PX15` where feasible; preserve originals regardless. Built-in operational summaries remain MVP.

CLOUD: Direct OneDrive/Dropbox API integration and remote upload verification may be evaluated only if filesystem-based backup proves insufficient. No commitment to live database synchronization or provider-specific APIs in MVP.

CUSTOM: Typed metadata-based fields and field groups, ordering, enumerations, search/filter, templates/reports integration and export/import. Avoid uncontrolled ALTER TABLE per custom field. Retire without destroying data. Legacy values imported in MVP and surfaced after activation. Any GUI validation exercise of custom fields is limited to dynamic form layout.

SEC + SVC (first planned post-MVP security release): Optional SQLCipher database encryption and all SEC-01–07 requirements, together with the protected local service in §10.8. Include verified conversion of unencrypted MVP profiles, OS/password unlock, key recovery, rotation, cross-platform restoration, and interface unlock enforcement. Execute SEC-T01–06 and SVC-T01–09 before protected profiles ship. Other future feature ordering remains undecided.

## 12. Acceptance and release sequence

1. Phase 0: Toolkit selected by owner: egui + wgpu (GTK4 + Libadwaita superseded; Libcosmic NO-GO). Prioritize the Windows target using Ubuntu cross-builds, Wine/Vulkan and native Windows CI; validate Linux/Flatpak continuously. Do not require Windows VM or physical Windows 11 desktop testing during Phase 0; native Windows 11 desktop acceptance is reserved for the final MVP release candidate. Reuse toolkit-independent historical tests, including 100,000-job virtualized grids, keyboard/accessibility, date/time editing, multiple open records, document drag-and-drop, print preview, theme/localization, GPU/backend compatibility and frame-time performance. CAT matrix and dynamic custom-field experiments remain synthetic UI spikes only. Validate dedicated CLI and MCP stdio executable launch, common installation and profile resolution on both platforms. Assess GUI usability using HIG-informed layout and interactions, not visual similarity to GNOME widgets. Do not resume prior GUI toolkits.
2. Establish persistence, schema, exact finance primitives, fixtures, standard unencrypted SQLite, age archive encryption, local/cloud-folder backup/export and migration safety; test independent recoverability before real data entry.
3. Implement clients/prices, job/project modes, quote conversion, notes, pricing and scheduling; CLI early for independent verification on isolated test profiles; production access requires GUI-managed permission policy.
4. Implement financial lifecycle, allocations and correction workflows; property-based decimal/rounding, allocation, numbering and concurrency tests; implement and validate FIN-06–11 and FIN-FX-T01–20. Compare imported real-world sanitized fixtures with original totals.
5. Folder automation and TPL-01–20: restricted Typst worker, versioned schemas, portable templates, basic customization and advanced source editing, CPU previews, PDF/PDF/A-2u validation, active legacy template migration, recoverable issuance and immutable archives. Build Italian and English templates and complete TPL-T01–16; validate multilingual output independently of GUI language.
6. GUI, remaining MVP features, approved CLI/MCP operation catalogue, field-level capability boundaries and GUI-reviewed Action Proposals (CAP-01–04, CLI-02–04, MCP-03–06, PROP-01–04); test usability with actual user workflow. Package Windows and Linux, cross-OS backup/restore and migration rehearsal; execute I18N-05 in both languages.
7. MVP acceptance: execute the physical Windows 11 acceptance gate in §12.3 using the native CI-built installer; no Windows VM stage. All mandatory requirements pass or documented owner-approved bounded exception; no unverified loss/corruption, incomplete accounting reconciliation, missing critical user workflow, failed installation or inaccessible essential controls. Deferred features must not be required for core operation. Release with migration checklist, recovery instructions, user documentation, license inventory and reproducible tests.
8. First planned post-MVP security release: implement Option B and SQLCipher together using the service-ready backend boundary; validate identity separation, host companion installation, migration/recovery and all SVC/SEC acceptance gates. Perform dedicated native Windows security validation on physical Windows hardware before shipping protected mode; the MVP Wine results are not sufficient evidence for OS-enforced isolation.
9. Remaining future releases per §11; order not yet selected.

Key end-to-end tests: import→reconcile→edit job with notes→quote conversion→invoice→partial payments across invoices→credit/refund→void/correct; price/FX change leaves posted history intact; FIN-FX-T01–20 realized and potential FX, cross-currency settlements/refunds, separate fees, multi-allocation, rounding, migration and report reconciliation; independent/project modes preserve records; Unicode and path collision; simulated crash at DB/file boundaries; legacy CAT and custom payloads retained; TPL-T01–16 (including malicious template paths, timeouts, PDF/A validation, immutable snapshots and fault-injected issuance); offline installation; GUI/CLI/MCP concurrent changes and all ACCESS-T01–10 and AUTH-T01–08 policy/backend tests; backup/restore on both platforms including original documents and exact balances; SEC-T00 and all BAK-T01–11 scenarios, plus MCP-T01–04, CLI-T01–03, CAP-T01–04 and PROP-T01–06, and independent recovery without WordLedger (SEC-T01–06 deferred to SQLCipher release). Build an acceptance matrix mapping requirements to automated/manual tests and verified TO3000 evidence.

### 12.1 Approved build and packaging requirements (MVP)

| ID | Requirement |
|---|---|
| BUILD-01 | Support Windows x86-64 cross-compilation from a pinned Ubuntu LTS container running on Podman. Use `cargo-xwin` with LLVM/Clang/LLD and Rust target `x86_64-pc-windows-msvc`. The normal Linux development workflow must not require a Windows host. |
| BUILD-02 | Version the Containerfile, Rust toolchain, dependency lockfile, cargo-xwin version and build scripts. Record SDK/CRT versions and provenance, comply with Microsoft SDK/CRT license terms, and document acquisition/cache setup. Use locked dependencies, separate build outputs per target and explicit cache keys. Reproducible environment and commands are required; bit-for-bit reproducible binaries are not assumed. |
| BUILD-03 | Build the shared Cargo workspace for native Linux and Windows MSVC from the same commit, with common schemas, tests and business logic. Build GUI, CLI, MCP and internal rendering worker together; headless binaries do not initialize graphical components. No separate MinGW production distribution is required. |
| BUILD-04 | Bundle standard unencrypted SQLite via `rusqlite` and its bundled build configuration. Verify native dependency cross-compilation and inventory all required redistributable runtime libraries. SQLCipher remains deferred to the first post-MVP security release. |
| BUILD-05 | GitHub Actions shall run automated native Linux and native Windows builds and tests on every pull request. Pin runner/toolchain and dependency versions where practical. Run applicable formatting, lint, unit, integration, contract, authorization and interprocess tests; publish logs and test results. Windows hosted CI may use Windows Server; it is not evidence of Windows 11 desktop acceptance. |
| BUILD-06 | Produce the canonical Windows release artifacts using native Windows CI and package GUI, CLI, MCP and the internal rendering worker with fonts, approved packages and applicable offline validation dependencies in one self-contained installer, with necessary permitted runtime dependencies, version metadata and checksums. Use Inno Setup for the Windows installer with per-user installation, no administrator requirement in MVP and manual updates. Produce Linux Flatpak from the matching source revision. Cross-compiled development executables are not the canonical release artifacts. |

**Distribution policy (approved):**

DIST-01: Package all MVP executables and permitted dependencies with Inno Setup on Windows. Default to per-user installation and require no administrative privileges for normal installation, upgrade or execution. Preserve business data on uninstall. Windows updates are user-initiated/manual initially; distribute version-compatible binaries together. Linux is distributed and updated through Flatpak; publication on Flathub is optional. The protected-service upgrade may need an elevated installation step; this is not an MVP prerequisite.

DIST-02: No telemetry, automatic crash uploads, mandatory account or vendor login. Keep diagnostic/crash reports local, with explicit manual export and appropriate minimization/redaction. Core business, document, backup and recovery workflows work offline; optional cloud synchronization uses independently configured provider clients. Maintain stable application identifiers; exact installer settings, package IDs, update artifacts and dependency licensing remain implementation work.

The source-code licence is still an owner decision. Do not infer open-source distribution terms from the use of Rust or Flatpak. Inventory third-party licensing and redistribution obligations separately.

Initial build spike: compile and execute the three minimal user-facing binaries with egui/eframe/wgpu, bundled SQLite and the relevant CLI/MCP stack, plus the internal headless Typst rendering worker; include age dependency builds. Exercise restricted World, PDF/A-2u generation/independent validation, CPU raster preview and worker cancellation before committing to the full stack. Validate Windows standard streams, exit status, native dependency linkage and Vulkan adapter initialization under Wine. Capture the precise working toolchain and environment. If the selected cross-toolchain or Wine renderer fails, document the blocker and obtain approval before changing the approved toolchain; native Windows CI remains available for diagnostics. No Windows VM is introduced as a workaround.

Example developer commands (illustrative, not evidence of completed builds; exact Cargo package names, SDK setup and compiler versions follow the initial spike):

```bash
# In the pinned Ubuntu build container, after provisioning Rust and LLVM:
rustup target add x86_64-pc-windows-msvc
cargo build --workspace --locked
cargo xwin build --workspace --locked --target x86_64-pc-windows-msvc
cargo xwin build --workspace --locked --release --target x86_64-pc-windows-msvc
```

Use the existing Ubuntu container with its dedicated home directory. Keep Linux and Windows outputs separate. Install Rust/cargo-xwin, Wine and Mesa Lavapipe inside that container using `wordledger-dev-setup-v2.sh`; no host-side Wine installation, GPU passthrough or NVIDIA driver configuration required. Use display integration for interactive tests. The container is not an OS security sandbox. Verify CPU Vulkan adapter selection and report actual compatibility; do not silently assume it works. Keep the Windows release installer and its build provenance available as CI artifacts.

### 12.2 Approved continuous validation strategy (MVP)

| Level | Environment | Frequency | Purpose |
|---|---|---|---|
| L1 | Native Linux / Ubuntu container and Linux host | Continuous development | Business logic, GUI and integration feedback; Flatpak checks. |
| L2 | Ubuntu container / cargo-xwin / MSVC | Continuous development, after significant changes | Build all three Windows user-facing executables and the internal worker; catch target/linkage regressions. |
| L3 | Existing Ubuntu container / Wine / Vulkan (Lavapipe) | During development | Interactive Windows-binary testing, automated compatible tests and protocol checks. |
| L4 | GitHub Actions / native Windows and Linux | Every pull request | Automated native builds and integration/concurrency tests; canonical Windows release build. |
| L5 | Physical Windows 11 x86-64 machine | Final MVP acceptance only | Native desktop, GPU, installer and complete acceptance validation. |

No local, remote or project-managed Windows VM desktop test stage is required. Hosted CI runners are retained for automated native compilation and tests; their underlying virtualization is not a request for a separate Windows VM testing environment. There is no routine manual testing on a physical Windows machine before final MVP acceptance. Windows 11 remains the primary release target notwithstanding the Linux-first development workflow.

| ID | Requirement |
|---|---|
| TEST-01 | Windows development builds must be exercised under Wine with Vulkan preferred. Select the backend explicitly through supported wgpu/eframe configuration (e.g. `WGPU_BACKEND=vulkan` if the application honors it). Confirm actual adapter/backend in diagnostics. Do not require DX12 translation for Wine development. Wine is a development tool, not a supported production platform. |
| TEST-02 | Maintain automated cross-platform tests and compatible Windows-target tests under Wine where feasible. Native Windows CI is mandatory for target-specific regressions; record environment-specific skips, failures and limitations rather than reporting them as passes. |
| TEST-03 | Use a dedicated Wine prefix and synthetic or sanitized isolated profiles. GUI, CLI and MCP Windows executables must share the same prefix/profile and authorization store during integration tests. Never use live production business data or actual cloud backups in automated tests. Keep Wine stdout diagnostics out of MCP protocol streams. |
| TEST-04 | The final MVP release candidate must pass the physical Windows 11 acceptance gate in §12.3; Wine or Windows Server CI cannot substitute for this gate. No Windows VM tests or intermediate physical desktop milestones are required. |
| TEST-05 | Validate native wgpu GPU adapter selection, rendering stability, performance and applicable display/driver behavior on the physical Windows 11 machine before release. Wine performance figures are development indicators, not native Windows benchmarks. |
| TEST-06 | Exercise authorization and database concurrency with independent OS processes on Linux and native Windows CI, and use Wine for preliminary Windows-binary checks. Repeat required native desktop integration scenarios in final acceptance. Maintain the existing ACCESS/AUTH, backup and recovery gates. |

Illustrative Wine launch (inside the existing Ubuntu container, after setup; use actual installed executable names):

```bash
source ~/.local/share/wordledger-dev/env.sh
wordledger-wine ./wordledger.exe
wordledger-wine ./wordledger-cli.exe --help
```

For Cargo cross-tests, use the configured target runner in the container; it must preserve stdout, stderr and exit status. Execute standalone Windows test binaries through the same configured Wine wrapper. A Linux-native MCP harness may spawn `wine /path/to/wordledger-mcp.exe --transport stdio` with the same test prefix and clean redirected protocol streams. Test the actual authorization policy; never add a production bypass for the runner.

### 12.3 Final physical Windows 11 MVP acceptance gate

Use the canonical native-CI release-candidate installer on a physical Windows 11 x86-64 machine. Record the OS build, hardware/GPU and driver, display configuration, application version/commit, installer checksum, test fixtures and evidence. Complete the existing requirement-to-test matrix and the following checks, using standard-user operation wherever applicable:

| Area | Acceptance coverage |
|---|---|
| Deployment | Clean installation, upgrade, uninstallation without business data deletion, required runtime dependencies bundled, all three user-facing binaries and internal worker present and version-compatible; licensed fonts/packages and selected offline validation dependencies packaged. |
| GUI and GPU | Actual native wgpu renderer, startup, large-grid scrolling and responsiveness, layout, light/dark themes, keyboard/accessibility (including Narrator where applicable), DPI and display behavior, input/IME, error handling. |
| Windows desktop integration | File dialogs, paths/Unicode, clipboard, drag-and-drop, external file/folder opening, printing and document preview. |
| CLI/MCP | PowerShell/cmd command execution, exit status and redirection, real stdio client connection, independent modes, disabled-by-default and GUI-exclusive policy changes, runtime revocation, GUI closed and concurrent processes; operation/field allowlists, typed CLI confirmation plans, MCP attachment exclusion and GUI-only proposal review, stale/revoked proposal rejection and exactly-once execution. |
| Business data | Core end-to-end workflows, migration/reconciliation, historical prices/FX, multi-currency allocations, refund FX, potential valuation, fee reconciliation, document consistency, crash/recovery and transaction integrity. |
| Documents and backup | TPL-T01–16 as applicable, including Typst CPU preview, offline PDF/PDF/A-2u validation, both template editing modes, localized templates, immutable archival snapshots and independent reconstruction; local and OneDrive/Dropbox folder backup destinations, encrypted archives, verification, retention, recovery without WordLedger and cross-platform restoration. A successful local publication is not proof of remote cloud upload. |
| Localization | Italian default, complete English interface and documentation, independent client document language and locale, stable machine-readable CLI/MCP output. |

Wine and Windows Server CI do not establish native Windows 11 accessibility, GPU/driver performance, desktop-shell integration, cloud-provider behavior, installer correctness or OS security isolation. Native desktop-specific defects found during the final acceptance stage must be corrected and the affected acceptance tests rerun on the physical machine before release; the final stage may include necessary retests. No mandatory test is waived merely because native desktop testing is deferred. This schedule accepts the risk of discovering platform-specific defects late, not the risk of shipping known critical defects or unverified required behavior. The first post-MVP security release has its own dedicated native security gates (§10.8–10.9); Wine is insufficient for Windows Services, NTFS ACLs, peer identity and token enforcement.

### 12.4 Acceptance tests for approved workflow, document management, ancillary features and distribution

These MVP gates supplement existing UX, TPL, BAK, CAP and platform tests; they do not widen CLI/MCP capabilities or require Windows VM testing. PDF/A alternative is included in TPL-T08, and backup onboarding/defaults in BAK-T09–11.

| ID | Scenario and required result |
|---|---|
| WF-T01 | Fresh install defaults to Mixed; create both project-bound and independent jobs for one client; preserve same-client invariant and invoice eligible jobs across projects. |
| WF-T02 | Switch between Project, Independent and Mixed; enforce creation rules in all three interfaces, keep old records visible and billable, do not move folders or change relationships automatically. |
| WF-T03 | Explicit reassignment/detachment and accepted-quote conversion; enforce membership, financial locks and same-client constraints, preserve origin and immutable historical documents, audit changes. |
| FILE-T01 | Drag/drop copies by default; explicit move/link/adopt, configurable folders and rename; stable associations and no unintended relocation or overwrite. |
| FILE-T02 | External add/modify/remove/rename; rescan identifies changes, retains missing references and allows relinking; ambiguous matches require review; archived-file alteration is reported without replacing original provenance. |
| FILE-T03 | Back up/restore managed files and linked references, with linked contents included only by explicit selection; deletion confirms and uses trash where supported, with permanent-deletion warning otherwise; immutable finalized artifacts protected. |
| OTHER-T01 | Dashboard visibility/order, saved compound filters and global search over records/notes/Work Notes/Markdown; no attached-file-content indexing; custom statuses cannot alter structural financial state. |
| OTHER-T02 | Time tracking with pause/resume, close/restart/crash recovery, audit correction and explicit billable-duration transfer; per-job totals reconcile. |
| OTHER-T03 | Hierarchical Markdown knowledgebase with attachments, external edit reconciliation and search; day/week/month/timeline calendar, in-app and desktop reminder delivery where supported. |
| OTHER-T04 | CSV/XLSX import with preview/mapping and duplicate/error handling; CSV/JSON/XLSX export, authorized data only; preserve independent portable archive format; printable Italian/English account statement reconciles with authoritative totals. |
| DIST-T01 | Native CI-built Inno Setup installer installs and upgrades per user without elevation; all binaries version-compatible; uninstall retains business data. Verify at final physical Windows acceptance. |
| DIST-T02 | Flatpak install/update with same data and policy contract; offline core operation, no account, telemetry or crash upload; local diagnostics manually exportable and appropriately redacted. |

## 13. Sources and open decisions

Project primary sources (page numbers refer to the supplied PDFs):
- `Most important fields for the user.png`: highlighted editor fields and excluded/low-priority tabs; Work Notes retained by explicit user instruction.
- `TO30003DWorkflowModesGuide.pdf`, pp. 2–5: modes, conversion, invoice/payment workflow.
- `TO30003DFolderAutomationGuide.pdf`, pp. 3–9: folder layout, naming, related folders, relocation; FTP section excluded.
- `TO3000V10DatabaseScheme.pdf`, p. 1: historical tables, keys, financial allocations and custom metadata; not current 3D schema.
- `TO30003DHelp.pdf`, pp. 13–20 (migration), 29–55 (grid/navigation), 64–89 (settings), 99–193 (business entities), 209–215 (calendars/reports/knowledgebase), 224–261 (currency/templates), 262–288 (import/counting/time/mass actions), 289–304 (queries/reports). Main document is 3D+.
- `TO30003DRTFTemplatesGuide.pdf`, pp. 4–37: syntax, output documents and variables.
- `ExportingTO30003DDataGuide.pdf`, p. 2: query/simple exports and CSV.
- `TO30003DCustomQueriesGuide.pdf`, pp. 3–10; `TO30003DCustomReportsGuide.pdf`, pp. 3–13: deferred query/report authoring; originals preserved.

Additional primary migration evidence (owner-provided 6 December 2026): `TO3000-3D-schema.sql` (actual 5D DDL), `Identificazione del database.csv`, `Versione del database.csv`, `DB-01 Inventario delle tabelle.csv`, `DB-02 Colonne e tipi di dato.csv`, `DB-03 Logica implementata nel database.csv`, `DB-04 Trigger.csv`, `DB-05 Application Version.csv`, and reported FIN-T01–09, FIN-T04B, FIN-T05B and FIN-T08/09 clarification results. See §§5.2–5.3 and 8. No record-level business data export or database connection has been supplied/tested here.

External technical references: [GNOME HIG](https://developer.gnome.org/hig/), [egui](https://github.com/emilk/egui), [eframe](https://docs.rs/eframe/latest/eframe/), [wgpu](https://wgpu.rs/), [egui_extras](https://docs.rs/egui_extras/latest/egui_extras/), [AccessKit](https://github.com/AccessKit/accesskit), [Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk), [Windows standard handles](https://learn.microsoft.com/windows/console/getstdhandle), [SQLite backup](https://www.sqlite.org/backup.html), [SQLite WAL](https://www.sqlite.org/wal.html), [Typst documentation](https://typst.app/docs/), [Typst open source](https://typst.app/open-source/), [Typst PDF](https://typst.app/docs/reference/pdf/), [ODT format description](https://wwws.loc.gov/preservation/digital/formats/fdd/fdd000428.shtml), [Pandoc manual](https://pandoc.org/MANUAL.html), [MCP specification](https://modelcontextprotocol.io/specification/latest), [Google Tasks task resource](https://developers.google.com/workspace/tasks/reference/rest/v1/tasks), [Flatpak sandbox](https://docs.flatpak.org/en/latest/sandbox-permissions.html).

Typst integration references: [Typst World](https://docs.rs/typst/latest/typst/trait.World.html), [typst-render](https://docs.rs/typst-render/latest/typst_render/), [Typst PDF standards](https://typst.app/docs/reference/pdf/), [veraPDF validation](https://docs.verapdf.org/validation/). Pin versions in the initial spike; these links describe capabilities, not completed integration tests.

Build and validation references: [Rust Windows MSVC target](https://doc.rust-lang.org/rustc/platform-support/windows-msvc.html), [cargo-xwin](https://github.com/rust-cross/cargo-xwin), [Cargo target runner configuration](https://doc.rust-lang.org/cargo/reference/config.html#targettriplerunner), [Wine](https://www.winehq.org/), [GitHub-hosted runners](https://docs.github.com/en/actions/using-github-hosted-runners/about-github-hosted-runners), [Podman](https://podman.io/).

Authorization/service references: [SQLite rollback-journal locking](https://www.sqlite.org/lockingv3.html), [Windows named-pipe security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights), [Windows client impersonation](https://learn.microsoft.com/en-us/windows/win32/ipc/impersonating-a-named-pipe-client), [Windows UAC](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/user-account-control/how-it-works), [Flatpak sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html).

Additional technical references: [SQLCipher](https://github.com/sqlcipher/sqlcipher), [SQLCipher API](https://www.zetetic.net/sqlcipher/sqlcipher-api/), [rusqlite](https://github.com/rusqlite/rusqlite), [age format and tooling](https://github.com/FiloSottile/age), [rage](https://github.com/str4d/rage), [Windows DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/), [Secret Service specification](https://specifications.freedesktop.org/secret-service-spec/latest/).

Decisions requiring verification/approval: multiple business profiles are explicitly excluded (EXCL-MULTIBUSINESS), not an open decision; approved §10.10–10.14 catalogue, CAP-01–04, CLI-02–04, MCP-03–06 and PROP-01–04; exact typed tool/command schemas, bounded pagination, field registry, proposal expiration/retention, revocation coordination and execution recovery require implementation validation; no direct definitive financial operations through MCP; approved Ubuntu LTS/Podman, cargo-xwin/MSVC, Wine/Vulkan, native Windows GitHub Actions and physical Windows 11 final acceptance only; exact pinned toolchain/SDK, Wine compatibility and Inno Setup integration still to validate; no Windows VM required; 5D DDL, inventories, all trigger bodies and internal schema version acquired; record-level mapping/reconciliation and separate 3D migration coverage remain unverified; egui/eframe/wgpu version compatibility, GPU backends, Flatpak runtime, Windows packaging, performance, accessibility, HIG-informed layout/usability, lightweight design-system and desktop integration validation; approved TPL-01–20 architecture, both editing modes and PDF/A-2u default; pin compiler and resource limits, validate restricted World and worker protocol, choose offline per-output PDF/A validator packaging and validate the approved explicit ordinary-PDF alternative, verify template usability, independent reproduction and active RTF conversion fidelity; approved default Disabled for both interfaces and local per-profile policy storage; approved SQLite rollback-journal policy guard and service-ready backend contract; lock fairness, timeouts, read-only hot-journal behavior and platform concurrency remain to be tested; approved age archive architecture with packaging and cross-platform recovery still to validate; SQLCipher and Option B jointly prioritized immediately after MVP; key wrapping, protected GUI identity/user-presence, distinct external caller identities, IPC protocol, secure key storage under service identity, host service packaging for Flatpak, upgrade-policy default and inner snapshot encryption strategy require validation or owner approval as stated in §10.8; approved separate GUI/CLI/MCP executables, joint installer/update, shared policy enforcement and Windows/Flatpak launch validation (exact executable names provisional); editable ODT/DOCX deferred outside MVP; printable account statements and all three workflow modes approved, Mixed default; common discount/tax bases and representative financial fixtures established; payment FX and VOID/DELETE turnover semantics confirmed, FIN-06–11 approved for MVP (cumulative residual allocation, symmetric negative ties, credit-note/refund FX, cross-currency settlement, non-destructive as-of valuation and separate bank fees); these product decisions are closed, while implementation/property tests, historical as-of data completeness, migrated rate/amount evidence, remaining source precision edge cases, manual phantom storage, proposed adjustment-history UX improvement and source numbering edge cases require validation or approval as applicable; existing WordLedger issued-number non-reuse policy retained; Italian electronic invoicing and SDI are approved product exclusions (EXCL-FISCAL), not open implementation decisions; approved ancillary MVP baseline, managed/linked document policy, CSV/XLSX imports and CSV/JSON/XLSX exports, 24-hour encrypted backup defaults with 14/8/12 retention and 48-hour staleness warning, per-user Inno Setup and Flatpak distribution; implementation validation for external-file reconciliation, source numbering/status compatibility, notification support, import/export correctness, recovery, provider folders and packaging remains necessary. Owner decisions still to close: source code licence, detailed source-to-target migration mapping and development/specification organization; previously identified post-MVP security design choices and remaining financial migration/compatibility questions are retained as applicable. No production code, encryption/key recovery, cloud-folder synchronization, access-control implementation, Typst worker/validation or renderer compatibility, migration or benchmarks tested by this specification update. Original full research report unavailable; reconcile this baseline against it if recovered.
````
## 22. UI-CANON-0.7 amendment (awaiting ratification)

**Status: PROPOSED, awaiting ratification.** Sections 1 to 21 are the ratified UI-CANON-0.6 and are not edited. Ratification is an owner decision (OQ-03) and stays an open blocker; until the owner approves it, every row below is a proposal and the coverage matrix marks the rows it resolves PROPOSED, never COVERED. Nothing here adds a token, a product scope or a requirement: each rule uses the roles of 2.2, the scale of 2.4 and the components of section 9, and it records what M6 (FR-58) built or needs.

**Amendment ID:** `UI-CANON-0.7-PROPOSED`. **Base:** `UI-CANON-0.6-20261212`. **Answers:** OQ-16 (missing actions and states; template transfer and folder layout) and OQ-28 (issuer identity and validator settings). **Records:** the components and states that the M6 views added (grid, saved views, open-record strip, job-progress rows, proposals, migration reconciliation).

### 22.1 Gap index

| Anchor | Question | Resolves | Source of the gap |
|---|---|---|---|
| [AM-01](#am-01) | OQ-28 | V32 has no issuer identity group | `features/settings/issuer.rs` |
| [AM-02](#am-02) | OQ-28 | V32 has no validator setting | `features/settings/documents.rs` |
| [AM-03](#am-03) | OQ-16 | V28 and V118 have no action that exports a template bundle | `features/templates/transfer.rs` |
| [AM-04](#am-04) | OQ-16 | V35 lists three folders only and names no unavailable-root state | `features/settings/folders.rs` |
| [AM-05](#am-05) | M6 | C38 to C42 grid on the shared widget | `widgets/grid/view.rs` |
| [AM-06](#am-06) | M6 | Saved-view bar (no component names it) | `widgets/grid/view_bar.rs` |
| [AM-07](#am-07) | M6 | Module navigation holds every module | `shell/routes.rs` |
| [AM-08](#am-08) | M6 | C66 words and states | `shell/strip.rs` |
| [AM-09](#am-09) | M6 | C48 with several jobs | `executor/strip.rs` |
| [AM-10](#am-10) | M6 | V100 to V102 and C75 as built | `features/proposals/view.rs`, `review.rs` |
| [AM-11](#am-11) | M6 | C60 reconciliation as built | `features/migration/view_report.rs` |

Gaps that this amendment does not resolve keep their `CANON GAP` comment: native file choosers (C34), the "Now" shortcut (C20), the workflow-mode and field-type items of 14.5 and every gap not named in 22.1. They are listed for the owner in 22.4.

### 22.2 Resolved gaps

<a id="am-01"></a>
#### AM-01 Issuer identity group in V32 (OQ-28)

V32 Business settings gains one **Issuer** group, a C55 group between "Document numbering" and "Documents". Geometry: C55 (max 900, rows 56-64, section spacing 24). Fields, each a C27 single-line input except the address and payment details, which are C28: legal name (required), address, country, VAT ID, tax code, e-mail, phone, payment details, logo. The logo is a path (C34 typed, with a stored-logo line and a Remove action) until a native chooser exists; the path is read by the backend, never by the view.

| State | Rule (roles of 2.2) |
|---|---|
| Default | Read-only rows: `muted` label, `text` value, one Edit button; an unset value is a not-set word in `faint` |
| Hover / focus | Edit button as C01 secondary; 2pt `focus` outline, never clipped by the row |
| Active | Edit opens the same group as editable rows; Save is the only primary action (`accent`, `on_accent`) |
| Disabled | `disabled`, `disabled_text`, with the reason in words when the owner lacks the Business root |
| Loading | One loading line in `muted`; the group keeps its place in the list |
| Error | A missing required field names the field in a `danger` line with an icon beside the control; Save stays reachable; a refused save changes nothing |
| Empty | A new profile shows the rows as not set, with the Edit button; the legal name is requested before the first document is issued |
| Dark | Same roles; no hex in view code |

Rule: a save is one explicit transaction (C55); nothing is written while typing.

<a id="am-02"></a>
#### AM-02 PDF/A validator setting in V32 (OQ-28)

V32 gains a **Documents** group (C55) that holds the offline PDF/A validator: state (ready, not configured, not runnable, version unreadable), path, version, Change and Remove. The path is typed (C34 interim). A state is always a word plus an icon, never colour alone: ready uses `success`, the three unavailable states use `warning`. An unavailable validator never blocks the ordinary-PDF alternative; it only states that PDF/A-2u output is "not evidenced" until a validator runs. States as AM-01; Empty is "not configured" with the Change action as the single next step.

<a id="am-03"></a>
#### AM-03 Template bundle export (OQ-16)

V118 (version history) gains one action per version: **Export bundle**. It opens an inline step in the same route (no modal): back link, title naming the version number, a typed path field (C34 interim), one primary Export button and a result line. V119 (import) keeps its rule that a refused bundle stores nothing and an accepted bundle is stored as a **draft**, never published; its result reports the file count and the font and warning lists.

| State | Rule |
|---|---|
| Default | Path empty, Export disabled until a path is typed |
| Hover / focus / active | Standard C01 states; focus outline 2pt `focus` |
| Disabled | Export off while the path is empty or an export runs |
| Loading | An exporting line in `muted`; Back stays enabled; the work runs on the worker |
| Error | Refusal in a `danger` line with its reason (path unusable, unsafe entry, too large) and no partial file |
| Empty | A template with no published version offers no export; the line says so |
| Done | One `success` line with icon and a done word; the path remains editable |
| Dark | Same roles |

<a id="am-04"></a>
#### AM-04 Folder layout in V35 (OQ-16)

V35 lists, besides Incoming, Work and Outgoing, the **client**, **project**, **job** and **Business-root** subfolder names as C27 fields. A subfolder is renamed, never added or removed, because default places are positional. Renaming shows a preview line with the count of folders that would be renamed before Save. An **unavailable root** is one `warning` line with icon under the path, next to Relocate; it blocks nothing except actions that need the root, and each such action names the reason beside it (C41 rule). A profile with no root shows one choose-root action as its empty state.

<a id="am-05"></a>
#### AM-05 Shared grid (C38 to C42, M6)

The grid widget implements C38 to C42 with these recorded departures, which become the rule until a table dependency is approved:

- The table is a virtualized `ScrollArea` with fixed row height (36 standard), not egui_extras `TableBuilder`; only visible rows are laid out.
- Sorting is **single-key**, across all matches on the backend; Shift multi-sort (C39) is withdrawn. A header menu is the keyboard alternative and states the direction in words.
- The footer (C42) states the loaded count and, for counted lists only, the total. A scoped amount total is not shown for a list the backend does not total; it is never a sum across currencies.
- Default column widths sum to at most 750pt plus the 36pt check column so the M3/M4 minimum window (960pt) shows every default column.
- Selection is by row ID, capped (500); "all matches" is an explicit second step (C41) and any filter change cancels it.

| State | Rule |
|---|---|
| Default | Header 36 (`subtle`, `muted` label), rows 36 (`surface`), 1pt `line` separators |
| Hover / selected | Hover tint `subtle`; selected `selection` plus a leading check, never tint alone |
| Focus | 2pt `focus` outline on the focused row or header, visible over selection |
| Active | Pressed header shows the sort arrow in `accent` |
| Disabled | Controls `disabled`/`disabled_text` with the reason; a locked column shows no resizer |
| Loading | First page: a single "Loading" row; next pages: footer says "Loading more" and rows stay |
| Error | A `danger` line above the rows with a Retry action; loaded rows stay readable |
| Empty | "No matching records" (V42) when filtered; the module's own empty text otherwise |
| Dark | Same roles |

<a id="am-06"></a>
#### AM-06 Saved-view bar (M6)

No canon component names it. It is defined as a **C28 menu plus C29 field plus C51 confirmation** above the grid: Apply (menu), Save as, Update, Rename, Delete. Delete asks C51 and never runs on Enter. A view stores the column layout, group, filter and sort; applying a view whose column no longer exists drops that column and says so in one `info` line. States: Default (menu closed, current view name in `text`); Hover/focus/active as C28; Disabled when the backend refuses views (reason beside it); Loading while the list loads; Error is a `danger` line naming the problem code's message and keeping the grid unchanged; Empty reads "No saved views" with the Save action only; Dark: same roles.

<a id="am-07"></a>
#### AM-07 Module navigation list (M6)

The navigation (216 expanded, 56 rail) lists the modules in one flat order: Home, Clients, Catalog, Prices, Projects, Jobs, Quotes, Invoices, Credit notes, Payments, Refunds, Batch, Accounts, Rates, Files, Templates, Proposals, Dashboard, Calendar, Time, Knowledge, Transfer, Settings and Protection. Documents has no module of its own (section 10), the search results open from the search box, and Migration stays out of the list until its owner-approved entry exists. Section 10 links to batch, accounts and rates from records and from settings stay the preferred paths; the list entries remain until those links exist. The order is a code constant matched by the navigation tests; each entry's accessible name is its title.

<a id="am-08"></a>
#### AM-08 Open-record strip words and states (C66)

C66 is shown only while more than one record is open. Each tab is 120 to 240 wide and 36 high: title (ellipsized, full title in the accessible name), a close button and a dirty dot. Every state is also in the accessible name, so no state rests on colour or the dot alone: **unsaved**, **conflict** (`danger` icon and word) and **other dataset** (`warning` icon and word). One `info` line under the strip states that drafts were kept from another dataset; C50's banner is not drawn. Hover: `subtle`; focus: 2pt `focus`; active tab: `selection` with an `accent` underline of 2pt; disabled: not applicable (a tab is always closable; closing a dirty tab asks C51). Loading and Empty: not applicable, the strip is absent with one record. Dark: same roles. Words (close, unsaved, conflict) belong to the message catalog in both languages.

<a id="am-09"></a>
#### AM-09 Job progress rows (C48 with several jobs)

C48 shows the stage of a running job and the way to cancel it. With several jobs, **one row per running job** that has announced a stage is stacked above the module content: a spinner, the stage as text (never an invented percentage) and a Cancel button. Cancel is a secondary button, disabled once cancelling has started (`disabled_text`). A job that has not announced a stage has no row; a finished job leaves its row and its outcome is reported through C49 and the module. Failure text uses `danger` with an icon. Default, Hover, Focus and Active follow C01; Loading is the stage text itself; Empty means no rows (the region takes no height); Dark: same roles.

<a id="am-10"></a>
#### AM-10 Action proposals as built (V100 to V102, V135, C75, C76)

- **Inbox (V100/C75):** columns action, target, origin, created, state; rows 40; one filter, by state (prepared, approved, rejected, executed, stale, expired), default All. Created shows the stored instant as UTC text until a regional time zone exists. A state is a word, never colour alone. Selecting or pressing Enter on a row opens its review and never executes (C75 acceptance).
- **Review (V101/C76):** the stored plan stands beside a fresh dry run; every figure is the backend's. Each decision button is enabled only when the backend review allows it and shows the refusal reason when not; Enter never decides (C51). Where the record a proposal changes cannot be opened, the panel states the reason and the next step in words (V102). Batch commit proposals list their consequences and leave item tables to the batch module.
- **Outcome (V135):** one result line with icon: executed (`success`), refused or stale (`warning`), failed (`danger`).

| State | Rule |
|---|---|
| Default / hover / focus / active | C75 rows with `selection` on selection; 2pt `focus`; buttons per C01 |
| Disabled | Approve, Reject and Execute are `disabled` with the backend's reason |
| Loading | "Loading" in the inbox; in the review the stored plan shows and the fresh plan says "Checking the current record" |
| Error | `danger` line with Retry; the stored plan stays readable |
| Empty | "No proposals" with one sentence on where proposals come from |
| Dark | Same roles |

<a id="am-11"></a>
#### AM-11 Migration reconciliation as built (V77, V107, C60)

The reconciliation lists, per table and per currency, the source count and the staged count as exact numbers (the money totals are posted minor units, shown as integers under a heading that says so). A row states **whether the backend listed a discrepancy**; the interface does not compute a difference or a reason, because the contract gives none and a difference would be a financial formula in the adapter. While any discrepancy is listed, **Accept stays disabled** and the reason is on the row. The confirmation names the retained prior dataset in words. States: Default (rows 36, exact numeric text right-aligned); Hover/focus/active as C40; Disabled (Accept with reason in `disabled_text`); Loading (stage text and Cancel, as AM-09); Error (`danger` line, nothing activated); Empty ("Nothing to reconcile", Accept disabled); Dark: same roles. Needs-review cells keep the C40 amendment of 14.5.

### 22.3 Consequences for the coverage matrix and the source

- `docs/traceability/canon-coverage-matrix.md` marks the rows of FILE-01, TPL-03 and TPL-12/TPL-13 **PROPOSED** and cites AM-01 to AM-04. Rows that this amendment does not resolve (TPL-06, TPL-18) keep PARTIAL.
- Each resolved `CANON GAP` comment in the source now cites `UI-CANON-0.7 amendment AM-nn` and keeps no other text of the gap; the comments are text only and change no code.
- Tests: `tests/test_canon_amendment.py` pins the digest of sections 1 to 21 and checks this section, its anchors and the citations.

### 22.4 Open items and blockers

- **Ratification (OQ-03): open, owner decision.** Until approved, this section is not normative; implementation follows it only as a record of what shipped.
- Not resolved here and kept as `CANON GAP`: native choosers (C34), the "Now" shortcut and local time zone (C20), editable import mapping (C67), per-value review links (V99), a language and a currency as finite choices, and the items listed as outstanding in 14.5.
- No mockup exists for any amended or added view or state in this section; no runtime, theme, width, keyboard or screen-reader review was run for it (14.2 step 4). Native Italian review of the catalog words is pending (OQ-02).
- The Italian term for "job" differs across catalogs (incarico, commessa, lavoro); the owner has not chosen one.

## 23. UI-CANON-0.8 amendment (owner decisions of 19 December 2026)

**Status: PROPOSED.** The owner approved the decisions below in the project thread on 19 December 2026 (UX and design system review). They are recorded here as text and wait for the formal ratification of section 22 and this section (OQ-03). Sections 1 to 21 are not edited. Nothing here adds a token: every rule uses the roles of 2.2, the scale of 2.4 and the components of section 9.

<a id="am-12"></a>
#### AM-12 Grouped module navigation (C04; replaces the flat list of AM-07)

The navigation lists the modules in four groups, each under a small section label (2.3, 11/600, upper case, `muted`) that the owner can fold; every group starts open. **Workspace:** Home, Dashboard, Calendar, Clients, Projects, Jobs, Quotes, Time. **Finance:** Invoices, Credit notes, Payments, Refunds, Client accounts, Batch operations, Prices, Exchange rates. **Resources:** Files, Templates, Knowledgebase, Service catalog. **System:** Proposals, Import and export, Settings, Data protection. Rows are 32pt (the compact control height of 2.4) so the groups fit a 900pt window. The current module has `selection` fill and a 3pt `accent` marker. Each group label is a Tab stop before its modules. Merging Home and Dashboard into one "Today" view is approved and is later work.

<a id="am-13"></a>
#### AM-13 Action order (C31, C51)

On every platform the buttons follow the Windows order: the action first, Cancel rightmost, right-aligned. The commit bar keeps Tab in reading order (Save, then Cancel). A C51 confirmation keeps Cancel focused and first in Tab order, Escape cancels and Enter never accepts. Primary actions (New, Save, Record) use `accent` with `on_accent`; actions that end or remove something use `danger` on `danger_bg` with a `danger` border (C12). The mockups were updated on 19 December 2026 to show this order wherever an action stands beside Cancel or a second action.

<a id="am-14"></a>
#### AM-14 Grid width and status marks (C38 to C43)

A grid draws its columns up to 1.6 times their stored widths so that a wide window is filled; the stored widths, the 750pt rule of AM-05 and resizing stay as they are. A status label has one mark per tone, so it reads the same without colour: neutral ●, success ✓ (`success`), warning ⚠, danger ✖. Success marks completed jobs and projects, settled invoices, done follow-ups and executed proposals. The mockups were updated on the same date to draw these marks in place of the coloured dots. Those edits to AM-13 and AM-14 changed 277 of the 282 ratified images in place, so their bytes no longer match the package hashes recorded in section 14; the ratified text of that section stands as the record of the 0.6 package.

<a id="am-15"></a>
#### AM-15 Undo for archiving (C49)

Archiving a client or a contact runs without a C51 confirmation; once the backend has archived it, a toast above the record names it ("Archived: {name}") with Undo and Dismiss. Undo unarchives at the record's revision then, and only while that record is open; leaving the record, a new archive or 8 seconds close the toast. Ctrl+Z undoes while no text field has the focus. The toast uses `info` on `info_bg`, never blocks, and a refused archive shows no toast. Every other confirmation stays.

Catalog entries and prices keep their C51 confirmation for now: their writes answer without the record, so the revision that an unarchive needs is not known after the archive, and every price write is one the owner confirms. Undo for them needs the write to return the record (backend change, owner decision).

Reference images: [Light](mockups/AM15-archive-undo-light.png) · [Dark](mockups/AM15-archive-undo-dark.png). The backdrop is the V08 grid; in the app the toast stands above the open client record.

![AM15-archive-undo — light](mockups/AM15-archive-undo-light.png)

![AM15-archive-undo — dark](mockups/AM15-archive-undo-dark.png)

<a id="am-16"></a>
#### AM-16 Shell frame and icons (C02, C03, C04, 2.5)

The ready window follows the 3.1 shell and the mockups: the sidebar (`sidebar` fill) starts with the temporary "W" tile, the product name and "Local workspace"; each module row carries its Lucide line icon (ISC, a bundled subset) left of its title, and the icon is decoration, never the accessible name. A header bar above every page holds the module title (24/600) and, on the right, the global search; the line under it separates the page. A 28pt status footer on `surface` shows the backup health with its mark, the database kind (its tooltip names the graphics adapter, which no longer sits on the home page), the last verified backup and the language choice. Tab runs sidebar, header, page, footer. On a rail the menu button comes first and the tile under it carries the product name. The startup and recovery pages keep the product title and the language choice at the top, as before. Module titles are drawn by the header only, not again by the module.

## 24. UI-CANON-0.9 amendment (owner decisions of 21 December 2026)

**Status: PROPOSED.** Recorded for plan B (canon compliance) and, like sections 22 and 23, waiting for formal ratification (OQ-03). AM-17 and AM-18 record owner decisions. AM-19 is a design reading of C38 to C42 that the owner has not confirmed separately. Sections 1 to 21 are not edited; in section 22 only the AM-05 row of 22.1 changes (AM-19). Nothing here adds a token: every rule uses the roles of 2.2, the scale of 2.4 and the components of section 9.

<a id="am-17"></a>
#### AM-17 Glossary: Job = Lavoro (section 13)

This row supersedes the "Job" row of the section 13 glossary, and closes the open item of 22.4 about the Italian term.

| English | Italian |
|---|---|
| Job | Lavoro |

The plural is **Lavori**. The noun is masculine, so articles and participles agree with it ("il lavoro", "un nuovo lavoro"). "Incarico" and "Commessa" are no longer used for a job.

These phrases are kept: "Note di lavoro", "Modalità di lavoro", "Stato del lavoro" and "Area di lavoro". A sentence in which the job sense meets another sense of "lavoro" is rewritten so that it reads in one way only.

English keeps "Job". CLI and MCP identifiers stay language-neutral, as do catalog message IDs and contexts, JSON keys and exit codes (section 13). User-authored and imported text, and documents already issued, stay as they are.

Where a mockup or a string table of sections 1 to 21 shows another term, this glossary overrules it. The images and tables are not redrawn:

- mockups [V04 edit job, Italian, light](mockups/V04-edit-job-it-light.png) (`V04-edit-job-it-light.png`) and [dark](mockups/V04-edit-job-it-dark.png) (`V04-edit-job-it-dark.png`): page title, breadcrumb, module name, section title, field label and note hint say "incarico" or "Incarichi";
- the V75 string table (Change workflow mode), rows that say "incarico" or "incarichi";
- the Italian name of the job confirmation document in V28 ("Conferma di incarico" reads "Conferma di lavoro").

<a id="am-18"></a>
#### AM-18 Shortcut registry (4.4, V93)

The keyboard map of 4.4 applies as written. The application shortcuts live in **one registry**: Ctrl+N, Ctrl+S, Ctrl+F, Ctrl+Shift+F, Ctrl+W, Ctrl+Tab, Ctrl+Shift+Tab, Alt+Left, F1, Escape and Ctrl+Z (AM-15). No view reads one of these on its own. The other keys of 4.4 (Tab, arrows, Home, End, Page Up, Page Down, Space, Enter, Ctrl+C, Ctrl+A), and Enter or Escape inside a focused field or an open popup, stay with the control that has the focus.

| Rule | Behaviour |
|---|---|
| Modal gate | Nothing in the registry acts behind a modal dialog or layer; the modal or popup handles its own Escape |
| Ctrl+N | The New action of the current list, through the dirty guard; nothing when the route has no eligible New |
| Ctrl+S | Saves the current editable draft only; never issues a document |
| Ctrl+F | Focuses the local search of the route; nothing when there is none, and never the global search |
| Ctrl+Shift+F | Focuses the global search from every route |
| Alt+Left, Ctrl+W | Go through the dirty guard |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+Z | Not taken while a text field has the focus (assumed reading of "own semantics" for Tab) |
| Escape | Closes the topmost popup or modal, otherwise the navigation drawer or an active local search; never discards a draft |

The V93 shortcuts list is read-only and **generated from the registry**: the same rows in the same order, with key names and descriptions from the message catalog in both languages. It replaces the typed-input reading of the "Keyboard shortcuts" row of the V93 field table. A tooltip that names a shortcut takes it from the registry (4.4, hints).

**Ctrl+K is withdrawn.** It is not in 4.4; the application opened the global search with it. It now does nothing and appears in no list, hint or catalog. The global search is Ctrl+Shift+F.

<a id="am-19"></a>
#### AM-19 Grid core (C38 to C42)

Sorting is done by the backend (AM-05). A list that the backend does not sort draws C38 to C42 with **no sort arrow, no click-to-sort and no group menu**, in the header and in the header menu alike. No list sorts or groups only the rows it has loaded. Everything else in AM-05 and AM-14 applies to it: virtualized rows, selection by row ID shown by the `selection` fill and a leading mark, the focus outline, keyboard row navigation, column widths and the footer. Lists that the backend sorts keep their sort arrow, header menu and grouping.

The reference of AM-05 to the legacy grid source (22.1) is retired: the shared grid is the only grid, and the legacy one is to be removed.

## 25. UI-CANON-0.10 amendment (owner request of 24 December 2026)

**Status: PROPOSED.** Waiting for formal ratification (OQ-03), like sections 22 to 24. AM-20 records the owner's request to move the interface language choice out of the main view into Preferences and to make it a combo box. Sections 1 to 24 are not edited. Nothing here adds a token, a product scope or a requirement.

<a id="am-20"></a>
#### AM-20 Interface language choice (AM-16, C02, V31, V55; I18N-01)

This supersedes two statements of AM-16: that the status footer holds the language choice, and that the startup and recovery pages keep that choice as before.

| Place | Behaviour |
|---|---|
| Status footer of the ready window (C02) | Backup health, database kind and last verified backup only. No language control. Tab still runs sidebar, header, page, footer |
| Preferences (V31) | The "Interface language" row is where the ready window chooses the language: a C18 finite choice |
| Startup, recovery and overlay pages (V55 and the pages shown before a dataset is ready) | These pages cannot reach Preferences, so they keep the choice at the top, under the product title: the visible label "Interface language" and the same C18 combo box. This is the component of the V55 "Interface language" row |

Both places offer one list of languages, each named in itself, and share one stored choice. The control is disabled while a write is pending; a refused write keeps the language in force and says why under the control. A further language is a further option of the same control, with no change of layout.

Where a mockup of sections 1 to 21 shows another language control, this amendment overrules it. The images are not redrawn.
