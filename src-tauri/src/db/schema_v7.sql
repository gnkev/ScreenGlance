-- ScreenGlance schema v7: how long the PC was on (awake), whatever was in
-- front: idle and locked time count, sleep and paused tracking don't. A
-- tally of its own; sessions and app totals are unaffected. Rows never
-- cross a day boundary (the tracker splits them).

CREATE TABLE pc_on (
    id       INTEGER PRIMARY KEY,
    start_ts INTEGER NOT NULL,
    end_ts   INTEGER NOT NULL
);
CREATE INDEX idx_pc_on_start ON pc_on (start_ts);
