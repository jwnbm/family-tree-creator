-- An empty death date is not evidence of life. Older records remain unknown.
ALTER TABLE persons ADD COLUMN alive_confirmed_year INTEGER
    CHECK (alive_confirmed_year IS NULL OR alive_confirmed_year BETWEEN -2147483648 AND 2147483647);
