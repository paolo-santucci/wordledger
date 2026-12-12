-- Clients and contacts, catalogue and prices, projects, quotes and jobs.
-- Additive: no table is rebuilt and no existing value changes. Codes have no
-- CHECK list: an unknown one is kept and reviewed.
INSERT INTO code_series VALUES ('project','PJ',1),('quote','QT',1);
CREATE TABLE business_setting(
  id INTEGER PRIMARY KEY CHECK(id = 1),
  workflow_mode TEXT NOT NULL,
  default_currency TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
INSERT INTO business_setting VALUES (1,'mixed','EUR',0);

-- display_name is the name of a client and default_currency its currency.
CREATE TABLE contact(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  client_id TEXT NOT NULL REFERENCES client(id),
  salutation TEXT,
  name TEXT NOT NULL,
  role TEXT,
  notes TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
ALTER TABLE client ADD COLUMN kind TEXT NOT NULL DEFAULT 'client';
ALTER TABLE client ADD COLUMN company TEXT;
ALTER TABLE client ADD COLUMN salutation TEXT;
ALTER TABLE client ADD COLUMN address TEXT;
ALTER TABLE client ADD COLUMN country TEXT;
ALTER TABLE client ADD COLUMN website TEXT;
ALTER TABLE client ADD COLUMN application_info TEXT;
ALTER TABLE client ADD COLUMN vat_id TEXT;
ALTER TABLE client ADD COLUMN tax_code TEXT;
ALTER TABLE client ADD COLUMN notes TEXT;
ALTER TABLE client ADD COLUMN locale TEXT;
ALTER TABLE client ADD COLUMN minimum_fee_minor INTEGER;
ALTER TABLE client ADD COLUMN minimum_fee_scope TEXT;
ALTER TABLE client ADD COLUMN invoice_threshold_minor INTEGER;
ALTER TABLE client ADD COLUMN invoice_period TEXT;
ALTER TABLE client ADD COLUMN payment_terms_days INTEGER;
ALTER TABLE client ADD COLUMN pm_contact_id TEXT REFERENCES contact(id);
ALTER TABLE client ADD COLUMN converted_at TEXT;
ALTER TABLE client ADD COLUMN archived_at TEXT;
CREATE TABLE party_channel(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  client_id TEXT NOT NULL REFERENCES client(id),
  contact_id TEXT REFERENCES contact(id),
  kind TEXT NOT NULL,
  value TEXT NOT NULL,
  label TEXT,
  is_primary INTEGER NOT NULL CHECK(is_primary IN (0, 1)),
  position INTEGER NOT NULL) STRICT;
CREATE TABLE client_category(
  client_id TEXT NOT NULL REFERENCES client(id),
  category TEXT NOT NULL,
  PRIMARY KEY(client_id, category)) STRICT;
CREATE TABLE client_history(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  client_id TEXT NOT NULL REFERENCES client(id),
  kind TEXT NOT NULL,
  occurred_on TEXT NOT NULL,
  text TEXT NOT NULL,
  due_on TEXT,
  done_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE service_group(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  parent_id TEXT REFERENCES service_group(id),
  name TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE service(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  group_id TEXT NOT NULL REFERENCES service_group(id),
  name TEXT NOT NULL,
  service_type TEXT NOT NULL,
  source_language TEXT,
  target_language TEXT,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE unit(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE unit_ratio(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  from_unit_id TEXT NOT NULL REFERENCES unit(id),
  to_unit_id TEXT NOT NULL REFERENCES unit(id),
  ratio TEXT NOT NULL,                         -- canonical decimal
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK(from_unit_id <> to_unit_id)) STRICT;
CREATE TABLE price(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  client_id TEXT REFERENCES client(id),        -- NULL = general
  service_id TEXT NOT NULL REFERENCES service(id),
  unit_id TEXT NOT NULL REFERENCES unit(id),
  currency TEXT NOT NULL,
  unit_price TEXT NOT NULL,                    -- canonical decimal
  copied_from_id TEXT REFERENCES price(id),
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE special_status(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  name TEXT NOT NULL,
  colour TEXT NOT NULL,
  applies_to TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE project(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  name TEXT NOT NULL,
  description TEXT,
  start_at TEXT,
  deadline_at TEXT,
  completed_at TEXT,
  cancelled_at TEXT,
  status TEXT NOT NULL,
  origin_quote_id TEXT REFERENCES quote(id),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE quote(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  contact_id TEXT REFERENCES contact(id),
  title TEXT NOT NULL,
  currency TEXT NOT NULL,
  status TEXT NOT NULL,
  requested_on TEXT,
  answered_on TEXT,
  notes TEXT,
  total_minor INTEGER NOT NULL,
  converted_at TEXT,
  conversion_target TEXT,
  project_id TEXT REFERENCES project(id),
  cloned_from_id TEXT REFERENCES quote(id),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE quote_item(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  quote_id TEXT NOT NULL REFERENCES quote(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  name TEXT NOT NULL,
  service_group_id TEXT REFERENCES service_group(id),
  service_id TEXT REFERENCES service(id),
  notes TEXT,
  pricing_mode TEXT NOT NULL,
  rate TEXT,
  quantity TEXT NOT NULL,
  unit_id TEXT REFERENCES unit(id),
  unit_kind TEXT,
  unit_name TEXT,
  source_quantity TEXT,
  source_unit_id TEXT REFERENCES unit(id),
  source_unit_kind TEXT,
  source_unit_name TEXT,
  conversion_ratio TEXT,
  price_source TEXT NOT NULL,
  price_id TEXT REFERENCES price(id),
  minimum_fee_minor INTEGER,
  amount_minor INTEGER NOT NULL) STRICT;

-- title is the name of a job. unit_price_minor is kept for schema-3 rows and is
-- 0 on rows written from schema 4. A schema-3 job has no pricing_mode.
ALTER TABLE job ADD COLUMN project_id TEXT REFERENCES project(id);
ALTER TABLE job ADD COLUMN contact_id TEXT REFERENCES contact(id);
ALTER TABLE job ADD COLUMN client_reference TEXT;
ALTER TABLE job ADD COLUMN po_number TEXT;
ALTER TABLE job ADD COLUMN service_group_id TEXT REFERENCES service_group(id);
ALTER TABLE job ADD COLUMN service_id TEXT REFERENCES service(id);
ALTER TABLE job ADD COLUMN assigned_at TEXT;
ALTER TABLE job ADD COLUMN deadline_at TEXT;
ALTER TABLE job ADD COLUMN completed_at TEXT;
ALTER TABLE job ADD COLUMN cancelled_at TEXT;
ALTER TABLE job ADD COLUMN work_notes TEXT;
ALTER TABLE job ADD COLUMN instructions TEXT;
ALTER TABLE job ADD COLUMN origin_quote_id TEXT REFERENCES quote(id);
ALTER TABLE job ADD COLUMN origin_quote_item_id TEXT REFERENCES quote_item(id);
ALTER TABLE job ADD COLUMN pricing_mode TEXT;
ALTER TABLE job ADD COLUMN rate TEXT;
ALTER TABLE job ADD COLUMN unit_id TEXT REFERENCES unit(id);
ALTER TABLE job ADD COLUMN unit_kind TEXT;
ALTER TABLE job ADD COLUMN unit_name TEXT;
ALTER TABLE job ADD COLUMN source_quantity TEXT;
ALTER TABLE job ADD COLUMN source_unit_id TEXT REFERENCES unit(id);
ALTER TABLE job ADD COLUMN source_unit_kind TEXT;
ALTER TABLE job ADD COLUMN source_unit_name TEXT;
ALTER TABLE job ADD COLUMN conversion_ratio TEXT;
ALTER TABLE job ADD COLUMN price_source TEXT;
ALTER TABLE job ADD COLUMN price_id TEXT REFERENCES price(id);
ALTER TABLE job ADD COLUMN minimum_fee_minor INTEGER;
CREATE TABLE job_special_status(
  job_id TEXT NOT NULL REFERENCES job(id),
  special_status_id TEXT NOT NULL REFERENCES special_status(id),
  PRIMARY KEY(job_id, special_status_id)) STRICT;
CREATE TABLE project_special_status(
  project_id TEXT NOT NULL REFERENCES project(id),
  special_status_id TEXT NOT NULL REFERENCES special_status(id),
  PRIMARY KEY(project_id, special_status_id)) STRICT;
CREATE TABLE job_membership_change(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  job_id TEXT NOT NULL REFERENCES job(id),
  from_project_id TEXT REFERENCES project(id),
  to_project_id TEXT REFERENCES project(id),
  changed_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;
CREATE TABLE idempotency_record(
  actor TEXT NOT NULL,
  operation TEXT NOT NULL,
  key TEXT NOT NULL,
  payload_sha256 TEXT NOT NULL CHECK(length(payload_sha256) = 64),
  result_ids TEXT NOT NULL,                    -- JSON array
  created_at TEXT NOT NULL,
  PRIMARY KEY(actor, operation, key)) STRICT;

CREATE UNIQUE INDEX party_channel_primary
  ON party_channel(client_id, coalesce(contact_id, ''), kind) WHERE is_primary = 1;
CREATE UNIQUE INDEX unit_active_name ON unit(name) WHERE archived_at IS NULL;
CREATE UNIQUE INDEX unit_ratio_active ON unit_ratio(from_unit_id, to_unit_id)
  WHERE archived_at IS NULL;
CREATE UNIQUE INDEX price_active_key
  ON price(coalesce(client_id, ''), service_id, unit_id, currency) WHERE archived_at IS NULL;
CREATE UNIQUE INDEX special_status_active_name ON special_status(name) WHERE archived_at IS NULL;
CREATE UNIQUE INDEX job_origin_item ON job(origin_quote_item_id)
  WHERE origin_quote_item_id IS NOT NULL;

CREATE INDEX client_created ON client(created_at, id);
CREATE INDEX contact_client ON contact(client_id, name, id);
CREATE INDEX client_history_client ON client_history(client_id, occurred_on, id);
CREATE INDEX service_group_member ON service(group_id);
CREATE INDEX project_client ON project(client_id);
CREATE INDEX project_created ON project(created_at, id);
CREATE INDEX job_project ON job(project_id);
CREATE INDEX job_status_created ON job(status, created_at, id);
CREATE INDEX job_created ON job(created_at, id);
CREATE INDEX quote_client ON quote(client_id);
CREATE INDEX quote_created ON quote(created_at, id);
CREATE INDEX quote_item_position ON quote_item(quote_id, position);
