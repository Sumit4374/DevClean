-- Scan IDs are historical references. Scan retention must never cascade into recovery.
CREATE TABLE cleanup_operations (
  id TEXT PRIMARY KEY,
  created_at INTEGER NOT NULL,
  status TEXT NOT NULL,
  data TEXT NOT NULL
);
CREATE INDEX cleanup_recent ON cleanup_operations(created_at DESC, id DESC);
CREATE TABLE cleanup_items (
  operation_id TEXT NOT NULL REFERENCES cleanup_operations(id),
  candidate_id INTEGER NOT NULL,
  ordinal INTEGER NOT NULL,
  data TEXT NOT NULL,
  PRIMARY KEY(operation_id, candidate_id),
  UNIQUE(operation_id, ordinal)
);
CREATE TABLE restore_operations (
  id TEXT PRIMARY KEY,
  operation_id TEXT NOT NULL,
  candidate_id INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  data TEXT NOT NULL,
  FOREIGN KEY(operation_id, candidate_id) REFERENCES cleanup_items(operation_id, candidate_id)
);
CREATE INDEX restoration_history ON restore_operations(operation_id, created_at, id);
PRAGMA user_version=5;
