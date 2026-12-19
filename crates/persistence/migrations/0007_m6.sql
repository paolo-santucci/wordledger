-- Schema 7 (M6, AD-22): every table of the UX and interfaces package, written
-- whole. Additive and forward-only: no existing table is altered and no counted
-- row is seeded. All tables are STRICT, ids are 32 characters, and there is no
-- *_minor column, so the money-sum check is unchanged. Timestamps are UTC text.
-- The migration runner registers this file in a later step.

-- ---------------------------------------------------------------- proposals
-- An inert record of an action prepared by CLI or MCP and reviewed by the GUI.
-- kind is one of the 14 allowlisted target operations (AD-25, OQ-26).
CREATE TABLE act_proposal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL CHECK(kind IN (
    'invoice.issue', 'credit_note.issue', 'payment.record', 'refund.record',
    'payment.allocate', 'refund.allocate', 'adjustment.record', 'price.update',
    'price.copy_to_client', 'batch.invoice_commit', 'batch.payment_commit',
    'client.archive', 'project.cancel', 'job.cancel')),
  payload TEXT NOT NULL,                       -- canonical JSON of the typed request
  payload_sha256 TEXT NOT NULL,
  plan TEXT NOT NULL,                          -- stored dry-run plan JSON
  plan_sha256 TEXT NOT NULL,
  source TEXT NOT NULL CHECK(source IN ('cli', 'mcp')),
  source_policy_revision INTEGER NOT NULL,
  origin_instance TEXT NOT NULL,
  note TEXT,
  idempotency_key TEXT NOT NULL UNIQUE,
  state TEXT NOT NULL CHECK(state IN ('prepared', 'approved', 'rejected', 'executed', 'stale', 'expired')),
  state_reason TEXT,
  last_failure TEXT,
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  reviewed_at TEXT,
  executed_at TEXT,
  result TEXT,
  audit_event_id INTEGER REFERENCES audit_event(seq),   -- audit_event is keyed by seq
  revision INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE act_proposal_target(
  proposal_id TEXT NOT NULL REFERENCES act_proposal(id),
  seq INTEGER NOT NULL,
  record_kind TEXT NOT NULL,
  record_id TEXT NOT NULL CHECK(length(record_id) = 32),
  expected_revision INTEGER,
  PRIMARY KEY(proposal_id, seq)) STRICT;

CREATE TRIGGER act_proposal_kept BEFORE DELETE ON act_proposal
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
-- A closed proposal never changes again.
CREATE TRIGGER act_proposal_closed BEFORE UPDATE ON act_proposal
  WHEN OLD.state IN ('rejected', 'executed', 'stale', 'expired')
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
-- What was prepared stays as it was prepared.
CREATE TRIGGER act_proposal_frozen BEFORE UPDATE ON act_proposal
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.kind IS NOT OLD.kind
    OR NEW.payload IS NOT OLD.payload OR NEW.payload_sha256 IS NOT OLD.payload_sha256
    OR NEW.plan IS NOT OLD.plan OR NEW.plan_sha256 IS NOT OLD.plan_sha256
    OR NEW.source IS NOT OLD.source
    OR NEW.source_policy_revision IS NOT OLD.source_policy_revision
    OR NEW.origin_instance IS NOT OLD.origin_instance
    OR NEW.idempotency_key IS NOT OLD.idempotency_key
    OR NEW.created_at IS NOT OLD.created_at OR NEW.expires_at IS NOT OLD.expires_at
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
-- prepared -> approved | rejected | stale | expired; approved -> executed | stale | expired.
CREATE TRIGGER act_proposal_forward BEFORE UPDATE OF state ON act_proposal
  WHEN NEW.state IS NOT OLD.state
    AND NOT (OLD.state = 'prepared' AND NEW.state IN ('approved', 'rejected', 'stale', 'expired'))
    AND NOT (OLD.state = 'approved' AND NEW.state IN ('executed', 'stale', 'expired'))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER act_proposal_target_frozen BEFORE UPDATE ON act_proposal_target
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER act_proposal_target_kept BEFORE DELETE ON act_proposal_target
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

-- -------------------------------------------------------------- saved views
CREATE TABLE ui_saved_view(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  module TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('view', 'filter', 'dashboard')),
  name TEXT NOT NULL,
  name_fold TEXT NOT NULL,
  definition TEXT NOT NULL,                    -- JSON
  definition_version INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  UNIQUE(module, kind, name_fold)) STRICT;

-- ------------------------------------------------------------------- time
CREATE TABLE time_session(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  job_id TEXT NOT NULL REFERENCES job(id),
  state TEXT NOT NULL CHECK(state IN ('running', 'paused', 'recovery', 'stopped')),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
-- At most one session is live in the whole dataset.
CREATE UNIQUE INDEX one_active ON time_session((1))
  WHERE state IN ('running', 'paused', 'recovery');

CREATE TABLE time_interval(
  session_id TEXT NOT NULL REFERENCES time_session(id),
  seq INTEGER NOT NULL,
  started_at TEXT NOT NULL,
  ended_at TEXT,
  end_kind TEXT CHECK(end_kind IN ('pause', 'stop', 'recovered')),
  PRIMARY KEY(session_id, seq),
  CHECK(ended_at IS NULL OR ended_at >= started_at)) STRICT;

CREATE TABLE time_entry(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  job_id TEXT NOT NULL REFERENCES job(id),
  session_id TEXT REFERENCES time_session(id),
  seconds INTEGER NOT NULL CHECK(seconds >= 0),
  started_on TEXT NOT NULL,
  source TEXT NOT NULL CHECK(source IN ('timer', 'manual')),
  note TEXT,
  applied_at TEXT,
  applied_job_revision INTEGER,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE time_entry_correction(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  entry_id TEXT NOT NULL REFERENCES time_entry(id),
  old_seconds INTEGER NOT NULL CHECK(old_seconds >= 0),
  new_seconds INTEGER NOT NULL CHECK(new_seconds >= 0),
  reason TEXT NOT NULL,
  corrected_at TEXT NOT NULL) STRICT;
CREATE TRIGGER time_entry_correction_frozen BEFORE UPDATE ON time_entry_correction
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER time_entry_correction_kept BEFORE DELETE ON time_entry_correction
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

-- ------------------------------------------------------------ knowledgebase
-- Cycles in parent_id are refused by the service, not here.
CREATE TABLE kb_article(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  parent_id TEXT REFERENCES kb_article(id) CHECK(parent_id IS NOT id),
  title TEXT NOT NULL,
  title_fold TEXT NOT NULL,
  sort_order INTEGER NOT NULL,
  fs_entry_id TEXT NOT NULL REFERENCES fs_entry(id),
  content_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  UNIQUE(parent_id, title_fold)) STRICT;
-- NULLs are distinct in a UNIQUE constraint, so root articles need their own index.
CREATE UNIQUE INDEX kb_article_root_title ON kb_article(title_fold) WHERE parent_id IS NULL;

CREATE TABLE kb_attachment(
  article_id TEXT NOT NULL REFERENCES kb_article(id),
  fs_entry_id TEXT NOT NULL REFERENCES fs_entry(id),
  PRIMARY KEY(article_id, fs_entry_id)) STRICT;

-- --------------------------------------------------------------- reminders
CREATE TABLE cal_reminder(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  subject_kind TEXT NOT NULL,
  subject_id TEXT NOT NULL CHECK(length(subject_id) = 32),
  due_at TEXT NOT NULL,
  note TEXT,
  state TEXT NOT NULL CHECK(state IN ('pending', 'dismissed')),
  notified_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE INDEX cal_reminder_due ON cal_reminder(state, due_at);

-- ------------------------------------------------------ structured imports
CREATE TABLE imp_run(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  scenario TEXT NOT NULL CHECK(scenario IN ('clients', 'contacts', 'jobs')),
  format TEXT NOT NULL CHECK(format IN ('csv', 'xlsx', 'json')),
  source_sha256 TEXT NOT NULL CHECK(length(source_sha256) = 64),
  mapping TEXT NOT NULL,                       -- JSON
  mapping_sha256 TEXT NOT NULL CHECK(length(mapping_sha256) = 64),
  idempotency_key TEXT NOT NULL UNIQUE,
  state TEXT NOT NULL CHECK(state IN ('running', 'done', 'failed', 'cancelled')),
  rows_total INTEGER NOT NULL CHECK(rows_total >= 0),
  rows_done INTEGER NOT NULL CHECK(rows_done >= 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL) STRICT;

-- One row per source row: where it went or why it was refused. No cell value.
CREATE TABLE imp_row(
  run_id TEXT NOT NULL REFERENCES imp_run(id),
  row_no INTEGER NOT NULL CHECK(row_no >= 0),
  outcome TEXT NOT NULL CHECK(outcome IN ('created', 'rejected')),
  record_kind TEXT,
  record_id TEXT CHECK(record_id IS NULL OR length(record_id) = 32),
  reason_code TEXT,
  PRIMARY KEY(run_id, row_no)) STRICT;

-- ------------------------------------------------------ TO3000 provenance
CREATE TABLE mig_run(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  source_set_sha256 TEXT NOT NULL UNIQUE CHECK(length(source_set_sha256) = 64),
  mapping_version TEXT NOT NULL,
  mapping_sha256 TEXT NOT NULL CHECK(length(mapping_sha256) = 64),
  tool_version TEXT NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('staged', 'reconciled', 'signed_off', 'activated', 'rejected', 'abandoned')),
  report_sha256 TEXT CHECK(report_sha256 IS NULL OR length(report_sha256) = 64),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL) STRICT;

CREATE TABLE mig_source_file(
  run_id TEXT NOT NULL REFERENCES mig_run(id),
  name TEXT NOT NULL,
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  encoding TEXT NOT NULL CHECK(encoding IN ('cp1252', 'utf16le', 'utf8')),
  row_count INTEGER NOT NULL CHECK(row_count >= 0),
  PRIMARY KEY(run_id, name)) STRICT;

CREATE TABLE mig_id_map(
  run_id TEXT NOT NULL REFERENCES mig_run(id),
  source_table TEXT NOT NULL,
  source_key TEXT NOT NULL,
  target_kind TEXT NOT NULL,
  target_id TEXT NOT NULL CHECK(length(target_id) = 32),
  PRIMARY KEY(source_table, source_key)) STRICT;

CREATE TABLE mig_payload(
  run_id TEXT NOT NULL REFERENCES mig_run(id),
  source_table TEXT NOT NULL,
  source_key TEXT NOT NULL,
  column_name TEXT NOT NULL,
  blob_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  PRIMARY KEY(source_table, source_key, column_name)) STRICT;

CREATE TABLE mig_skipped(
  run_id TEXT NOT NULL REFERENCES mig_run(id),
  source_table TEXT NOT NULL,
  reason_code TEXT NOT NULL,
  item_count INTEGER NOT NULL CHECK(item_count >= 0),
  PRIMARY KEY(run_id, source_table, reason_code)) STRICT;

CREATE TABLE mig_signoff(
  run_id TEXT PRIMARY KEY REFERENCES mig_run(id),
  report_sha256 TEXT NOT NULL CHECK(length(report_sha256) = 64),
  decision TEXT NOT NULL CHECK(decision IN ('accepted', 'rejected')),
  signed_at TEXT NOT NULL) STRICT;
CREATE TRIGGER mig_signoff_frozen BEFORE UPDATE ON mig_signoff
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER mig_signoff_kept BEFORE DELETE ON mig_signoff
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
