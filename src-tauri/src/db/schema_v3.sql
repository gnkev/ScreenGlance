-- ScreenGlance schema v3: launches by time across all apps (Week and Today
-- screens count launches per day without picking an app first).

CREATE INDEX idx_launches_ts ON launches (ts);
