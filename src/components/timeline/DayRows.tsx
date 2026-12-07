import { motion } from "motion/react";
import { dayLabel } from "../../lib/dates";
import { formatDuration } from "../../lib/format";
import type { TimelineDay } from "../../types/api";
import { DayStrip, HourAxis } from "./DayStrip";
import styles from "./Timeline.module.css";
import type { TooltipBinder } from "./useTooltip";

interface Props {
  days: TimelineDay[];
  today: string;
  nowTs: number;
  compact: boolean;
  bind: TooltipBinder;
}

/** Week and month views: one strip per day, newest at the bottom. */
export function DayRows({ days, today, nowTs, compact, bind }: Props) {
  const first = days[0];
  return (
    <div className={styles.rows} data-compact={compact}>
      {days.map((day, i) => (
        <motion.div
          key={day.day}
          className={styles.row}
          initial={{ opacity: 0, x: -8 }}
          animate={{ opacity: 1, x: 0, transition: { delay: Math.min(i, 12) * 0.04 } }}
        >
          <span className={styles.rowLabel} data-today={day.day === today}>
            {dayLabel(day.day)}
          </span>
          <DayStrip day={day} size="small" nowTs={nowTs} bind={bind} />
          <span className={styles.rowTotal}>
            {day.day <= today && (
              <>
                {formatDuration(day.activeSec)}
                {day.idleSec > 0 && (
                  <span className={styles.idleText}> +{formatDuration(day.idleSec)} idle</span>
                )}
              </>
            )}
          </span>
        </motion.div>
      ))}
      {first && (
        <div className={styles.row}>
          <span />
          <HourAxis startTs={first.startTs} endTs={first.startTs + 86_400} />
          <span />
        </div>
      )}
    </div>
  );
}
