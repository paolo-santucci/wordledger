# [LP-SPEC] WordLegger MVP — implementation of product spec v0.18

```yaml
# metadata
project: wordlegger
version: 1.1.0
supersedes: "lp-20261128-wordlegger-product-spec-v0-6-spec.md (GTK4-era, archived in wordlegger_old/)"
context-priority: high
```

**Date**: 2026-12-07 (revised 2026-12-12)
**Author**: orchestrator (lp-spec-writer protocol)
**Status**: approved
**Plan ref**: `docs/plans/lp-20261207-wordlegger-mvp-plan.md`

**Requirements source**: `docs/wordlegger-product-spec-v0.18.md` (authoritative)
**Assessment source**: `docs/specs/lp-20261207-wordlegger-mvp-assessment.md`

---

## 1. Context & Problem

### 1.1 Current state

WordLegger already has a working technical skeleton. It is not a blank repository and the initiative must not be planned as one.

| Artefact | State | Usable as |
|----------|-------|-----------|
| Rust workspace (`apps/*`, `crates/*`) | 4 executables, 11 library crates, locked dependency graph, pinned toolchain, CI-enforced dependency directions | The foundation every milestone extends |
| `wl-persistence` | WAL, `synchronous=FULL`, foreign keys, busy timeout, revision CAS, first-run race safety, `STRICT` schema, `user_version` gate | Connection and durability policy to generalise; **no migration runner** |
| `wl-authorization` | Separate `access.sqlite`, rollback-journal guard, revision history, fail-closed policy reads, GUI-only administration | AUTH-01–05 target; needs the full capability model |
| `wl-backend-api` | `Backend` + `PolicyAdmin` traits, caller identity never a request parameter | Contract to grow into the §10.10 catalogue |
| `apps/gui` | egui/eframe synthetic record and two policy selectors; short synchronous backend calls | Shell to build the real UI on |
| `apps/cli` / `apps/mcp` | Two demo operations each; real stdio MCP with per-call policy checks | Transport and error contracts to extend |
| `apps/render-worker` | Bounded JSON in, one fixed bundled Typst template, PDF bytes out | Process boundary to harden and generalise |
| `wl-backup`, `wl-migration`, `wl-design-system` | Placeholder crates | Reserved boundaries |
| Phase 0 validation | **GO with accepted limitations** (owner, 2026-12-07) | Accepted baseline, not release evidence |
| UI canon | `docs/canon/ui-design-bible.md` + tokens/components/views JSON + mockups | Design input; no v0.18 coverage matrix |

**Phase 0 status.** Accepted by the owner on 2026-12-07 (`docs/PHASE-0-VALIDATION.md`, Readiness). Carried forward as open limitations: behaviour on a Windows machine without the Visual C++ runtime is unverified; dynamic labels are not announced by screen readers; Wine idle CPU is high; two `quick-xml` advisories remain. The acceptance does not establish release readiness. No requirement in this specification is satisfied merely by the skeleton.

### 1.2 Problem statement

The product requirements are fully specified (v0.18, 881 lines) but almost none of the product exists: there is no money type, no client/job/invoice entity, no migration path, no backup, no document issuance, no CLI/MCP catalogue and no localization pipeline. The gap between a validated counter demo and a releasable translation-business application is the whole MVP.

### 1.3 Opportunity

The expensive, risky architecture is already decided and proven enough to build on: egui + wgpu on Windows 11 and Flatpak, a typed backend boundary with independent GUI-only CLI/MCP policy, an internal Typst worker, and a build/validation ladder that does not require a Windows host. Finishing the MVP is now a sequencing problem, not a technology-selection problem. Doing it in evidence-bearing increments — money and recoverability first, business workflows second, finance third, documents fourth — keeps every step independently verifiable and avoids re-opening settled decisions.

---

## 2. Goals & Non-Goals

### Goals

1. Deliver the complete MVP enumerated in v0.18 §1.1 as seven milestones matching §12 steps 1–7, each with its own SP-spec/SP-plan.
2. Make every financial result exact and reproducible: per-currency scale, signed amounts, ordered tax/discount components, deterministic rounding residuals, realized and potential FX, with property-based tests.
3. Guarantee independent recoverability: verified, hashed, `age`-encrypted portable archives that restore across Windows ↔ Linux using documented standard tools only.
4. Preserve migrated business data without silent coercion, omission or retrospective recalculation, including deferred-functionality payloads.
5. Ship the approved CLI and MCP interfaces: operation catalogue, field-level capabilities, Action Proposals reviewed only in the GUI, and fail-closed policy enforcement.
6. Deliver Italian-first localization with complete English support and identical authoritative amounts in both languages.
7. Keep the backend contract service-ready so the post-MVP Option B service and SQLCipher can replace `backend-local` without moving business rules.
8. Build on the accepted Phase 0 baseline and keep the validation ladder (Linux → cross-build → Wine → native CI → physical Windows 11) honest throughout.

### Non-Goals

1. SQLCipher, database unlock and key recovery — first post-MVP security release.
2. The isolated local service (Option B) and authenticated IPC — first post-MVP security release.
3. CATCount, AnyCount, Google Calendar/Tasks sync, custom query/report/pivot authoring, custom fields, direct cloud-provider APIs.
4. Italian electronic invoicing (FatturaPA), SDI integration, statutory accounting and legally compliant digital preservation.
5. Multiple independent business profiles or profile switching.
6. Editable ODT/DOCX output, a WYSIWYG page designer, or an integrated PDF viewer/print engine.
7. Direct synchronization of the live database or any network service.
8. Replacing or porting the existing skeleton; it is the baseline.

---

## 3. Functional Requirements

Priority: **Must** blocks its milestone; **Should** included if it does not jeopardise the milestone; **Could** deferred unless trivial.

### 3.1 Platform, architecture and backend

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-ARCH-01 | All GUI, CLI and MCP adapters invoke one versioned typed `Backend` contract; no adapter contains SQL, financial formulas, filesystem mutation or policy logic. | Must |
| FR-ARCH-02 | Every backend operation declares a capability (`READ`, `EXPORT`, `WRITE`, `DRAFT`, `FINANCIAL`, `DESTRUCTIVE`, `MAINTENANCE`, `ADMIN`), an interface allowlist and a field allowlist; unclassified operations are denied. | Must |
| FR-ARCH-03 | Domain and application crates have no dependency on transport, UI, database or platform crates, and CI fails on a dependency-direction violation. | Must |
| FR-ARCH-04 | Application services own transaction lifetimes and authorization checkpoints; adapters never hold a connection across a user action or remote call. | Must |
| FR-ARCH-05 | Every MVP workflow completes offline with no account, subscription or vendor service. | Must |
| FR-ARCH-06 | The backend contract has conformance tests and a mock implementation, so a future IPC backend can replace `backend-local` without changing adapters or business rules. | Must |

### 3.2 Domain primitives

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-DOM-01 | Money is stored as exact decimal or integer minor units keyed by a currency table carrying each currency's scale, with checked conversion and rounding and no binary floating point. | Must |
| FR-DOM-02 | Business time is obtained through an injected `Clock`; a fixed clock is used in tests and no production path reads a hard-coded date. | Must |
| FR-DOM-03 | An unknown legacy enum, currency, fee kind or status is preserved as a raw value with a needs-review flag, displayed read-only, and never coerced or rewritten by an ordinary save. | Must |
| FR-DOM-04 | Identifiers are stable opaque values separate from human codes; human document numbers are allocated separately and never reused once issued. | Must |

### 3.3 Persistence, data safety and audit

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-DATA-01 | Schema migrations are versioned, checksummed, forward-only and transactional where feasible; an older schema upgrades and a newer one is refused for writes. | Must |
| FR-DATA-02 | A verified pre-migration backup is required before any migration or restore that may replace active data; if it cannot be created, the operation is blocked. | Must |
| FR-DATA-03 | Migration, restore, backup publication and profile activation run under an exclusive cross-interface maintenance lock with an actionable failure when another interface holds the profile. | Must |
| FR-DATA-04 | Consistent snapshots use the SQLite Backup API, not a copy of a live main database file. | Must |
| FR-DATA-05 | A portable archive is a versioned ZIP with a SHA-256 manifest, database snapshot, schema/data dictionary, complete JSON and CSV exports, documents, templates/assets, legacy payloads, settings and checksums, excluding secrets and interface policy. | Must |
| FR-DATA-06 | Restore verifies manifest, hashes, schema, counts and relationships into a staged profile and activates only after verification, retaining the prior profile. | Must |
| FR-DATA-07 | The system survives an acknowledged commit followed by a process kill, an uncommitted transaction, a full disk, a denied permission, a corrupted file and an interrupted backup without losing an acknowledged write. | Must |
| FR-DATA-08 | An audit trail records writes, numbering allocation, migration, recovery and financial corrections by identifier, without logging business payloads or secrets. | Must |

### 3.4 Clients, pricing and workflow

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-CRM-01 | Clients and prospects are managed with conversion that retains identity and history, multiple emails/phones with a primary flag, PM assignment, address/country, tax identifiers, categories, notes, marketing history and follow-ups. | Must |
| FR-CRM-02 | A referenced record is archived rather than silently deleted. | Must |
| FR-PRICE-01 | Service groups and services carry source/target language pairs, arbitrary service types, units with conversion ratios, and general plus client-specific prices with explicit overrides. | Must |
| FR-PRICE-02 | Price resolution falls back from client to general price by service, unit and currency; minimum fee applies only at its defined scope; per-unit, flat and free pricing are supported. | Must |
| FR-PRICE-03 | Each job and quote item stores the agreed rate, volume, currency and conversion assumptions; later price-list, unit or rate changes never alter posted history. | Must |
| FR-WF-01 | Project, Independent and Mixed modes are enforced in the shared backend, with Mixed as the first-launch default; mode changes affect only new-record creation and presentation. | Must |
| FR-WF-02 | A job's project and contact must belong to the same client, and pre-existing records remain consultable and billable in every mode. | Must |
| FR-WF-03 | Explicit reassignment and detachment are allowed subject to mode, same-client and posted-document constraints, with audit history and no automatic folder relocation. | Must |
| FR-WF-04 | Multi-item quotations support draft items, statuses and conversion to project-plus-jobs or independent jobs with traceable origin, preserved agreed values and no duplicate conversion. | Must |
| FR-WF-05 | Projects and jobs carry the documented fields, work notes, instructions, flags and special statuses with configurable name and colour that never redefine structural states; completion is independent of invoicing and payment. | Must |

### 3.5 Financial model

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-FIN-01 | An invoice bills one or many eligible jobs of one client and currency, prevents duplicate active billing, and distinguishes draft, issued, settled, overdue and void with payment status derived from allocations. | Must |
| FR-FIN-02 | Issued financial fields are immutable outside a controlled correction workflow; voiding retains reason, date, rendered original and full history and never reuses an identifier. | Must |
| FR-FIN-03 | Document numbering supports global and client-specific sequences, configurable prefix/suffix and reset schedule, atomic allocation and legacy code preservation without collision. | Must |
| FR-FIN-04 | Payments allocate many-to-many to invoices with positive exact amounts, partial settlement, unallocated excess and payment dates, refusing over-allocation and cross-client allocation. | Must |
| FR-FIN-05 | Credit notes link to the original invoice and split reduction of unpaid principal from refundable credit; refunds allocate against credits many-to-many. | Must |
| FR-FIN-06 | Taxes, discounts, markups, minimum fees, invoice-level adjustments and expenses are ordered components with explicit basis, ordering, rounding and taxable flag. | Must |
| FR-FIN-07 | Every posted amount stores currency code, scale, exact amount, quantity and rate, base-currency value and applied FX snapshot; mixed currencies are never summed without explicit conversion. | Must |
| FR-FIN-08 | Realized FX is computed per posted allocation as payment value minus historical invoice value, stored with rates, provenance and policy version, and never mutates the original invoice. | Must |
| FR-FIN-09 | Rounding residuals are allocated deterministically and cumulatively (half-up, ties away from zero), so partial allocations sum exactly and appending never changes earlier ones. | Must |
| FR-FIN-10 | Cross-currency payments and refunds store both native amounts, both rate snapshots and the implied cross rate, require explicit confirmation and never silently settle balances. | Must |
| FR-FIN-11 | Open-balance valuation computes potential FX at a selected date and rate without changing posted values, reporting unavailable values explicitly rather than as zero. | Must |
| FR-FIN-12 | Bank fees are recorded separately from gross receipts, FX and turnover, with gross, fee and net cash impacts reconciled and incomplete decompositions flagged. | Must |
| FR-FIN-13 | Batch invoicing and mass payment linking provide dry-run, eligibility preview, explicit confirmation, stable identifiers, transactional execution and an idempotent failure report. | Must |
| FR-FIN-14 | Account views and built-in summaries distinguish invoiced revenue, cash receipts, refunds, fees, realized FX and potential FX, in native and base currency. | Must |
| FR-FIN-15 | The default calculation is TO3000-compatible: rounded job amounts are summed, discounts and markups share that subtotal, taxes are non-compounding on the net and rounded individually, and non-taxable invoice expenses are added after tax, with FIN-T01–09 (including T04B and T05B) as regression fixtures. | Must |
| FR-FIN-16 | Write-offs, rounding and legacy phantom payments are recorded as explicit non-cash settlement adjustments, distinct from invoice expenses and bank fees, and never counted as cash received or as realized FX. | Must |

### 3.6 Folders and documents

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-FILE-01 | A configurable Business root creates client, project and job folders idempotently with the documented default subfolders, and folder templates and names are customizable. | Must |
| FR-FILE-02 | Managed files are distinguished from linked external files; linked content enters backups only by explicit selection, and adopting or relocating folders is non-destructive. | Must |
| FR-FILE-03 | Paths are relative, Unicode- and Windows-safe, collision-checked and protected against traversal and symlink/reparse escape; no overwrite without explicit resolution. | Must |
| FR-FILE-04 | Folder relocation and bulk rename are dry-run-able, journaled and recoverable, never deleting an original before verification. | Must |
| FR-FILE-05 | External changes are reconciled non-destructively: missing files retain their association with a missing status and a relink path; uncertain renames are suggestions, not silent merges. | Must |
| FR-FILE-06 | File deletion requires confirmation and uses the OS trash where available, warning before permanent deletion; removing a link never deletes the external original; finalized PDFs and snapshots cannot be overwritten or deleted by file operations, and an altered one is reported as an integrity incident. | Must |

### 3.7 Templating and issuance

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-TPL-01 | Documents are generated by a dedicated internal Typst worker from versioned JSON snapshots, with no bundled general-purpose compiler and no compiler inside the GUI process. | Must |
| FR-TPL-02 | The worker protocol is private, versioned and bounded, passes only approved source, snapshot, assets, fonts and options, and returns bounded diagnostics, previews or PDF bytes. | Must |
| FR-TPL-03 | Templates are portable directories with a `template.json` manifest, typed parameter declarations, localized metadata and relative paths, imported and exported as validated ZIPs. | Must |
| FR-TPL-04 | Document JSON schemas are versioned and generated from typed DTOs, carry canonical decimal strings plus Rust-generated display strings, and never encode money as JSON floats. | Must |
| FR-TPL-05 | Authoritative money, taxes, discounts, FX, rounding and totals are computed by the core before rendering; templates may format and summarize but never change accounting values. | Must |
| FR-TPL-06 | A template catalogue offers multiple templates per document type with resolution order document > client default > global default and visible incompatible/missing reporting. | Must |
| FR-TPL-07 | Italian and English built-in templates and sample snapshots exist for every required document type, with document language independent of interface language. | Must |
| FR-TPL-08 | A simple parameter-based customization mode edits declared values only, validates ranges, previews and saves as a new version without rewriting Typst source. | Must |
| FR-TPL-09 | An advanced source editor provides highlighting, file navigation, validation diagnostics with file/line, safe external-edit reload and immutable promotion of validated drafts. | Must |
| FR-TPL-10 | Preview renders pages to raster on CPU with multipage navigation, zoom, debounce, cancellation, bounded caches and stale-result suppression, using the same compiler and snapshot as export. | Must |
| FR-TPL-11 | Finalized financial documents default to PDF/A-2u with independent validation recorded; a failed or unavailable validator blocks issuance as verified PDF/A unless the user explicitly selects ordinary PDF for that document. | Must |
| FR-TPL-12 | Every issued document stores its original PDF bytes and an immutable snapshot of JSON, parameters, template sources, assets/fonts/packages, hashes, compiler version, locale and validation result; regeneration never replaces the original. | Must |
| FR-TPL-13 | Template versions are immutable once used, rollback selects a prior version, built-in originals cannot be overwritten, and historical sources/assets are never garbage-collected. | Must |
| FR-TPL-14 | Compilation is restricted to an allowlisted immutable resource bundle: no path traversal, absolute paths, symlinks, filesystem discovery, database, environment, network, shell or plugins, with enforced time/memory/output limits. | Must |
| FR-TPL-15 | Issuance separates preview, draft save, issue, regeneration and print, and coordinates numbering, business commit and file publication through an idempotent journal with revalidation at publication. | Must |
| FR-TPL-16 | Legacy RTF templates and generated documents are preserved, catalogued and mapped, with assisted recreation of active templates and raw source retained for unmapped features. | Must |
| FR-TPL-17 | Standalone source/data bundles export with manifest, checksums and compilation instructions, and independent offline compilation is verified on both platforms. | Must |
| FR-TPL-18 | Completed PDFs are opened and printed through the operating-system viewer and print facilities (portals on Flatpak), with unavailable handlers reported, export offered and the stored file unchanged. | Must |

### 3.8 Migration and preservation

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-MIG-01 | CSV exports from TO3000 Advanced import through explicit field mapping covering encoding, locale dates/decimals, nulls and stable identifiers, preserving source IDs and payloads. | Must |
| FR-MIG-02 | Import proceeds as dry-run inventory, mapping report, staging import and reconciliation report, requiring explicit signoff before activation, idempotent retry and no mutation of the source. | Must |
| FR-MIG-03 | Deferred-functionality data (CAT schemes, AnyCount/CATCount values, `.PX15` files, custom fields, saved filters, knowledgebase, settings) is preserved as typed values or opaque source-identified payloads and never silently omitted. | Must |
| FR-MIG-04 | The TO3000 5D MDF/BAK path is a documented, owner-assisted Windows procedure that restores to a separate instance and enumerates schema before mapping; it is never parsed as SQLite. | Must |
| FR-MIG-05 | Import retains a traceable original-to-new mapping, source checksums and a version manifest, excludes mail/FTP credentials, and reports every skipped item. | Must |
| FR-MIG-06 | Reconciliation covers clients, contacts, projects, jobs, quotes, prices, invoice lines, taxes, credits, payments, refunds, allocations, numbers, base totals, outstanding balances and file hashes. | Must |

### 3.9 Local protection and backup

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-SEC-01 | The MVP database is ordinary unencrypted SQLite in a per-user local non-synchronized directory, with no non-functional encryption controls and explicit documentation of the same-user limitation. | Must |
| FR-BAK-01 | One immutable, locally verified archive is published to each configured destination, and one failing destination neither invalidates others nor reduces protection. | Must |
| FR-BAK-02 | Backups run on a configurable schedule defaulting to 24 hours, with manual trigger, last success, missed-run indication, overdue retry at next startup and no bypass of interface policy. | Must |
| FR-BAK-03 | Archives are ZIP plus SHA-256 manifest with `age` encryption enabled by default for local and cloud-folder destinations; disabling it requires an explicit warned GUI choice. | Must |
| FR-BAK-04 | Publication stages locally, verifies bytes and uses atomic no-overwrite rename; partial artifacts are invalid and interrupted staging is recovered or cleaned. | Must |
| FR-BAK-05 | Per-destination status distinguishes pending, locally verified, failed and remote-unknown; filesystem publication is never reported as cloud upload. | Must |
| FR-BAK-06 | Retention defaults to 14 daily, 8 weekly and 12 monthly copies, never deletes the last verified copy and never prunes because a newer archive failed. | Must |
| FR-BAK-07 | First-run onboarding guides destination and `age` identity setup, permits deferral, and keeps a persistent warning until a backup is verified. | Must |
| FR-BAK-08 | Independent recovery is documented and tested with `age`/`rage`, ZIP and standard SQLite tools, in Italian and English, across Windows and Linux. | Must |
| FR-BAK-09 | Destinations include local, external and provider-synchronized folders used through the filesystem only; paths inside the active data directory or causing recursive inclusion are refused, and a destination without a verified backup for 48 hours raises a stale warning. | Must |

### 3.10 External interfaces

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-ACCESS-01 | CLI and MCP each have exactly three independently configurable modes, changed only through the GUI, with both Disabled on a fresh profile and fail-closed on missing or invalid policy. | Must |
| FR-ACCESS-02 | Authorization is enforced per operation at the backend boundary, re-evaluated on every call, and no mutation commits after a restrictive change is acknowledged. | Must |
| FR-CLI-01 | The CLI provides hierarchical `entity action` commands with stable JSON/CSV/table output, documented exit codes 0–10 and diagnostics on stderr only. | Must |
| FR-CLI-02 | Sensitive operations require dry-run plans and explicit confirmation bound to exact revisions; idempotency keys prevent duplicate financial records. | Must |
| FR-MCP-01 | The MCP server exposes the approved typed tool catalogue over stdio with per-tool schemas, capability, field allowlists, bounded pagination and structured errors. | Must |
| FR-MCP-02 | MCP never performs definitive financial operations, destructive actions or maintenance mutations, even in Read & write, and never returns attached-file content or arbitrary paths. | Must |
| FR-PROP-01 | A persisted, typed `ActionProposal` can be prepared by CLI or MCP with no business effect, and only the GUI may review, approve, reject or execute it. | Must |
| FR-PROP-02 | Proposals revalidate payload, revisions, expiry, profile and source authorization at execution, become stale on change or revocation, and execute idempotently through the same service as the GUI. | Must |
| FR-CAP-01 | The operation registry is the single source for runtime authorization and advertised capabilities; unknown operations, fields, aliases and indirect paths are denied. | Must |

### 3.11 GUI, localization and ancillary MVP

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-UX-01 | The GUI uses egui/eframe with a coherent WordLegger identity, HIG-informed layout, keyboard-complete primary workflows, visible focus and AccessKit semantics. | Must |
| FR-UX-02 | A shared virtualized grid supports sort, filter, column resize/reorder/visibility, grouping, saved views, global date filter, global search and multi-selection over database-backed paged queries. | Must |
| FR-UX-03 | The job editor exposes the documented fast path plus work notes, instructions, statuses and folder access, with field-level validation and preserved drafts on failure. | Must |
| FR-UX-04 | At least three records can be open simultaneously with independent drafts, base revisions and conflict resolution. | Must |
| FR-UX-05 | Expensive operations run off the UI event loop with progress, cancellation and repaint-on-completion, and idle CPU remains low. | Must |
| FR-I18N-01 | A fresh installation defaults to Italian, English is fully supported, the language selector is persistent and the OS locale never overrides it. | Must |
| FR-I18N-02 | Every application-owned user-facing string is served from gettext catalogs with contexts, plurals and named placeholders; no user-facing literal exists in domain or persistence. | Must |
| FR-I18N-03 | Interface language, regional formats, per-client document locale, currency and timezone are independent, with locale parsing/formatting only at the UI boundary. | Must |
| FR-I18N-04 | The same invoice rendered in Italian and English yields identical authoritative amounts, taxes, discounts and FX. | Must |
| FR-I18N-05 | CI verifies catalog completeness and placeholder consistency; a missing application string is a release defect. | Must |
| FR-OTHER-01 | Operational dashboard widgets, saved compound filters and global search over structured records, notes and knowledgebase text are available; attachment contents are not indexed. | Must |
| FR-OTHER-02 | Time tracking supports start/pause/resume/stop, persists across restart and crash, allows audited correction and applies duration to billable quantity only on explicit confirmation. | Must |
| FR-OTHER-03 | A hierarchical Markdown knowledgebase with attachments, search and safe external-edit reconciliation is stored under the Business root. | Must |
| FR-OTHER-04 | CSV/XLSX import scenarios and CSV/JSON/XLSX exports preserve types, currency/locale semantics and authorization, and a printable Italian/English account statement is generated from authoritative summaries. | Must |
| FR-OTHER-05 | An internal calendar with day/week/month/timeline views, status filters, local and desktop reminders, and open-record navigation is available. | Must |
| FR-OTHER-06 | Context-sensitive help and guided creation flows exist for client, contact, service, quote, job and invoice. | Should |

### 3.12 Build, validation and acceptance harness

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-BUILD-01 | The workspace builds for native Linux and Windows MSVC from the same commit, with the GUI, CLI, MCP and worker built and versioned together. | Must |
| FR-BUILD-02 | The canonical Windows artifacts are produced by native Windows CI and packaged with Inno Setup per-user, with required runtime dependencies (including the Visual C++ runtime) bundled, no administrator requirement and no business-data loss on uninstall. | Must |
| FR-BUILD-03 | A Flatpak bundle is produced from the matching revision with narrow permissions and portal integration. | Must |
| FR-TEST-01 | A deterministic fixture generator produces the documented dataset sizes under a fixed seed and publishes a machine-readable manifest of counts and known values. | Must |
| FR-TEST-02 | A diagnostics CLI asserts every manifest oracle and exposes seed/check/benchmark/backup/restore/info with stable JSON and exit codes. | Must |
| FR-TEST-03 | An acceptance matrix maps every requirement to automated or manual tests, and no milestone may cite unrun commands or the archived prototypes as evidence. | Must |
| FR-TEST-04 | The physical Windows 11 acceptance gate is executed on the native-CI release candidate and recorded with environment, checksums and results. | Must |

---

## 4. Non-Functional Requirements

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Performance | 100k-row grid remains responsive. The thresholds are **[ASSUMED]** (OQ-17); v0.18 sets no numbers: first page ≤500 ms p95, sort ≤300 ms p95, filter ≤500 ms p95 including debounce, selection-to-detail ≤150 ms p95, scroll ≥50 FPS median, no UI-thread block >150 ms, idle CPU ≤2 % on native platforms. | Release-build measurements with dataset, hardware and git SHA recorded |
| NFR-02 | Durability | An acknowledged commit survives a kill; a full disk, denied permission, corrupted file or interrupted backup leaves at least one verified recoverable copy and an actionable diagnostic. | Kill/disk-full/permission/corruption suites in CI |
| NFR-03 | Security | No arbitrary SQL, generic filesystem write or policy editing is exposed; secrets never appear in logs, arguments, archives or crash reports; template compilation cannot reach network, shell or host paths. | Security suites per milestone; zero findings |
| NFR-04 | Privacy | No network request in any MVP workflow; no business data in registry or toolkit config; logs carry identifiers and codes, not payloads. | Offline session shows zero outbound connections |
| NFR-05 | Accessibility | Primary workflows are keyboard-complete, focus is visible and ordered, controls expose names/roles/values, status is never colour-only, contrast meets 4.5:1/3:1, and 200 % text/scaling does not clip in Italian or English. | AccessKit tree plus Narrator/NVDA and Orca checks |
| NFR-06 | Localization quality | Italian is the fresh-install default; every MVP surface is translated; plurals/placeholders consistent; native Italian review before release; identical amounts in both languages. | CI completeness green; I18N-05 executed |
| NFR-07 | Maintainability | One pinned toolchain; `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test` green; no `unwrap` on user input on production paths; property tests for money, allocation and numbering. | CI green on every merge |
| NFR-08 | Reproducibility | Locked dependencies and vendored Flatpak sources; identical fixture output across machines; every benchmark records dataset, seed, hardware, git SHA and toolchain. | Byte-identical manifest across two machines |
| NFR-09 | Portability | A profile and archive move between Windows 11 and Linux without loss; uninstall preserves business data; the live database never sits on a network share or sync folder. | Cross-OS restore rehearsal |
| NFR-10 | Recoverability | Every profile has a verified backup exercised by a restore drill into a separate dataset; the last verified copy is never deleted; independent decryption/restore is performed periodically. | BAK-T01–11 plus drill artefact |
| NFR-11 | Licensing | A licence inventory covers every dependency, bundled font and native runtime; an SBOM is produced per release; redistributable fonts only. | Inventory and SBOM attached to release |

---

## 5. Architectural Constraints

### 5.1 Stack & patterns

- **Language/build**: Rust, one pinned toolchain, one workspace (`apps/*`, `crates/*`), locked dependencies. Windows via `cargo-xwin` MSVC from the Ubuntu container; canonical release from native Windows CI.
- **GUI**: egui + eframe + wgpu + winit, `egui_extras` where it satisfies requirements, AccessKit. No GTK4, Libadwaita, Libcosmic or Iced.
- **Architecture**: hexagonal. `backend-api` defines the typed contract; `backend-local` composes application, persistence, authorization and platform; adapters depend only on the API. A future `backend-ipc` replaces the composition root, not the rules.
- **Persistence**: SQLite via `rusqlite` (bundled), WAL, `synchronous=FULL`, foreign keys, bounded busy timeout, optimistic revisions, versioned migrations.
- **Exact arithmetic**: per-currency-scale money, canonical decimals for rates/quantities, checked conversions, half-up rounding with ties away from zero.
- **Time**: injected `Clock` port; fixed clock in tests.
- **Documents**: internal Typst worker; restricted World; versioned JSON schemas; PDF/A-2u default with explicit ordinary-PDF alternative.
- **Archives**: ZIP + SHA-256 manifest + `age`; independent recovery with standard tools.
- **Localization**: gettext catalogs for `it` and `en`; domain exposes codes, not labels.
- **CLI/MCP**: `clap`; `rmcp` stdio; operation registry with capabilities and field allowlists; GUI-only Action Proposal review.

### 5.2 Integration boundaries

| System | Direction | Contract / Notes |
|--------|-----------|------------------|
| TO3000 CSV export | inbound | Primary tested migration path; explicit mapping, encoding, locale formats |
| TO3000 5D MDF/BAK | inbound | Owner-assisted Windows procedure; never parsed as SQLite |
| SQLite | internal | Backup API snapshots; forward-only migrations |
| Typst worker | internal | Private bounded parent-child protocol; no DB paths or credentials |
| `age` / `rage` | outbound (recovery) | Recipient-based encryption; independent recovery |
| Provider-synchronized folders | outbound | Filesystem only; no provider API or credentials; remote status unknown |
| OS viewers/printers | outbound | Open/print completed PDFs; portal-aware on Flatpak |
| gettext catalogs | inbound | One text domain; completeness checked in CI |
| CLI consumers / MCP clients | inbound | Stable typed contracts; independent policy modes |

### 5.3 Hard constraints

1. **Backend boundary.** Adapters contain no SQL, no financial formula, no filesystem mutation and no policy decision.
2. **Capability model.** Every operation and field is classified in one registry; unknown means denied.
3. **GUI-only policy.** Only the GUI changes CLI/MCP modes; no flag, environment variable, import or restored setting can.
4. **Unencrypted MVP.** Ordinary SQLite, per-user location, documented same-user limitation, no non-functional encryption controls.
5. **No arbitrary SQL or filesystem.** No interface exposes generic query, command or path access.
6. **Exact money.** No binary floating point for money, rates or quantities; no assumption that all currencies use two decimals.
7. **No retrospective repricing.** Posted history is immutable; corrections go through explicit audited workflows.
8. **Preserve unknowns.** Never coerce an unrecognised legacy value; flag it.
9. **Maintenance lock and staged publication.** Migration, restore, backup and profile activation are exclusive and staged.
10. **Immutable issued documents.** Original PDF bytes and snapshots are never replaced; regeneration is a distinct rendition.
11. **Template sandbox.** No network, shell, host paths, plugins or unbounded resources during compilation.
12. **Independent recovery.** Every archive must be recoverable without WordLegger.
13. **Offline core.** No network dependency, account or telemetry.
14. **Synthetic fixtures only.** No real or private business data in the repository or CI.
15. **Honest evidence.** No milestone claims a pass without a recorded command, result and environment.
16. **Service-ready contract.** No feature may require clients to bypass `backend-api` or embed business rules.
17. **Italian-first.** Fresh install Italian; English complete; OS locale never overrides an explicit choice.

---

## 6. High-Level Roadmap

Seven milestones, one per MVP step of v0.18 §12. Phase 0 (step 1) was accepted on 2026-12-07; M1 is what remains of it: traceability before feature work.

```mermaid
gantt
    title WordLegger MVP — indicative sequence
    dateFormat  YYYY-MM-DD
    section M1
    Baseline traceability                 :m1, 2026-12-14, 7d
    section M2
    Persistence, money, fixtures, backup  :m2, after m1, 42d
    section M3
    CRM, pricing, workflow, quotes, jobs  :m3, after m2, 42d
    section M4
    Financial lifecycle, FX, corrections  :m4, after m3, 42d
    section M5
    Files, templates, issuance            :m5, after m4, 42d
    section M6
    GUI completion, CLI/MCP catalogue     :m6, after m5, 49d
    section M7
    Acceptance, migration, release        :m7, after m6, 28d
```

| Phase | Description | Key deliverable | FRs included | Depends on |
|-------|-------------|-----------------|--------------|------------|
| 1 | **Baseline traceability.** Phase 0 is already accepted. Build the requirement-to-test matrix and the canon coverage matrix, and record which build and architecture requirements the skeleton already evidences. | Requirement-to-test matrix and canon coverage matrix. | FR-BUILD-01, FR-BUILD-02, FR-BUILD-03, FR-TEST-03, FR-ARCH-03 | — |
| 2 | **Persistence, exact money, fixtures, backup and migration safety.** Real schema and migration runner, money/FX/tax primitives, clock, unknown-value policy, fixture harness, portable archives, `age`, backup destinations, maintenance lock, staged restore. | A verified encrypted archive that restores into a second dataset with exact reconciliation, plus a green fixture oracle. | FR-DOM-01…04, FR-DATA-01…08, FR-SEC-01, FR-BAK-01…09, FR-TEST-01, FR-TEST-02, FR-ARCH-04 | Phase 1 |
| 3 | **CRM, pricing, workflow, quotations and jobs.** Clients/prospects, prices and units, three workflow modes, projects, quotes and conversion, jobs and notes, with the backend catalogue and capability enforcement in place. | A job created through the GUI, verified through the CLI, persisting prices, notes, timeline and mode rules. | FR-CRM-01, FR-CRM-02, FR-PRICE-01…03, FR-WF-01…05, FR-ARCH-01, FR-ARCH-02, FR-ACCESS-01, FR-ACCESS-02, FR-CLI-01, FR-CLI-02 | Phase 2 |
| 4 | **Financial lifecycle, FX and corrections.** Invoicing, numbering, credits, payments, refunds, allocations, rounding residuals, realized/potential FX, fees, batch operations and property tests. | An end-to-end run reconciled to the minor unit, with FIN-T01–09 regressions, FIN-FX-T01–20 (T06 closes in Phase 6) and property suites green. | FR-FIN-01…16, FR-DOM-04, FR-DATA-08 | Phase 3 |
| 5 | **Folders, documents and templates.** Folder automation, managed/linked files, Typst worker hardening, portable templates, both editing modes, preview, PDF/A validation, immutable issuance and RTF migration. | An issued invoice rendered in Italian and English from a frozen snapshot, independently validated and reproducible. | FR-FILE-01…06, FR-TPL-01…18, FR-I18N-04 | Phase 4 |
| 6 | **GUI completion, CLI/MCP catalogue, ancillary MVP and packaging.** Grid and saved views, full job/invoice UI, dashboard, calendar, knowledgebase, time tracking, import/export, MCP tool catalogue, Action Proposals, localization completion, the TO3000 import engine on synthetic fixtures, Windows and Flatpak packaging. | A packaged Windows install and Flatpak bundle running the complete MVP surface in Italian and English. | FR-UX-01…05, FR-I18N-01…05, FR-MCP-01, FR-MCP-02, FR-PROP-01, FR-PROP-02, FR-CAP-01, FR-OTHER-01…06, FR-ARCH-05, FR-ARCH-06, FR-MIG-01…03, FR-MIG-05 | Phase 5 |
| 7 | **Acceptance, migration rehearsal and release.** Owner-gated migration against the sanitized 5D dataset, full acceptance matrix, cross-OS restore rehearsal, physical Windows 11 gate, documentation and licence inventory. | A signed-off acceptance matrix with every mandatory requirement passing or explicitly excepted. | FR-MIG-04, FR-MIG-06, FR-TEST-04, FR-BUILD-02, FR-BUILD-03, FR-BAK-08, FR-I18N-05 | Phase 6 + owner inputs |

**Phase gates**

<!-- Ranges in the "FRs included" column are inclusive (e.g. FR-FIN-01…14 covers all fourteen).
     The plan's SP generation briefs enumerate the exact IDs per milestone. -->

| Phase | Hard prerequisite | Evidence required to exit |
|-------|-------------------|---------------------------|
| 1 | None | Every FR and NFR has a planned test; canon gaps against v0.18 are listed |
| 2 | Money/clock/unknown-value decisions frozen | Archive round-trip with exact reconciliation; kill and disk-full suites green; independent `age` recovery performed; SEC-T00 and BAK-T01–11 (parts needing CLI or documents close in Phases 3 and 5) |
| 3 | Capability registry and policy guard extended | GUI-created job reproduced via CLI; WF-T01–03 and the AUTH-T01–T07 subset green |
| 4 | Phase 3 data | Property suites green; FIN-T01–09 and FIN-FX-T01–05, T07–T20 executed; no retrospective repricing |
| 5 | Phase 4 authoritative values | Snapshot reproduction byte-checked; PDF/A validated; TPL-T01–16 and FILE-T01–03 green |
| 6 | Phase 5 pipeline | ACCESS-T01–10, AUTH-T01–08, CAP-T01–04, PROP-T01–05, CLI-T01–03, MCP-T01–04, OTHER-T01–04, DIST-T02, I18N-05 and FIN-FX-T06 executed, not asserted |
| 7 | Phase 6 packaging; sanitized dataset; native Italian review | Acceptance matrix complete; migration reconciliation signed off; Windows 11 gate (including DIST-T01) recorded |

---

## 7. Risks & Mitigations

| ID | Risk | Likelihood | Impact | Mitigation |
|----|------|-----------|--------|------------|
| AR-01 | The accepted Phase 0 baseline is read as evidence for MVP requirements | Med | High | M1 records what the skeleton does and does not evidence; no later milestone may cite it as proof |
| AR-02 | FIN-06–11 are the hardest requirements and have no foundation | High | High | Money/FX primitives and property tests are M2 work, before any entity schema freezes |
| AR-03 | Persistence lacks a migration runner and maintenance lock | High | High | M2 delivers versioned migrations, pre-migration backup and the exclusive lock |
| AR-04 | GUI synchronous calls and no grid | High | High | M6 delivers the async executor and paged grid; M2 defines the query contract |
| AR-05 | MCP has no capability registry or field allowlists | High | High | M3 introduces the registry; M6 completes the catalogue and Action Proposals |
| AR-06 | Worker has no bounds or PDF/A validation | High | High | M5 hardens the World, limits and validation before issuance ships |
| AR-07 | No i18n infrastructure | High | High | Catalog scaffolding in M2; completeness CI from M3 onward |
| AR-08 | Canon not traceable to v0.18 | Med | Med | Ratify a coverage matrix in M1/M6 before UI-heavy work |
| AR-09 | No fixture harness | High | High | M2 delivers generator, manifest and `check`; every later claim uses it |
| AR-10 | Physical Windows 11 gate is owner-gated | High | High | M1 and M7 name the owner input; no VM substitute is accepted |
| AR-11 | Licence undecided | Med | Med | Owner decision in M1; blocks distribution only |
| AR-12 | `quick-xml` advisories via Typst | Low | Low | Keep the worker template fixed; no XML or bibliography inputs |
| AR-13 | Scope of OTHER-01–20 is broad and can absorb unbounded work | High | Med | §3.11 fixes the minimum deliverable per item; anything beyond is future |
| AR-14 | Solo-owner throughput; gates may be skipped silently | Med | High | Binary evidence-bearing gates; only an owner-approved bounded exception may skip one |
| AR-15 | Migration depends on a dataset the owner must sanitize | High | High | M7 is explicitly blocked on it; all earlier work uses synthetic fixtures |
| AR-16 | Native Italian review has no named owner | Med | High | Recorded as an owner gate; catalogs remain provisional until signed off |
| AR-17 | PDF/A validator packaging is unproven offline | Med | Med | Explicit ordinary-PDF alternative is approved; validation state is recorded honestly |

---

## 8. Open Questions

### 8.1 Owner-gated

- [ ] **OQ-01** — Physical Windows 11 x86-64 machine for the final acceptance gate. The Phase 0 install was run by the owner on such a machine.
- [ ] **OQ-02** — Lawful, sanitized TO3000 5D dataset for migration reconciliation (M7).
- [ ] **OQ-03** — Named native Italian reviewer and the milestone at which sign-off lands.
- [ ] **OQ-04** — Source-code licence, which blocks distribution and SBOM claims.
- [ ] **OQ-05** — UI canon ratification against v0.18 (coverage matrix, security/access screens, missing surfaces).

### 8.2 Assumptions

- [ ] **OQ-06** — **[ASSUMED]** v0.18 is authoritative over the canon and over any earlier v0.6-era plan, which is archived in `wordlegger_old/`.
- [ ] **OQ-07** — **[ASSUMED]** Money uses integer minor units keyed by a currency scale table plus canonical decimals for rates/quantities, with `rust_decimal`-class checked arithmetic.
- [ ] **OQ-08** — **[ASSUMED]** The maintenance lock is a profile-owned lock file plus SQLite exclusive locking, failing with an actionable message.
- [ ] **OQ-09** — **[ASSUMED]** Staged publication is stage → fsync → verify hash/counts → atomic no-overwrite rename → sidecar manifest.
- [ ] **OQ-10** — **[ASSUMED]** Unknown legacy values are stored raw with a needs-review flag, displayed read-only and never coerced.
- [ ] **OQ-11** — **[ASSUMED]** The existing skeleton is the baseline; M1 adds traceability only and no physical-Windows step (v0.18 §12 reserves that for final acceptance).
- [ ] **OQ-12** — **[ASSUMED]** The seven milestones map one-to-one to v0.18 §12 steps 1–7; no phase is merged.
- [ ] **OQ-13** — **[ASSUMED]** Default backup retention is 14 daily / 8 weekly / 12 monthly, as approved in BAK-07.
- [ ] **OQ-14** — **[ASSUMED]** The canonical Windows release is Inno Setup per-user, built by native Windows CI, with cross-builds as development only.
- [ ] **OQ-15** — **[ASSUMED]** Dates in §6 are indicative sequencing only; no hard deadline exists.
- [ ] **OQ-16** — **[ASSUMED]** The `design-system` crate grows from `docs/canon/mockup/tokens.json` and `components.json` rather than a new visual language.
- [ ] **OQ-17** — **[ASSUMED]** The grid performance thresholds in NFR-01, which have no source in v0.18.
- [ ] **OQ-18** — Detailed source-to-target migration mapping (listed by v0.18 §13 as an open owner decision).
- [ ] **OQ-19** — **[ASSUMED]** Screen-reader support stays an MVP requirement (NFR-05, v0.18 UX-04); the owner's "not a priority" decision covered Phase 0 only.

---

## 9. Glossary

| Term | Definition |
|------|------------|
| MVP | The release boundary in v0.18 §1.1, excluding SQLCipher, Option B and the deferred feature families. |
| LP / SP | Long Plan (this document and its plan) / Short Plan (one milestone's spec and plan). |
| Backend contract | The typed `Backend` trait in `wl-backend-api` that all adapters call. |
| Capability | Internal classification (`READ`, `EXPORT`, `WRITE`, `DRAFT`, `FINANCIAL`, `DESTRUCTIVE`, `MAINTENANCE`, `ADMIN`) checked per operation. |
| Action Proposal | A persisted, typed sensitive action prepared by CLI/MCP and executed only after GUI review. |
| Operation registry | The single table of operation IDs, capabilities, allowlists, confirmations and audit policy. |
| Maintenance lock | Exclusive cross-interface lock held during migration, restore, backup publication and activation. |
| Staged publication | Stage → fsync → verify → atomic rename, so a published artefact is complete. |
| Portable archive | Versioned ZIP with manifest, snapshot, exports, documents, templates and checksums, optionally `age`-encrypted. |
| Realized FX | Signed difference between allocated historical invoice base value and allocated gross payment base value. |
| Potential FX | Non-destructive open-balance valuation at a selected date and rate. |
| Rounding residual | Deterministic cumulative allocation of base-currency rounding differences across partial allocations. |
| Managed file | A file under the Business root, tracked by relative path and checksum. |
| Linked file | A reference to a file outside managed storage, included in backups only by explicit selection. |
| Template version | An immutable set of Typst sources, manifest, assets and fonts referenced by issued snapshots. |
| Document snapshot | The immutable JSON, parameters, template version, hashes, compiler version, locale and validation result stored with an issued PDF. |
| Restricted World | A Typst `World` backed only by an allowlisted resource bundle with no host filesystem or network. |
| Phase 0 | The toolkit/build validation phase; accepted with limitations on 2026-12-07. |
| [ASSUMED] | A value chosen by the spec writer in place of missing input, listed in §8. |

---

## 10. Spec Impact

N/A — new LP-spec, not a revision.
