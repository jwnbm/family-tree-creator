ALTER TABLE persons ADD COLUMN legacy_display_mode TEXT NOT NULL DEFAULT 'name_only' CHECK (legacy_display_mode IN ('name_only', 'name_and_photo'));
ALTER TABLE persons ADD COLUMN legacy_photo_scale REAL NOT NULL DEFAULT 1.0;
ALTER TABLE persons ADD COLUMN legacy_parent_edge_bend_percent REAL NOT NULL DEFAULT 50.0;
ALTER TABLE persons ADD COLUMN legacy_birth_date_raw TEXT;
ALTER TABLE persons ADD COLUMN legacy_death_date_raw TEXT;
