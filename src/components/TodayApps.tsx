import { motion } from "motion/react";
import { formatDuration } from "../lib/format";
import type { DebugTodayTotals } from "../types/api";
import styles from "./TodayApps.module.css";

/** Phase 1 debug table: today's totals per app, straight from the database. */
export function TodayApps({ totals }: { totals: DebugTodayTotals | null }) {
  return (
    <section className={styles.card}>
      <header className={styles.header}>
        <h2 className={styles.heading}>Today’s apps</h2>
        {totals && (
          <span className={styles.summary}>
            {formatDuration(totals.totalActiveSec)} active
            {totals.totalIdleSec > 0 && (
              <span className={styles.idle}> · {formatDuration(totals.totalIdleSec)} idle</span>
            )}
          </span>
        )}
      </header>

      {!totals ? (
        <p className={styles.muted}>Loading…</p>
      ) : totals.apps.length === 0 ? (
        <p className={styles.muted}>
          Nothing tracked yet today. Use an app for a bit and it will show up here.
        </p>
      ) : (
        <ul className={styles.table}>
          <li className={styles.headRow}>
            <span>App</span>
            <span>Active</span>
            <span>Idle</span>
            <span>Launches</span>
          </li>
          {totals.apps.map((app, i) => (
            <motion.li
              key={app.appId}
              layout
              className={styles.row}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0, transition: { delay: Math.min(i, 10) * 0.04 } }}
            >
              <span className={styles.name}>
                <strong>{app.name}</strong>
                <small title={app.exePath}>{app.exePath}</small>
              </span>
              <span>{formatDuration(app.activeSec)}</span>
              <span className={app.idleSec > 0 ? styles.idle : styles.muted}>
                {app.idleSec > 0 ? formatDuration(app.idleSec) : "–"}
              </span>
              <span>{app.launches}</span>
            </motion.li>
          ))}
        </ul>
      )}
    </section>
  );
}
