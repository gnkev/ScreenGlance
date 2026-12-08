import { motion } from "motion/react";
import { useState } from "react";
import { AppRow } from "../components/AppRow";
import { Card } from "../components/Card";
import { type Bar, StackedBars } from "../components/charts/StackedBars";
import { Timeline } from "../components/timeline/Timeline";
import { Tooltip } from "../components/timeline/Tooltip";
import { useTooltip } from "../components/timeline/useTooltip";
import { api } from "../lib/api";
import { CATEGORIES, CATEGORY_COLORS } from "../lib/categories";
import { addDays, dayLabel, rangeFor, rangeTitle } from "../lib/dates";
import { formatDuration } from "../lib/format";
import { useLive } from "../lib/liveUsage";
import { stagger } from "../lib/motion";
import { useNavigation } from "../lib/navigation";
import { usePolling } from "../lib/usePolling";
import type { DaySummary, RangeSummary } from "../types/api";
import styles from "./Screen.module.css";
import { Stat } from "./Stat";
import week from "./WeekScreen.module.css";

const TOP_APPS = 8;

export function WeekScreen() {
  const today = useLive((s) => s.day);
  // null = the current week, so the view follows the calendar.
  const [anchor, setAnchor] = useState<string | null>(null);
  const current = anchor ?? today;

  return (
    <div className={styles.stack}>
      {current && today ? (
        <WeekView
          anchor={current}
          today={today}
          onAnchor={(next) => setAnchor(rangeFor("week", next).from > today ? null : next)}
          isCurrent={anchor === null}
          onToday={() => setAnchor(null)}
        />
      ) : (
        <p className={styles.muted}>Loading…</p>
      )}
      <section>
        <h2 className={week.historyTitle}>History</h2>
        <Timeline today={today} ranges={["week", "month", "year"]} initialRange="month" />
      </section>
    </div>
  );
}

interface ViewProps {
  anchor: string;
  today: string;
  isCurrent: boolean;
  onAnchor: (anchor: string) => void;
  onToday: () => void;
}

function WeekView({ anchor, today, isCurrent, onAnchor, onToday }: ViewProps) {
  const { from, to } = rangeFor("week", anchor);
  const previous = rangeFor("week", addDays(from, -7));
  const includesToday = from <= today && today <= to;
  const { data, error } = usePolling(
    () =>
      Promise.all([api.getRangeSummary(from, to), api.getRangeSummary(previous.from, previous.to)]),
    [from, to],
    includesToday,
  );
  const { bind, state, nodeRef } = useTooltip();
  const { navigate } = useNavigation();

  const [summary, last] = data ?? [null, null];
  const elapsed = summary ? summary.days.filter((d) => d.day <= today).length : 0;
  const comparison = summary && last ? compare(summary, last, elapsed) : null;

  const bars: Bar[] = (summary?.days ?? []).map((day, i) => ({
    key: day.day,
    label: dayLabel(day.day),
    highlight: day.day === today,
    segments: CATEGORIES.map((category) => ({
      key: category,
      value: day.categories.find((c) => c.category === category)?.sec ?? 0,
      color: CATEGORY_COLORS[category],
    })),
    tooltip: dayTooltip(day, summary?.pcOn[i] ?? null),
  }));
  const topSec = summary?.apps[0]?.activeSec ?? 0;
  const categoryTotal = summary?.categories.reduce((sum, c) => sum + c.sec, 0) ?? 0;
  const categories = [...(summary?.categories ?? [])].sort((a, b) => b.sec - a.sec);

  return (
    <>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>{isCurrent ? "This week" : "Week"}</h1>
          <p className={styles.subtitle}>{rangeTitle("week", { from, to })}</p>
        </div>
        <div className={styles.nav}>
          {!isCurrent && (
            <button className={styles.pillButton} onClick={onToday}>
              This week
            </button>
          )}
          <button
            className={styles.navButton}
            onClick={() => onAnchor(addDays(from, -7))}
            aria-label="Previous week"
          >
            ‹
          </button>
          <button
            className={styles.navButton}
            onClick={() => onAnchor(addDays(from, 7))}
            disabled={includesToday}
            aria-label="Next week"
          >
            ›
          </button>
        </div>
      </header>

      {error && <p className={styles.muted}>Couldn’t load this week: {error}</p>}

      <div className={styles.stats}>
        <Stat label="Screen time" value={summary?.totalActiveSec ?? 0} />
        <Stat
          label="Daily average"
          value={elapsed > 0 && summary ? summary.totalActiveSec / elapsed : 0}
          note={elapsed > 0 ? `over ${elapsed} ${elapsed === 1 ? "day" : "days"}` : undefined}
        />
        <div className={styles.stat}>
          <span className={styles.statLabel}>Compared with last week</span>
          <span className={styles.statValue}>
            {comparison ? (
              <span className={comparison.delta > 0 ? styles.up : styles.down}>
                {comparison.delta > 0 ? "▲ " : comparison.delta < 0 ? "▼ " : ""}
                {formatDuration(Math.abs(comparison.delta))}
              </span>
            ) : (
              "–"
            )}
          </span>
          <span className={styles.statNote}>
            {comparison
              ? `${comparison.delta > 0 ? "more" : "less"} than ${
                  isCurrent ? "last week by this day" : "the week before"
                }`
              : " "}
          </span>
        </div>
        <Stat label="Launches" value={summary?.totalLaunches ?? 0} kind="count" />
        <Stat
          label="PC on"
          value={summary?.totalPcOnSec ?? 0}
          note="idle and locked time included"
        />
      </div>

      <Card title="Day by day">
        {summary ? (
          <StackedBars bars={bars} scaleMin={3600} formatValue={formatDuration} bind={bind} />
        ) : (
          <div className={week.placeholder} />
        )}
        <Tooltip state={state} nodeRef={nodeRef} />
      </Card>

      <div className={styles.columns}>
        <Card title="Categories">
          {categories.length === 0 ? (
            <p className={styles.muted}>Nothing tracked this week.</p>
          ) : (
            <ul className={week.categories}>
              {categories.map((c, i) => (
                <motion.li
                  key={c.category}
                  initial={{ opacity: 0, x: -8 }}
                  animate={{ opacity: 1, x: 0, transition: { delay: stagger(i) } }}
                >
                  <span className={week.categoryName}>
                    <i style={{ background: CATEGORY_COLORS[c.category] }} />
                    {c.category}
                  </span>
                  <strong>{formatDuration(c.sec)}</strong>
                  <span className={week.share}>{Math.round((c.sec / categoryTotal) * 100)}%</span>
                </motion.li>
              ))}
            </ul>
          )}
        </Card>
        <Card title="Top apps">
          {!summary || summary.apps.length === 0 ? (
            <p className={styles.muted}>{summary ? "No apps this week." : "Loading…"}</p>
          ) : (
            <ul className={styles.list}>
              {summary.apps.slice(0, TOP_APPS).map((app, i) => (
                <motion.li
                  key={app.appId}
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0, transition: { delay: stagger(i) } }}
                >
                  <AppRow
                    app={app}
                    value={formatDuration(app.activeSec)}
                    detail={`${app.launches} ${app.launches === 1 ? "launch" : "launches"}`}
                    share={topSec > 0 ? app.activeSec / topSec : 0}
                    onClick={() => navigate({ name: "app", appId: app.appId })}
                  />
                </motion.li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </>
  );
}

/**
 * This week against last week. For the current week only the days so far
 * are compared (Mon–Wed against last Mon–Wed), so a Wednesday isn't
 * measured against a whole week.
 */
function compare(summary: RangeSummary, last: RangeSummary, elapsed: number) {
  const days = Math.min(elapsed, summary.days.length);
  if (days === 0) return null;
  const sum = (list: DaySummary[]) => list.slice(0, days).reduce((s, d) => s + d.activeSec, 0);
  const before = sum(last.days);
  if (before === 0) return null;
  return { delta: sum(summary.days) - before };
}

/** `pcOnSec`: how long the PC was on that day; null before it was recorded. */
function dayTooltip(day: DaySummary, pcOnSec: number | null) {
  return {
    kind: "active" as const,
    title: dayLabel(day.day),
    subtitle:
      (day.activeSec === 0
        ? "Nothing tracked"
        : `${formatDuration(day.activeSec)} active` +
          (day.idleSec > 0 ? ` · ${formatDuration(day.idleSec)} idle` : "")) +
      (pcOnSec ? ` · PC on ${formatDuration(pcOnSec)}` : ""),
    lines: [...day.categories]
      .sort((a, b) => b.sec - a.sec)
      .map((c) => ({
        text: `${c.category} · ${formatDuration(c.sec)}`,
        color: CATEGORY_COLORS[c.category],
      })),
  };
}
