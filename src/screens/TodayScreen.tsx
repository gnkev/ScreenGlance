import { motion } from "motion/react";
import { useMemo, useState } from "react";
import { AnimatedValue } from "../components/AnimatedValue";
import { AppRow } from "../components/AppRow";
import { Card } from "../components/Card";
import { LimitBar } from "../components/LimitBar";
import { CategoryRing } from "../components/charts/CategoryRing";
import { type Bar, StackedBars } from "../components/charts/StackedBars";
import { DayStrip, HourAxis } from "../components/timeline/DayStrip";
import { Tooltip } from "../components/timeline/Tooltip";
import { useTooltip } from "../components/timeline/useTooltip";
import { api } from "../lib/api";
import { CATEGORIES, CATEGORY_COLORS } from "../lib/categories";
import { rangeTitle } from "../lib/dates";
import { formatClock, formatDuration, formatHour } from "../lib/format";
import { appliesOn, limitSec, remainingText, useAppLimit } from "../lib/limits";
import { selectApp, selectUsage, useLive } from "../lib/liveUsage";
import { stagger } from "../lib/motion";
import { useNavigation } from "../lib/navigation";
import { usePolling } from "../lib/usePolling";
import type { Category, CategorySec, HourBucket } from "../types/api";
import styles from "./Screen.module.css";
import today from "./TodayScreen.module.css";

const TOP_APPS = 8;

export function TodayScreen() {
  const day = useLive((s) => s.day);
  const foreground = useLive((s) => s.foreground);

  return (
    <div className={styles.stack}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>Today</h1>
          <p className={styles.subtitle}>
            {day ? rangeTitle("day", { from: day, to: day }) : "…"}
            {foreground && <> · Using {foreground.name}</>}
          </p>
        </div>
      </header>
      <div className={styles.columns}>
        <TotalCard />
        <TopAppsCard />
      </div>
      {day && <HourlyCard day={day} />}
      {day && <SessionsCard day={day} />}
    </div>
  );
}

/** The big ring: today's total, split by category. */
function TotalCard() {
  const usage = useLive((s) => s.usage);
  const apps = useLive((s) => s.apps);
  const totals = useLive((s) => s.totals);
  const pcOnSec = useLive((s) => s.pcOnSec);

  const categories = useMemo(() => {
    const sums = new Map<Category, number>();
    for (const [id, u] of usage) {
      const category = apps.get(id)?.category ?? "Other";
      sums.set(category, (sums.get(category) ?? 0) + u.activeSec);
    }
    return CATEGORIES.filter((c) => (sums.get(c) ?? 0) > 0).map((c): CategorySec => ({
      category: c,
      sec: sums.get(c) ?? 0,
    }));
  }, [usage, apps]);
  const legend = [...categories].sort((a, b) => b.sec - a.sec);

  return (
    <Card title="Screen time">
      <CategoryRing categories={categories}>
        <AnimatedValue value={totals.activeSec} className={today.total} />
        <span className={today.totalNote}>
          {totals.idleSec > 0 && (
            <span className={today.idle}>{formatDuration(totals.idleSec)} idle · </span>
          )}
          {totals.launches} {totals.launches === 1 ? "launch" : "launches"}
        </span>
      </CategoryRing>
      <ul className={today.legend}>
        {legend.map((c) => (
          <motion.li key={c.category} layout="position">
            <i style={{ background: CATEGORY_COLORS[c.category] }} />
            <span>{c.category}</span>
            <strong>{formatDuration(c.sec)}</strong>
          </motion.li>
        ))}
      </ul>
      <p
        className={today.pcOn}
        title="Counted separately: app times aren’t taken from it. Sleep, shut-down and paused time don’t count."
      >
        <span>PC on today</span>
        <strong>{formatDuration(pcOnSec)}</strong>
        <small>includes idle and locked time</small>
      </p>
    </Card>
  );
}

function TopAppsCard() {
  const order = useLive((s) => s.order);
  const loaded = useLive((s) => s.day !== null);
  const [showAll, setShowAll] = useState(false);
  const visible = showAll ? order : order.slice(0, TOP_APPS);

  return (
    <Card title="Top apps" aside={order.length > 0 && `${order.length} used today`}>
      {!loaded ? (
        <p className={styles.muted}>Loading…</p>
      ) : order.length === 0 ? (
        <p className={styles.muted}>
          Nothing yet today. Use an app for a bit and it shows up here.
        </p>
      ) : (
        <ul className={styles.list}>
          {visible.map((id, i) => (
            <motion.li
              key={id}
              layout="position"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0, transition: { delay: stagger(i) } }}
            >
              <LiveAppRow appId={id} />
            </motion.li>
          ))}
        </ul>
      )}
      {order.length > TOP_APPS && (
        <div className={today.moreRow}>
          <button className={styles.more} onClick={() => setShowAll(!showAll)}>
            {showAll ? "Show fewer" : `Show all ${order.length}`}
          </button>
        </div>
      )}
    </Card>
  );
}

/** A row that re-renders only when this app's own numbers change. */
function LiveAppRow({ appId }: { appId: number }) {
  const app = useLive(selectApp(appId));
  const usage = useLive(selectUsage(appId));
  const topSec = useLive((s) =>
    s.order[0] === undefined ? 0 : (s.usage.get(s.order[0])?.activeSec ?? 0),
  );
  const limit = useAppLimit(appId);
  const day = useLive((s) => s.day);
  const { navigate } = useNavigation();
  if (!app) return null;
  const launches = `${usage.launches} ${usage.launches === 1 ? "launch" : "launches"}`;
  // With a limit on today, the bar shows the limit instead of the share.
  const limited = limit && appliesOn(limit, day) ? limitSec(limit) : null;
  return (
    <AppRow
      app={app}
      value={<AnimatedValue value={usage.activeSec} />}
      detail={limited ? remainingText(usage.activeSec, limited) : launches}
      share={topSec > 0 ? usage.activeSec / topSec : 0}
      bar={limited ? <LimitBar usedSec={usage.activeSec} limitSec={limited} /> : undefined}
      onClick={() => navigate({ name: "app", appId })}
    />
  );
}

function HourlyCard({ day }: { day: string }) {
  // "Now" is taken when the data arrives, so the highlighted hour matches it.
  const data = usePolling(
    async () => ({ hours: await api.getHourlyTimeline(day), nowTs: Date.now() / 1000 }),
    [day],
  ).data;
  const { bind, state, nodeRef } = useTooltip();
  const hours = data?.hours;
  const nowTs = data?.nowTs ?? 0;

  const bars: Bar[] = (hours ?? []).map((hour, i) => ({
    key: String(hour.startTs),
    label: i % 3 === 0 ? formatHour(hour.startTs) : "",
    highlight: nowTs >= hour.startTs && nowTs < hour.endTs,
    segments: [
      ...CATEGORIES.map((category) => ({
        key: category,
        value: hour.categories.find((c) => c.category === category)?.sec ?? 0,
        color: CATEGORY_COLORS[category],
      })),
      { key: "idle", value: hour.idleSec, color: "var(--idle)" },
    ],
    tooltip: hourTooltip(hour),
  }));

  return (
    <Card title="Hour by hour" aside={<CategoryKey />}>
      {hours ? (
        <StackedBars bars={bars} scaleMin={1800} formatValue={formatDuration} bind={bind} />
      ) : (
        <div className={today.placeholder} />
      )}
      <Tooltip state={state} nodeRef={nodeRef} />
    </Card>
  );
}

function hourTooltip(hour: HourBucket) {
  return {
    kind: "active" as const,
    title: `${formatClock(hour.startTs)} – ${formatClock(hour.endTs)}`,
    subtitle:
      hour.activeSec + hour.idleSec === 0
        ? "Nothing tracked"
        : `${formatDuration(hour.activeSec)} active` +
          (hour.idleSec > 0 ? ` · ${formatDuration(hour.idleSec)} idle` : ""),
    lines: hour.categories.map((c) => ({
      text: `${c.category} · ${formatDuration(c.sec)}`,
      color: CATEGORY_COLORS[c.category],
    })),
  };
}

function CategoryKey() {
  return (
    <span className={today.key}>
      <i style={{ background: "var(--idle)" }} /> Idle
    </span>
  );
}

/** Today's sessions as a strip, with idle periods in orange. */
function SessionsCard({ day }: { day: string }) {
  const data = usePolling(
    async () => ({ days: await api.getTimeline(day, day, true), nowTs: Date.now() / 1000 }),
    [day],
  ).data;
  const { bind, state, nodeRef } = useTooltip();
  const first = data?.days[0];
  return (
    <Card title="Sessions">
      {first ? (
        <>
          <DayStrip day={first} size="large" nowTs={data.nowTs} bind={bind} />
          <HourAxis startTs={first.startTs} endTs={first.endTs} />
        </>
      ) : (
        <div className={today.placeholder} />
      )}
      <Tooltip state={state} nodeRef={nodeRef} />
    </Card>
  );
}
