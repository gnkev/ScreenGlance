import { motion } from "motion/react";
import type { ReactNode } from "react";
import { CATEGORY_COLORS } from "../../lib/categories";
import type { CategorySec } from "../../types/api";
import styles from "./CategoryRing.module.css";

const RADIUS = 80;
const STROKE = 22;
/** Gap between segments, in percent of the circle. */
const GAP = 1.2;

interface Props {
  categories: CategorySec[];
  children: ReactNode;
}

/**
 * A donut showing how time splits across categories, with any content
 * (usually the total) in the middle. Segments glide to new sizes live.
 */
export function CategoryRing({ categories, children }: Props) {
  const total = categories.reduce((sum, c) => sum + c.sec, 0);
  const visible = categories.filter((c) => c.sec > 0);
  const gap = visible.length > 1 ? GAP : 0;
  let offset = 0;

  return (
    <div className={styles.ring}>
      <svg viewBox="0 0 200 200" className={styles.svg} aria-hidden>
        <circle className={styles.track} cx="100" cy="100" r={RADIUS} strokeWidth={STROKE} />
        {total > 0 &&
          visible.map((c) => {
            const length = (c.sec / total) * 100;
            const drawn = Math.max(length - gap, 0.01);
            const start = offset;
            offset += length;
            return (
              <motion.circle
                key={c.category}
                cx="100"
                cy="100"
                r={RADIUS}
                fill="none"
                stroke={CATEGORY_COLORS[c.category]}
                strokeWidth={STROKE}
                strokeLinecap="butt"
                // pathLength=100 lets the dash values below be percentages.
                pathLength={100}
                initial={{ strokeDasharray: `0 100`, strokeDashoffset: -start }}
                animate={{ strokeDasharray: `${drawn} ${100 - drawn}`, strokeDashoffset: -start }}
              />
            );
          })}
      </svg>
      <div className={styles.center}>{children}</div>
    </div>
  );
}
