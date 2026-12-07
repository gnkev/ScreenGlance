import { type FormEvent, useState } from "react";
import { api } from "../lib/api";
import { CATEGORIES } from "../lib/categories";
import { EVERY_DAY, reloadLimits } from "../lib/limits";
import { usePolling } from "../lib/usePolling";
import type { AppInfo, Category, LimitInfo, LimitScope } from "../types/api";
import styles from "./Form.module.css";

interface Props {
  /** The limit to edit; omit to create one. */
  limit?: LimitInfo;
  /** Fixes the limit to this app (App detail screen). */
  app?: AppInfo;
  /** After saving or deleting. */
  onDone?: () => void;
  onCancel?: () => void;
}

const SCOPES: { scope: LimitScope; label: string }[] = [
  { scope: "app", label: "App" },
  { scope: "category", label: "Category" },
  { scope: "total", label: "Whole PC" },
];
const DAY_LETTERS = ["M", "T", "W", "T", "F", "S", "S"];
const DAY_NAMES = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const HOURS = Array.from({ length: 25 }, (_, h) => h);
const MINUTES = Array.from({ length: 60 }, (_, m) => m);

/** Create, edit or delete a daily limit. */
export function LimitEditor({ limit, app, onDone, onCancel }: Props) {
  const initialMinutes = limit?.minutes ?? 60;
  const [scope, setScope] = useState<LimitScope>(limit?.scope ?? "app");
  const [appId, setAppId] = useState(
    limit?.scope === "app" ? (limit.target ?? "") : app ? String(app.appId) : "",
  );
  const [category, setCategory] = useState<Category>(
    limit?.scope === "category" ? (limit.target as Category) : "Games",
  );
  const [hours, setHours] = useState(Math.floor(initialMinutes / 60));
  const [minutes, setMinutes] = useState(initialMinutes % 60);
  const [days, setDays] = useState(limit?.daysMask ?? EVERY_DAY);
  const [strict, setStrict] = useState(limit?.mode === "strict");
  const [enabled, setEnabled] = useState(limit?.enabled ?? true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  // The app picker lists every app ever seen (only needed without a fixed app).
  const apps = usePolling(() => (app ? Promise.resolve([]) : api.listApps()), [app], false).data;
  const pickable = (apps ?? [])
    .filter((a) => !a.hidden || String(a.appId) === appId)
    .sort((a, b) => a.name.localeCompare(b.name));

  const total = Math.min(hours * 60 + minutes, 24 * 60);
  const target = scope === "app" ? appId : scope === "category" ? category : null;
  const valid = total >= 1 && days !== 0 && (scope !== "app" || appId !== "");

  const edit = (apply: () => void) => {
    apply();
    setError(null);
    setConfirmDelete(false);
  };

  const save = (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    api
      .upsertLimit({
        id: limit?.id ?? null,
        scope,
        target,
        minutes: total,
        daysMask: days,
        mode: strict && scope !== "total" ? "strict" : "gentle",
        enabled,
      })
      .then(async () => {
        await reloadLimits();
        onDone?.();
      })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  const remove = () => {
    if (!limit) return;
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    setBusy(true);
    api
      .deleteLimit(limit.id)
      .then(async () => {
        await reloadLimits();
        onDone?.();
      })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  return (
    <form className={styles.form} onSubmit={save}>
      {!app && (
        <div className={styles.segmented} role="group" aria-label="Limit on">
          {SCOPES.map((s) => (
            <button
              key={s.scope}
              type="button"
              className={styles.segment}
              aria-pressed={scope === s.scope}
              onClick={() => edit(() => setScope(s.scope))}
            >
              {s.label}
            </button>
          ))}
        </div>
      )}

      {!app && scope === "app" && (
        <label className={styles.field}>
          <span>App</span>
          <select value={appId} onChange={(e) => edit(() => setAppId(e.target.value))}>
            <option value="" disabled>
              {apps ? "Pick an app" : "Loading…"}
            </option>
            {pickable.map((a) => (
              <option key={a.appId} value={a.appId}>
                {a.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {!app && scope === "category" && (
        <label className={styles.field}>
          <span>Category</span>
          <select
            value={category}
            onChange={(e) => edit(() => setCategory(e.target.value as Category))}
          >
            {CATEGORIES.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>
        </label>
      )}

      <div className={styles.pair}>
        <label className={styles.field}>
          <span>Hours</span>
          <select
            value={hours}
            onChange={(e) =>
              edit(() => {
                const h = Number(e.target.value);
                setHours(h);
                if (h === 24) setMinutes(0);
              })
            }
          >
            {HOURS.map((h) => (
              <option key={h} value={h}>
                {h} h
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          <span>Minutes</span>
          <select
            value={minutes}
            disabled={hours === 24}
            onChange={(e) => edit(() => setMinutes(Number(e.target.value)))}
          >
            {MINUTES.map((m) => (
              <option key={m} value={m}>
                {m} min
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className={styles.field}>
        <span className={styles.legend}>Days</span>
        <div className={styles.days} role="group" aria-label="Days">
          {DAY_LETTERS.map((letter, i) => (
            <button
              key={DAY_NAMES[i]}
              type="button"
              className={styles.day}
              aria-label={DAY_NAMES[i]}
              aria-pressed={(days & (1 << i)) !== 0}
              onClick={() => edit(() => setDays(days ^ (1 << i)))}
            >
              {letter}
            </button>
          ))}
        </div>
      </div>

      <label className={styles.toggle}>
        <input
          type="checkbox"
          checked={strict && scope !== "total"}
          disabled={scope === "total"}
          onChange={(e) => edit(() => setStrict(e.target.checked))}
        />
        <span className={styles.switch} aria-hidden />
        <span>
          <strong>Strict mode</strong>
          <small>
            {scope === "total"
              ? "Only for app and category limits."
              : "When time's up, minimize the app whenever it's opened, until you add time."}
          </small>
        </span>
      </label>

      {limit && (
        <label className={styles.toggle}>
          <input
            type="checkbox"
            checked={enabled}
            onChange={(e) => edit(() => setEnabled(e.target.checked))}
          />
          <span className={styles.switch} aria-hidden />
          <span>
            <strong>Limit on</strong>
            <small>Turn it off for a while without deleting it.</small>
          </span>
        </label>
      )}

      <div className={styles.actions}>
        <span className={`${styles.status} ${error ? styles.error : ""}`}>
          {error ?? (days === 0 ? "Pick at least one day." : total < 1 ? "Set a time." : "")}
        </span>
        <div className={styles.buttons}>
          {limit && (
            <button type="button" className={styles.danger} disabled={busy} onClick={remove}>
              {confirmDelete ? "Really delete?" : "Delete"}
            </button>
          )}
          {onCancel && (
            <button type="button" className={styles.secondary} onClick={onCancel}>
              Cancel
            </button>
          )}
          <button type="submit" className={styles.primary} disabled={!valid || busy}>
            {limit ? "Save" : "Add limit"}
          </button>
        </div>
      </div>
    </form>
  );
}
