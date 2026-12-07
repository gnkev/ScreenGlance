//! Totals for the dashboard screens (SPEC §9): time per hour and per day,
//! split by category, and one app's history. Pure functions over stored
//! spans, so they're easy to test.

use std::collections::HashMap;

use serde::Serialize;

use crate::identity::categories;
use crate::timeline::{DayWindow, Span, spans_in};

const HOUR: i64 = 3600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySec {
    pub category: String,
    pub sec: i64,
}

/// One hour of a day. Hours are counted from the day's start in real
/// seconds, so a daylight-saving day simply has 23 or 25 of them.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourBucket {
    pub start_ts: i64,
    pub end_ts: i64,
    pub active_sec: i64,
    pub idle_sec: i64,
    /// Active time by category, largest first.
    pub categories: Vec<CategorySec>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DaySummary {
    pub day: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub active_sec: i64,
    pub idle_sec: i64,
    pub launches: i64,
    /// Active time by category, in the fixed category order.
    pub categories: Vec<CategorySec>,
}

/// App id → category name, for every app that might appear in the spans.
pub type Categories = HashMap<i64, String>;

/// Splits a day into hours and adds up active (by category) and idle time.
pub fn hourly(
    window: &DayWindow,
    active: &[Span],
    idle: &[Span],
    categories: &Categories,
) -> Vec<HourBucket> {
    let mut buckets: Vec<HourBucket> = (window.start..window.end)
        .step_by(HOUR as usize)
        .map(|start| HourBucket {
            start_ts: start,
            end_ts: (start + HOUR).min(window.end),
            active_sec: 0,
            idle_sec: 0,
            categories: Vec::new(),
        })
        .collect();
    let mut by_category: Vec<HashMap<&str, i64>> = vec![HashMap::new(); buckets.len()];

    for span in spans_in(active, window) {
        for_each_hour(&span, window, |i, sec| {
            if let (Some(bucket), Some(map)) = (buckets.get_mut(i), by_category.get_mut(i)) {
                bucket.active_sec += sec;
                *map.entry(category_of(categories, span.app_id)).or_default() += sec;
            }
        });
    }
    for span in spans_in(idle, window) {
        for_each_hour(&span, window, |i, sec| {
            if let Some(bucket) = buckets.get_mut(i) {
                bucket.idle_sec += sec;
            }
        });
    }
    for (bucket, map) in buckets.iter_mut().zip(by_category) {
        bucket.categories = sorted_by_time(map);
    }
    buckets
}

/// Per-day totals, with active time by category and launch counts.
/// `launch_times` must be sorted.
pub fn daily(
    windows: &[DayWindow],
    active: &[Span],
    idle: &[Span],
    launch_times: &[i64],
    categories: &Categories,
) -> Vec<DaySummary> {
    windows
        .iter()
        .map(|window| {
            let mut by_category: HashMap<&str, i64> = HashMap::new();
            let mut active_sec = 0;
            for span in spans_in(active, window) {
                let sec = span.end - span.start;
                active_sec += sec;
                *by_category
                    .entry(category_of(categories, span.app_id))
                    .or_default() += sec;
            }
            let idle_sec = spans_in(idle, window).iter().map(|s| s.end - s.start).sum();
            DaySummary {
                day: window.day.format("%Y-%m-%d").to_string(),
                start_ts: window.start,
                end_ts: window.end,
                active_sec,
                idle_sec,
                launches: count_in(launch_times, window.start, window.end),
                categories: in_category_order(by_category),
            }
        })
        .collect()
}

/// Range totals by category, in the fixed category order.
pub fn category_totals(days: &[DaySummary]) -> Vec<CategorySec> {
    let mut by_category: HashMap<&str, i64> = HashMap::new();
    for day in days {
        for c in &day.categories {
            *by_category.entry(c.category.as_str()).or_default() += c.sec;
        }
    }
    in_category_order(by_category)
}

fn category_of(categories: &Categories, app_id: i64) -> &str {
    categories
        .get(&app_id)
        .map_or(categories::OTHER, String::as_str)
}

/// Calls `f(hour index, seconds)` for each hour the (clipped) span touches.
fn for_each_hour(span: &Span, window: &DayWindow, mut f: impl FnMut(usize, i64)) {
    let mut t = span.start;
    while t < span.end {
        let index = (t - window.start) / HOUR;
        let hour_end = (window.start + (index + 1) * HOUR).min(span.end);
        f(index as usize, hour_end - t);
        t = hour_end;
    }
}

fn count_in(sorted: &[i64], start: i64, end: i64) -> i64 {
    let lo = sorted.partition_point(|&t| t < start);
    let hi = sorted.partition_point(|&t| t < end);
    (hi - lo) as i64
}

fn sorted_by_time(map: HashMap<&str, i64>) -> Vec<CategorySec> {
    let mut list = to_list(map);
    list.sort_by(|a, b| b.sec.cmp(&a.sec).then_with(|| a.category.cmp(&b.category)));
    list
}

/// Fixed order (Games, Coding, …, Other) so stacked bars line up day to day.
fn in_category_order(map: HashMap<&str, i64>) -> Vec<CategorySec> {
    let rank = |c: &str| {
        categories::ALL
            .iter()
            .position(|known| *known == c)
            .unwrap_or(categories::ALL.len())
    };
    let mut list = to_list(map);
    list.sort_by(|a, b| {
        rank(&a.category)
            .cmp(&rank(&b.category))
            .then_with(|| a.category.cmp(&b.category))
    });
    list
}

fn to_list(map: HashMap<&str, i64>) -> Vec<CategorySec> {
    map.into_iter()
        .filter(|(_, sec)| *sec > 0)
        .map(|(category, sec)| CategorySec {
            category: category.to_owned(),
            sec,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    const START: i64 = 1_000_000;

    fn window(day_offset: i64, len: i64) -> DayWindow {
        DayWindow {
            day: NaiveDate::from_ymd_opt(2026, 12, 7 + day_offset as u32).unwrap(),
            start: START + day_offset * 86_400,
            end: START + day_offset * 86_400 + len,
        }
    }

    fn span(app_id: i64, start: i64, end: i64) -> Span {
        Span {
            app_id,
            start: START + start,
            end: START + end,
        }
    }

    fn categories() -> Categories {
        HashMap::from([(1, "Coding".to_owned()), (2, "Games".to_owned())])
    }

    fn sec(category: &str, sec: i64) -> CategorySec {
        CategorySec {
            category: category.into(),
            sec,
        }
    }

    #[test]
    fn spans_are_split_across_hours_by_category() {
        let hours = hourly(
            &window(0, 86_400),
            &[
                span(1, 3000, 4200),
                span(2, 3300, 3500),
                span(9, 4000, 4100),
            ],
            &[span(1, 7000, 7300)],
            &categories(),
        );
        assert_eq!(hours.len(), 24);
        assert_eq!(hours[0].active_sec, 800);
        assert_eq!(
            hours[0].categories,
            vec![sec("Coding", 600), sec("Games", 200)]
        );
        assert_eq!(hours[1].active_sec, 700);
        assert_eq!(
            hours[1].categories,
            vec![sec("Coding", 600), sec("Other", 100)]
        );
        // The idle period 7000..7300 straddles the 7200 boundary.
        assert_eq!((hours[1].idle_sec, hours[2].idle_sec), (200, 100));
        assert_eq!(hours[1].start_ts, START + 3600);
        assert_eq!(hours[1].end_ts - hours[1].start_ts, 3600);
    }

    #[test]
    fn a_daylight_saving_day_has_23_or_25_hours() {
        let short = hourly(&window(0, 23 * 3600), &[], &[], &categories());
        let long = hourly(&window(0, 25 * 3600), &[], &[], &categories());
        assert_eq!((short.len(), long.len()), (23, 25));
    }

    #[test]
    fn days_add_up_categories_in_fixed_order_and_count_launches() {
        let days = daily(
            &[window(0, 86_400), window(1, 86_400)],
            &[
                span(1, 100, 700),
                span(2, 800, 1000),
                span(2, 86_500, 86_600),
            ],
            &[span(1, 700, 800)],
            &[START + 50, START + 60, START + 86_450],
            &categories(),
        );
        assert_eq!(
            days[0].categories,
            vec![sec("Games", 200), sec("Coding", 600)]
        );
        assert_eq!(
            (days[0].active_sec, days[0].idle_sec, days[0].launches),
            (800, 100, 2)
        );
        assert_eq!(days[1].launches, 1);
        assert_eq!(days[1].day, "2026-12-08");
        assert_eq!(
            category_totals(&days),
            vec![sec("Games", 300), sec("Coding", 600)]
        );
    }
}
