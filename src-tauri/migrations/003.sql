CREATE TABLE policy_revision (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL);
INSERT INTO policy_revision VALUES (1,1);
PRAGMA user_version=3;
