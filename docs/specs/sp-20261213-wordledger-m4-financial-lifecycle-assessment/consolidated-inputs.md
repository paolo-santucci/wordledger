# M4 consolidated assessment inputs (2026-12-13)

Static review by five read-only agents; nothing was built or run. Per-module detail (read for depth):
domain-money-review.md, persistence-review.md, application-backend-review.md, adapters-review.md, fixtures-diagnostics-review.md (same folder). Each ends in its own "## Spec Inputs".

## Spec Inputs

### Blockers (decide in spec, fix in first waves)
- B1 Schema-3 finance tables are placeholders: no FX/base snapshots on payment or allocation, no credit notes, refunds, adjustments, components, legal numbers, due/void fields, rate catalogue. Migration 0005.
- B2 invoice_line.unit_price_minor cannot hold 0.085; schema-4 jobs store 0 there. Snapshot rate text and line amount from StoredJobPricing; never recompute from the catalogue.
- B3 Old archives (schema 3/4) must still restore: no new money defaults or backfills, no counted seed rows, no unknown codes; new RecordCounts fields need serde default (restore.rs upgrade_staged compares summaries exactly).
- B4 Fixtures bill the same job repeatedly and bill cancelled/open jobs. A uniqueness constraint breaks seeding/upgrade. Use a job_billing link table released on void; fix generator, GENERATOR_VERSION, manifests; no conflicting SQL backfill.
- B5 job update/reopen/cancel/reassign and client currency change have no billing guard.
- B6 Plan carries no amounts; GUI Execution::Owner skips the plan token. Financial confirmations need typed amounts in the plan and DryRun then Confirm(token); every touched record bumps revision.
- B7 Confirm operations are refused in Read-only even for dry-run: simulations need separate Read operations.
- B8 No independent financial oracle: hand-written expected values from product spec 5.2/5.4 for every FIN-T and FIN-FX-T id, driven through application operations.

### Cross-module rules
- Posted rows immutable; corrections are new linked rows. Numbering allocated only inside the committing transaction, separate from internal HumanCode.
- Store lifecycle draft/issued/void; derive settled/overdue; keep legacy "paid" readable without rewriting.
- New tables must be registered in migrations, dictionary (since is hard-coded to 4), records TOTALS/CODED/counts, bulk_load MUST_BE_EMPTY, reconcile::tables, diagnostics rows; add a completeness test.
- One FinanceBackend trait; arithmetic pure in wl-domain; no SQL or formulas in adapters; MCP never posts.
- Batch replay needs persisted per-item outcomes (idempotency stores only result ids).
- Keep IT/EN catalogues equivalent.

### Decisions the spec must make (record as [ASSUMED] with rationale)
Billable job states; batch atomic vs per item; legal number format and reset defaults; draft invoice shape; treatment of legacy paid/duplicate billing; extent of GUI in M4 (M6 is GUI completion; M3 did ship views); UI canon V21/V23 mockups are stale.
