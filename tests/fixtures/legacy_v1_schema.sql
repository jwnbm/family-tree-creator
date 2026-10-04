-- Frozen v1 schema from SqliteTreeRepository at 1b58690 before runtime removal.
-- Independent contract for the populated conversion fixture and empty v1 projects.
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS tree_metadata (
    id INTEGER PRIMARY KEY CHECK (id = 1), schema_version INTEGER NOT NULL, updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS persons (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, gender INTEGER NOT NULL, birth TEXT,
    memo TEXT NOT NULL, position_x REAL NOT NULL, position_y REAL NOT NULL,
    deceased INTEGER NOT NULL, death TEXT, photo_path TEXT, display_mode INTEGER NOT NULL,
    photo_scale REAL NOT NULL, parent_edge_bend_percent REAL NOT NULL DEFAULT 50.0
);
CREATE TABLE IF NOT EXISTS parent_child_edges (
    parent_id TEXT NOT NULL, child_id TEXT NOT NULL, kind TEXT NOT NULL,
    FOREIGN KEY(parent_id) REFERENCES persons(id) ON DELETE CASCADE,
    FOREIGN KEY(child_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS spouses (
    person1_id TEXT NOT NULL, person2_id TEXT NOT NULL, memo TEXT NOT NULL,
    FOREIGN KEY(person1_id) REFERENCES persons(id) ON DELETE CASCADE,
    FOREIGN KEY(person2_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS families (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, color_r INTEGER, color_g INTEGER, color_b INTEGER
);
CREATE TABLE IF NOT EXISTS family_members (
    family_id TEXT NOT NULL, person_id TEXT NOT NULL, PRIMARY KEY(family_id, person_id),
    FOREIGN KEY(family_id) REFERENCES families(id) ON DELETE CASCADE,
    FOREIGN KEY(person_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS events (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, date TEXT, description TEXT NOT NULL,
    position_x REAL NOT NULL, position_y REAL NOT NULL,
    color_r INTEGER NOT NULL, color_g INTEGER NOT NULL, color_b INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS event_relations (
    event_id TEXT NOT NULL, person_id TEXT NOT NULL, relation_type INTEGER NOT NULL, memo TEXT NOT NULL,
    FOREIGN KEY(event_id) REFERENCES events(id) ON DELETE CASCADE,
    FOREIGN KEY(person_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_parent_child_parent ON parent_child_edges(parent_id);
CREATE INDEX IF NOT EXISTS idx_parent_child_child ON parent_child_edges(child_id);
CREATE INDEX IF NOT EXISTS idx_family_members_person ON family_members(person_id);
CREATE INDEX IF NOT EXISTS idx_event_relations_event ON event_relations(event_id);
CREATE INDEX IF NOT EXISTS idx_event_relations_person ON event_relations(person_id);
INSERT INTO tree_metadata VALUES (1, 1, '2026-10-04T00:00:00Z');
