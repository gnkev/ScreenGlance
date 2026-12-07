import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { LimitIcon } from "../components/LimitIcon";
import { api } from "../lib/api";
import { formatDuration } from "../lib/format";
import type { LimitAlert } from "../types/api";
import styles from "./Alerts.module.css";
import { closeWindow, useAlert } from "./useAlert";

function title(alert: LimitAlert): string {
  if (alert.scope === "app") return `Time’s up for ${alert.name ?? "this app"}`;
  if (alert.scope === "category") return `That’s your ${alert.name} time for today`;
  return "That’s your screen time for today";
}

function strictNote(alert: LimitAlert): string | null {
  if (!alert.strict) return null;
  const rule =
    alert.scope === "category"
      ? `${alert.name} apps get minimized if opened, until you add time.`
      : `${alert.name ?? "It"} gets minimized if opened, until you add time.`;
  return alert.blocked ? `It was minimized. ${rule}` : `Strict mode: ${rule}`;
}

/** The 100% popup: add a little time, or call it a day. */
export function LimitPopup() {
  const alert = useAlert();
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const addTime = (minutes: number) => {
    if (!alert) return;
    setBusy(true);
    api
      .snoozeLimit(alert.limitId, minutes)
      .then(() => setOpen(false))
      .catch((e: unknown) => {
        setError(String(e));
        setBusy(false);
      });
  };

  const note = alert && strictNote(alert);
  return (
    <div className={styles.stage}>
      <AnimatePresence onExitComplete={closeWindow}>
        {alert && open && (
          <motion.div
            key="popup"
            className={styles.popup}
            role="alertdialog"
            aria-labelledby="popup-title"
            initial={{ opacity: 0, scale: 0.85 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.9, transition: { duration: 0.15 } }}
          >
            <motion.div
              initial={{ y: -10, rotate: -8 }}
              animate={{ y: 0, rotate: 0 }}
              transition={{ type: "spring", stiffness: 260, damping: 9, delay: 0.1 }}
            >
              <LimitIcon limit={alert} size={64} />
            </motion.div>
            <h1 id="popup-title">{title(alert)}</h1>
            <p>
              You’ve used {formatDuration(alert.usedSec)} of your {formatDuration(alert.limitSec)}{" "}
              limit.
            </p>
            {note && <p className={styles.note}>{note}</p>}
            {error && <p className={styles.error}>{error}</p>}
            <div className={styles.choices}>
              <button className={styles.option} disabled={busy} onClick={() => addTime(5)}>
                5 more minutes
              </button>
              <button className={styles.option} disabled={busy} onClick={() => addTime(30)}>
                Add 30 min
              </button>
              <button className={styles.done} disabled={busy} onClick={() => setOpen(false)}>
                OK, I’m done
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
