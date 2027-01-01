ALTER TABLE scans ADD COLUMN history TEXT;
ALTER TABLE nodes RENAME TO legacy_nodes;
CREATE TABLE nodes (
  scan INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
  id INTEGER NOT NULL,
  parent INTEGER,
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  allocated INTEGER NOT NULL,
  apparent INTEGER NOT NULL,
  direct_allocated INTEGER NOT NULL,
  direct_apparent INTEGER NOT NULL,
  modified INTEGER NOT NULL,
  project INTEGER,
  kind TEXT NOT NULL,
  children INTEGER NOT NULL,
  partial INTEGER NOT NULL,
  PRIMARY KEY(scan,id)
);
INSERT INTO nodes SELECT scan,id,parent,json_extract(data,'$.name'),json_extract(data,'$.path'),
  json_extract(data,'$.size.allocated'),json_extract(data,'$.size.apparent'),
  json_extract(data,'$.direct.allocated'),json_extract(data,'$.direct.apparent'),
  json_extract(data,'$.modified'),json_extract(data,'$.project'),
  COALESCE(json_extract(data,'$.category'),CASE WHEN json_extract(data,'$.directory') THEN 'Folders' ELSE 'Files' END),
  json_extract(data,'$.children'),json_extract(data,'$.partial')
FROM legacy_nodes;
DROP TABLE legacy_nodes;
CREATE INDEX tree_size ON nodes(scan,parent,allocated DESC,id);
CREATE INDEX tree_name ON nodes(scan,parent,name COLLATE NOCASE,id);
PRAGMA user_version=2;
