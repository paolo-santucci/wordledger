-- The regional number and date format of the profile, apart from the interface
-- language. It lives beside `language` in the single settings row of the registry
-- and is never archived, so a restore does not change it.
ALTER TABLE backup_settings ADD COLUMN format_region TEXT NOT NULL DEFAULT 'it'
  CHECK(format_region IN ('it','en_gb','en_us'));
