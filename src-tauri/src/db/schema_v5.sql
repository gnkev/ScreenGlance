-- ScreenGlance schema v5: the daily message (Phase 5).

-- The message picked for each part of each day, so it stays the same until
-- the part of the day changes and templates aren't repeated within 3 days.
CREATE TABLE message_history (
    day      TEXT    NOT NULL,
    slot     TEXT    NOT NULL,
    template TEXT    NOT NULL,
    text     TEXT    NOT NULL,
    ts       INTEGER NOT NULL,
    PRIMARY KEY (day, slot)
);
