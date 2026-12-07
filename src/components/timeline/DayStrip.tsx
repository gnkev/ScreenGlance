import { formatClock, formatDuration, formatHour } from "../../lib/format";
import type { TimelineBlock, TimelineDay } from "../../types/api";
import styles from "./Timeline.module.css";
import type { TooltipBinder, TooltipContent, TooltipLine } from "./useTooltip";

interface StripProps {
  day: TimelineDay;
  size: "large" | "small";
  /** Unix seconds; draws a "now" marker if it falls inside the day. */
  nowTs: number;
  bind: TooltipBinder;
}

/** One day as a horizontal strip: purple blocks of activity, orange idle periods. */
export function DayStrip({ day, size, nowTs, bind }: StripProps) {
  const length = day.endTs - day.startTs;
  const percent = (seconds: number) => `${(seconds / length) * 100}%`;
  return (
    <div className={styles.strip} data-size={size}>
      {day.blocks.map((block) => (
        <div
          key={`${block.kind}-${block.startTs}`}
          className={styles.block}
          data-kind={block.kind}
          style={{
            left: percent(block.startTs - day.startTs),
            width: percent(block.endTs - block.startTs),
          }}
          {...bind(blockTooltip(block))}
        />
      ))}
      {nowTs >= day.startTs && nowTs < day.endTs && (
        <div className={styles.now} style={{ left: percent(nowTs - day.startTs) }} />
      )}
    </div>
  );
}

function blockTooltip(block: TimelineBlock): TooltipContent {
  const subtitle = `${formatClock(block.startTs)} – ${formatClock(block.endTs)}`;
  if (block.kind === "idle") {
    const app = block.apps[0];
    return {
      kind: "idle",
      title: `Idle · ${formatDuration(block.sec)}`,
      subtitle,
      lines: app ? [{ text: `No input while ${app.name} was open`, app }] : [],
    };
  }
  const lines: TooltipLine[] = block.apps.map((app) => ({
    text: `${app.name} · ${formatDuration(app.sec)}`,
    app,
  }));
  if (block.moreApps > 0) lines.push({ text: `+ ${block.moreApps} more` });
  return { kind: "active", title: `Active · ${formatDuration(block.sec)}`, subtitle, lines };
}

/** Hour labels every 3 hours under a strip. */
export function HourAxis({ startTs, endTs }: { startTs: number; endTs: number }) {
  const step = 3 * 3600;
  const ticks: number[] = [];
  for (let ts = startTs; ts <= endTs; ts += step) ticks.push(ts);
  return (
    <div className={styles.axis}>
      {ticks.map((ts, i) => (
        <span
          key={ts}
          className={styles.tick}
          data-edge={i === 0 ? "start" : ts + step > endTs ? "end" : undefined}
          style={{ left: `${((ts - startTs) / (endTs - startTs)) * 100}%` }}
        >
          {formatHour(ts)}
        </span>
      ))}
    </div>
  );
}
