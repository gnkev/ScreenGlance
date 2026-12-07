import { AppEditForm } from "../components/AppEditForm";
import { AppIcon } from "../components/AppIcon";
import { Card } from "../components/Card";
import { LimitBar } from "../components/LimitBar";
import { LimitEditor } from "../components/LimitEditor";
import { CategoryChip } from "../components/CategoryChip";
import { type Bar, StackedBars } from "../components/charts/StackedBars";
import { Tooltip } from "../components/timeline/Tooltip";
import { useTooltip } from "../components/timeline/useTooltip";
import { api } from "../lib/api";
import { CATEGORY_COLORS } from "../lib/categories";
import { addDays, dayLabel } from "../lib/dates";
import { formatDuration } from "../lib/format";
import { appliesOn, limitSec, remainingText, useAppLimit } from "../lib/limits";
import { reload as reloadToday, selectUsage, upsertApp, useLive } from "../lib/liveUsage";
import { useNavigation } from "../lib/navigation";
import { usePolling } from "../lib/usePolling";
import type { AppDetail, AppInfo, DaySummary } from "../types/api";
import detail from "./AppDetailScreen.module.css";
import styles from "./Screen.module.css";
import { Stat } from "./Stat";

/** Days of history shown. */
const DAYS = 30;

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

export function AppDetailScreen({ appId }: { appId: number }) {
  const today = useLive((s) => s.day);
  const todayUsage = useLive(selectUsage(appId));
  const { back } = useNavigation();
  const from = today ? addDays(today, -(DAYS - 1)) : null;
  const { data, error, reload } = usePolling(
    () => (today && from ? api.getAppDetail(appId, from, today) : Promise.resolve(null)),
    [appId, today, from],
  );

  if (error) return <p className={styles.muted}>Couldn’t load this app: {error}</p>;
  if (!data || !today) return <p className={styles.muted}>Loading…</p>;
  const { app } = data;

  const daysUsed = data.days.filter((d) => d.activeSec > 0).length;
  const lastWeek = data.days.slice(-7).reduce((sum, d) => sum + d.activeSec, 0);

  const onSaved = () => {
    // Refresh this page, the shared app info and today's totals (hiding
    // an app removes it from them).
    reload();
    void api.listApps().then((list) => {
      const updated = list.find((a) => a.appId === appId);
      if (updated) upsertApp(updated);
    });
    void reloadToday();
  };

  return (
    <div className={styles.stack}>
      <button className={detail.back} onClick={back}>
        ‹ Back
      </button>
      <header className={detail.hero}>
        <AppIcon app={app} size={72} />
        <div className={detail.heroText}>
          <h1 className={styles.title}>{app.name}</h1>
          <div className={detail.meta}>
            <CategoryChip category={app.category} />
            {app.hidden && <span className={detail.hidden}>Hidden</span>}
            <span>First seen {dateFormat.format(new Date(data.firstSeenTs * 1000))}</span>
          </div>
          <small className={detail.path} title={app.exePath}>
            {app.exePath}
          </small>
        </div>
      </header>

      <div className={styles.stats}>
        <Stat label="Today" value={todayUsage.activeSec} />
        <Stat label="Last 7 days" value={lastWeek} />
        <Stat
          label="Daily average"
          value={daysUsed > 0 ? data.totalActiveSec / daysUsed : 0}
          note={`on ${daysUsed} of the last ${DAYS} days`}
        />
        <Stat
          label="Launches"
          value={data.totalLaunches}
          kind="count"
          note={`in the last ${DAYS} days`}
        />
      </div>

      <HistoryCard data={data} today={today} />

      <div className={detail.columns}>
        <Card title="Settings">
          {/* key: start the form fresh when the saved values change */}
          <AppEditForm
            key={`${app.customName}|${app.category}|${app.hidden}`}
            app={app}
            onSaved={onSaved}
          />
        </Card>
        <LimitCard app={app} usedSec={todayUsage.activeSec} />
      </div>
    </div>
  );
}

/** This app's daily limit: a live bar and the editor (or a form to add one). */
function LimitCard({ app, usedSec }: { app: AppInfo; usedSec: number }) {
  const limit = useAppLimit(app.appId);
  const day = useLive((s) => s.day);
  const total = limit ? limitSec(limit) : 0;
  const today = limit !== undefined && appliesOn(limit, day);
  return (
    <Card title="Daily limit" aside={today && remainingText(usedSec, total)}>
      {limit ? (
        <div className={detail.limitBar}>
          <LimitBar usedSec={today ? usedSec : 0} limitSec={total} size="large" />
          <span className={styles.muted}>
            {today
              ? `${formatDuration(usedSec)} of ${formatDuration(total)} today`
              : "Not on today"}
            {limit.extraMinutes > 0 && ` (${limit.extraMinutes}m added)`}
          </span>
        </div>
      ) : (
        <p className={styles.muted}>
          Give {app.name} a daily budget: a heads-up at 90% and a friendly popup when time’s up.
        </p>
      )}
      {/* key: start fresh when the limit is added, removed or changed elsewhere */}
      <LimitEditor
        key={
          limit
            ? `${limit.id}|${limit.minutes}|${limit.daysMask}|${limit.mode}|${limit.enabled}`
            : "new"
        }
        limit={limit}
        app={app}
      />
    </Card>
  );
}

function HistoryCard({ data, today }: { data: AppDetail; today: string }) {
  const { bind, state, nodeRef } = useTooltip();
  const color = CATEGORY_COLORS[data.app.category];
  const bars = (selector: (d: DaySummary) => Bar["segments"]): Bar[] =>
    data.days.map((day, i) => ({
      key: day.day,
      // Label every 5th day, counting back from today so today is labelled.
      label: (data.days.length - 1 - i) % 5 === 0 ? dayLabel(day.day) : "",
      highlight: day.day === today,
      segments: selector(day),
      tooltip: {
        kind: "active",
        title: dayLabel(day.day),
        subtitle:
          day.activeSec + day.idleSec === 0
            ? "Not used"
            : `${formatDuration(day.activeSec)} active` +
              (day.idleSec > 0 ? ` · ${formatDuration(day.idleSec)} idle` : ""),
        lines: [{ text: `${day.launches} ${day.launches === 1 ? "launch" : "launches"}` }],
      },
    }));

  return (
    <Card title={`Last ${DAYS} days`}>
      <StackedBars
        bars={bars((d) => [
          { key: "active", value: d.activeSec, color },
          { key: "idle", value: d.idleSec, color: "var(--idle)" },
        ])}
        scaleMin={1800}
        formatValue={formatDuration}
        bind={bind}
      />
      <h3 className={detail.subheading}>Launches</h3>
      <StackedBars
        bars={bars((d) => [{ key: "launches", value: d.launches, color: "var(--active)" }])}
        scaleMin={2}
        formatValue={(v) => String(Math.round(v))}
        bind={bind}
        height={70}
      />
      <Tooltip state={state} nodeRef={nodeRef} />
    </Card>
  );
}
