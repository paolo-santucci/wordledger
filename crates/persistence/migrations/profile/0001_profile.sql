-- The dataset registry, preferences and backup records of one profile. The CHECK
-- lists cover internal codes only. Dataset rows are never deleted.
CREATE TABLE dataset(instance_id TEXT PRIMARY KEY, rel_path TEXT NOT NULL UNIQUE,
  lineage_id TEXT, synthetic INTEGER NOT NULL CHECK(synthetic IN (0,1)),
  origin TEXT NOT NULL CHECK(origin IN ('created','adopted','restored','fixture')),
  state TEXT NOT NULL CHECK(state IN ('active','retained','damaged','legacy')),
  created_at TEXT NOT NULL, activated_at TEXT) STRICT;
CREATE TABLE active_dataset(id INTEGER PRIMARY KEY CHECK(id=1),
  instance_id TEXT NOT NULL REFERENCES dataset(instance_id),
  epoch INTEGER NOT NULL CHECK(epoch BETWEEN 0 AND 1048575)) STRICT;
CREATE TABLE backup_settings(id INTEGER PRIMARY KEY CHECK(id=1),
  encryption TEXT NOT NULL CHECK(encryption IN ('unset','recipient','plaintext')),
  recipient TEXT, plaintext_acknowledged_at TEXT,
  interval_hours INTEGER NOT NULL DEFAULT 24 CHECK(interval_hours BETWEEN 1 AND 168),
  keep_daily INTEGER NOT NULL DEFAULT 14, keep_weekly INTEGER NOT NULL DEFAULT 8,
  keep_monthly INTEGER NOT NULL DEFAULT 12,
  onboarding TEXT NOT NULL CHECK(onboarding IN ('not_started','deferred','configured')),
  language TEXT NOT NULL DEFAULT 'it' CHECK(language IN ('it','en')),
  revision INTEGER NOT NULL) STRICT;
CREATE TABLE backup_destination(id TEXT PRIMARY KEY, label TEXT NOT NULL,
  path TEXT NOT NULL,                          -- canonical, UTF-8 only
  kind TEXT NOT NULL CHECK(kind IN ('local','external','synced')),
  added_at TEXT NOT NULL, removed_at TEXT, revision INTEGER NOT NULL) STRICT;
CREATE UNIQUE INDEX destination_path ON backup_destination(path) WHERE removed_at IS NULL;
CREATE TABLE backup_run(id TEXT PRIMARY KEY,
  trigger TEXT NOT NULL CHECK(trigger IN ('manual','scheduled','startup_overdue','pre_operation')),
  started_at TEXT NOT NULL, finished_at TEXT,
  outcome TEXT NOT NULL CHECK(outcome IN ('running','succeeded','partial','failed')),
  instance_id TEXT NOT NULL, audit_seq INTEGER, plaintext_sha256 TEXT, ciphertext_sha256 TEXT,
  reason_code TEXT) STRICT;
CREATE TABLE backup_copy(run_id TEXT NOT NULL REFERENCES backup_run(id),
  destination_id TEXT NOT NULL REFERENCES backup_destination(id),
  status TEXT NOT NULL CHECK(status IN ('pending','locally_verified','failed','pruned')),
  file_name TEXT NOT NULL, bytes INTEGER, sha256 TEXT, verified_at TEXT, reason_code TEXT,
  PRIMARY KEY(run_id, destination_id)) STRICT;
CREATE TABLE protection_snapshot(id TEXT PRIMARY KEY, rel_path TEXT NOT NULL, operation TEXT NOT NULL,
  instance_id TEXT NOT NULL, schema_version INTEGER NOT NULL, sha256 TEXT NOT NULL,
  audit_seq INTEGER, created_at TEXT NOT NULL) STRICT;   -- newest 3 kept
CREATE TABLE staged_restore(id TEXT PRIMARY KEY, created_at TEXT NOT NULL, manifest_sha256 TEXT NOT NULL,
  schema_version INTEGER NOT NULL, synthetic INTEGER NOT NULL,
  staged_db_sha256 TEXT,                       -- set when staging ends, re-checked by activation
  state TEXT NOT NULL CHECK(state IN ('verified','activated','discarded','failed'))) STRICT;
CREATE TABLE maintenance_log(seq INTEGER PRIMARY KEY AUTOINCREMENT, occurred_at TEXT NOT NULL,
  operation TEXT NOT NULL, outcome TEXT NOT NULL, instance_id TEXT, detail_code TEXT) STRICT;
