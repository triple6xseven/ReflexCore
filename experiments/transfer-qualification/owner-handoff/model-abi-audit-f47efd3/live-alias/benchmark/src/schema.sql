
CREATE TABLE scope(
  id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL UNIQUE,
  root_volume TEXT, root_file TEXT, generation INTEGER NOT NULL,
  files INTEGER NOT NULL, dirs INTEGER NOT NULL, skipped INTEGER NOT NULL,
  coverage TEXT NOT NULL CHECK(coverage IN ('complete','partial')),
  scanned_ms INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL,
  logical INTEGER NOT NULL, previous_logical INTEGER
);
CREATE TABLE directory(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  relative TEXT NOT NULL, path_key TEXT NOT NULL,
  logical INTEGER NOT NULL DEFAULT 0, files INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX directory_scope ON directory(scope);
CREATE TABLE entry(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  parent INTEGER NOT NULL REFERENCES directory(id) ON DELETE CASCADE,
  name TEXT NOT NULL, name_key TEXT NOT NULL, extension TEXT NOT NULL,
  is_directory INTEGER NOT NULL, size INTEGER, created INTEGER, modified INTEGER,
  attributes INTEGER NOT NULL, file_id TEXT
);
CREATE INDEX entry_name ON entry(scope, name_key);
CREATE INDEX entry_size ON entry(scope, size DESC);
