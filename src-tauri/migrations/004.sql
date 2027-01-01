ALTER TABLE policy_revision ADD COLUMN generation INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version=4;
