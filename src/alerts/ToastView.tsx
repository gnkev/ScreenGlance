import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { LimitIcon } from "../components/LimitIcon";
import { formatDuration } from "../lib/format";
import styles from "./Alerts.module.css";
import { closeWindow, subject, timeLeft, useAlert } from "./useAlert";

const SHOW_MS = 8000;

/** The 90% heads-up in the corner. Goes away by itself, or when clicked. */
export function ToastView() {
  const alert = useAlert();
  const [open, setOpen] = useState(true);

  useEffect(() => {
    if (!alert) return;
    // A newer alert restarts the timer.
    const timer = window.setTimeout(() => setOpen(false), SHOW_MS);
    return () => window.clearTimeout(timer);
  }, [alert]);

  return (
    <div className={styles.stage}>
      <AnimatePresence onExitComplete={closeWindow}>
        {alert && open && (
          <motion.div
            key="toast"
            className={styles.toast}
            role="status"
            initial={{ opacity: 0, y: 28, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 28, transition: { duration: 0.2 } }}
            onClick={() => setOpen(false)}
          >
            <LimitIcon limit={alert} size={44} />
            <div className={styles.toastText}>
              <strong>
                {timeLeft(alert)} of {subject(alert)} left
              </strong>
              <span>
                {formatDuration(alert.usedSec)} of your {formatDuration(alert.limitSec)} used
              </span>
            </div>
            <button className={styles.close} aria-label="Dismiss">
              ×
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
