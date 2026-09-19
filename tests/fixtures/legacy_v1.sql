PRAGMA foreign_keys = ON;

CREATE TABLE tree_metadata (id INTEGER PRIMARY KEY CHECK (id = 1), schema_version INTEGER NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE persons (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, gender INTEGER NOT NULL, birth TEXT,
    memo TEXT NOT NULL, position_x REAL NOT NULL, position_y REAL NOT NULL,
    deceased INTEGER NOT NULL, death TEXT, photo_path TEXT, display_mode INTEGER NOT NULL,
    photo_scale REAL NOT NULL, parent_edge_bend_percent REAL NOT NULL DEFAULT 50.0
);
CREATE TABLE parent_child_edges (
    parent_id TEXT NOT NULL, child_id TEXT NOT NULL, kind TEXT NOT NULL,
    FOREIGN KEY(parent_id) REFERENCES persons(id) ON DELETE CASCADE,
    FOREIGN KEY(child_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE spouses (
    person1_id TEXT NOT NULL, person2_id TEXT NOT NULL, memo TEXT NOT NULL,
    FOREIGN KEY(person1_id) REFERENCES persons(id) ON DELETE CASCADE,
    FOREIGN KEY(person2_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE families (id TEXT PRIMARY KEY, name TEXT NOT NULL, color_r INTEGER, color_g INTEGER, color_b INTEGER);
CREATE TABLE family_members (
    family_id TEXT NOT NULL, person_id TEXT NOT NULL, PRIMARY KEY(family_id, person_id),
    FOREIGN KEY(family_id) REFERENCES families(id) ON DELETE CASCADE,
    FOREIGN KEY(person_id) REFERENCES persons(id) ON DELETE CASCADE
);
CREATE TABLE events (id TEXT PRIMARY KEY, name TEXT NOT NULL, date TEXT, description TEXT NOT NULL, position_x REAL NOT NULL, position_y REAL NOT NULL, color_r INTEGER NOT NULL, color_g INTEGER NOT NULL, color_b INTEGER NOT NULL);
CREATE TABLE event_relations (
    event_id TEXT NOT NULL, person_id TEXT NOT NULL, relation_type INTEGER NOT NULL, memo TEXT NOT NULL,
    FOREIGN KEY(event_id) REFERENCES events(id) ON DELETE CASCADE,
    FOREIGN KEY(person_id) REFERENCES persons(id) ON DELETE CASCADE
);

CREATE INDEX idx_parent_child_parent ON parent_child_edges(parent_id);
CREATE INDEX idx_parent_child_child ON parent_child_edges(child_id);
CREATE INDEX idx_family_members_person ON family_members(person_id);
CREATE INDEX idx_event_relations_event ON event_relations(event_id);
CREATE INDEX idx_event_relations_person ON event_relations(person_id);

INSERT INTO tree_metadata VALUES (1, 1, '2026-09-19T00:00:00Z');
INSERT INTO persons VALUES
 ('00000000-0000-0000-0000-000000000001', 'Ada', 1, '-0044-03-15', 'memo Ada', 11.5, -2.0, 1, '0001-01-01', 'photos/readable.png', 1, 1.25, 40.0),
 ('00000000-0000-0000-0000-000000000002', 'Babbage', 0, '1815-12-10', 'memo Babbage', 5.0, 8.5, 0, NULL, 'photos/missing.png', 0, 1.0, 50.0),
 ('00000000-0000-0000-0000-000000000003', 'Child', 2, 'not-a-date', 'memo Child', 20.0, 30.0, 0, 'not-a-death', 'photos/unreadable.png', 0, 1.0, 50.0);
INSERT INTO parent_child_edges VALUES ('00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000003', 'adoptive');
INSERT INTO spouses VALUES ('00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-000000000001', 'married');
INSERT INTO families VALUES ('00000000-0000-0000-0000-000000000010', 'Pioneers', 7, 8, 9);
INSERT INTO family_members VALUES
 ('00000000-0000-0000-0000-000000000010', '00000000-0000-0000-0000-000000000001'),
 ('00000000-0000-0000-0000-000000000010', '00000000-0000-0000-0000-000000000003');
INSERT INTO events VALUES ('00000000-0000-0000-0000-000000000020', 'Invention', '1843-01-01', 'event memo', 12.0, 13.0, 1, 2, 3);
INSERT INTO event_relations VALUES
 ('00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000001', 0, 'line'),
 ('00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000002', 1, 'to person'),
 ('00000000-0000-0000-0000-000000000020', '00000000-0000-0000-0000-000000000003', 2, 'to event');
