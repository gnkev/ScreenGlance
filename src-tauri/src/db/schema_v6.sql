-- ScreenGlance schema v6: the user's own app icons.
-- custom_icon_at: when the user last picked an icon for the app (the file is
--   icons\custom\<app id>.png); NULL = the app's own icon or a monogram.
--   It's the icon's cache-busting version while set.

ALTER TABLE apps ADD COLUMN custom_icon_at INTEGER;
