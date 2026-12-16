-- Folders, documents and templates (M5). Additive only: new tables, indexes and
-- triggers, and the backfill of `blob` from the `file` rows. No table of an
-- earlier schema is changed. `blob` is the only table that is not counted, and no
-- counted row is seeded. The `file` owner kinds gain client, project, quote,
-- credit_note and template, which needs no DDL.

CREATE TABLE blob(
  sha256 TEXT PRIMARY KEY CHECK(length(sha256) = 64),   -- content address: files/<sha256[0..2]>/<sha256>
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  created_at TEXT NOT NULL) STRICT;
-- Two lengths under one digest abort here; the runner refuses them by name first.
INSERT INTO blob(sha256, byte_len, created_at)
  SELECT sha256, byte_len, min(created_at) FROM file GROUP BY sha256, byte_len;

CREATE TABLE doc_issuer(
  id INTEGER PRIMARY KEY CHECK(id = 1),
  legal_name TEXT NOT NULL,
  address TEXT NOT NULL,
  country TEXT,
  vat_id TEXT,
  tax_code TEXT,
  email TEXT,
  phone TEXT,
  payment_details TEXT,
  logo_sha256 TEXT REFERENCES blob(sha256),
  revision INTEGER NOT NULL DEFAULT 0) STRICT;

CREATE TABLE fs_folder_template(
  kind TEXT PRIMARY KEY CHECK(kind IN ('client', 'project', 'job', 'root')),
  name_pattern TEXT NOT NULL,                  -- empty for the root
  subfolders TEXT NOT NULL,                    -- JSON array of relative paths
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fs_record_folder(
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL CHECK(length(owner_id) = 32),
  mode TEXT NOT NULL CHECK(mode IN ('managed', 'linked')),
  rel_path TEXT,                               -- under the Business root
  fold_key TEXT,
  external_path TEXT,                          -- linked only: the absolute path
  origin TEXT NOT NULL CHECK(origin IN ('created', 'adopted')),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(owner_kind, owner_id),
  CHECK((mode = 'managed') = (rel_path IS NOT NULL)),
  CHECK((mode = 'managed') = (fold_key IS NOT NULL)),
  CHECK((mode = 'linked') = (external_path IS NOT NULL))) STRICT;

CREATE TABLE tpl_template(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE,
  doc_type TEXT NOT NULL,
  origin TEXT NOT NULL CHECK(origin IN ('builtin', 'imported', 'derived', 'legacy')),
  name_it TEXT NOT NULL,
  name_en TEXT NOT NULL,
  derived_from_version_id TEXT REFERENCES tpl_version(id),
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE tpl_version(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  template_id TEXT NOT NULL REFERENCES tpl_template(id),
  version_no INTEGER NOT NULL CHECK(version_no >= 1),
  state TEXT NOT NULL CHECK(state IN ('draft', 'published')),
  schema_major INTEGER NOT NULL CHECK(schema_major >= 1),
  languages TEXT NOT NULL,                     -- comma-separated: it,en
  parent_version_id TEXT REFERENCES tpl_version(id),
  published_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  UNIQUE(template_id, version_no)) STRICT;
-- The reference to the version is deferred: a version born published receives
-- its files first, in the same transaction, then its own row.
CREATE TABLE tpl_version_file(
  version_id TEXT NOT NULL REFERENCES tpl_version(id) DEFERRABLE INITIALLY DEFERRED,
  path TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('manifest', 'source', 'asset', 'font', 'params', 'sample')),
  sha256 TEXT NOT NULL REFERENCES blob(sha256),
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  PRIMARY KEY(version_id, path)) STRICT;
CREATE TABLE tpl_default(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  scope_key TEXT NOT NULL UNIQUE,              -- global:<type> | client:<id>:<type>
  doc_type TEXT NOT NULL,
  client_id TEXT REFERENCES client(id),
  template_id TEXT NOT NULL REFERENCES tpl_template(id),
  version_id TEXT REFERENCES tpl_version(id),  -- NULL = latest published
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK(scope_key = coalesce('client:' || client_id, 'global') || ':' || doc_type)) STRICT;
CREATE TABLE tpl_legacy_source(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL CHECK(kind IN ('template', 'document')),
  original_name TEXT NOT NULL,
  sha256 TEXT NOT NULL REFERENCES blob(sha256),
  mapped_template_id TEXT REFERENCES tpl_template(id),
  created_at TEXT NOT NULL) STRICT;

-- One row per idempotency attempt of an issue. Its digests are not references:
-- the blobs are registered only when the issue commits.
CREATE TABLE doc_issue_journal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  idempotency_key TEXT NOT NULL,
  request_sha256 TEXT NOT NULL CHECK(length(request_sha256) = 64),
  operation TEXT NOT NULL,
  record_kind TEXT NOT NULL,
  record_id TEXT NOT NULL CHECK(length(record_id) = 32),
  stage TEXT NOT NULL CHECK(stage IN
    ('prepared', 'rendered', 'committed', 'published', 'failed', 'abandoned')),
  attempt INTEGER NOT NULL CHECK(attempt >= 0),
  provisional_number TEXT NOT NULL,
  facts_json TEXT NOT NULL CHECK(length(CAST(facts_json AS BLOB)) <= 4194304),
  pdf_sha256 TEXT CHECK(length(pdf_sha256) = 64),
  bundle_sha256 TEXT CHECK(length(bundle_sha256) = 64),
  report_sha256 TEXT CHECK(length(report_sha256) = 64),
  validation TEXT CHECK(validation IN
    ('passed', 'failed', 'timed_out', 'unavailable', 'not_requested')),
  error_code TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL) STRICT;
CREATE TABLE doc_facts(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  record_kind TEXT NOT NULL,
  record_id TEXT NOT NULL CHECK(length(record_id) = 32),
  schema_type TEXT NOT NULL,
  schema_major INTEGER NOT NULL CHECK(schema_major >= 1),
  language TEXT NOT NULL CHECK(language IN ('it', 'en')),
  facts_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  issuer_revision INTEGER NOT NULL,
  captured_after_issue INTEGER NOT NULL CHECK(captured_after_issue IN (0, 1)),
  created_at TEXT NOT NULL,
  UNIQUE(record_kind, record_id)) STRICT;
CREATE TABLE doc_rendition(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  record_kind TEXT NOT NULL,
  record_id TEXT NOT NULL CHECK(length(record_id) = 32),
  doc_type TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('original', 'regeneration', 'generated')),
  facts_id TEXT REFERENCES doc_facts(id),
  snapshot_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  template_version_id TEXT NOT NULL REFERENCES tpl_version(id),   -- published only
  language TEXT NOT NULL CHECK(language IN ('it', 'en')),
  format TEXT NOT NULL CHECK(format IN ('pdfa_2u', 'pdf')),
  choice TEXT NOT NULL CHECK(choice IN ('default', 'ordinary_confirmed')),
  pdf_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  bundle_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  page_count INTEGER NOT NULL CHECK(page_count >= 1),
  compiler TEXT NOT NULL,
  fonts_sha256 TEXT NOT NULL CHECK(length(fonts_sha256) = 64),    -- of the font set, not a blob
  validation TEXT NOT NULL CHECK(validation IN
    ('passed', 'failed', 'timed_out', 'unavailable', 'not_requested')),
  validator_tool TEXT,
  validator_version TEXT,
  validation_profile TEXT,
  report_sha256 TEXT REFERENCES blob(sha256),
  warnings TEXT NOT NULL,                      -- JSON array
  journal_id TEXT REFERENCES doc_issue_journal(id),
  created_at TEXT NOT NULL,
  -- An invoice or credit-note original is a validated PDF/A unless the owner
  -- confirmed an ordinary PDF, and nothing claims PDF/A without passing.
  CHECK(record_kind NOT IN ('invoice', 'credit_note') OR role <> 'original'
        OR (format = 'pdfa_2u' AND validation = 'passed') OR choice = 'ordinary_confirmed'),
  CHECK(format <> 'pdfa_2u' OR validation = 'passed')) STRICT;

CREATE TABLE fs_entry(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  owner_kind TEXT NOT NULL,
  owner_id TEXT NOT NULL CHECK(length(owner_id) = 32),
  mode TEXT NOT NULL CHECK(mode IN ('managed', 'linked')),
  rel_path TEXT,
  fold_key TEXT,
  external_path TEXT,
  file_id TEXT REFERENCES file(id),            -- current captured version
  state TEXT NOT NULL CHECK(state IN ('present', 'modified', 'missing', 'incident', 'removed')),
  include_content INTEGER NOT NULL CHECK(include_content IN (0, 1)),
  protected INTEGER NOT NULL CHECK(protected IN (0, 1)),
  rendition_id TEXT REFERENCES doc_rendition(id),
  observed_len INTEGER CHECK(observed_len >= 0),
  observed_mtime_ns INTEGER,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK((mode = 'managed') = (rel_path IS NOT NULL)),
  CHECK((mode = 'managed') = (fold_key IS NOT NULL)),
  CHECK((mode = 'linked') = (external_path IS NOT NULL)),
  CHECK(include_content = 0 OR mode = 'linked')) STRICT;
-- Every captured version of an entry, the current one included. Versions are
-- ordered by the time of their `file` row.
CREATE TABLE fs_entry_version(
  file_id TEXT PRIMARY KEY REFERENCES file(id),
  entry_id TEXT NOT NULL REFERENCES fs_entry(id),
  created_at TEXT NOT NULL) STRICT;

CREATE TABLE fs_operation(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL CHECK(kind IN ('relocate', 'bulk_rename', 'cleanup')),
  state TEXT NOT NULL CHECK(state IN ('planned', 'running', 'done', 'rolled_back', 'failed')),
  params TEXT,                                 -- JSON; holds absolute roots
  idempotency_key TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  CHECK(state IN ('planned', 'running') OR params IS NULL)) STRICT;
CREATE TABLE fs_operation_step(
  operation_id TEXT NOT NULL REFERENCES fs_operation(id),
  seq INTEGER NOT NULL CHECK(seq >= 0),
  action TEXT NOT NULL CHECK(action IN ('copy', 'rename', 'trash')),
  from_rel TEXT NOT NULL,
  to_rel TEXT NOT NULL,
  sha256 TEXT CHECK(length(sha256) = 64),      -- of the file on disk, not a blob
  state TEXT NOT NULL CHECK(state IN ('pending', 'intent', 'done', 'verified', 'reverted')),
  updated_at TEXT NOT NULL,
  PRIMARY KEY(operation_id, seq)) STRICT;
CREATE TABLE fs_incident(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  subject_kind TEXT NOT NULL CHECK(subject_kind IN ('blob', 'fs_entry')),
  subject_id TEXT NOT NULL,                    -- the digest, or the entry id
  expected_sha256 TEXT NOT NULL REFERENCES blob(sha256),
  observed_sha256 TEXT CHECK(length(observed_sha256) = 64),       -- NULL: missing
  detected_at TEXT NOT NULL,
  resolved_at TEXT,
  resolution TEXT CHECK(resolution IN ('restored', 'acknowledged')),
  CHECK((resolved_at IS NULL) = (resolution IS NULL))) STRICT;

CREATE UNIQUE INDEX fs_record_folder_fold ON fs_record_folder(fold_key) WHERE mode = 'managed';
CREATE UNIQUE INDEX fs_entry_fold ON fs_entry(fold_key) WHERE mode = 'managed' AND state <> 'removed';
CREATE UNIQUE INDEX doc_rendition_original ON doc_rendition(record_kind, record_id) WHERE role = 'original';
CREATE UNIQUE INDEX doc_issue_journal_live ON doc_issue_journal(idempotency_key)
  WHERE stage NOT IN ('failed', 'abandoned');
CREATE UNIQUE INDEX fs_incident_open ON fs_incident(subject_kind, subject_id, expected_sha256)
  WHERE resolved_at IS NULL;
CREATE INDEX fs_entry_owner ON fs_entry(owner_kind, owner_id);
CREATE INDEX fs_entry_file ON fs_entry(file_id);
CREATE INDEX fs_entry_version_entry ON fs_entry_version(entry_id);
CREATE INDEX fs_operation_key ON fs_operation(idempotency_key);
CREATE INDEX fs_operation_pending ON fs_operation(created_at, id) WHERE state IN ('planned', 'running');
CREATE INDEX fs_incident_detected ON fs_incident(detected_at, id);
CREATE INDEX doc_rendition_record ON doc_rendition(record_kind, record_id, created_at);
CREATE INDEX doc_rendition_created ON doc_rendition(created_at, id);
CREATE INDEX doc_rendition_version ON doc_rendition(template_version_id);
CREATE INDEX doc_issue_journal_key ON doc_issue_journal(idempotency_key);
CREATE INDEX doc_issue_journal_unfinished ON doc_issue_journal(created_at, id)
  WHERE stage NOT IN ('published', 'failed', 'abandoned');

-- Immutability. No valid application path reaches a trigger. REPLACE conflict
-- resolution removes the conflicting row without firing its delete triggers, so
-- the inserts and updates that could replace a protected row are refused too.

-- A digest names one content. Registering a blob again with the same length is
-- left to the conflict clause of the insert.
CREATE TRIGGER blob_frozen BEFORE UPDATE ON blob BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER blob_kept BEFORE DELETE ON blob BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER blob_no_replace BEFORE INSERT ON blob
  WHEN EXISTS (SELECT 1 FROM blob WHERE sha256 = NEW.sha256 AND byte_len IS NOT NEW.byte_len)
    OR EXISTS (SELECT 1 FROM blob WHERE rowid = NEW.rowid AND sha256 IS NOT NEW.sha256)
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

CREATE TRIGGER doc_facts_frozen BEFORE UPDATE ON doc_facts BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_facts_kept BEFORE DELETE ON doc_facts BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_facts_no_replace BEFORE INSERT ON doc_facts
  WHEN EXISTS (SELECT 1 FROM doc_facts WHERE id = NEW.id OR rowid = NEW.rowid
      OR (record_kind = NEW.record_kind AND record_id = NEW.record_id))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

CREATE TRIGGER doc_rendition_frozen BEFORE UPDATE ON doc_rendition
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_rendition_kept BEFORE DELETE ON doc_rendition
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_rendition_no_replace BEFORE INSERT ON doc_rendition
  WHEN EXISTS (SELECT 1 FROM doc_rendition WHERE id = NEW.id OR rowid = NEW.rowid
      OR (NEW.role = 'original' AND role = 'original'
          AND record_kind = NEW.record_kind AND record_id = NEW.record_id))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_rendition_published_version BEFORE INSERT ON doc_rendition
  WHEN (SELECT state FROM tpl_version WHERE id = NEW.template_version_id) IS NOT 'published'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

-- A published version and its files never change; a built-in one is born so.
CREATE TRIGGER tpl_version_builtin BEFORE INSERT ON tpl_version
  WHEN NEW.state <> 'published'
    AND (SELECT origin FROM tpl_template WHERE id = NEW.template_id) = 'builtin'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_frozen BEFORE UPDATE ON tpl_version WHEN OLD.state = 'published'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_identity BEFORE UPDATE ON tpl_version
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.template_id IS NOT OLD.template_id OR NEW.version_no IS NOT OLD.version_no
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_kept BEFORE DELETE ON tpl_version WHEN OLD.state = 'published'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_no_replace BEFORE INSERT ON tpl_version
  WHEN EXISTS (SELECT 1 FROM tpl_version WHERE id = NEW.id OR rowid = NEW.rowid
      OR (template_id = NEW.template_id AND version_no = NEW.version_no))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_file_late BEFORE INSERT ON tpl_version_file
  WHEN (SELECT state FROM tpl_version WHERE id = NEW.version_id) = 'published'
    OR EXISTS (SELECT 1 FROM tpl_version_file f JOIN tpl_version v ON v.id = f.version_id
      WHERE f.rowid = NEW.rowid AND v.state = 'published')
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_file_frozen BEFORE UPDATE ON tpl_version_file
  WHEN (SELECT state FROM tpl_version WHERE id = OLD.version_id) = 'published'
    OR (SELECT state FROM tpl_version WHERE id = NEW.version_id) = 'published'
    OR NEW.rowid IS NOT OLD.rowid
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER tpl_version_file_kept BEFORE DELETE ON tpl_version_file
  WHEN (SELECT state FROM tpl_version WHERE id = OLD.version_id) = 'published'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

-- A protected entry keeps its owner, path, version and rendition and stays.
CREATE TRIGGER fs_entry_protected_frozen
  BEFORE UPDATE OF owner_kind, owner_id, mode, rel_path, fold_key, external_path, file_id, protected,
    rendition_id
  ON fs_entry WHEN OLD.protected = 1
    AND (NEW.owner_kind IS NOT OLD.owner_kind OR NEW.owner_id IS NOT OLD.owner_id
      OR NEW.mode IS NOT OLD.mode OR NEW.rel_path IS NOT OLD.rel_path
      OR NEW.fold_key IS NOT OLD.fold_key OR NEW.external_path IS NOT OLD.external_path
      OR NEW.file_id IS NOT OLD.file_id OR NEW.protected IS NOT OLD.protected
      OR NEW.rendition_id IS NOT OLD.rendition_id)
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_protected_not_removed BEFORE UPDATE OF state ON fs_entry
  WHEN OLD.protected = 1 AND NEW.state = 'removed'
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_protected_kept BEFORE DELETE ON fs_entry WHEN OLD.protected = 1
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_identity BEFORE UPDATE ON fs_entry
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR (NEW.fold_key IS NOT OLD.fold_key
        AND EXISTS (SELECT 1 FROM fs_entry WHERE protected = 1 AND fold_key = NEW.fold_key))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_no_replace BEFORE INSERT ON fs_entry
  WHEN EXISTS (SELECT 1 FROM fs_entry WHERE protected = 1
      AND (id = NEW.id OR rowid = NEW.rowid OR fold_key = NEW.fold_key))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_version_frozen BEFORE UPDATE ON fs_entry_version
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_version_kept BEFORE DELETE ON fs_entry_version
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER fs_entry_version_no_replace BEFORE INSERT ON fs_entry_version
  WHEN EXISTS (SELECT 1 FROM fs_entry_version WHERE file_id = NEW.file_id OR rowid = NEW.rowid)
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;

-- Journal stages move forward only: prepared -> rendered -> committed ->
-- published, any unfinished one to failed or abandoned, and rendered back to
-- prepared for another attempt. A finished row never changes.
CREATE TRIGGER doc_issue_journal_finished BEFORE UPDATE ON doc_issue_journal
  WHEN OLD.stage IN ('published', 'failed', 'abandoned')
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_issue_journal_forward BEFORE UPDATE OF stage, attempt ON doc_issue_journal
  WHEN NEW.stage IS NOT OLD.stage
    AND NOT (OLD.stage = 'prepared' AND NEW.stage = 'rendered')
    AND NOT (OLD.stage = 'rendered' AND NEW.stage = 'committed')
    AND NOT (OLD.stage = 'committed' AND NEW.stage = 'published')
    AND NEW.stage NOT IN ('failed', 'abandoned')
    AND NOT (OLD.stage = 'rendered' AND NEW.stage = 'prepared' AND NEW.attempt = OLD.attempt + 1)
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_issue_journal_identity BEFORE UPDATE ON doc_issue_journal
  WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid
    OR NEW.idempotency_key IS NOT OLD.idempotency_key
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
CREATE TRIGGER doc_issue_journal_no_replace BEFORE INSERT ON doc_issue_journal
  WHEN EXISTS (SELECT 1 FROM doc_issue_journal WHERE id = NEW.id OR rowid = NEW.rowid
      OR (idempotency_key = NEW.idempotency_key AND stage NOT IN ('failed', 'abandoned')
          AND NEW.stage NOT IN ('failed', 'abandoned')))
  BEGIN SELECT RAISE(ABORT, 'immutable record'); END;
