# Consolidated assessment inputs: UI canon defects (Plan A)

Sources: search-bugs.md, preview-bugs.md, shell-forms-bugs.md, records-refresh-bugs.md, fonts-bugs.md (details there), audit-egui.md, audit-ui-designer.md.

## Cross-module concerns
- Preview fix (0/1-based pages) makes latent crashes and cache bugs reachable (preview BUG-001..005): ship together.
- Commit bar changes (shell-forms) touch view files that other items also edit (destructive styling, radio names, blocking records): plan waves to avoid file overlap.
- i18n catalogs are shared by search, navigation labels and others: one owner per wave.
- CJK: GUI and render worker have separate font sets; neither covers CJK.

## Spec Inputs

### search


**Root cause (confirmed):** the GUI has no request, job or completion for `SearchAdmin::rebuild_search_index`; the index is never created and the model waits for an invalidation nothing emits.

**Affected files**
- apps/gui/src/features/search/worker.rs: `Rebuild` request, `Rebuilt` reply, use the owner side, `is_read` false, cancel token.
- apps/gui/src/features/search/mod.rs and view.rs: single-flight trigger, loop guard, progress and failure states.
- apps/gui/src/executor/business.rs: pass the job context/cancel to the search handler.
- apps/gui/src/i18n: any new strings, IT and EN.
- apps/gui/src/features/search/search_tests.rs and an integration test with a real backend.
- Follow-ups: crates/backend-local/src/search_index.rs plus an `ArticleText` implementation (BUG-001); search/open.rs (BUG-002, BUG-003).

**Related latent bugs:** BUG-001 to BUG-007 above. BUG-001 should be in Plan A, since search is otherwise still incomplete against its requirement; 002 and 003 are cheap to include.

**Constraints**
- AGENTS.md: no SQL or financial formulas in the UI, CLI or MCP adapters; typed backend requests; fail-closed; no arbitrary filesystem access; IT/EN parity; synthetic fixtures; record real test results.
- tests/check_architecture.py: SQLite only in `wl-authorization` and `wl-persistence`, so the GUI gets no rusqlite dependency; index handling stays behind `SearchAdmin`. An `ArticleText` implementation belongs in the composition or persistence side, reading only under the Business root.
- Keep `search.rebuild` Hidden for CLI and MCP (registry and conformance tests pin it); do not make queries rebuild inline.
- Canon 0.8 amendments treated as binding; Plan B layout work excluded.


### preview

Root cause:
- A (confirmed; draft path also proven at runtime by audit-egui.md): GUI 0-based pages against a 1-based contract.
- B (confirmed by code and the project's test workaround, not run here): sample_source reads sample.json from database rows only, so unstored built-ins give TemplateInvalid.
Affected files:
- apps/gui/src/features/documents/{preview.rs, view_preview.rs, documents_tests.rs}
- apps/gui/src/features/templates/{preview.rs, customize.rs, editor.rs, mod.rs, templates_tests.rs}
- crates/application/src/documents/{preview.rs, issuance.rs}, crates/application/src/templates/defaults.rs, two test doubles in crates/application/tests/
- crates/backend-local/tests/support/samples/documents.rs; optionally crates/backend-api/src/{documents.rs, mock/documents.rs}
Related latent bugs: BUG-001 window underflow/abort; BUG-002 stale cache after save; BUG-003 blank pane on later window; BUG-004 page count shrink; BUG-005 last valid page lost; BUG-006 fit width. BUG-001 to BUG-005 should ship with the fix for A, since A's fix makes them reachable.
Constraints: keep protocol 1-based; preview stays read-only; small backend change limited to sample retrieval; architecture check; canon C36; IT/EN parity.


### shell-forms

Root cause
- 4: one shell ScrollArea (app.rs:764) holds every editor, and commit rows are ordinary content inside it (plus nested areas). Confirmed.
- 7: two catalog contexts with the same text behind two routes. Confirmed.
- 8: labelled_by(group) on each radio overrides its name. Confirmed.
- 9: no rule routes destructive actions through widgets/button.rs; dialog role chosen per call site, catalog editing hard-codes Primary; guard.rs builds its own dialog. Confirmed.
Affected files
- 4: app.rs, widgets/form.rs, widgets/scroll.rs, group A and group B view files listed under BUG-004.
- 7: locales/{wordledger.pot,en,it} shared catalog and dashboard fragment; shell/routes.rs only if contexts change.
- 8: features/clients/view_form.rs.
- 9: table and dialog list under BUG-009; widgets/button.rs; shell/guard.rs.
Related latent bugs
- Ctrl+S behind modals; duplicate Ctrl+S consumers; group B order; focus outline over the footer; button::add wrap/Id hazard.
Constraints
- As above: AGENTS.md, check_architecture.py, check_catalogs.py, AM-12/13, C31, C51, Tab/AccessKit order. Owner decisions: Italian names for Home and Dashboard; whether archive counts as destructive; whether group B and calendar card are in item 4 scope (recommended: group B yes, calendar card no).


### records-refresh


**Root cause**
- Item 5: `named()` discards references without code or number; settlement blockers never have one.
- Item 6: refresh needs three links (event mapped in `written`, module in the table, a real arm in `drop_cache`). Numbering lacks the last two; business root lacks all three.

**Affected files**
- `apps/gui/src/features/invoices/view_record.rs`, `write_tests.rs`
- `apps/gui/src/executor/stale.rs`, `invalidation.rs`, `invalidation_tests.rs`
- `apps/gui/src/features/files/mod.rs` (narrow reload method), `features/knowledge/model.rs` (narrow reload method)
- Read only, no change expected: `crates/application/src/finance/views.rs`, `crates/backend-api/src/finance.rs`, `features/settings/numbering.rs`

**Related latent bugs**
- R1 relocation staleness (suggest including: same files and mechanism); R2 unmapped writers and R3 proposal path (suggest separate tickets); R4, R5 minor.

**Constraints**
- No `void_blockers` contract change; no wildcard arm; update the pinned test; narrow cache drops that keep drafts and pending writes; EN/IT parity; architecture check must pass.

**Open questions**
- Can `ProposalExecute` issue invoices or credit notes (R3)?
- Should R1 be in Plan A?


### fonts


**Root cause:** `palette.rs` `fonts()` bundles no face with CJK coverage, and egui does not fall back to system fonts (confirmed).

**Affected files:** `apps/gui/src/widgets/palette.rs` (and its tests); new font and licence in `apps/gui/assets/fonts/`; `docs/traceability/licence-inventory.md`; possibly `packaging/flatpak/io.github.paolosantucci.WordLedger.json` and `packaging/windows/wordledger.iss` for licence files.

**Related latent bugs:** F-1 PDF/preview CJK loss (owner decision, AD-09); F-2 RTL and complex scripts; F-3 uninventoried egui fonts; F-4 licence texts not distributed.

**Constraints:** OFL-1.1 static Regular face, appended last in four families, git-tracked, inventoried under the desktop-app section, no new GUI dependency, font must be supplied or its download authorised by the owner (blocker).

