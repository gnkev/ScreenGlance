import { AnimatedValue } from "../components/AnimatedValue";
import styles from "./Screen.module.css";

/** A stat tile: label, a counting-up value and an optional note below. */
export function Stat({
  label,
  value,
  note,
  kind = "duration",
}: {
  label: string;
  value: number;
  note?: string;
  kind?: "duration" | "count";
}) {
  return (
    <div className={styles.stat}>
      <span className={styles.statLabel}>{label}</span>
      <AnimatedValue value={value} kind={kind} className={styles.statValue} />
      {note && <span className={styles.statNote}>{note}</span>}
    </div>
  );
}
