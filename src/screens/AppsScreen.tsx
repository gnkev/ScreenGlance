import { motion } from "motion/react";
import { useMemo, useState } from "react";
import { AppRow } from "../components/AppRow";
import { Card } from "../components/Card";
import { CategoryChip } from "../components/CategoryChip";
import { api } from "../lib/api";
import { CATEGORIES } from "../lib/categories";
import { formatDuration } from "../lib/format";
import { useLive } from "../lib/liveUsage";
import { stagger } from "../lib/motion";
import { useNavigation } from "../lib/navigation";
import { usePolling } from "../lib/usePolling";
import type { Category } from "../types/api";
import apps from "./AppsScreen.module.css";
import styles from "./Screen.module.css";

/** Every app ever seen: search, filter by category, and find hidden ones. */
export function AppsScreen() {
  const { data: list, error } = usePolling(() => api.listApps(), [], false);
  const usage = useLive((s) => s.usage);
  const { navigate } = useNavigation();
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<Category | null>(null);
  const [showHidden, setShowHidden] = useState(false);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (list ?? [])
      .filter((a) => showHidden || !a.hidden)
      .filter((a) => !category || a.category === category)
      .filter((a) => !q || a.name.toLowerCase().includes(q) || a.exePath.toLowerCase().includes(q));
  }, [list, query, category, showHidden]);
  const hiddenCount = (list ?? []).filter((a) => a.hidden).length;

  return (
    <div className={styles.stack}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>Apps</h1>
          <p className={styles.subtitle}>
            {list ? `${list.length} apps seen` : "…"} · click one for its history
          </p>
        </div>
      </header>

      <div className={apps.filters}>
        <input
          className={apps.search}
          type="search"
          placeholder="Search apps"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className={apps.chips}>
          <button
            className={apps.filter}
            data-active={category === null}
            onClick={() => setCategory(null)}
          >
            All
          </button>
          {CATEGORIES.map((c) => (
            <button
              key={c}
              className={apps.filter}
              data-active={category === c}
              onClick={() => setCategory(category === c ? null : c)}
            >
              {c}
            </button>
          ))}
        </div>
        {hiddenCount > 0 && (
          <label className={apps.hiddenToggle}>
            <input
              type="checkbox"
              checked={showHidden}
              onChange={(e) => setShowHidden(e.target.checked)}
            />
            Show {hiddenCount} hidden
          </label>
        )}
      </div>

      <Card>
        {error && <p className={styles.muted}>Couldn’t load apps: {error}</p>}
        {list && filtered.length === 0 && <p className={styles.muted}>No apps match.</p>}
        <ul className={styles.list}>
          {filtered.map((app, i) => {
            const today = usage.get(app.appId)?.activeSec ?? 0;
            return (
              <motion.li
                key={app.appId}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0, transition: { delay: stagger(i) } }}
              >
                <AppRow
                  app={app}
                  subtitle={
                    <span className={apps.meta}>
                      <CategoryChip category={app.category} />
                      {app.hidden && <span className={apps.hiddenBadge}>Hidden</span>}
                      <small title={app.exePath}>{app.exePath}</small>
                    </span>
                  }
                  value={today > 0 ? formatDuration(today) : "–"}
                  detail="today"
                  onClick={() => navigate({ name: "app", appId: app.appId })}
                />
              </motion.li>
            );
          })}
        </ul>
      </Card>
    </div>
  );
}
