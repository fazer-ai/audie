CREATE TABLE entry (
    -- AUTOINCREMENT, so the id of a deleted entry is never given to another.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('reading', 'dictation')),
    -- Milliseconds since 1970, UTC.
    at INTEGER NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1)),
    -- What was read, or the final text of a dictation. Never updated: entry_search has no trigger
    -- for it.
    text TEXT NOT NULL,
    language TEXT,
    source TEXT,
    voice TEXT,
    raw_text TEXT,
    duration_ms INTEGER,
    -- A name in the audio folder.
    audio_file TEXT UNIQUE,
    CHECK (kind = 'reading' OR (raw_text IS NOT NULL AND duration_ms IS NOT NULL))
) STRICT;

CREATE INDEX entry_by_time ON entry (at, id);
CREATE INDEX entry_by_kind ON entry (kind, at, id);
CREATE INDEX entry_favorite ON entry (at, id) WHERE favorite = 1;

-- Apart from the entry, so a page of the list never reads through it.
CREATE TABLE timeline (
    entry_id INTEGER PRIMARY KEY REFERENCES entry (id) ON DELETE CASCADE,
    json TEXT NOT NULL
) STRICT;

-- Finds words whatever their case and accents. The text itself stays only in entry.
CREATE VIRTUAL TABLE entry_search USING fts5 (
    text,
    content = 'entry',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
-- Without it the words of a deleted text stay in the index until SQLite rewrites that part.
INSERT INTO entry_search (entry_search, rank) VALUES ('secure-delete', 1);

CREATE TRIGGER entry_added AFTER INSERT ON entry BEGIN
    INSERT INTO entry_search (rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER entry_deleted AFTER DELETE ON entry BEGIN
    INSERT INTO entry_search (entry_search, rowid, text) VALUES ('delete', old.id, old.text);
END;

-- How far the import of the old app went, in at most one row.
CREATE TABLE old_app_import (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    -- The last entry of the old history that was dealt with, by its id there.
    last_entry INTEGER NOT NULL,
    -- The old file as it was when it was read to the end, to not read it again.
    finished_with TEXT
) STRICT;
