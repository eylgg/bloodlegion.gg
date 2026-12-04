-- The groups officers hid from everyone else: they, and anyone in them, show only to officers.
ALTER TABLE raids ADD COLUMN hidden_groups smallint[] NOT NULL DEFAULT '{}';
