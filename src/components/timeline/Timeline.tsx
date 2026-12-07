import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import { type RangeKind, rangeFor, rangeTitle, shiftAnchor } from "../../lib/dates";
import { formatDuration } from "../../lib/format";
import type { TimelineDay } from "../../types/api";
import { DayRows } from "./DayRows";
import { DayStrip, HourAxis } from "./DayStrip";
import styles from "./Timeline.module.css";
import { Tooltip } from "./Tooltip";
import { useTooltip } from "./useTooltip";
import { YearBars } from "./YearBars";

const RANGES: { kind: RangeKind; label: string }[] = [
  { kind: "day", label: "Day" },
  { kind: "week", label: "Week" },
  { kind: "month", label: "Month" },
  { kind: "year", label: "Year" },
];

const REFRESH_MS = 30_000;

interface Loaded {
  key: string;
  days: TimelineDay[];
  nowTs: number;
}

interface Props {
  today: string | null;
  /** Which tabs to offer; all four by default. */
  ranges?: RangeKind[];
  initialRange?: RangeKind;
}

/** Usage over a day, week, month or year, with idle time in orange. */
export function Timeline({ today, ranges, initialRange = "day" }: Props) {
  const [range, setRange] = useState<RangeKind>(initialRange);
  const tabs = ranges ? RANGES.filter((r) => ranges.includes(r.kind)) : RANGES;
  // null = follow today, so the view rolls over at the day reset time.
  const [anchor, setAnchor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { bind, state: tooltip, nodeRef } = useTooltip();

  const current = anchor ?? today;
  const span = current ? rangeFor(range, current) : null;
  const from = span?.from ?? null;
  const to = span?.to ?? null;
  const key = `${range}|${from}|${to}`;
  // Ranges that include today refresh while you watch.
  const live = Boolean(today && from && to && from <= today && today <= to);

  useEffect(() => {
    if (!from || !to) return;
    let cancelled = false;
    const load = () => {
      api
        .getTimeline(from, to, range !== "year")
        .then((days) => {
          if (cancelled) return;
          setLoaded({ key: `${range}|${from}|${to}`, days, nowTs: Date.now() / 1000 });
          setError(null);
        })
        .catch((e: unknown) => {
          if (!cancelled) setError(String(e));
        });
    };
    load();
    const timer = live ? window.setInterval(load, REFRESH_MS) : undefined;
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [from, to, range, live]);

  const data = loaded?.key === key ? loaded : null;
  const nextAnchor = current ? shiftAnchor(range, current, 1) : null;
  const canGoForward = Boolean(today && nextAnchor && rangeFor(range, nextAnchor).from <= today);

  const go = (direction: -1 | 1) => {
    if (!current || !today) return;
    const next = shiftAnchor(range, current, direction);
    const nextSpan = rangeFor(range, next);
    // Landing on the range that contains today: go back to following today.
    setAnchor(nextSpan.from <= today && today <= nextSpan.to ? null : next);
  };

  const totals = data?.days.reduce(
    (sum, day) => ({ active: sum.active + day.activeSec, idle: sum.idle + day.idleSec }),
    { active: 0, idle: 0 },
  );
  const activeDays = data?.days.filter((d) => d.activeSec > 0).length ?? 0;

  return (
    <section className={styles.card}>
      <header className={styles.header}>
        <div className={styles.tabs} role="tablist">
          {tabs.map(({ kind, label }) => (
            <button
              key={kind}
              role="tab"
              aria-selected={kind === range}
              className={styles.tab}
              data-active={kind === range}
              onClick={() => setRange(kind)}
            >
              {kind === range && (
                <motion.span layoutId="range-tab" className={styles.tabHighlight} />
              )}
              <span className={styles.tabLabel}>{label}</span>
            </button>
          ))}
        </div>

        <div className={styles.nav}>
          {anchor && (
            <button className={styles.todayButton} onClick={() => setAnchor(null)}>
              Today
            </button>
          )}
          <button className={styles.navButton} onClick={() => go(-1)} aria-label="Previous">
            ‹
          </button>
          <span className={styles.title}>{span ? rangeTitle(range, span) : "…"}</span>
          <button
            className={styles.navButton}
            onClick={() => go(1)}
            disabled={!canGoForward}
            aria-label="Next"
          >
            ›
          </button>
        </div>
      </header>

      <div className={styles.summary}>
        <span>
          <i className={styles.dot} data-kind="active" />
          Active {totals ? formatDuration(totals.active) : "–"}
        </span>
        <span>
          <i className={styles.dot} data-kind="idle" />
          Idle {totals ? formatDuration(totals.idle) : "–"}
        </span>
        {range !== "day" && totals && activeDays > 0 && (
          <span>{formatDuration(totals.active / activeDays)} a day on average</span>
        )}
      </div>

      {error && <p className={styles.error}>Couldn’t load the timeline: {error}</p>}

      <motion.div key={key} initial={{ opacity: 0 }} animate={{ opacity: data ? 1 : 0.4 }}>
        {!data || !today ? (
          <div className={styles.placeholder} />
        ) : range === "day" ? (
          data.days[0] && (
            <>
              <DayStrip day={data.days[0]} size="large" nowTs={data.nowTs} bind={bind} />
              <HourAxis startTs={data.days[0].startTs} endTs={data.days[0].endTs} />
            </>
          )
        ) : range === "year" ? (
          <YearBars days={data.days} bind={bind} />
        ) : (
          <DayRows
            days={data.days}
            today={today}
            nowTs={data.nowTs}
            compact={range === "month"}
            bind={bind}
          />
        )}
      </motion.div>

      <Tooltip state={tooltip} nodeRef={nodeRef} />
    </section>
  );
}
