import { motion } from "motion/react";
import { stagger } from "../../lib/motion";
import type { TooltipBinder, TooltipContent } from "../timeline/useTooltip";
import styles from "./StackedBars.module.css";

export interface BarSegment {
  key: string;
  value: number;
  color: string;
}

export interface Bar {
  key: string;
  /** Label under the bar; empty to skip (e.g. every other hour). */
  label?: string;
  /** Bottom to top. */
  segments: BarSegment[];
  /** Draws attention to the bar, e.g. today or the current hour. */
  highlight?: boolean;
  tooltip?: TooltipContent;
}

interface Props {
  bars: Bar[];
  /** The value a full-height bar stands for; at least the tallest bar. */
  scaleMin: number;
  /** Labels the guide lines, e.g. a duration formatter. */
  formatValue: (value: number) => string;
  bind: TooltipBinder;
  height?: number;
}

/** Vertical bars made of coloured segments, growing in with a spring. */
export function StackedBars({ bars, scaleMin, formatValue, bind, height = 180 }: Props) {
  const tallest = Math.max(0, ...bars.map((b) => b.segments.reduce((sum, s) => sum + s.value, 0)));
  const max = Math.max(scaleMin, tallest);

  return (
    <div className={styles.chart}>
      <div className={styles.plot} style={{ height }}>
        {[1, 0.5].map((f) => (
          <div key={f} className={styles.guide} style={{ bottom: `${f * 100}%` }}>
            <span>{formatValue(max * f)}</span>
          </div>
        ))}
        <div className={styles.bars}>
          {bars.map((bar, i) => (
            <div
              key={bar.key}
              className={styles.column}
              data-highlight={bar.highlight}
              {...(bar.tooltip ? bind(bar.tooltip) : {})}
            >
              <div className={styles.stack}>
                {bar.segments
                  .filter((s) => s.value > 0)
                  .map((segment) => (
                    <motion.div
                      key={segment.key}
                      className={styles.segment}
                      style={{ background: segment.color }}
                      initial={{ height: 0 }}
                      animate={{
                        height: `${(segment.value / max) * 100}%`,
                        transition: { delay: stagger(i) / 2 },
                      }}
                    />
                  ))}
              </div>
            </div>
          ))}
        </div>
      </div>
      <div className={styles.labels}>
        {bars.map((bar) => (
          <span key={bar.key} data-highlight={bar.highlight}>
            {bar.label}
          </span>
        ))}
      </div>
    </div>
  );
}
