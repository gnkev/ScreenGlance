-- ScreenGlance schema v2: app identity (Phase 2).
-- name_source: where display_name came from (builtin, library, package,
--   version, installed, exe). Kept for troubleshooting.
-- identity_at: when the icon was last written; NULL = never resolved.
--   The UI uses it as the icon's cache-busting version.

ALTER TABLE apps ADD COLUMN name_source TEXT;
ALTER TABLE apps ADD COLUMN identity_at INTEGER;
