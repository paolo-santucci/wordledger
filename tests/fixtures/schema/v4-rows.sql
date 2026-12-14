-- Synthetic schema-4 rows with the legacy finance cases M4 keeps read-only:
-- a stored paid status, a job on two invoices, a cancelled job on an invoice, a
-- foreign payment without rate, and unknown status, currency and fee codes.
--
-- Run this after the migrations 0001 to 0004, in that order, on an empty
-- database: together they are a schema-4 store, ledger and identity included.
-- Schema 4 has no rate column on a payment, so the payment without rate is the
-- foreign one (PM-000002) that no allocation converts to the base currency.
-- There is no file row: `v3-rows.sql` already covers a managed file.

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
BEGIN;

INSERT INTO schema_migration(version, name, sha256, applied_at) VALUES
  (1, 'demo', '6cb6e9b9c303fdd89af76162672478b631ef6c5e40551f03a0043e03b8a4b079', '2027-02-01T09:00:00.000Z'),
  (2, 'ledger_identity', 'cdba2acbe3458b3ad5fa6720f0471bbebd292ec49a09079f0887bb71ac8214ac', '2027-02-01T09:00:00.000Z'),
  (3, 'core_audit', '4791549ddcaf887d49a43e562b43775c61a775a9c2cd2121a5f0c0eb99d06dad', '2027-02-01T09:00:00.000Z'),
  (4, 'business_core', '4dd302013fe9650807bde424e5db6544f9777acc1f208afb939a546627885c53', '2027-02-01T09:00:00.000Z');
INSERT INTO dataset_info(id, lineage_id, synthetic, created_at, created_by_version)
  VALUES (1, '5eed0000000000000000000000000004', 1, '2027-02-01T09:00:00.000Z', '0.1.0');

INSERT INTO audit_event(occurred_at, actor, category, action, outcome, detail_code) VALUES
  ('2027-02-01T09:00:00.000Z', 'system', 'maintenance', 'dataset.create', 'succeeded', NULL),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'client'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'client'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'client'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'job'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'job'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'job'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'job'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'job'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'invoice'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'invoice'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'invoice'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'payment'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'payment'),
  ('2027-02-01T09:00:00.000Z', 'gui', 'business', 'code.allocate', 'succeeded', 'payment');
INSERT INTO code_allocation(code, series, allocated_at, audit_seq) VALUES
  ('CL-000001', 'client', '2027-02-01T09:00:00.000Z', 2),
  ('CL-000002', 'client', '2027-02-01T09:00:00.000Z', 3),
  ('CL-000003', 'client', '2027-02-01T09:00:00.000Z', 4),
  ('JB-000001', 'job', '2027-02-01T09:00:00.000Z', 5),
  ('JB-000002', 'job', '2027-02-01T09:00:00.000Z', 6),
  ('JB-000003', 'job', '2027-02-01T09:00:00.000Z', 7),
  ('JB-000004', 'job', '2027-02-01T09:00:00.000Z', 8),
  ('JB-000005', 'job', '2027-02-01T09:00:00.000Z', 9),
  ('IV-000001', 'invoice', '2027-02-01T09:00:00.000Z', 10),
  ('IV-000002', 'invoice', '2027-02-01T09:00:00.000Z', 11),
  ('IV-000003', 'invoice', '2027-02-01T09:00:00.000Z', 12),
  ('PM-000001', 'payment', '2027-02-01T09:00:00.000Z', 13),
  ('PM-000002', 'payment', '2027-02-01T09:00:00.000Z', 14),
  ('PM-000003', 'payment', '2027-02-01T09:00:00.000Z', 15);
UPDATE code_series SET next_value = 4 WHERE series IN ('client', 'invoice', 'payment');
UPDATE code_series SET next_value = 6 WHERE series = 'job';

INSERT INTO client(id, code, display_name, default_currency, created_at, revision) VALUES
  ('c0000000000000000000000000000001', 'CL-000001', 'Synthetic Client One', 'EUR', '2027-02-01T09:00:00.000Z', 0),
  ('c0000000000000000000000000000002', 'CL-000002', 'Synthetic Client Two', 'USD', '2027-02-01T09:00:00.000Z', 0),
  ('c0000000000000000000000000000003', 'CL-000003', 'Synthetic Client Three', 'ZZZ', '2027-02-01T09:00:00.000Z', 0);

-- Jobs 1 to 4 keep a schema-3 amount (no pricing mode). JB-000001 goes on two
-- invoices, JB-000002 is cancelled and invoiced, JB-000004 has unknown codes.
INSERT INTO job(id, code, client_id, title, status, currency, quantity, unit_price_minor,
    amount_minor, completed_at, cancelled_at, created_at, revision) VALUES
  ('b0000000000000000000000000000001', 'JB-000001', 'c0000000000000000000000000000001', 'Synthetic translation', 'delivered', 'EUR', '1000', 10, 10000, '2027-01-20T17:00', NULL, '2027-02-01T09:00:00.000Z', 0),
  ('b0000000000000000000000000000002', 'JB-000002', 'c0000000000000000000000000000001', 'Synthetic revision', 'cancelled', 'EUR', '1500', 3, 4500, NULL, '2027-01-25T09:00:00.000Z', '2027-02-01T09:00:00.000Z', 1),
  ('b0000000000000000000000000000003', 'JB-000003', 'c0000000000000000000000000000002', 'Synthetic localisation', 'delivered', 'USD', '2505', 10, 25050, '2027-01-22T12:00', NULL, '2027-02-01T09:00:00.000Z', 0),
  ('b0000000000000000000000000000004', 'JB-000004', 'c0000000000000000000000000000003', 'Synthetic subtitling', 'in-review', 'XBT', '3.5', 200, 700, NULL, NULL, '2027-02-01T09:00:00.000Z', 0);
-- A job priced by schema 4 and on no invoice.
INSERT INTO job(id, code, client_id, title, status, currency, quantity, unit_price_minor,
    amount_minor, pricing_mode, rate, price_source, completed_at, created_at, revision) VALUES
  ('b0000000000000000000000000000005', 'JB-000005', 'c0000000000000000000000000000001', 'Synthetic certification', 'delivered', 'EUR', '1', 0, 8000, 'flat', '80', 'manual', '2027-01-28T10:00', '2027-02-01T09:00:00.000Z', 0);

-- IV-000001 stores paid. IV-000002 bills JB-000001 again, with the cancelled job.
INSERT INTO invoice(id, code, client_id, status, currency, issue_date, total_minor, base_currency,
    base_total_minor, fx_rate, created_at, revision) VALUES
  ('d0000000000000000000000000000001', 'IV-000001', 'c0000000000000000000000000000001', 'paid', 'EUR', '2027-02-02', 12000, 'EUR', 12000, NULL, '2027-02-01T09:00:00.000Z', 1),
  ('d0000000000000000000000000000002', 'IV-000002', 'c0000000000000000000000000000001', 'issued', 'EUR', '2027-02-03', 14500, 'EUR', 14500, NULL, '2027-02-01T09:00:00.000Z', 0),
  ('d0000000000000000000000000000003', 'IV-000003', 'c0000000000000000000000000000002', 'Disputed', 'USD', '2027-02-04', 25050, 'EUR', 23046, '0.92', '2027-02-01T09:00:00.000Z', 0);

INSERT INTO invoice_line(id, invoice_id, line_no, job_id, description, quantity, unit_price_minor,
    amount_minor) VALUES
  ('e0000000000000000000000000000001', 'd0000000000000000000000000000001', 1, 'b0000000000000000000000000000001', 'Synthetic translation', '1000', 10, 10000),
  ('e0000000000000000000000000000002', 'd0000000000000000000000000000001', 2, NULL, 'Synthetic surcharge', '1', 2000, 2000),
  ('e0000000000000000000000000000003', 'd0000000000000000000000000000002', 1, 'b0000000000000000000000000000001', 'Synthetic translation', '1000', 10, 10000),
  ('e0000000000000000000000000000004', 'd0000000000000000000000000000002', 2, 'b0000000000000000000000000000002', 'Synthetic revision', '1500', 3, 4500),
  ('e0000000000000000000000000000005', 'd0000000000000000000000000000003', 1, 'b0000000000000000000000000000003', 'Synthetic localisation', '2505', 10, 25050),
  ('e0000000000000000000000000000006', 'd0000000000000000000000000000003', 2, NULL, 'Synthetic complimentary item', '1', 0, 0);

INSERT INTO payment(id, code, client_id, currency, amount_minor, received_on, fee_kind, fee_minor,
    created_at, revision) VALUES
  ('f0000000000000000000000000000001', 'PM-000001', 'c0000000000000000000000000000001', 'EUR', 12000, '2027-02-10', 'bank', 150, '2027-02-01T09:00:00.000Z', 0),
  ('f0000000000000000000000000000002', 'PM-000002', 'c0000000000000000000000000000002', 'USD', 5000, '2027-02-11', NULL, NULL, '2027-02-01T09:00:00.000Z', 0),
  ('f0000000000000000000000000000003', 'PM-000003', 'c0000000000000000000000000000002', 'XBT', 500, '2027-02-12', 'crypto', 5, '2027-02-01T09:00:00.000Z', 0);

INSERT INTO allocation(id, payment_id, invoice_id, currency, amount_minor, base_amount_minor,
    created_at) VALUES
  ('a0000000000000000000000000000001', 'f0000000000000000000000000000001', 'd0000000000000000000000000000001', 'EUR', 12000, 12000, '2027-02-01T09:00:00.000Z'),
  ('a0000000000000000000000000000002', 'f0000000000000000000000000000003', 'd0000000000000000000000000000003', 'XBT', 500, 460, '2027-02-01T09:00:00.000Z');

COMMIT;
PRAGMA user_version = 4;
