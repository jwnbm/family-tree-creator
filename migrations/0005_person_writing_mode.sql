ALTER TABLE persons ADD COLUMN writing_mode TEXT NOT NULL DEFAULT 'horizontal'
    CHECK (writing_mode IN ('horizontal', 'vertical'));
