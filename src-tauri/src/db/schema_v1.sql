-- ScreenGlance schema v1: SPEC §6 plus idle_periods for the idle timeline.
-- All timestamps are Unix seconds, UTC. Rows in sessions and idle_periods
-- never cross a day boundary (the tracker splits them).

CREATE TABLE apps (
    id           INTEGER PRIMARY KEY,
    exe_path     TEXT    NOT NULL UNIQUE,
    display_name TEXT    NOT NULL,
    custom_name  TEXT,
    icon_path    TEXT,
    category     TEXT,
    hidden       INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL
);

CREATE TABLE sessions (
    id         INTEGER PRIMARY KEY,
    app_id     INTEGER NOT NULL REFERENCES apps (id),
    start_ts   INTEGER NOT NULL,
    end_ts     INTEGER NOT NULL,
    active_sec INTEGER NOT NULL
);
CREATE INDEX idx_sessions_app_start ON sessions (app_id, start_ts);
CREATE INDEX idx_sessions_start ON sessions (start_ts);

-- Stretches with no keyboard/mouse input (at least the idle timeout) while an
-- app was in front. Not counted as screen time; shown in orange on the timeline.
CREATE TABLE idle_periods (
    id       INTEGER PRIMARY KEY,
    app_id   INTEGER NOT NULL REFERENCES apps (id),
    start_ts INTEGER NOT NULL,
    end_ts   INTEGER NOT NULL
);
CREATE INDEX idx_idle_app_start ON idle_periods (app_id, start_ts);
CREATE INDEX idx_idle_start ON idle_periods (start_ts);

CREATE TABLE launches (
    id     INTEGER PRIMARY KEY,
    app_id INTEGER NOT NULL REFERENCES apps (id),
    ts     INTEGER NOT NULL
);
CREATE INDEX idx_launches_app_ts ON launches (app_id, ts);

CREATE TABLE limits (
    id        INTEGER PRIMARY KEY,
    scope     TEXT    NOT NULL CHECK (scope IN ('app', 'category', 'total')),
    target    TEXT,
    minutes   INTEGER NOT NULL,
    days_mask INTEGER NOT NULL DEFAULT 127,
    mode      TEXT    NOT NULL DEFAULT 'gentle' CHECK (mode IN ('gentle', 'strict')),
    enabled   INTEGER NOT NULL DEFAULT 1
);

-- One row per (limit, day, threshold), so each notification fires at most once a day.
CREATE TABLE limit_events (
    id        INTEGER PRIMARY KEY,
    limit_id  INTEGER NOT NULL REFERENCES limits (id) ON DELETE CASCADE,
    day       TEXT    NOT NULL,
    threshold INTEGER NOT NULL,
    ts        INTEGER NOT NULL,
    UNIQUE (limit_id, day, threshold)
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
