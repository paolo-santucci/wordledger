-- Financial lifecycle (M4). Additive only: new tables, indexes and triggers. The
-- schema-3 tables invoice, invoice_line, payment and allocation are not changed
-- and stay read-only legacy evidence. No counted row is seeded.
INSERT INTO code_series VALUES ('credit_note','CN',1),('refund','RF',1),('batch','BT',1);

CREATE TABLE fin_exchange_rate(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  currency TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  rate TEXT NOT NULL,                          -- base units per one currency unit
  rate_on TEXT NOT NULL,
  note TEXT,
  supersedes_id TEXT REFERENCES fin_exchange_rate(id),
  superseded_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK(currency <> base_currency)) STRICT;
CREATE TABLE fin_rate_snapshot(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  currency TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  rate TEXT NOT NULL,
  direction TEXT NOT NULL,                     -- base_per_unit
  rate_on TEXT NOT NULL,
  source TEXT NOT NULL,                        -- entered | catalogue
  catalogue_rate_id TEXT REFERENCES fin_exchange_rate(id),
  created_at TEXT NOT NULL,
  CHECK(currency <> base_currency)) STRICT;

CREATE TABLE fin_numbering_sequence(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  document_kind TEXT NOT NULL,                 -- invoice | credit_note
  client_id TEXT REFERENCES client(id),        -- NULL = global
  prefix TEXT NOT NULL,
  suffix TEXT NOT NULL,
  min_digits INTEGER NOT NULL CHECK(min_digits BETWEEN 1 AND 12),
  reset_period TEXT NOT NULL,                  -- never | yearly | monthly
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_numbering_counter(
  sequence_id TEXT NOT NULL REFERENCES fin_numbering_sequence(id),
  period_key TEXT NOT NULL,                    -- '-' | 'YYYY' | 'YYYY-MM'
  next_value INTEGER NOT NULL CHECK(next_value >= 1),
  revision INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(sequence_id, period_key)) STRICT;
CREATE TABLE fin_document_number(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  document_kind TEXT NOT NULL,
  number TEXT NOT NULL,
  origin TEXT NOT NULL,                        -- issued; 'legacy' reserved for the M6 import
  sequence_id TEXT REFERENCES fin_numbering_sequence(id),
  period_key TEXT,
  value INTEGER CHECK(value >= 1),
  allocated_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;

CREATE TABLE fin_invoice(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- internal, 'invoice' series
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,                        -- draft | issued | void
  currency TEXT NOT NULL,
  corrects_invoice_id TEXT REFERENCES fin_invoice(id),
  notes TEXT,
  due_on TEXT,                                 -- draft: optional entered due date; issued: the due date
  number_id TEXT UNIQUE REFERENCES fin_document_number(id),
  issue_on TEXT,
  issued_at TEXT,
  scale INTEGER CHECK(scale BETWEEN 0 AND 4),
  base_currency TEXT,
  base_scale INTEGER CHECK(base_scale BETWEEN 0 AND 4),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),       -- NULL when currency = base currency
  lines_total_minor INTEGER,
  net_minor INTEGER,
  tax_basis_minor INTEGER,
  tax_total_minor INTEGER,
  total_minor INTEGER CHECK(total_minor > 0),
  base_total_minor INTEGER CHECK(base_total_minor >= 0),
  calc_policy TEXT,
  client_name TEXT, client_company TEXT, client_address TEXT, client_country TEXT,
  client_vat_id TEXT, client_tax_code TEXT, payment_terms_days INTEGER,
  ledger_seq INTEGER NOT NULL DEFAULT 0,       -- last leg position on this invoice
  credit_seq INTEGER NOT NULL DEFAULT 0,       -- last credit-note position on this invoice
  voided_on TEXT, voided_at TEXT, void_reason TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_invoice_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  job_id TEXT NOT NULL REFERENCES job(id),
  job_code TEXT NOT NULL,
  description TEXT NOT NULL,
  pricing_mode TEXT,                           -- NULL for a schema-3 job
  rate TEXT,                                   -- canonical decimal, copied from the job
  quantity TEXT NOT NULL,
  unit_kind TEXT,
  unit_name TEXT,
  price_source TEXT NOT NULL,                  -- client | general | manual | none | legacy
  amount_minor INTEGER NOT NULL CHECK(amount_minor >= 0),
  UNIQUE(invoice_id, position),
  UNIQUE(invoice_id, job_id)) STRICT;
CREATE TABLE fin_job_billing(
  job_id TEXT PRIMARY KEY REFERENCES job(id),
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  line_id TEXT NOT NULL UNIQUE REFERENCES fin_invoice_line(id),
  since TEXT NOT NULL) STRICT;

CREATE TABLE fin_credit_note(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'credit_note' series
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,                        -- draft | issued | void
  scope TEXT NOT NULL,                         -- remainder | lines
  currency TEXT NOT NULL,
  notes TEXT,
  number_id TEXT UNIQUE REFERENCES fin_document_number(id),
  issue_on TEXT,
  issued_at TEXT,
  scale INTEGER CHECK(scale BETWEEN 0 AND 4),
  base_currency TEXT,
  base_scale INTEGER CHECK(base_scale BETWEEN 0 AND 4),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),       -- the invoice's snapshot
  lines_total_minor INTEGER,
  net_minor INTEGER,
  tax_basis_minor INTEGER,
  tax_total_minor INTEGER,
  total_minor INTEGER CHECK(total_minor > 0),
  base_total_minor INTEGER CHECK(base_total_minor >= 0),
  reduction_minor INTEGER CHECK(reduction_minor >= 0),
  refundable_minor INTEGER CHECK(refundable_minor >= 0),
  credit_seq INTEGER CHECK(credit_seq >= 1),
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  calc_policy TEXT,
  voided_on TEXT, voided_at TEXT, void_reason TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_credit_note_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  credit_note_id TEXT NOT NULL REFERENCES fin_credit_note(id),
  invoice_line_id TEXT NOT NULL REFERENCES fin_invoice_line(id),
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  UNIQUE(credit_note_id, invoice_line_id)) STRICT;
CREATE TABLE fin_component(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT REFERENCES fin_invoice(id),
  credit_note_id TEXT REFERENCES fin_credit_note(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  kind TEXT NOT NULL,                          -- minimum_fee | discount | markup | adjustment | expense | tax
  label TEXT NOT NULL,
  percent TEXT,                                -- canonical decimal 0..100
  fixed_minor INTEGER,                         -- entered fixed amount; signed for adjustments
  taxable INTEGER NOT NULL CHECK(taxable IN (0, 1)),
  basis_minor INTEGER,                         -- written at issue
  amount_minor INTEGER,                        -- written at issue
  source_component_id TEXT REFERENCES fin_component(id),      -- credit note: the invoice component
  CHECK((invoice_id IS NULL) <> (credit_note_id IS NULL)),
  CHECK((percent IS NULL) <> (fixed_minor IS NULL))) STRICT;

CREATE TABLE fin_payment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'payment' series
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  completeness TEXT NOT NULL,                  -- complete | net_only
  gross_minor INTEGER CHECK(gross_minor > 0),
  observed_net_minor INTEGER CHECK(observed_net_minor > 0),
  base_currency TEXT NOT NULL,
  base_scale INTEGER NOT NULL CHECK(base_scale BETWEEN 0 AND 4),
  base_gross_minor INTEGER CHECK(base_gross_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  received_on TEXT NOT NULL,
  method TEXT, reference TEXT, notes TEXT,
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK((gross_minor IS NULL) <> (observed_net_minor IS NULL))) STRICT;
CREATE TABLE fin_refund(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'refund' series
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  completeness TEXT NOT NULL,
  gross_minor INTEGER CHECK(gross_minor > 0),
  observed_net_minor INTEGER CHECK(observed_net_minor > 0),
  base_currency TEXT NOT NULL,
  base_scale INTEGER NOT NULL CHECK(base_scale BETWEEN 0 AND 4),
  base_gross_minor INTEGER CHECK(base_gross_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  paid_on TEXT NOT NULL,
  method TEXT, reference TEXT, notes TEXT,
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK((gross_minor IS NULL) <> (observed_net_minor IS NULL))) STRICT;
CREATE TABLE fin_bank_fee(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT UNIQUE REFERENCES fin_payment(id),
  refund_id TEXT UNIQUE REFERENCES fin_refund(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  base_currency TEXT NOT NULL,
  base_minor INTEGER NOT NULL CHECK(base_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  fee_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  CHECK((payment_id IS NULL) <> (refund_id IS NULL))) STRICT;
CREATE TABLE fin_cash_reversal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT UNIQUE REFERENCES fin_payment(id),
  refund_id TEXT UNIQUE REFERENCES fin_refund(id),
  reason TEXT NOT NULL,
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL,
  CHECK((payment_id IS NULL) <> (refund_id IS NULL))) STRICT;

CREATE TABLE fin_settlement(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL,           -- payment_allocation | refund_allocation | credit_reduction | write_off | rounding | legacy_phantom
  client_id TEXT NOT NULL REFERENCES client(id),
  effective_on TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  difference_kind TEXT NOT NULL,               -- realized_fx | rounding_residual | none
  difference_minor INTEGER,                    -- NULL when unavailable or none
  implied_rate TEXT,                           -- document units per cash unit, 12 digits
  policy TEXT NOT NULL,                        -- fin-alloc/1
  reason TEXT,                                 -- non-cash adjustments
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;
CREATE TABLE fin_settlement_leg(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  settlement_id TEXT NOT NULL REFERENCES fin_settlement(id),
  role TEXT NOT NULL,                          -- target | source
  invoice_id TEXT REFERENCES fin_invoice(id),
  credit_note_id TEXT REFERENCES fin_credit_note(id),
  payment_id TEXT REFERENCES fin_payment(id),
  refund_id TEXT REFERENCES fin_refund(id),
  seq INTEGER NOT NULL CHECK(seq >= 1),        -- position on that record's ledger
  currency TEXT NOT NULL,
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  base_minor INTEGER CHECK(base_minor >= 0),   -- posted cumulative share; NULL when unavailable
  CHECK((invoice_id IS NOT NULL) + (credit_note_id IS NOT NULL)
      + (payment_id IS NOT NULL) + (refund_id IS NOT NULL) = 1),
  UNIQUE(settlement_id, role)) STRICT;
CREATE TABLE fin_reversal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  settlement_id TEXT NOT NULL UNIQUE REFERENCES fin_settlement(id),
  cause TEXT NOT NULL,                         -- reversal | credit_void
  reason TEXT NOT NULL,
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;
CREATE TABLE fin_share_adjustment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  leg_id TEXT NOT NULL REFERENCES fin_settlement_leg(id),
  reversal_id TEXT NOT NULL REFERENCES fin_reversal(id),
  base_delta_minor INTEGER NOT NULL CHECK(base_delta_minor <> 0),
  difference_delta_minor INTEGER,              -- NULL when the difference is unavailable or none
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL,
  UNIQUE(leg_id, reversal_id)) STRICT;

CREATE TABLE fin_batch_run(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'batch' series
  kind TEXT NOT NULL,                          -- invoice_drafts | payments
  actor TEXT NOT NULL,
  status TEXT NOT NULL,                        -- running | finished
  item_count INTEGER NOT NULL CHECK(item_count BETWEEN 1 AND 500),
  plan_token TEXT NOT NULL CHECK(length(plan_token) = 64),
  created_at TEXT NOT NULL,
  finished_at TEXT,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_batch_item(
  run_id TEXT NOT NULL REFERENCES fin_batch_run(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  status TEXT NOT NULL,                        -- pending | applied | failed | excluded
  request TEXT NOT NULL,                       -- canonical JSON of the item request
  result_ids TEXT,                             -- JSON array
  outcome_code TEXT,                           -- exclusion or refusal code
  finished_at TEXT,
  PRIMARY KEY(run_id, position)) STRICT;

CREATE UNIQUE INDEX fin_exchange_rate_active ON fin_exchange_rate(currency, base_currency, rate_on)
  WHERE superseded_at IS NULL;
CREATE UNIQUE INDEX fin_numbering_sequence_active
  ON fin_numbering_sequence(document_kind, coalesce(client_id, '')) WHERE archived_at IS NULL;
CREATE UNIQUE INDEX fin_document_number_issued ON fin_document_number(document_kind, number)
  WHERE origin = 'issued';
CREATE UNIQUE INDEX fin_document_number_value ON fin_document_number(sequence_id, period_key, value)
  WHERE sequence_id IS NOT NULL;
CREATE UNIQUE INDEX fin_credit_note_position ON fin_credit_note(invoice_id, credit_seq)
  WHERE credit_seq IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_invoice ON fin_settlement_leg(invoice_id, seq) WHERE invoice_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_credit_note ON fin_settlement_leg(credit_note_id, seq) WHERE credit_note_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_payment ON fin_settlement_leg(payment_id, seq) WHERE payment_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_refund ON fin_settlement_leg(refund_id, seq) WHERE refund_id IS NOT NULL;
CREATE INDEX fin_exchange_rate_lookup ON fin_exchange_rate(currency, rate_on);
CREATE INDEX fin_document_number_text ON fin_document_number(number);
CREATE INDEX fin_invoice_client ON fin_invoice(client_id, status);
CREATE INDEX fin_invoice_created ON fin_invoice(created_at, id);
CREATE INDEX fin_invoice_due ON fin_invoice(status, due_on);
CREATE INDEX fin_invoice_issue ON fin_invoice(issue_on);
CREATE INDEX fin_invoice_line_job ON fin_invoice_line(job_id);
CREATE INDEX fin_job_billing_invoice ON fin_job_billing(invoice_id);
CREATE INDEX fin_credit_note_invoice ON fin_credit_note(invoice_id);
CREATE INDEX fin_credit_note_created ON fin_credit_note(created_at, id);
CREATE INDEX fin_component_invoice ON fin_component(invoice_id, position);
CREATE INDEX fin_component_credit_note ON fin_component(credit_note_id, position);
CREATE INDEX fin_payment_client ON fin_payment(client_id, received_on);
CREATE INDEX fin_payment_created ON fin_payment(created_at, id);
CREATE INDEX fin_refund_client ON fin_refund(client_id, paid_on);
CREATE INDEX fin_refund_created ON fin_refund(created_at, id);
CREATE INDEX fin_settlement_effective ON fin_settlement(effective_on);
CREATE INDEX fin_settlement_client ON fin_settlement(client_id, effective_on);
CREATE INDEX fin_leg_settlement ON fin_settlement_leg(settlement_id);
CREATE INDEX fin_share_adjustment_leg ON fin_share_adjustment(leg_id);
CREATE INDEX fin_share_adjustment_effective ON fin_share_adjustment(effective_on);
CREATE INDEX legacy_invoice_line_job ON invoice_line(job_id);   -- legacy billing lookup; an index changes no row

-- Immutability. No valid application path reaches a trigger (OQ-44).
CREATE TRIGGER fin_invoice_frozen BEFORE UPDATE OF code, client_id, currency, corrects_invoice_id, number_id,
  issue_on, issued_at, due_on, scale, base_currency, base_scale, fx_snapshot_id, lines_total_minor, net_minor,
  tax_basis_minor, tax_total_minor, total_minor, base_total_minor, calc_policy, client_name, client_company,
  client_address, client_country, client_vat_id, client_tax_code, payment_terms_days
  ON fin_invoice WHEN OLD.status <> 'draft' BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_void_final BEFORE UPDATE OF status, voided_on, voided_at, void_reason
  ON fin_invoice WHEN OLD.status = 'void' BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- Status moves forward only: draft -> issued, issued -> void (OQ-44). Any other change, including
-- issued -> draft, aborts, so frozen columns can never be reopened through a status regression.
CREATE TRIGGER fin_invoice_status_forward BEFORE UPDATE OF status ON fin_invoice
  WHEN NEW.status IS NOT OLD.status
   AND NOT (OLD.status = 'draft' AND NEW.status = 'issued')
   AND NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- An issued row must carry its posting facts; void facts change only with the issued -> void move.
CREATE TRIGGER fin_invoice_issue_complete BEFORE UPDATE OF status ON fin_invoice
  WHEN NEW.status = 'issued' AND OLD.status = 'draft'
   AND (NEW.number_id IS NULL OR NEW.issue_on IS NULL OR NEW.issued_at IS NULL OR NEW.due_on IS NULL
        OR NEW.total_minor IS NULL OR NEW.base_total_minor IS NULL OR NEW.calc_policy IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_void_fields BEFORE UPDATE OF voided_on, voided_at, void_reason ON fin_invoice
  WHEN NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_born_draft BEFORE INSERT ON fin_invoice WHEN NEW.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_kept BEFORE DELETE ON fin_invoice WHEN OLD.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same seven for credit notes.
CREATE TRIGGER fin_credit_note_frozen BEFORE UPDATE OF code, invoice_id, client_id, scope, currency, number_id,
  issue_on, issued_at, scale, base_currency, base_scale, fx_snapshot_id, lines_total_minor, net_minor,
  tax_basis_minor, tax_total_minor, total_minor, base_total_minor, reduction_minor, refundable_minor,
  credit_seq, calc_policy
  ON fin_credit_note WHEN OLD.status <> 'draft' BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_void_final BEFORE UPDATE OF status, voided_on, voided_at, void_reason
  ON fin_credit_note
  WHEN OLD.status = 'void'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_status_forward BEFORE UPDATE OF status ON fin_credit_note
  WHEN NEW.status IS NOT OLD.status
   AND NOT (OLD.status = 'draft' AND NEW.status = 'issued')
   AND NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_issue_complete BEFORE UPDATE OF status ON fin_credit_note
  WHEN NEW.status = 'issued' AND OLD.status = 'draft'
   AND (NEW.number_id IS NULL OR NEW.issue_on IS NULL OR NEW.issued_at IS NULL
        OR NEW.total_minor IS NULL OR NEW.base_total_minor IS NULL OR NEW.calc_policy IS NULL
        OR NEW.reduction_minor IS NULL OR NEW.refundable_minor IS NULL OR NEW.credit_seq IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_void_fields BEFORE UPDATE OF voided_on, voided_at, void_reason ON fin_credit_note
  WHEN NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_born_draft BEFORE INSERT ON fin_credit_note
  WHEN NEW.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_kept BEFORE DELETE ON fin_credit_note
  WHEN OLD.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_line_frozen BEFORE UPDATE ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) <> 'draft'
    OR (SELECT status FROM fin_invoice WHERE id = NEW.invoice_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_line_kept BEFORE DELETE ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- No late child: a line can be inserted only while its parent is a draft (OQ-44).
CREATE TRIGGER fin_invoice_line_late BEFORE INSERT ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = NEW.invoice_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same three for credit-note lines and for components (parent: the invoice or the credit note).
CREATE TRIGGER fin_credit_note_line_frozen BEFORE UPDATE ON fin_credit_note_line
  WHEN (SELECT status FROM fin_credit_note WHERE id = OLD.credit_note_id) <> 'draft'
    OR (SELECT status FROM fin_credit_note WHERE id = NEW.credit_note_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_line_kept BEFORE DELETE ON fin_credit_note_line
  WHEN (SELECT status FROM fin_credit_note WHERE id = OLD.credit_note_id) <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_line_late BEFORE INSERT ON fin_credit_note_line
  WHEN (SELECT status FROM fin_credit_note WHERE id = NEW.credit_note_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_component_frozen BEFORE UPDATE ON fin_component
  WHEN coalesce((SELECT status FROM fin_invoice WHERE id = OLD.invoice_id),
                (SELECT status FROM fin_credit_note WHERE id = OLD.credit_note_id)) <> 'draft'
    OR coalesce((SELECT status FROM fin_invoice WHERE id = NEW.invoice_id),
                (SELECT status FROM fin_credit_note WHERE id = NEW.credit_note_id)) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_component_kept BEFORE DELETE ON fin_component
  WHEN coalesce((SELECT status FROM fin_invoice WHERE id = OLD.invoice_id),
                (SELECT status FROM fin_credit_note WHERE id = OLD.credit_note_id)) <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_component_late BEFORE INSERT ON fin_component
  WHEN coalesce((SELECT status FROM fin_invoice WHERE id = NEW.invoice_id),
                (SELECT status FROM fin_credit_note WHERE id = NEW.credit_note_id)) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_late BEFORE INSERT ON fin_job_billing
  WHEN (SELECT status FROM fin_invoice WHERE id = NEW.invoice_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_kept BEFORE DELETE ON fin_job_billing
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) = 'issued'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_frozen BEFORE UPDATE ON fin_job_billing
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_frozen BEFORE UPDATE OF code, client_id, currency, scale, completeness, gross_minor,
  observed_net_minor, base_currency, base_scale, base_gross_minor, fx_snapshot_id, received_on
  ON fin_payment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_kept BEFORE DELETE ON fin_payment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same pair for refunds.
CREATE TRIGGER fin_refund_frozen BEFORE UPDATE OF code, client_id, currency, scale, completeness, gross_minor,
  observed_net_minor, base_currency, base_scale, base_gross_minor, fx_snapshot_id, paid_on
  ON fin_refund BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_refund_kept BEFORE DELETE ON fin_refund BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_exchange_rate_frozen BEFORE UPDATE OF currency, base_currency, rate, rate_on, supersedes_id
  ON fin_exchange_rate BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- Insert-only postings, and rows that are never deleted.
CREATE TRIGGER fin_rate_snapshot_frozen BEFORE UPDATE ON fin_rate_snapshot BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_rate_snapshot_kept BEFORE DELETE ON fin_rate_snapshot BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_document_number_frozen BEFORE UPDATE ON fin_document_number BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_document_number_kept BEFORE DELETE ON fin_document_number BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_bank_fee_frozen BEFORE UPDATE ON fin_bank_fee BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_bank_fee_kept BEFORE DELETE ON fin_bank_fee BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_cash_reversal_frozen BEFORE UPDATE ON fin_cash_reversal BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_cash_reversal_kept BEFORE DELETE ON fin_cash_reversal BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_frozen BEFORE UPDATE ON fin_settlement BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_kept BEFORE DELETE ON fin_settlement BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_leg_frozen BEFORE UPDATE ON fin_settlement_leg BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_leg_kept BEFORE DELETE ON fin_settlement_leg BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_reversal_frozen BEFORE UPDATE ON fin_reversal BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_reversal_kept BEFORE DELETE ON fin_reversal BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_share_adjustment_frozen BEFORE UPDATE ON fin_share_adjustment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_share_adjustment_kept BEFORE DELETE ON fin_share_adjustment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_exchange_rate_kept BEFORE DELETE ON fin_exchange_rate BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_batch_run_kept BEFORE DELETE ON fin_batch_run BEGIN SELECT RAISE(ABORT, 'posted record'); END;

-- A void row carries its date, time and reason.
CREATE TRIGGER fin_invoice_void_complete BEFORE UPDATE OF status ON fin_invoice
  WHEN NEW.status = 'void' AND OLD.status = 'issued'
   AND (NEW.voided_on IS NULL OR NEW.voided_at IS NULL OR NEW.void_reason IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_void_complete BEFORE UPDATE OF status ON fin_credit_note
  WHEN NEW.status = 'void' AND OLD.status = 'issued'
   AND (NEW.voided_on IS NULL OR NEW.voided_at IS NULL OR NEW.void_reason IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- A batch item never changes run and a counter never changes sequence.
CREATE TRIGGER fin_batch_item_parent BEFORE UPDATE OF run_id ON fin_batch_item WHEN NEW.run_id IS NOT OLD.run_id
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_numbering_counter_parent BEFORE UPDATE OF sequence_id ON fin_numbering_counter
  WHEN NEW.sequence_id IS NOT OLD.sequence_id
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- REPLACE conflict resolution removes the conflicting row without firing its delete triggers (unless
-- recursive_triggers is on), so every unique key of a posted row, the rowid included, is guarded here.
-- UPDATE OR REPLACE: the identity of a row never changes, and a row cannot take a posted row's key.
-- Insert-only tables and fin_job_billing already refuse every update.
CREATE TRIGGER fin_invoice_identity BEFORE UPDATE ON fin_invoice
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.code IS NOT OLD.code
    OR (NEW.number_id IS NOT OLD.number_id
        AND EXISTS (SELECT 1 FROM fin_invoice WHERE number_id = NEW.number_id))
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_identity BEFORE UPDATE ON fin_credit_note
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.code IS NOT OLD.code
    OR NEW.invoice_id IS NOT OLD.invoice_id
    OR (NEW.number_id IS NOT OLD.number_id
        AND EXISTS (SELECT 1 FROM fin_credit_note WHERE number_id = NEW.number_id))
    OR (NEW.credit_seq IS NOT OLD.credit_seq
        AND EXISTS (SELECT 1 FROM fin_credit_note WHERE invoice_id = NEW.invoice_id AND credit_seq = NEW.credit_seq))
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_line_identity BEFORE UPDATE ON fin_invoice_line
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_line_identity BEFORE UPDATE ON fin_credit_note_line
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_component_identity BEFORE UPDATE ON fin_component
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_identity BEFORE UPDATE ON fin_payment
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_refund_identity BEFORE UPDATE ON fin_refund
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_exchange_rate_identity BEFORE UPDATE ON fin_exchange_rate
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR (OLD.superseded_at IS NOT NULL AND NEW.superseded_at IS NULL
        AND EXISTS (SELECT 1 FROM fin_exchange_rate WHERE currency = OLD.currency
          AND base_currency = OLD.base_currency AND rate_on = OLD.rate_on AND superseded_at IS NULL))
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_batch_run_identity BEFORE UPDATE ON fin_batch_run
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.code IS NOT OLD.code
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_no_replace BEFORE INSERT ON fin_invoice
  WHEN EXISTS (SELECT 1 FROM fin_invoice WHERE rowid = NEW.rowid AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_invoice WHERE id = NEW.id AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_invoice WHERE code = NEW.code AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_invoice WHERE number_id = NEW.number_id AND status <> 'draft')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_no_replace BEFORE INSERT ON fin_credit_note
  WHEN EXISTS (SELECT 1 FROM fin_credit_note WHERE rowid = NEW.rowid AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_credit_note WHERE id = NEW.id AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_credit_note WHERE code = NEW.code AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_credit_note WHERE number_id = NEW.number_id AND status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_credit_note WHERE invoice_id = NEW.invoice_id AND credit_seq = NEW.credit_seq AND status <> 'draft')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_line_no_replace BEFORE INSERT ON fin_invoice_line
  WHEN EXISTS (SELECT 1 FROM fin_invoice_line l JOIN fin_invoice p ON p.id = l.invoice_id WHERE l.rowid = NEW.rowid AND p.status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_invoice_line l JOIN fin_invoice p ON p.id = l.invoice_id WHERE l.id = NEW.id AND p.status <> 'draft')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_credit_note_line_no_replace BEFORE INSERT ON fin_credit_note_line
  WHEN EXISTS (SELECT 1 FROM fin_credit_note_line l JOIN fin_credit_note p ON p.id = l.credit_note_id WHERE l.rowid = NEW.rowid AND p.status <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_credit_note_line l JOIN fin_credit_note p ON p.id = l.credit_note_id WHERE l.id = NEW.id AND p.status <> 'draft')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_component_no_replace BEFORE INSERT ON fin_component
  WHEN EXISTS (SELECT 1 FROM fin_component c WHERE c.rowid = NEW.rowid AND coalesce((SELECT status FROM fin_invoice WHERE id = c.invoice_id),
        (SELECT status FROM fin_credit_note WHERE id = c.credit_note_id)) <> 'draft')
    OR EXISTS (SELECT 1 FROM fin_component c WHERE c.id = NEW.id AND coalesce((SELECT status FROM fin_invoice WHERE id = c.invoice_id),
        (SELECT status FROM fin_credit_note WHERE id = c.credit_note_id)) <> 'draft')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_no_replace BEFORE INSERT ON fin_job_billing
  WHEN EXISTS (SELECT 1 FROM fin_job_billing b JOIN fin_invoice p ON p.id = b.invoice_id WHERE b.rowid = NEW.rowid AND p.status = 'issued')
    OR EXISTS (SELECT 1 FROM fin_job_billing b JOIN fin_invoice p ON p.id = b.invoice_id WHERE b.job_id = NEW.job_id AND p.status = 'issued')
    OR EXISTS (SELECT 1 FROM fin_job_billing b JOIN fin_invoice p ON p.id = b.invoice_id WHERE b.line_id = NEW.line_id AND p.status = 'issued')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_no_replace BEFORE INSERT ON fin_payment
  WHEN EXISTS (SELECT 1 FROM fin_payment WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_payment WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_payment WHERE code = NEW.code)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_refund_no_replace BEFORE INSERT ON fin_refund
  WHEN EXISTS (SELECT 1 FROM fin_refund WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_refund WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_refund WHERE code = NEW.code)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_batch_run_no_replace BEFORE INSERT ON fin_batch_run
  WHEN EXISTS (SELECT 1 FROM fin_batch_run WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_batch_run WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_batch_run WHERE code = NEW.code)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_exchange_rate_no_replace BEFORE INSERT ON fin_exchange_rate
  WHEN EXISTS (SELECT 1 FROM fin_exchange_rate WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_exchange_rate WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_exchange_rate WHERE currency = NEW.currency AND base_currency = NEW.base_currency AND rate_on = NEW.rate_on AND superseded_at IS NULL AND NEW.superseded_at IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_rate_snapshot_no_replace BEFORE INSERT ON fin_rate_snapshot
  WHEN EXISTS (SELECT 1 FROM fin_rate_snapshot WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_rate_snapshot WHERE id = NEW.id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_document_number_no_replace BEFORE INSERT ON fin_document_number
  WHEN EXISTS (SELECT 1 FROM fin_document_number WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_document_number WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_document_number WHERE document_kind = NEW.document_kind AND number = NEW.number AND origin = 'issued' AND NEW.origin = 'issued')
    OR EXISTS (SELECT 1 FROM fin_document_number WHERE sequence_id = NEW.sequence_id AND period_key = NEW.period_key AND value = NEW.value)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_bank_fee_no_replace BEFORE INSERT ON fin_bank_fee
  WHEN EXISTS (SELECT 1 FROM fin_bank_fee WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_bank_fee WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_bank_fee WHERE payment_id = NEW.payment_id)
    OR EXISTS (SELECT 1 FROM fin_bank_fee WHERE refund_id = NEW.refund_id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_cash_reversal_no_replace BEFORE INSERT ON fin_cash_reversal
  WHEN EXISTS (SELECT 1 FROM fin_cash_reversal WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_cash_reversal WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_cash_reversal WHERE payment_id = NEW.payment_id)
    OR EXISTS (SELECT 1 FROM fin_cash_reversal WHERE refund_id = NEW.refund_id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_no_replace BEFORE INSERT ON fin_settlement
  WHEN EXISTS (SELECT 1 FROM fin_settlement WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_settlement WHERE id = NEW.id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_settlement_leg_no_replace BEFORE INSERT ON fin_settlement_leg
  WHEN EXISTS (SELECT 1 FROM fin_settlement_leg WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE settlement_id = NEW.settlement_id AND role = NEW.role)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE invoice_id = NEW.invoice_id AND seq = NEW.seq)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE credit_note_id = NEW.credit_note_id AND seq = NEW.seq)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE payment_id = NEW.payment_id AND seq = NEW.seq)
    OR EXISTS (SELECT 1 FROM fin_settlement_leg WHERE refund_id = NEW.refund_id AND seq = NEW.seq)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_reversal_no_replace BEFORE INSERT ON fin_reversal
  WHEN EXISTS (SELECT 1 FROM fin_reversal WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_reversal WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_reversal WHERE settlement_id = NEW.settlement_id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_share_adjustment_no_replace BEFORE INSERT ON fin_share_adjustment
  WHEN EXISTS (SELECT 1 FROM fin_share_adjustment WHERE rowid = NEW.rowid)
    OR EXISTS (SELECT 1 FROM fin_share_adjustment WHERE id = NEW.id)
    OR EXISTS (SELECT 1 FROM fin_share_adjustment WHERE leg_id = NEW.leg_id AND reversal_id = NEW.reversal_id)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
