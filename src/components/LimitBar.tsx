import { motion } from "motion/react";
import { formatDuration } from "../lib/format";
import styles from "./LimitBar.module.css";

/** Green below 70%, amber from 70%, coral from 90% (SPEC §9). */
function level(ratio: number) {
  if (ratio >= 0.9) return "danger";
  if (ratio >= 0.7) return "warn";
  return "ok";
}

/** How much of a limit is used, filling live. */
export function LimitBar({
  usedSec,
  limitSec,
  size = "normal",
}: {
  usedSec: number;
  limitSec: number;
  size?: "normal" | "large";
}) {
  const ratio = limitSec > 0 ? usedSec / limitSec : 0;
  return (
    <span
      className={styles.track}
      data-size={size}
      role="meter"
      aria-valuemin={0}
      aria-valuemax={limitSec}
      aria-valuenow={Math.min(usedSec, limitSec)}
      aria-valuetext={`${formatDuration(usedSec)} of ${formatDuration(limitSec)}`}
    >
      <motion.span
        className={styles.fill}
        data-level={level(ratio)}
        initial={{ width: 0 }}
        animate={{ width: `${Math.min(ratio, 1) * 100}%` }}
      />
    </span>
  );
}
