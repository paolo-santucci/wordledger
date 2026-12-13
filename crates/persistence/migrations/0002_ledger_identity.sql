CREATE TABLE schema_migration(
  version INTEGER PRIMARY KEY CHECK(version >= 1),
  name TEXT NOT NULL,
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),
  applied_at TEXT                              -- NULL = adopted baseline
) STRICT;
CREATE TABLE dataset_info(
  id INTEGER PRIMARY KEY CHECK(id = 1),
  lineage_id TEXT NOT NULL CHECK(length(lineage_id) = 32),
  synthetic INTEGER NOT NULL CHECK(synthetic IN (0, 1)),
  created_at TEXT NOT NULL,
  created_by_version TEXT NOT NULL
) STRICT;
PRAGMA application_id = 1464616772;
