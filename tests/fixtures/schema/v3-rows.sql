-- Synthetic schema-3 rows with unknown status, currency and fee codes.
--
-- Run this after the migrations 0001, 0002 and 0003, in that order, on an empty
-- database: together they are a schema-3 store, ledger and identity included.
-- The one `file` row describes a managed file that is not part of this script.
-- Its bytes are the line "synthetic attachment of the schema-3 fixture" with a
-- final LF, stored as files/8c/<sha256>.

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
BEGIN;

INSERT INTO schema_migration(version, name, sha256, applied_at) VALUES
  (1, 'demo', '6cb6e9b9c303fdd89af76162672478b631ef6c5e40551f03a0043e03b8a4b079', '2027-01-10T09:00:00.000Z'),
  (2, 'ledger_identity', 'cdba2acbe3458b3ad5fa6720f0471bbebd292ec49a09079f0887bb71ac8214ac', '2027-01-10T09:00:00.000Z'),
  (3, 'core_audit', '4791549ddcaf887d49a43e562b43775c61a775a9c2cd2121a5f0c0eb99d06dad', '2027-01-10T09:00:00.000Z');
INSERT INTO dataset_info(id, lineage_id, synthetic, created_at, created_by_version)
  VALUES (1, '5eed0000000000000000000000000003', 1, '2027-01-10T09:00:00.000Z', '0.1.0');
UPDATE demo SET value = 7, revision = 3 WHERE id = 1;

INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'system', 'maintenance', 'dataset.create', NULL, NULL, 'succeeded', NULL);
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'client');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'client');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'client');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'job');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'job');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'job');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'job');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'invoice');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'invoice');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'payment');
INSERT INTO audit_event(occurred_at, actor, category, action, subject_kind, subject_id, outcome, detail_code)
  VALUES ('2027-01-10T09:00:00.000Z', 'gui', 'business', 'code.allocate', NULL, NULL, 'succeeded', 'payment');

INSERT INTO code_allocation(code, series, allocated_at, audit_seq) VALUES
  ('CL-000001', 'client', '2027-01-10T09:00:00.000Z', 2),
  ('CL-000002', 'client', '2027-01-10T09:00:00.000Z', 3),
  ('CL-000003', 'client', '2027-01-10T09:00:00.000Z', 4),
  ('JB-000001', 'job', '2027-01-10T09:00:00.000Z', 5),
  ('JB-000002', 'job', '2027-01-10T09:00:00.000Z', 6),
  ('JB-000003', 'job', '2027-01-10T09:00:00.000Z', 7),
  ('JB-000004', 'job', '2027-01-10T09:00:00.000Z', 8),
  ('IV-000001', 'invoice', '2027-01-10T09:00:00.000Z', 9),
  ('IV-000002', 'invoice', '2027-01-10T09:00:00.000Z', 10),
  ('PM-000001', 'payment', '2027-01-10T09:00:00.000Z', 11),
  ('PM-000002', 'payment', '2027-01-10T09:00:00.000Z', 12);
UPDATE code_series SET next_value = 4 WHERE series = 'client';
UPDATE code_series SET next_value = 5 WHERE series = 'job';
UPDATE code_series SET next_value = 3 WHERE series IN ('invoice', 'payment');

INSERT INTO client(id, code, display_name, default_currency, created_at, revision) VALUES
  ('c0000000000000000000000000000001', 'CL-000001', 'Synthetic Client One', 'EUR', '2027-01-10T09:00:00.000Z', 0),
  ('c0000000000000000000000000000002', 'CL-000002', 'Synthetic Client Two', 'USD', '2027-01-10T09:00:00.000Z', 2),
  ('c0000000000000000000000000000003', 'CL-000003', 'Synthetic Client Three', 'ZZZ', '2027-01-10T09:00:00.000Z', 0);

-- The last status is "in-r", e acute, "vision" and a trailing space.
INSERT INTO job(id, code, client_id, title, status, currency, quantity, unit_price_minor, amount_minor, created_at, revision) VALUES
  ('b0000000000000000000000000000001', 'JB-000001', 'c0000000000000000000000000000001', 'Synthetic translation', 'open', 'EUR', '1000', 12, 12000, '2027-01-10T09:00:00.000Z', 0),
  ('b0000000000000000000000000000002', 'JB-000002', 'c0000000000000000000000000000001', 'Synthetic revision', 'delivered', 'JPY', '1500', 3, 4500, '2027-01-10T09:00:00.000Z', 1),
  ('b0000000000000000000000000000003', 'JB-000003', 'c0000000000000000000000000000002', 'Synthetic localisation', 'on_hold', 'USD', '2505', 10, 25050, '2027-01-10T09:00:00.000Z', 0),
  ('b0000000000000000000000000000004', 'JB-000004', 'c0000000000000000000000000000003', 'Synthetic subtitling', CAST(X'696E2D72C3A9766973696F6E20' AS TEXT), 'XBT', '3.5', 200, 700, '2027-01-10T09:00:00.000Z', 0);

INSERT INTO invoice(id, code, client_id, status, currency, issue_date, total_minor, base_currency, base_total_minor, fx_rate, created_at, revision) VALUES
  ('d0000000000000000000000000000001', 'IV-000001', 'c0000000000000000000000000000001', 'issued', 'EUR', '2027-01-11', 12000, 'EUR', 12000, NULL, '2027-01-10T09:00:00.000Z', 0),
  ('d0000000000000000000000000000002', 'IV-000002', 'c0000000000000000000000000000002', 'Disputed', 'USD', '2027-01-12', 25050, 'EUR', 23046, '0.92', '2027-01-10T09:00:00.000Z', 0);

INSERT INTO invoice_line(id, invoice_id, line_no, job_id, description, quantity, unit_price_minor, amount_minor) VALUES
  ('e0000000000000000000000000000001', 'd0000000000000000000000000000001', 1, 'b0000000000000000000000000000001', 'Synthetic translation', '1000', 10, 10000),
  ('e0000000000000000000000000000002', 'd0000000000000000000000000000001', 2, NULL, 'Synthetic surcharge', '1', 2000, 2000),
  ('e0000000000000000000000000000003', 'd0000000000000000000000000000002', 1, 'b0000000000000000000000000000003', 'Synthetic localisation', '2505', 10, 25050);

INSERT INTO payment(id, code, client_id, currency, amount_minor, received_on, fee_kind, fee_minor, created_at, revision) VALUES
  ('f0000000000000000000000000000001', 'PM-000001', 'c0000000000000000000000000000001', 'EUR', 10000, '2027-01-15', 'bank', 150, '2027-01-10T09:00:00.000Z', 0),
  ('f0000000000000000000000000000002', 'PM-000002', 'c0000000000000000000000000000002', 'XBT', 500, '2027-01-16', 'crypto', 5, '2027-01-10T09:00:00.000Z', 0);

INSERT INTO allocation(id, payment_id, invoice_id, currency, amount_minor, base_amount_minor, created_at) VALUES
  ('a0000000000000000000000000000001', 'f0000000000000000000000000000001', 'd0000000000000000000000000000001', 'EUR', 10000, 10000, '2027-01-10T09:00:00.000Z'),
  ('a0000000000000000000000000000002', 'f0000000000000000000000000000002', 'd0000000000000000000000000000002', 'XBT', 500, 460, '2027-01-10T09:00:00.000Z');

INSERT INTO file(id, sha256, byte_len, media_type, original_name, owner_kind, owner_id, created_at) VALUES
  ('90000000000000000000000000000001', '8cddaff76221d8c0d98c1adb3063867fdf407cce49ae51c02d349027091d9b7c', 45, 'text/plain', 'synthetic-note.txt', 'job', 'b0000000000000000000000000000001', '2027-01-10T09:00:00.000Z');

COMMIT;
PRAGMA user_version = 3;
