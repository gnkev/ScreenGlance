-- ScreenGlance schema v4: time limits (Phase 4).

-- Extra time added to a limit for one day ("5 more minutes", "Add 30 min").
CREATE TABLE limit_extensions (
    limit_id INTEGER NOT NULL REFERENCES limits (id) ON DELETE CASCADE,
    day      TEXT    NOT NULL,
    minutes  INTEGER NOT NULL,
    PRIMARY KEY (limit_id, day)
);

-- One limit per app, per category, and one for the whole PC.
CREATE UNIQUE INDEX idx_limits_target ON limits (scope, IFNULL(target, ''));
