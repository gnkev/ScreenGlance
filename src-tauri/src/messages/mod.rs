//! The daily message (SPEC §11), built locally from templates; nothing is
//! sent anywhere. A message is picked once per part of the day (morning,
//! afternoon, evening, night) and saved, so it stays put until the next part;
//! its numbers are filled in again each time, so they stay current.
//!
//! Picking: templates whose time of day and condition fit your stats, minus
//! any used in the last 3 days, chosen at random weighted towards the more
//! personal ones. The randomness is seeded by the day and part of day.

mod stats;
mod templates;

use std::collections::HashSet;

use chrono::{NaiveDate, Timelike, Weekday};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

pub use stats::{AppStat, Stats, build as build_stats};
use templates::TEMPLATES;

pub const MORNING: u8 = 1;
pub const AFTERNOON: u8 = 2;
pub const EVENING: u8 = 4;
pub const NIGHT: u8 = 8;
pub const DAYTIME: u8 = MORNING | AFTERNOON | EVENING;
pub const ANY: u8 = DAYTIME | NIGHT;

/// Templates aren't repeated within this many days (today included).
const NO_REPEAT_DAYS: u64 = 3;

/// Part of the day: one bit of the masks above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(u8);

impl Slot {
    /// Morning 5–12, afternoon 12–17, evening 17–22, night 22–5 (local time).
    pub fn at_hour(hour: u32) -> Self {
        Slot(match hour {
            5..=11 => MORNING,
            12..=16 => AFTERNOON,
            17..=21 => EVENING,
            _ => NIGHT,
        })
    }

    pub fn now() -> Self {
        Self::at_hour(chrono::Local::now().hour())
    }

    pub fn name(self) -> &'static str {
        match self.0 {
            MORNING => "morning",
            AFTERNOON => "afternoon",
            EVENING => "evening",
            _ => "night",
        }
    }

    pub fn greeting(self) -> &'static str {
        match self.0 {
            MORNING => "Good morning",
            AFTERNOON => "Good afternoon",
            EVENING => "Good evening",
            _ => "Hey, night owl",
        }
    }
}

/// What a template needs from your stats. `Option<&str>` categories mean
/// "only when that app is in this category" (`None`: any category).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Always fits: the fallbacks.
    Nothing,
    /// Under 5 minutes today.
    QuietSoFar,
    /// 5 minutes to an hour today.
    LightDay,
    /// 5 hours or more today.
    HeavyDay,
    /// Today well under (≤ 60%) or over (≥ 150%) the recent daily average.
    BelowAverage,
    AboveAverage,
    /// Today's most used app (15 min or more).
    TodayTop(Option<&'static str>),
    /// Yesterday's most used app (30 min or more).
    YesterdayTop(Option<&'static str>),
    /// Yesterday's top category had its biggest day of the last week.
    Record(Option<&'static str>),
    /// The same app late at night (10 PM–4 AM) two or more nights running.
    LateStreak(Option<&'static str>),
    /// This week's finished days vs the same days last week: 15% down / 20% up.
    WeekDown,
    WeekUp,
    /// Yesterday, every limit that applied stayed under / one ran out.
    LimitsKept,
    LimitMissed,
    /// ScreenGlance has under two days of data.
    NewHere,
    Weekday(Weekday),
}

#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub id: &'static str,
    /// Parts of the day it fits (bit mask).
    pub slots: u8,
    pub need: Need,
    pub text: &'static str,
}

impl Need {
    /// How likely a fitting template is picked: personal ones more often.
    fn weight(self) -> u64 {
        match self {
            Need::Nothing => 1,
            Need::Weekday(_) => 2,
            Need::TodayTop(Some(_)) | Need::YesterdayTop(Some(_)) => 5,
            Need::Record(_) | Need::LateStreak(_) | Need::LimitsKept | Need::LimitMissed => 6,
            Need::NewHere => 8,
            _ => 3,
        }
    }

    /// The placeholder values if `stats` meet this need, else `None`.
    fn vars(self, stats: &Stats) -> Option<Vec<(&'static str, String)>> {
        let in_category =
            |app: &AppStat, category: Option<&str>| category.is_none_or(|c| app.category == c);
        let app_vars = |app: &AppStat| vec![("app", app.name.clone()), ("dur", prose(app.sec))];
        match self {
            Need::Nothing => Some(vec![]),
            Need::QuietSoFar => (stats.today_total < 5 * 60).then(Vec::new),
            Need::LightDay => (5 * 60..3600).contains(&stats.today_total).then(Vec::new),
            Need::HeavyDay => (stats.today_total >= 5 * 3600).then(Vec::new),
            Need::BelowAverage => stats.vs_average.filter(|pct| *pct <= 60).map(|_| vec![]),
            Need::AboveAverage => stats.vs_average.filter(|pct| *pct >= 150).map(|_| vec![]),
            Need::TodayTop(category) => stats
                .today_top
                .as_ref()
                .filter(|app| app.sec >= 15 * 60 && in_category(app, category))
                .map(app_vars),
            Need::YesterdayTop(category) => stats
                .yesterday_top
                .as_ref()
                .filter(|app| app.sec >= 30 * 60 && in_category(app, category))
                .map(app_vars),
            Need::Record(category) => {
                let record = stats.record.as_ref()?;
                if !in_category(&record.top_app, category) {
                    return None;
                }
                let mut vars = app_vars(&record.top_app);
                vars.push(("cat_dur", prose(record.category_sec)));
                vars.push(("category", category_word(&record.top_app.category).into()));
                Some(vars)
            }
            Need::LateStreak(category) => {
                let (app, nights) = stats.late_streak.as_ref()?;
                if *nights < 2 || !in_category(app, category) {
                    return None;
                }
                let nth = ordinal(*nights);
                let mut vars = app_vars(app);
                vars.push(("n", nights.to_string()));
                vars.push(("Nth", capitalize(&nth)));
                vars.push(("nth", nth));
                Some(vars)
            }
            Need::WeekDown => stats
                .week_change
                .filter(|pct| *pct <= -15)
                .map(|pct| vec![("pct", (-pct).to_string())]),
            Need::WeekUp => stats
                .week_change
                .filter(|pct| *pct >= 20)
                .map(|pct| vec![("pct", pct.to_string())]),
            Need::LimitsKept => (stats.limits_yesterday == Some(None)).then(Vec::new),
            Need::LimitMissed => match &stats.limits_yesterday {
                Some(Some(name)) => Some(vec![("name", name.clone())]),
                _ => None,
            },
            Need::NewHere => (stats.days_tracked < 2).then(Vec::new),
            Need::Weekday(day) => (stats.weekday == day).then(Vec::new),
        }
    }
}

/// A picked message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyMessage {
    pub greeting: String,
    pub text: String,
    /// "morning", "afternoon", "evening" or "night".
    pub slot: &'static str,
}

/// Picks a template that fits and fills it in. `recent` are template ids to
/// avoid; if every fitting template is recent, repeats are allowed.
pub fn pick(
    templates: &[Template],
    stats: &Stats,
    slot: Slot,
    recent: &HashSet<String>,
    seed: u64,
) -> Option<(&'static str, String)> {
    let fitting: Vec<&Template> = templates
        .iter()
        .filter(|t| t.slots & slot.0 != 0)
        .filter(|t| t.need.vars(stats).is_some())
        .collect();
    let fresh: Vec<&Template> = fitting
        .iter()
        .copied()
        .filter(|t| !recent.contains(t.id))
        .collect();
    let choices = if fresh.is_empty() { fitting } else { fresh };
    let total: u64 = choices.iter().map(|t| t.need.weight()).sum();
    if total == 0 {
        return None;
    }
    let mut roll = SplitMix(seed).next() % total;
    for template in choices {
        let weight = template.need.weight();
        if roll < weight {
            return render(template, stats).map(|text| (template.id, text));
        }
        roll -= weight;
    }
    None
}

/// The template filled in from `stats`, or `None` if it doesn't fit them.
fn render(template: &Template, stats: &Stats) -> Option<String> {
    let vars = template.need.vars(stats)?;
    let total = ("total", prose(stats.today_total));
    Some(fill(
        template.text,
        vars.iter().chain(std::iter::once(&total)),
    ))
}

fn fill<'a>(text: &str, vars: impl Iterator<Item = &'a (&'static str, String)>) -> String {
    let mut out = text.to_owned();
    for (key, value) in vars {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Today's message for this part of the day. The template picked for it is
/// saved and kept until the part of the day changes, but filled in again from
/// `stats` each time, so its numbers stay current ("44 minutes and counting"
/// becomes "3h 50m and counting"). If it stops being true (a "light day so
/// far" that got busy, a favorite game that's no longer on top) another one
/// is picked.
pub fn daily(
    conn: &Connection,
    day: NaiveDate,
    slot: Slot,
    stats: impl FnOnce() -> rusqlite::Result<Stats>,
    now: i64,
) -> rusqlite::Result<DailyMessage> {
    let key = day.format("%Y-%m-%d").to_string();
    let message = |text| DailyMessage {
        greeting: slot.greeting().to_owned(),
        text,
        slot: slot.name(),
    };
    let saved: Option<(String, String)> = conn
        .query_row(
            "SELECT template, text FROM message_history WHERE day = ?1 AND slot = ?2",
            params![key, slot.name()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    // The fallback (or a template since removed) has nothing to fill in.
    let saved = match saved {
        Some((id, text)) => match TEMPLATES.iter().find(|t| t.id == id) {
            Some(template) => Some((template, text)),
            None => return Ok(message(text)),
        },
        None => None,
    };
    let stats = stats()?;
    if let Some((template, old_text)) = saved
        && let Some(text) = render(template, &stats)
    {
        if text != old_text {
            conn.execute(
                "UPDATE message_history SET text = ?3 WHERE day = ?1 AND slot = ?2",
                params![key, slot.name(), text],
            )?;
        }
        return Ok(message(text));
    }

    let since = (day - chrono::Days::new(NO_REPEAT_DAYS - 1))
        .format("%Y-%m-%d")
        .to_string();
    let mut stmt = conn.prepare_cached("SELECT template FROM message_history WHERE day >= ?1")?;
    let recent = stmt
        .query_map([since], |row| row.get(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    let seed = fnv(format!("{key}/{}", slot.name()).as_bytes());
    let (id, text) = pick(TEMPLATES, &stats, slot, &recent, seed)
        .unwrap_or(("fallback", "Hello! Here's to a good day.".to_owned()));
    conn.execute(
        "INSERT OR REPLACE INTO message_history (day, slot, template, text, ts)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![key, slot.name(), id, text, now],
    )?;
    Ok(message(text))
}

/// 45 min → "45 minutes", 1 min → "1 minute", 3h 12m → "3h 12m".
pub fn prose(sec: i64) -> String {
    let minutes = sec.max(0) / 60;
    match (minutes / 60, minutes % 60) {
        (0, 1) => "1 minute".into(),
        (0, m) => format!("{m} minutes"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

fn ordinal(n: u32) -> String {
    const WORDS: [&str; 6] = ["second", "third", "fourth", "fifth", "sixth", "seventh"];
    match n {
        2..=7 => WORDS[n as usize - 2].to_owned(),
        _ => format!("{n}th"),
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// "Games" → "gaming", for "your biggest gaming day".
fn category_word(category: &str) -> &'static str {
    match category {
        "Games" => "gaming",
        "Coding" => "coding",
        "Social" => "social",
        "Browsing" => "browsing",
        "Entertainment" => "entertainment",
        "Productivity" => "productivity",
        _ => "screen",
    }
}

/// FNV-1a: a tiny, stable hash for seeding.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// SplitMix64: a small random number generator, plenty for picking a
/// message (no need for the `rand` crate).
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use stats::Record;

    fn app(name: &str, category: &str, sec: i64) -> AppStat {
        AppStat {
            name: name.into(),
            category: category.into(),
            sec,
        }
    }

    /// Stats where every condition can be met.
    fn rich_stats() -> Stats {
        Stats {
            weekday: Weekday::Mon,
            today_total: 6 * 3600,
            today_top: Some(app("Elden Ring", "Games", 3 * 3600)),
            yesterday_top: Some(app("VS Code", "Coding", 3 * 3600 + 720)),
            record: Some(Record {
                top_app: app("VS Code", "Coding", 3 * 3600 + 720),
                category_sec: 4 * 3600,
            }),
            late_streak: Some((app("Elden Ring", "Games", 1800), 3)),
            vs_average: Some(40),
            week_change: Some(-20),
            limits_yesterday: Some(Some("Games".into())),
            days_tracked: 1,
        }
    }

    #[test]
    fn every_template_is_unique_and_only_uses_placeholders_it_gets() {
        let stats = rich_stats();
        let mut ids = HashSet::new();
        for template in TEMPLATES {
            assert!(ids.insert(template.id), "duplicate id {}", template.id);
            assert!(
                template.slots & ANY != 0,
                "{} fits no time of day",
                template.id
            );
            assert!(template.text.len() <= 130, "{} is too long", template.id);
            // Meet the need whatever it is, then check nothing is left unfilled.
            let mut s = stats.clone();
            match template.need {
                Need::QuietSoFar => s.today_total = 60,
                Need::LightDay => s.today_total = 1800,
                Need::AboveAverage => s.vs_average = Some(200),
                Need::WeekUp => s.week_change = Some(30),
                Need::LimitsKept => s.limits_yesterday = Some(None),
                Need::Weekday(day) => s.weekday = day,
                Need::TodayTop(Some(c)) => s.today_top.as_mut().unwrap().category = c.into(),
                Need::YesterdayTop(Some(c)) => {
                    s.yesterday_top.as_mut().unwrap().category = c.into()
                }
                Need::Record(Some(c)) => s.record.as_mut().unwrap().top_app.category = c.into(),
                Need::LateStreak(Some(c)) => s.late_streak.as_mut().unwrap().0.category = c.into(),
                _ => {}
            }
            let only = [*template];
            let slot = Slot(template.slots & template.slots.wrapping_neg()); // lowest bit
            let (_, text) = pick(&only, &s, slot, &HashSet::new(), 1)
                .unwrap_or_else(|| panic!("{} never fits", template.id));
            assert!(
                !text.contains('{'),
                "{}: unfilled placeholder in {text}",
                template.id
            );
        }
        assert!(TEMPLATES.len() >= 90);
    }

    #[test]
    fn picks_only_fitting_templates_and_avoids_recent_ones() {
        let quiet = Stats {
            today_total: 0,
            weekday: Weekday::Wed,
            days_tracked: 10,
            ..Stats::default()
        };
        let morning = Slot::at_hour(8);
        let mut seen = HashSet::new();
        for seed in 0..200 {
            let (id, _) = pick(TEMPLATES, &quiet, morning, &HashSet::new(), seed).unwrap();
            let template = TEMPLATES.iter().find(|t| t.id == id).unwrap();
            assert!(template.slots & MORNING != 0);
            assert!(matches!(template.need, Need::Nothing | Need::QuietSoFar));
            seen.insert(id);
        }
        assert!(seen.len() > 3, "should vary: {seen:?}");

        // With every fitting template recent, it still says something.
        let all: HashSet<String> = TEMPLATES.iter().map(|t| t.id.to_owned()).collect();
        assert!(pick(TEMPLATES, &quiet, morning, &all, 7).is_some());
        let mut recent = all.clone();
        recent.remove("quiet_1");
        assert_eq!(
            pick(TEMPLATES, &quiet, morning, &recent, 7).unwrap().0,
            "quiet_1"
        );
    }

    #[test]
    fn fills_in_the_spec_examples() {
        let stats = rich_stats();
        let only = |id: &str| [*TEMPLATES.iter().find(|t| t.id == id).unwrap()];
        let text = |id: &str, slot: u32| {
            pick(&only(id), &stats, Slot::at_hour(slot), &HashSet::new(), 0)
                .unwrap()
                .1
        };
        assert_eq!(
            text("rec_code", 9),
            "Morning! Yesterday you spent 3h 12m in VS Code. That's your longest coding day this week."
        );
        assert_eq!(
            text("late_games_n2", 23),
            "Late-night Elden Ring again? Third night in a row."
        );
        let light = Stats {
            today_total: 47 * 60,
            ..stats.clone()
        };
        let light_text = pick(
            &only("light_1"),
            &light,
            Slot::at_hour(14),
            &HashSet::new(),
            0,
        );
        assert_eq!(
            light_text.unwrap().1,
            "Light day so far: 47 minutes total. Nice."
        );
    }

    #[test]
    fn one_message_per_part_of_the_day_without_repeats() {
        let conn = open_in_memory().unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let stats = || Ok(rich_stats());
        let morning = Slot::at_hour(9);
        let first = daily(&conn, day, morning, stats, 0).unwrap();
        assert_eq!(first.greeting, "Good morning");
        // Same part of the day and stats: the same message.
        let again = daily(&conn, day, morning, stats, 0).unwrap();
        assert_eq!(again, first);

        let used: Vec<String> = (0..6)
            .map(|i| {
                let d = day + chrono::Days::new(i);
                daily(&conn, d, morning, stats, 0).unwrap();
                conn.query_row(
                    "SELECT template FROM message_history WHERE day = ?1",
                    [d.format("%Y-%m-%d").to_string()],
                    |r| r.get(0),
                )
                .unwrap()
            })
            .collect();
        for window in used.windows(3) {
            assert!(
                window[0] != window[1] && window[1] != window[2] && window[0] != window[2],
                "repeat within 3 days: {used:?}"
            );
        }
    }

    #[test]
    fn a_saved_message_keeps_its_numbers_current() {
        let conn = open_in_memory().unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let save = |slot: &str, template: &str, text: &str| {
            conn.execute(
                "INSERT INTO message_history (day, slot, template, text, ts)
                 VALUES ('2026-12-07', ?1, ?2, ?3, 0)",
                params![slot, template, text],
            )
            .unwrap();
        };
        let saved_text = |slot: &str| -> (String, String) {
            conn.query_row(
                "SELECT template, text FROM message_history WHERE day = '2026-12-07' AND slot = ?1",
                [slot],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        let busy = || {
            Ok(Stats {
                today_total: 5 * 3600,
                today_top: Some(app("Google Chrome", "Browsing", 3 * 3600 + 50 * 60)),
                ..rich_stats()
            })
        };

        // Picked at 44 minutes; read hours later, it says how long it is now.
        save(
            "evening",
            "tt_any_2",
            "Google Chrome is today's favorite: 44 minutes and counting.",
        );
        let evening = daily(&conn, day, Slot::at_hour(18), busy, 0).unwrap();
        let expected = "Google Chrome is today's favorite: 3h 50m and counting.";
        assert_eq!(evening.text, expected);
        assert_eq!(saved_text("evening"), ("tt_any_2".into(), expected.into()));

        // "Light day so far" stopped being true: another message replaces it.
        save(
            "afternoon",
            "light_1",
            "Light day so far: 47 minutes total. Nice.",
        );
        let afternoon = daily(&conn, day, Slot::at_hour(14), busy, 0).unwrap();
        let (template, text) = saved_text("afternoon");
        assert_ne!(template, "light_1");
        assert_eq!(afternoon.text, text);
        assert!(!text.contains("Light day"), "{text}");
    }

    #[test]
    fn prose_durations_read_naturally() {
        assert_eq!(prose(59), "0 minutes");
        assert_eq!(prose(60), "1 minute");
        assert_eq!(prose(47 * 60), "47 minutes");
        assert_eq!(prose(2 * 3600), "2h");
        assert_eq!(prose(3 * 3600 + 12 * 60), "3h 12m");
    }
}
