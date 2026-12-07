//! Time limits (SPEC §7): which limits apply today, how much of each is used,
//! and which alerts are due. Plain logic with no database or Windows calls,
//! so it's unit-tested below; the tracker feeds it live usage every second.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use serde::Serialize;

use crate::db::queries::{AppInfo, Usage};

/// 90%: a toast saying how much time is left.
pub const WARN: i64 = 90;
/// 100%: the popup (and in strict mode the app is minimized).
pub const DONE: i64 = 100;
/// 70% only changes the bar's colour in the UI, so nothing fires for it.
const THRESHOLDS: [i64; 2] = [WARN, DONE];

/// Monday is bit 0, Sunday bit 6.
pub const EVERY_DAY: i64 = 0b111_1111;

/// What a limit counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    App(i64),
    Category(String),
    /// The whole PC.
    Total,
}

impl Scope {
    /// Reads the `scope` and `target` columns (also what the UI sends).
    pub fn from_parts(kind: &str, target: Option<&str>) -> Option<Self> {
        match (kind, target) {
            ("app", Some(id)) => id.parse().ok().map(Scope::App),
            ("category", Some(category)) => Some(Scope::Category(category.to_owned())),
            ("total", None) => Some(Scope::Total),
            _ => None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Scope::App(_) => "app",
            Scope::Category(_) => "category",
            Scope::Total => "total",
        }
    }

    pub fn target(&self) -> Option<String> {
        match self {
            Scope::App(id) => Some(id.to_string()),
            Scope::Category(category) => Some(category.clone()),
            Scope::Total => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limit {
    /// 0 for a limit not saved yet.
    pub id: i64,
    pub scope: Scope,
    pub minutes: i64,
    pub days_mask: i64,
    /// Strict: at 100% the app is minimized whenever it comes to the front.
    pub strict: bool,
    pub enabled: bool,
}

/// App id → category, for category limits.
pub type Categories = HashMap<i64, String>;

impl Limit {
    pub fn applies_on(&self, day: NaiveDate) -> bool {
        self.enabled && self.days_mask & (1 << day.weekday().num_days_from_monday()) != 0
    }

    pub fn covers(&self, app_id: i64, categories: &Categories) -> bool {
        match &self.scope {
            Scope::App(id) => *id == app_id,
            Scope::Category(category) => categories.get(&app_id) == Some(category),
            Scope::Total => true,
        }
    }

    /// Active seconds that count toward this limit (idle time never does).
    /// `usage` should already leave out hidden apps.
    pub fn used_sec(&self, usage: &HashMap<i64, Usage>, categories: &Categories) -> i64 {
        usage
            .iter()
            .filter(|(id, _)| self.covers(**id, categories))
            .map(|(_, u)| u.active_sec)
            .sum()
    }
}

/// What has happened to the limits today: alerts already shown, time added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayLog {
    /// (limit id, threshold) pairs already alerted.
    pub fired: HashSet<(i64, i64)>,
    /// Limit id → minutes added today.
    pub extra_minutes: HashMap<i64, i64>,
}

impl DayLog {
    /// Today's length of a limit, including any time added.
    pub fn limit_sec(&self, limit: &Limit) -> i64 {
        let extra = self.extra_minutes.get(&limit.id).copied().unwrap_or(0);
        (limit.minutes + extra) * 60
    }
}

/// A threshold reached for the first time today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crossing {
    pub limit_id: i64,
    /// The highest threshold reached: the one to alert about.
    pub threshold: i64,
    /// Every threshold reached just now, all to be recorded as fired. More
    /// than one when usage jumps past several, e.g. starting up already
    /// over a limit: then only the popup shows, not a toast and a popup.
    pub reached: Vec<i64>,
    pub used_sec: i64,
    pub limit_sec: i64,
}

/// Finds thresholds reached for the first time today and marks them fired
/// in `log`, so each alert shows at most once a day per limit.
pub fn check(
    limits: &[Limit],
    day: NaiveDate,
    usage: &HashMap<i64, Usage>,
    categories: &Categories,
    log: &mut DayLog,
) -> Vec<Crossing> {
    let mut crossings = Vec::new();
    for limit in limits.iter().filter(|l| l.applies_on(day)) {
        let used_sec = limit.used_sec(usage, categories);
        let limit_sec = log.limit_sec(limit);
        let reached: Vec<i64> = THRESHOLDS
            .into_iter()
            .filter(|t| used_sec * 100 >= t * limit_sec)
            .filter(|t| !log.fired.contains(&(limit.id, *t)))
            .collect();
        let Some(&threshold) = reached.last() else {
            continue;
        };
        log.fired.extend(reached.iter().map(|t| (limit.id, *t)));
        crossings.push(Crossing {
            limit_id: limit.id,
            threshold,
            reached,
            used_sec,
            limit_sec,
        });
    }
    crossings
}

/// A strict limit that `app_id` has used up today: the app should be
/// minimized and the popup shown again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block<'a> {
    pub limit: &'a Limit,
    pub used_sec: i64,
    pub limit_sec: i64,
}

pub fn blocking<'a>(
    limits: &'a [Limit],
    day: NaiveDate,
    app_id: i64,
    usage: &HashMap<i64, Usage>,
    categories: &Categories,
    log: &DayLog,
) -> Option<Block<'a>> {
    limits
        .iter()
        .filter(|l| l.strict && l.applies_on(day) && l.covers(app_id, categories))
        .find_map(|limit| {
            let used_sec = limit.used_sec(usage, categories);
            let limit_sec = log.limit_sec(limit);
            (used_sec >= limit_sec).then_some(Block {
                limit,
                used_sec,
                limit_sec,
            })
        })
}

/// Sent to the UI as the `limit:threshold` event and shown as a toast (90%)
/// or the popup (100%).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitAlert {
    pub limit_id: i64,
    pub scope: &'static str,
    pub target: Option<String>,
    /// What the limit is on: the app's name or the category; `None` for
    /// the whole PC.
    pub name: Option<String>,
    /// The app, for its icon (app limits only).
    pub app: Option<AppInfo>,
    pub threshold: i64,
    pub used_sec: i64,
    pub limit_sec: i64,
    pub strict: bool,
    /// The app was just minimized (strict mode).
    pub blocked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: i64 = 1;
    const EDITOR: i64 = 2;
    // 2026-12-07 is a Monday.
    fn monday() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    }

    fn limit(id: i64, scope: Scope, minutes: i64) -> Limit {
        Limit {
            id,
            scope,
            minutes,
            days_mask: EVERY_DAY,
            strict: false,
            enabled: true,
        }
    }

    fn usage(entries: &[(i64, i64)]) -> HashMap<i64, Usage> {
        entries
            .iter()
            .map(|&(id, active_sec)| {
                (
                    id,
                    Usage {
                        active_sec,
                        idle_sec: 500,
                        launches: 1,
                    },
                )
            })
            .collect()
    }

    fn categories() -> Categories {
        HashMap::from([(GAME, "Games".to_owned()), (EDITOR, "Coding".to_owned())])
    }

    #[test]
    fn scopes_count_their_apps_and_never_idle_time() {
        let usage = usage(&[(GAME, 600), (EDITOR, 300)]);
        let cats = categories();
        assert_eq!(limit(1, Scope::App(GAME), 60).used_sec(&usage, &cats), 600);
        let games = Scope::Category("Games".into());
        assert_eq!(limit(1, games, 60).used_sec(&usage, &cats), 600);
        assert_eq!(limit(1, Scope::Total, 60).used_sec(&usage, &cats), 900);
    }

    #[test]
    fn each_threshold_fires_once_a_day() {
        let limits = [limit(7, Scope::App(GAME), 10)];
        let cats = categories();
        let mut log = DayLog::default();
        let mut at = |sec| check(&limits, monday(), &usage(&[(GAME, sec)]), &cats, &mut log);

        assert!(at(539).is_empty()); // just under 90% of 600 s
        let warn = at(540);
        assert_eq!((warn[0].threshold, warn[0].limit_sec), (WARN, 600));
        assert!(at(550).is_empty());
        assert_eq!(at(600)[0].threshold, DONE);
        assert!(at(700).is_empty());
    }

    #[test]
    fn jumping_past_both_thresholds_alerts_once_but_records_both() {
        let limits = [limit(7, Scope::App(GAME), 10)];
        let mut log = DayLog::default();
        let found = check(
            &limits,
            monday(),
            &usage(&[(GAME, 900)]),
            &categories(),
            &mut log,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].threshold, DONE);
        assert_eq!(found[0].reached, vec![WARN, DONE]);
        assert!(log.fired.contains(&(7, WARN)) && log.fired.contains(&(7, DONE)));
    }

    #[test]
    fn added_time_extends_the_limit_and_the_popup_can_return() {
        let limits = [limit(7, Scope::App(GAME), 10)];
        let cats = categories();
        let mut log = DayLog::default();
        check(&limits, monday(), &usage(&[(GAME, 600)]), &cats, &mut log);

        // "5 more minutes": the database adds the time and forgets the 100% alert.
        log.extra_minutes.insert(7, 5);
        log.fired.remove(&(7, DONE));
        assert!(check(&limits, monday(), &usage(&[(GAME, 899)]), &cats, &mut log).is_empty());
        let again = check(&limits, monday(), &usage(&[(GAME, 900)]), &cats, &mut log);
        assert_eq!((again[0].threshold, again[0].limit_sec), (DONE, 900));
    }

    #[test]
    fn disabled_limits_and_days_off_are_skipped() {
        let mut off = limit(1, Scope::Total, 1);
        off.enabled = false;
        let mut weekends = limit(2, Scope::Total, 1);
        weekends.days_mask = 0b110_0000; // Saturday and Sunday
        let mut log = DayLog::default();
        let found = check(
            &[off, weekends.clone()],
            monday(),
            &usage(&[(GAME, 3600)]),
            &categories(),
            &mut log,
        );
        assert!(found.is_empty());
        assert!(weekends.applies_on(monday() + chrono::Days::new(5)));
    }

    #[test]
    fn only_strict_limits_that_are_used_up_block_their_apps() {
        let mut strict = limit(1, Scope::Category("Games".into()), 10);
        strict.strict = true;
        let gentle = limit(2, Scope::App(EDITOR), 1);
        let limits = [strict, gentle];
        let cats = categories();
        let log = DayLog::default();
        let block = |app, sec| {
            blocking(
                &limits,
                monday(),
                app,
                &usage(&[(GAME, sec), (EDITOR, 600)]),
                &cats,
                &log,
            )
            .map(|b| b.limit.id)
        };
        assert_eq!(block(GAME, 599), None);
        assert_eq!(block(GAME, 600), Some(1));
        assert_eq!(block(EDITOR, 600), None); // over its gentle limit: no block
    }

    #[test]
    fn scope_round_trips_through_its_columns() {
        for scope in [Scope::App(5), Scope::Category("Games".into()), Scope::Total] {
            let target = scope.target();
            assert_eq!(
                Scope::from_parts(scope.kind(), target.as_deref()),
                Some(scope)
            );
        }
        assert_eq!(Scope::from_parts("app", Some("x")), None);
        assert_eq!(Scope::from_parts("total", Some("1")), None);
    }
}
