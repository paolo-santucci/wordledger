CREATE TABLE code_series(series TEXT PRIMARY KEY, prefix TEXT NOT NULL UNIQUE,
  next_value INTEGER NOT NULL CHECK(next_value >= 1)) STRICT;
INSERT INTO code_series VALUES ('client','CL',1),('job','JB',1),('invoice','IV',1),('payment','PM',1);
CREATE TABLE code_allocation(code TEXT PRIMARY KEY,
  series TEXT NOT NULL REFERENCES code_series(series),
  allocated_at TEXT NOT NULL, audit_seq INTEGER NOT NULL) STRICT;   -- never deleted: FR-06
CREATE TABLE client(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  display_name TEXT NOT NULL,
  default_currency TEXT NOT NULL,              -- raw code
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE job(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  title TEXT NOT NULL,
  status TEXT NOT NULL,                        -- raw code
  currency TEXT NOT NULL,                      -- raw code
  quantity TEXT NOT NULL,                      -- canonical decimal
  unit_price_minor INTEGER NOT NULL,
  amount_minor INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE invoice(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- internal code, not a legal number (M4)
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,
  currency TEXT NOT NULL,
  issue_date TEXT NOT NULL,                    -- YYYY-MM-DD
  total_minor INTEGER NOT NULL,
  base_currency TEXT NOT NULL,
  base_total_minor INTEGER NOT NULL,
  fx_rate TEXT,                                -- canonical decimal; NULL when currency = base_currency
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE invoice_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT NOT NULL REFERENCES invoice(id),
  line_no INTEGER NOT NULL CHECK(line_no >= 1),
  job_id TEXT REFERENCES job(id),
  description TEXT NOT NULL,
  quantity TEXT NOT NULL,
  unit_price_minor INTEGER NOT NULL,
  amount_minor INTEGER NOT NULL,
  UNIQUE(invoice_id, line_no)) STRICT;
CREATE TABLE payment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  amount_minor INTEGER NOT NULL,
  received_on TEXT NOT NULL,                   -- YYYY-MM-DD
  fee_kind TEXT,                               -- raw code
  fee_minor INTEGER,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE allocation(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT NOT NULL REFERENCES payment(id),
  invoice_id TEXT NOT NULL REFERENCES invoice(id),
  currency TEXT NOT NULL,                      -- payment currency
  amount_minor INTEGER NOT NULL,
  base_amount_minor INTEGER NOT NULL,          -- invoice base currency
  created_at TEXT NOT NULL) STRICT;
CREATE TABLE file(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),   -- content address: files/<sha256[0..2]>/<sha256>
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  media_type TEXT NOT NULL,
  original_name TEXT NOT NULL,
  owner_kind TEXT,                             -- 'invoice' | 'job' (raw)
  owner_id TEXT,
  created_at TEXT NOT NULL) STRICT;
CREATE TABLE audit_event(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  occurred_at TEXT NOT NULL,
  actor TEXT NOT NULL,                         -- gui | cli | mcp | diagnostics | system
  category TEXT NOT NULL,                      -- business | maintenance
  action TEXT NOT NULL,                        -- demo.increment, code.allocate, dataset.create, schema.migrate,
                                               -- backup.snapshot, backup.publish, restore.activate, fixture.seed
  subject_kind TEXT, subject_id TEXT,          -- identifiers only, never payloads or secrets
  outcome TEXT NOT NULL,                       -- succeeded | failed | refused
  detail_code TEXT) STRICT;
CREATE INDEX job_client ON job(client_id);
CREATE INDEX invoice_client ON invoice(client_id);
CREATE INDEX payment_client ON payment(client_id);
CREATE INDEX allocation_payment ON allocation(payment_id);
CREATE INDEX allocation_invoice ON allocation(invoice_id);
CREATE INDEX file_owner ON file(owner_kind, owner_id);
