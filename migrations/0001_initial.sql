-- UUIDs are canonical text values. Domain colors are RGB component integers, and
-- geometry is stored as REAL component columns. HistoricalDate is stored inline:
-- a zero `*_present` represents None; a nonzero value represents its components.

CREATE TABLE project_metadata (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1)
) STRICT;

CREATE TABLE media (
    id TEXT PRIMARY KEY,
    filename TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    data BLOB NOT NULL
) STRICT;

CREATE TABLE persons (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    gender TEXT NOT NULL CHECK (gender IN ('male', 'female', 'non_binary', 'unknown')),
    birth_present INTEGER NOT NULL DEFAULT 0 CHECK (birth_present IN (0, 1)),
    birth_qualifier TEXT CHECK (birth_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    birth_precision TEXT CHECK (birth_precision IN ('unknown', 'year', 'month', 'day')),
    birth_start_year INTEGER,
    birth_start_month INTEGER CHECK (birth_start_month BETWEEN 1 AND 12),
    birth_start_day INTEGER CHECK (birth_start_day BETWEEN 1 AND 31),
    birth_end_year INTEGER,
    birth_end_month INTEGER CHECK (birth_end_month BETWEEN 1 AND 12),
    birth_end_day INTEGER CHECK (birth_end_day BETWEEN 1 AND 31),
    birth_calendar TEXT CHECK (birth_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    death_present INTEGER NOT NULL DEFAULT 0 CHECK (death_present IN (0, 1)),
    death_qualifier TEXT CHECK (death_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    death_precision TEXT CHECK (death_precision IN ('unknown', 'year', 'month', 'day')),
    death_start_year INTEGER,
    death_start_month INTEGER CHECK (death_start_month BETWEEN 1 AND 12),
    death_start_day INTEGER CHECK (death_start_day BETWEEN 1 AND 31),
    death_end_year INTEGER,
    death_end_month INTEGER CHECK (death_end_month BETWEEN 1 AND 12),
    death_end_day INTEGER CHECK (death_end_day BETWEEN 1 AND 31),
    death_calendar TEXT CHECK (death_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    deceased INTEGER NOT NULL DEFAULT 0 CHECK (deceased IN (0, 1)),
    memo TEXT NOT NULL,
    position_x REAL NOT NULL,
    position_y REAL NOT NULL,
    photo_id TEXT REFERENCES media(id) ON DELETE SET NULL,
    CHECK (birth_present = 0 OR (birth_qualifier IS NOT NULL AND birth_precision IS NOT NULL AND birth_calendar IS NOT NULL)),
    CHECK (birth_present = 0 OR birth_qualifier = 'unknown' OR birth_start_year IS NOT NULL),
    CHECK (birth_present = 0 OR birth_precision NOT IN ('month', 'day') OR birth_start_month IS NOT NULL),
    CHECK (birth_present = 0 OR birth_precision <> 'day' OR birth_start_day IS NOT NULL),
    CHECK (birth_present = 0 OR (birth_qualifier = 'range' AND birth_end_year IS NOT NULL) OR (birth_qualifier <> 'range' AND birth_end_year IS NULL AND birth_end_month IS NULL AND birth_end_day IS NULL)),
    CHECK (death_present = 0 OR (death_qualifier IS NOT NULL AND death_precision IS NOT NULL AND death_calendar IS NOT NULL)),
    CHECK (death_present = 0 OR death_qualifier = 'unknown' OR death_start_year IS NOT NULL),
    CHECK (death_present = 0 OR death_precision NOT IN ('month', 'day') OR death_start_month IS NOT NULL),
    CHECK (death_present = 0 OR death_precision <> 'day' OR death_start_day IS NOT NULL),
    CHECK (death_present = 0 OR (death_qualifier = 'range' AND death_end_year IS NOT NULL) OR (death_qualifier <> 'range' AND death_end_year IS NULL AND death_end_month IS NULL AND death_end_day IS NULL))
) STRICT;

CREATE TABLE unions (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('marriage', 'partnership', 'custom')),
    custom_kind TEXT,
    started_present INTEGER NOT NULL DEFAULT 0 CHECK (started_present IN (0, 1)),
    started_qualifier TEXT CHECK (started_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    started_precision TEXT CHECK (started_precision IN ('unknown', 'year', 'month', 'day')),
    started_start_year INTEGER,
    started_start_month INTEGER CHECK (started_start_month BETWEEN 1 AND 12),
    started_start_day INTEGER CHECK (started_start_day BETWEEN 1 AND 31),
    started_end_year INTEGER,
    started_end_month INTEGER CHECK (started_end_month BETWEEN 1 AND 12),
    started_end_day INTEGER CHECK (started_end_day BETWEEN 1 AND 31),
    started_calendar TEXT CHECK (started_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    ended_present INTEGER NOT NULL DEFAULT 0 CHECK (ended_present IN (0, 1)),
    ended_qualifier TEXT CHECK (ended_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    ended_precision TEXT CHECK (ended_precision IN ('unknown', 'year', 'month', 'day')),
    ended_start_year INTEGER,
    ended_start_month INTEGER CHECK (ended_start_month BETWEEN 1 AND 12),
    ended_start_day INTEGER CHECK (ended_start_day BETWEEN 1 AND 31),
    ended_end_year INTEGER,
    ended_end_month INTEGER CHECK (ended_end_month BETWEEN 1 AND 12),
    ended_end_day INTEGER CHECK (ended_end_day BETWEEN 1 AND 31),
    ended_calendar TEXT CHECK (ended_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    ended_reason TEXT NOT NULL,
    note TEXT NOT NULL,
    CHECK ((kind = 'custom' AND custom_kind IS NOT NULL) OR (kind <> 'custom' AND custom_kind IS NULL)),
    CHECK (started_present = 0 OR (started_qualifier IS NOT NULL AND started_precision IS NOT NULL AND started_calendar IS NOT NULL)),
    CHECK (started_present = 0 OR started_qualifier = 'unknown' OR started_start_year IS NOT NULL),
    CHECK (started_present = 0 OR started_precision NOT IN ('month', 'day') OR started_start_month IS NOT NULL),
    CHECK (started_present = 0 OR started_precision <> 'day' OR started_start_day IS NOT NULL),
    CHECK (started_present = 0 OR (started_qualifier = 'range' AND started_end_year IS NOT NULL) OR (started_qualifier <> 'range' AND started_end_year IS NULL AND started_end_month IS NULL AND started_end_day IS NULL)),
    CHECK (ended_present = 0 OR (ended_qualifier IS NOT NULL AND ended_precision IS NOT NULL AND ended_calendar IS NOT NULL)),
    CHECK (ended_present = 0 OR ended_qualifier = 'unknown' OR ended_start_year IS NOT NULL),
    CHECK (ended_present = 0 OR ended_precision NOT IN ('month', 'day') OR ended_start_month IS NOT NULL),
    CHECK (ended_present = 0 OR ended_precision <> 'day' OR ended_start_day IS NOT NULL),
    CHECK (ended_present = 0 OR (ended_qualifier = 'range' AND ended_end_year IS NOT NULL) OR (ended_qualifier <> 'range' AND ended_end_year IS NULL AND ended_end_month IS NULL AND ended_end_day IS NULL))
) STRICT;

CREATE TABLE parentages (
    id TEXT PRIMARY KEY,
    parent_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    child_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('biological', 'adoptive', 'foster', 'step', 'guardian', 'unknown', 'custom')),
    custom_kind TEXT,
    valid_from_present INTEGER NOT NULL DEFAULT 0 CHECK (valid_from_present IN (0, 1)),
    valid_from_qualifier TEXT CHECK (valid_from_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    valid_from_precision TEXT CHECK (valid_from_precision IN ('unknown', 'year', 'month', 'day')),
    valid_from_start_year INTEGER,
    valid_from_start_month INTEGER CHECK (valid_from_start_month BETWEEN 1 AND 12),
    valid_from_start_day INTEGER CHECK (valid_from_start_day BETWEEN 1 AND 31),
    valid_from_end_year INTEGER,
    valid_from_end_month INTEGER CHECK (valid_from_end_month BETWEEN 1 AND 12),
    valid_from_end_day INTEGER CHECK (valid_from_end_day BETWEEN 1 AND 31),
    valid_from_calendar TEXT CHECK (valid_from_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    valid_to_present INTEGER NOT NULL DEFAULT 0 CHECK (valid_to_present IN (0, 1)),
    valid_to_qualifier TEXT CHECK (valid_to_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    valid_to_precision TEXT CHECK (valid_to_precision IN ('unknown', 'year', 'month', 'day')),
    valid_to_start_year INTEGER,
    valid_to_start_month INTEGER CHECK (valid_to_start_month BETWEEN 1 AND 12),
    valid_to_start_day INTEGER CHECK (valid_to_start_day BETWEEN 1 AND 31),
    valid_to_end_year INTEGER,
    valid_to_end_month INTEGER CHECK (valid_to_end_month BETWEEN 1 AND 12),
    valid_to_end_day INTEGER CHECK (valid_to_end_day BETWEEN 1 AND 31),
    valid_to_calendar TEXT CHECK (valid_to_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    note TEXT NOT NULL,
    union_id TEXT REFERENCES unions(id) ON DELETE SET NULL,
    CHECK (parent_id <> child_id),
    CHECK ((kind = 'custom' AND custom_kind IS NOT NULL) OR (kind <> 'custom' AND custom_kind IS NULL)),
    CHECK (valid_from_present = 0 OR (valid_from_qualifier IS NOT NULL AND valid_from_precision IS NOT NULL AND valid_from_calendar IS NOT NULL)),
    CHECK (valid_from_present = 0 OR valid_from_qualifier = 'unknown' OR valid_from_start_year IS NOT NULL),
    CHECK (valid_from_present = 0 OR valid_from_precision NOT IN ('month', 'day') OR valid_from_start_month IS NOT NULL),
    CHECK (valid_from_present = 0 OR valid_from_precision <> 'day' OR valid_from_start_day IS NOT NULL),
    CHECK (valid_from_present = 0 OR (valid_from_qualifier = 'range' AND valid_from_end_year IS NOT NULL) OR (valid_from_qualifier <> 'range' AND valid_from_end_year IS NULL AND valid_from_end_month IS NULL AND valid_from_end_day IS NULL)),
    CHECK (valid_to_present = 0 OR (valid_to_qualifier IS NOT NULL AND valid_to_precision IS NOT NULL AND valid_to_calendar IS NOT NULL)),
    CHECK (valid_to_present = 0 OR valid_to_qualifier = 'unknown' OR valid_to_start_year IS NOT NULL),
    CHECK (valid_to_present = 0 OR valid_to_precision NOT IN ('month', 'day') OR valid_to_start_month IS NOT NULL),
    CHECK (valid_to_present = 0 OR valid_to_precision <> 'day' OR valid_to_start_day IS NOT NULL),
    CHECK (valid_to_present = 0 OR (valid_to_qualifier = 'range' AND valid_to_end_year IS NOT NULL) OR (valid_to_qualifier <> 'range' AND valid_to_end_year IS NULL AND valid_to_end_month IS NULL AND valid_to_end_day IS NULL))
) STRICT;

CREATE TABLE union_participants (
    union_id TEXT NOT NULL REFERENCES unions(id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    PRIMARY KEY (union_id, person_id)
) STRICT;

CREATE TABLE visual_groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    color_red INTEGER,
    color_green INTEGER,
    color_blue INTEGER,
    CHECK (
        (color_red IS NULL AND color_green IS NULL AND color_blue IS NULL)
        OR (color_red IS NOT NULL AND color_green IS NOT NULL AND color_blue IS NOT NULL
            AND color_red BETWEEN 0 AND 255 AND color_green BETWEEN 0 AND 255 AND color_blue BETWEEN 0 AND 255)
    )
) STRICT;

CREATE TABLE visual_group_members (
    visual_group_id TEXT NOT NULL REFERENCES visual_groups(id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    PRIMARY KEY (visual_group_id, person_id)
) STRICT;

CREATE TABLE events (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    occurred_present INTEGER NOT NULL DEFAULT 0 CHECK (occurred_present IN (0, 1)),
    occurred_qualifier TEXT CHECK (occurred_qualifier IN ('exact', 'about', 'before', 'after', 'range', 'unknown')),
    occurred_precision TEXT CHECK (occurred_precision IN ('unknown', 'year', 'month', 'day')),
    occurred_start_year INTEGER,
    occurred_start_month INTEGER CHECK (occurred_start_month BETWEEN 1 AND 12),
    occurred_start_day INTEGER CHECK (occurred_start_day BETWEEN 1 AND 31),
    occurred_end_year INTEGER,
    occurred_end_month INTEGER CHECK (occurred_end_month BETWEEN 1 AND 12),
    occurred_end_day INTEGER CHECK (occurred_end_day BETWEEN 1 AND 31),
    occurred_calendar TEXT CHECK (occurred_calendar IN ('unspecified', 'proleptic_gregorian', 'julian')),
    description TEXT NOT NULL,
    position_x REAL NOT NULL,
    position_y REAL NOT NULL,
    color_red INTEGER NOT NULL CHECK (color_red BETWEEN 0 AND 255),
    color_green INTEGER NOT NULL CHECK (color_green BETWEEN 0 AND 255),
    color_blue INTEGER NOT NULL CHECK (color_blue BETWEEN 0 AND 255),
    CHECK (occurred_present = 0 OR (occurred_qualifier IS NOT NULL AND occurred_precision IS NOT NULL AND occurred_calendar IS NOT NULL)),
    CHECK (occurred_present = 0 OR occurred_qualifier = 'unknown' OR occurred_start_year IS NOT NULL),
    CHECK (occurred_present = 0 OR occurred_precision NOT IN ('month', 'day') OR occurred_start_month IS NOT NULL),
    CHECK (occurred_present = 0 OR occurred_precision <> 'day' OR occurred_start_day IS NOT NULL),
    CHECK (occurred_present = 0 OR (occurred_qualifier = 'range' AND occurred_end_year IS NOT NULL) OR (occurred_qualifier <> 'range' AND occurred_end_year IS NULL AND occurred_end_month IS NULL AND occurred_end_day IS NULL))
) STRICT;

CREATE TABLE event_participations (
    event_id TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('line', 'arrow_to_person', 'arrow_to_event')),
    note TEXT NOT NULL,
    PRIMARY KEY (event_id, person_id)
) STRICT;

CREATE UNIQUE INDEX ux_parentages_identity
    ON parentages(parent_id, child_id, kind, COALESCE(custom_kind, ''));
CREATE INDEX idx_parentages_parent ON parentages(parent_id);
CREATE INDEX idx_parentages_child ON parentages(child_id);
CREATE INDEX idx_union_participants_person ON union_participants(person_id);
CREATE INDEX idx_visual_group_members_person ON visual_group_members(person_id);
CREATE INDEX idx_event_participations_person ON event_participations(person_id);
