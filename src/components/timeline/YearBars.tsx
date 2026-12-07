import { motion } from "motion/react";
import { monthLabel } from "../../lib/dates";
import { formatDuration } from "../../lib/format";
import type { TimelineDay } from "../../types/api";
import styles from "./Timeline.module.css";
import type { TooltipBinder } from "./useTooltip";

interface MonthTotal {
  month: string; // "2026-03"
  activeSec: number;
  idleSec: number;
  activeDays: number;
}

function byMonth(days: TimelineDay[]): MonthTotal[] {
  const months = new Map<string, MonthTotal>();
  for (const day of days) {
    const month = day.day.slice(0, 7);
    const total = months.get(month) ?? { month, activeSec: 0, idleSec: 0, activeDays: 0 };
    total.activeSec += day.activeSec;
    total.idleSec += day.idleSec;
    if (day.activeSec > 0) total.activeDays += 1;
    months.set(month, total);
  }
  return [...months.values()];
}

/** Year view: one bar per month, active (purple) then idle (orange). */
export function YearBars({ days, bind }: { days: TimelineDay[]; bind: TooltipBinder }) {
  const months = byMonth(days);
  const max = Math.max(1, ...months.map((m) => m.activeSec + m.idleSec));
  return (
    <div className={styles.rows}>
      {months.map((m, i) => {
        const name = monthLabel(m.month, "long");
        const average = m.activeDays > 0 ? m.activeSec / m.activeDays : 0;
        const grow = { delay: Math.min(i, 12) * 0.04 };
        return (
          <div key={m.month} className={styles.row}>
            <span className={styles.rowLabel}>{monthLabel(m.month, "short")}</span>
            <div className={styles.bar}>
              <motion.div
                className={styles.barSegment}
                data-kind="active"
                initial={{ width: 0 }}
                animate={{ width: `${(m.activeSec / max) * 100}%`, transition: grow }}
                {...bind({
                  kind: "active",
                  title: `Active · ${formatDuration(m.activeSec)}`,
                  subtitle: name,
                  lines:
                    average > 0 ? [{ text: `${formatDuration(average)} a day on average` }] : [],
                })}
              />
              <motion.div
                className={styles.barSegment}
                data-kind="idle"
                initial={{ width: 0 }}
                animate={{ width: `${(m.idleSec / max) * 100}%`, transition: grow }}
                {...bind({
                  kind: "idle",
                  title: `Idle · ${formatDuration(m.idleSec)}`,
                  subtitle: name,
                  lines: [{ text: "Apps open with no keyboard or mouse input" }],
                })}
              />
            </div>
            <span className={styles.rowTotal}>
              {m.activeSec > 0 && formatDuration(m.activeSec)}
              {m.idleSec > 0 && (
                <span className={styles.idleText}> +{formatDuration(m.idleSec)} idle</span>
              )}
            </span>
          </div>
        );
      })}
    </div>
  );
}
