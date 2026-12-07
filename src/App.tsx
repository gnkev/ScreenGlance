import { useEffect, useState } from "react";
import styles from "./App.module.css";
import { StatusPill } from "./components/StatusPill";
import { Timeline } from "./components/timeline/Timeline";
import { TodayApps } from "./components/TodayApps";
import { api } from "./lib/api";
import type { DebugTodayTotals } from "./types/api";

const REFRESH_MS = 5000;

/** Dev dashboard until Phase 3: tracker status, the usage timeline and today's per-app totals. */
export default function App() {
  const [totals, setTotals] = useState<DebugTodayTotals | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Bumped after an edit to reload right away instead of at the next refresh.
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    let cancelled = false;
    const load = () => {
      api
        .debugTodayTotals()
        .then((result) => {
          if (cancelled) return;
          setTotals(result);
          setError(null);
        })
        .catch((e: unknown) => {
          if (!cancelled) setError(String(e));
        });
    };
    load();
    const timer = window.setInterval(load, REFRESH_MS);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [reloadKey]);

  return (
    <main className={styles.shell}>
      <header className={styles.header}>
        <h1 className={styles.title}>ScreenGlance</h1>
        {totals && <StatusPill status={totals.status} />}
      </header>
      {error && <p className={styles.error}>Couldn’t reach the tracker: {error}</p>}
      <Timeline today={totals?.day ?? null} />
      <TodayApps totals={totals} onChanged={() => setReloadKey((k) => k + 1)} />
    </main>
  );
}
