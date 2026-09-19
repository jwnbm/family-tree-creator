ALTER TABLE events ADD COLUMN legacy_date_raw TEXT CHECK (legacy_date_raw IS NULL OR occurred_present = 0);
