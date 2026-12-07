import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { formatDuration } from "../lib/format";
import type { DebugTodayTotals } from "../types/api";
import { AppEditor } from "./AppEditor";
import { AppIcon } from "./AppIcon";
import { CategoryChip } from "./CategoryChip";
import styles from "./TodayApps.module.css";

interface Props {
  totals: DebugTodayTotals | null;
  /** Called after an app was renamed or recategorized. */
  onChanged: () => void;
}

/** Today's totals per app, with a quick rename/category editor per row. */
export function TodayApps({ totals, onChanged }: Props) {
  const [editing, setEditing] = useState<number | null>(null);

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
            <span />
          </li>
          {totals.apps.map((app, i) => (
            <motion.li
              key={app.appId}
              layout="position"
              className={styles.item}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0, transition: { delay: Math.min(i, 10) * 0.04 } }}
            >
              <div className={styles.row}>
                <span className={styles.app}>
                  <AppIcon app={app} size={36} />
                  <span className={styles.name}>
                    <strong>{app.name}</strong>
                    <span className={styles.meta}>
                      <CategoryChip category={app.category} />
                      <small title={app.exePath}>{app.exePath}</small>
                    </span>
                  </span>
                </span>
                <span>{formatDuration(app.activeSec)}</span>
                <span className={app.idleSec > 0 ? styles.idle : styles.muted}>
                  {app.idleSec > 0 ? formatDuration(app.idleSec) : "–"}
                </span>
                <span>{app.launches}</span>
                <button
                  type="button"
                  className={styles.edit}
                  aria-label={`Edit ${app.name}`}
                  aria-expanded={editing === app.appId}
                  onClick={() => setEditing(editing === app.appId ? null : app.appId)}
                >
                  <PencilIcon />
                </button>
              </div>
              <AnimatePresence initial={false}>
                {editing === app.appId && (
                  <AppEditor
                    key="editor"
                    app={app}
                    onDone={(saved) => {
                      setEditing(null);
                      if (saved) onChanged();
                    }}
                  />
                )}
              </AnimatePresence>
            </motion.li>
          ))}
        </ul>
      )}
    </section>
  );
}

function PencilIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden>
      <path
        d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16v4Z M13.5 6.5l4 4"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
