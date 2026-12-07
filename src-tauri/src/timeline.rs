//! Builds the day-by-day timeline shown in the dashboard: merged blocks of
//! active use and idle periods per day, plus per-day totals.

use std::collections::HashMap;

use chrono::NaiveDate;
use serde::Serialize;

use crate::db::queries::AppInfo;

/// Active sessions closer together than this merge into one block, so a
/// day shows a handful of readable blocks instead of hundreds of slivers.
pub const MERGE_GAP_SEC: i64 = 120;
/// How many apps a block lists by name; the rest are counted in `more_apps`.
pub const MAX_BLOCK_APPS: usize = 3;
/// Extra history to load before the first day, for rows that started earlier
/// (only possible after the user changes the day reset time).
pub const LOOKBACK_SEC: i64 = 2 * 86_400;

/// One stored row: an active session or an idle period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub app_id: i64,
    pub start: i64,
    pub end: i64,
}

/// A day and its `[start, end)` in Unix time.
#[derive(Clone, Copy, Debug)]
pub struct DayWindow {
    pub day: NaiveDate,
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Active,
    Idle,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockApp {
    pub app_id: i64,
    pub name: String,
    pub exe_name: String,
    pub icon_version: Option<i64>,
    pub sec: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineBlock {
    pub kind: BlockKind,
    pub start_ts: i64,
    pub end_ts: i64,
    /// Time actually used (active) or idle inside the block.
    pub sec: i64,
    pub apps: Vec<BlockApp>,
    pub more_apps: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineDay {
    pub day: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub active_sec: i64,
    pub idle_sec: i64,
    pub blocks: Vec<TimelineBlock>,
}

/// `active` and `idle` must be sorted by start time.
pub fn build_days(
    days: &[DayWindow],
    active: &[Span],
    idle: &[Span],
    apps: &HashMap<i64, AppInfo>,
    with_blocks: bool,
) -> Vec<TimelineDay> {
    days.iter()
        .map(|window| {
            let active = spans_in(active, window);
            let idle = spans_in(idle, window);
            TimelineDay {
                day: window.day.format("%Y-%m-%d").to_string(),
                start_ts: window.start,
                end_ts: window.end,
                active_sec: total(&active),
                idle_sec: total(&idle),
                blocks: if with_blocks {
                    build_blocks(&active, &idle, apps)
                } else {
                    Vec::new()
                },
            }
        })
        .collect()
}

/// Spans overlapping the day, clipped to it.
pub(crate) fn spans_in(sorted: &[Span], window: &DayWindow) -> Vec<Span> {
    let lo = sorted.partition_point(|s| s.start < window.start - LOOKBACK_SEC);
    let hi = sorted.partition_point(|s| s.start < window.end);
    sorted
        .get(lo..hi)
        .unwrap_or_default()
        .iter()
        .filter(|s| s.end > window.start)
        .map(|s| Span {
            start: s.start.max(window.start),
            end: s.end.min(window.end),
            ..*s
        })
        .filter(|s| s.end > s.start)
        .collect()
}

fn total(spans: &[Span]) -> i64 {
    spans.iter().map(|s| s.end - s.start).sum()
}

struct Draft {
    kind: BlockKind,
    start: i64,
    end: i64,
    per_app: HashMap<i64, i64>,
}

fn build_blocks(
    active: &[Span],
    idle: &[Span],
    apps: &HashMap<i64, AppInfo>,
) -> Vec<TimelineBlock> {
    let mut spans: Vec<(BlockKind, Span)> = active
        .iter()
        .map(|s| (BlockKind::Active, *s))
        .chain(idle.iter().map(|s| (BlockKind::Idle, *s)))
        .collect();
    spans.sort_by_key(|(_, s)| s.start);

    let mut drafts: Vec<Draft> = Vec::new();
    for (kind, span) in spans {
        let len = span.end - span.start;
        if let Some(last) = drafts.last_mut()
            && last.kind == kind
            && span.start - last.end <= MERGE_GAP_SEC
        {
            last.end = last.end.max(span.end);
            *last.per_app.entry(span.app_id).or_default() += len;
            continue;
        }
        drafts.push(Draft {
            kind,
            start: span.start,
            end: span.end,
            per_app: HashMap::from([(span.app_id, len)]),
        });
    }

    drafts.into_iter().map(|d| finish_block(d, apps)).collect()
}

fn finish_block(draft: Draft, apps: &HashMap<i64, AppInfo>) -> TimelineBlock {
    let mut apps: Vec<BlockApp> = draft
        .per_app
        .into_iter()
        .map(|(app_id, sec)| {
            let app = apps.get(&app_id);
            BlockApp {
                app_id,
                name: app.map_or_else(|| format!("App {app_id}"), |a| a.name.clone()),
                exe_name: app.map(|a| a.exe_name.clone()).unwrap_or_default(),
                icon_version: app.and_then(|a| a.icon_version),
                sec,
            }
        })
        .collect();
    apps.sort_by(|a, b| b.sec.cmp(&a.sec).then(a.app_id.cmp(&b.app_id)));
    let sec = apps.iter().map(|a| a.sec).sum();
    let more_apps = apps.len().saturating_sub(MAX_BLOCK_APPS);
    apps.truncate(MAX_BLOCK_APPS);
    TimelineBlock {
        kind: draft.kind,
        start_ts: draft.start,
        end_ts: draft.end,
        sec,
        apps,
        more_apps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_START: i64 = 1_000_000;
    const DAY_END: i64 = DAY_START + 86_400;

    fn window() -> DayWindow {
        DayWindow {
            day: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            start: DAY_START,
            end: DAY_END,
        }
    }

    fn span(app_id: i64, start: i64, end: i64) -> Span {
        Span {
            app_id,
            start: DAY_START + start,
            end: DAY_START + end,
        }
    }

    fn names() -> HashMap<i64, AppInfo> {
        [(1, "Code"), (2, "Chrome"), (3, "Discord"), (4, "Steam")]
            .into_iter()
            .map(|(id, name)| {
                let info = AppInfo {
                    app_id: id,
                    exe_path: format!(r"C:\{name}.exe"),
                    exe_name: format!("{name}.exe"),
                    name: name.into(),
                    display_name: name.into(),
                    custom_name: None,
                    category: "Other".into(),
                    icon_version: None,
                    hidden: false,
                    custom_icon: false,
                };
                (id, info)
            })
            .collect()
    }

    fn app(app_id: i64, name: &str, sec: i64) -> BlockApp {
        BlockApp {
            app_id,
            name: name.into(),
            exe_name: format!("{name}.exe"),
            icon_version: None,
            sec,
        }
    }

    fn one_day(active: &[Span], idle: &[Span]) -> TimelineDay {
        build_days(&[window()], active, idle, &names(), true).remove(0)
    }

    /// (kind, start, end) of each block, relative to the day start.
    fn shape(day: &TimelineDay) -> Vec<(BlockKind, i64, i64)> {
        day.blocks
            .iter()
            .map(|b| (b.kind, b.start_ts - DAY_START, b.end_ts - DAY_START))
            .collect()
    }

    #[test]
    fn nearby_sessions_merge_into_one_block_with_per_app_totals() {
        let day = one_day(
            &[span(1, 0, 600), span(2, 660, 900), span(1, 900, 1200)],
            &[],
        );
        assert_eq!(shape(&day), vec![(BlockKind::Active, 0, 1200)]);
        let block = &day.blocks[0];
        assert_eq!(block.sec, 1140);
        assert_eq!(block.apps[0], app(1, "Code", 900));
        assert_eq!(block.apps[1], app(2, "Chrome", 240));
        assert_eq!(day.active_sec, 1140);
    }

    #[test]
    fn long_gaps_start_a_new_block() {
        let day = one_day(&[span(1, 0, 600), span(1, 1000, 1200)], &[]);
        assert_eq!(
            shape(&day),
            vec![(BlockKind::Active, 0, 600), (BlockKind::Active, 1000, 1200)]
        );
    }

    #[test]
    fn idle_periods_are_their_own_blocks_and_split_active_ones() {
        let day = one_day(
            &[span(1, 0, 600), span(1, 1200, 1500)],
            &[span(1, 600, 1200)],
        );
        assert_eq!(
            shape(&day),
            vec![
                (BlockKind::Active, 0, 600),
                (BlockKind::Idle, 600, 1200),
                (BlockKind::Active, 1200, 1500)
            ]
        );
        assert_eq!(day.idle_sec, 600);
        assert_eq!(day.blocks[1].apps[0].name, "Code");
    }

    #[test]
    fn rows_crossing_the_day_edges_are_clipped() {
        let day = one_day(&[span(1, -300, 300), span(2, 86_100, 86_700)], &[]);
        assert_eq!(
            shape(&day),
            vec![
                (BlockKind::Active, 0, 300),
                (BlockKind::Active, 86_100, 86_400)
            ]
        );
        assert_eq!(day.active_sec, 600);
    }

    #[test]
    fn blocks_list_the_top_three_apps_and_count_the_rest() {
        let day = one_day(
            &[
                span(1, 0, 400),
                span(2, 400, 700),
                span(3, 700, 900),
                span(4, 900, 1000),
            ],
            &[],
        );
        let block = &day.blocks[0];
        assert_eq!(
            block.apps.iter().map(|a| a.app_id).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(block.more_apps, 1);
        assert_eq!(block.sec, 1000);
    }

    #[test]
    fn totals_without_blocks_for_long_ranges() {
        let days = build_days(
            &[window()],
            &[span(1, 0, 600)],
            &[span(1, 600, 900)],
            &names(),
            false,
        );
        assert_eq!((days[0].active_sec, days[0].idle_sec), (600, 300));
        assert!(days[0].blocks.is_empty());
        assert_eq!(days[0].day, "2026-12-07");
    }
}
