import { AnimatePresence, motion } from "motion/react";
import { formatClock } from "../lib/format";
import type { TrackerStatus } from "../types/api";
import styles from "./StatusPill.module.css";

type Tone = "tracking" | "idle" | "off";

/** `pausedUntil` while paused until resumed (before the disclaimer is accepted). */
const UNTIL_RESUMED = 253_402_300_799;

function describe(status: TrackerStatus): { tone: Tone; text: string } {
  if (status.pausedUntil !== null) {
    if (status.pausedUntil >= UNTIL_RESUMED) return { tone: "off", text: "Paused" };
    return { tone: "off", text: `Paused until ${formatClock(status.pausedUntil)}` };
  }
  if (status.locked) return { tone: "off", text: "Locked" };
  if (status.idle) return { tone: "idle", text: "Idle" };
  if (status.foreground) return { tone: "tracking", text: `Tracking ${status.foreground}` };
  return { tone: "off", text: "Nothing to track" };
}

/** What the tracker is doing right now. */
export function StatusPill({ status }: { status: TrackerStatus }) {
  const { tone, text } = describe(status);
  return (
    <AnimatePresence mode="popLayout" initial={false}>
      <motion.span
        key={text}
        className={styles.pill}
        data-tone={tone}
        title={text}
        initial={{ opacity: 0, scale: 0.85 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0, scale: 0.85 }}
      >
        <span className={styles.dot} />
        <span className={styles.text}>{text}</span>
      </motion.span>
    </AnimatePresence>
  );
}
