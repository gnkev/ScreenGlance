import { type ChangeEvent, type FormEvent, useRef, useState } from "react";
import { api } from "../lib/api";
import { upsertApp } from "../lib/liveUsage";
import { AppIcon } from "./AppIcon";
import { CATEGORIES } from "../lib/categories";
import type { AppInfo, Category } from "../types/api";
import styles from "./Form.module.css";

interface Props {
  app: AppInfo;
  onSaved: () => void;
}

/** Rename, recategorize or hide an app. An empty name goes back to the automatic one. */
export function AppEditForm({ app, onSaved }: Props) {
  const [name, setName] = useState(app.customName ?? "");
  const [category, setCategory] = useState<Category>(app.category);
  const [hidden, setHidden] = useState(app.hidden);
  const [status, setStatus] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const dirty =
    name.trim() !== (app.customName ?? "") || category !== app.category || hidden !== app.hidden;

  const save = (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    api
      .updateApp(app.appId, { customName: name.trim(), category, hidden })
      .then(() => {
        setStatus("Saved");
        onSaved();
      })
      .catch((e: unknown) => setStatus(String(e)))
      .finally(() => setSaving(false));
  };

  return (
    <form className={styles.form} onSubmit={save}>
      <IconPicker app={app} onChanged={onSaved} />
      <label className={styles.field}>
        <span>Name</span>
        <input
          value={name}
          maxLength={80}
          placeholder={app.displayName}
          onChange={(e) => {
            setName(e.target.value);
            setStatus(null);
          }}
        />
      </label>
      <label className={styles.field}>
        <span>Category</span>
        <select
          value={category}
          onChange={(e) => {
            setCategory(e.target.value as Category);
            setStatus(null);
          }}
        >
          {CATEGORIES.map((c) => (
            <option key={c} value={c}>
              {c}
            </option>
          ))}
        </select>
      </label>
      <label className={styles.toggle}>
        <input
          type="checkbox"
          checked={hidden}
          onChange={(e) => {
            setHidden(e.target.checked);
            setStatus(null);
          }}
        />
        <span className={styles.switch} aria-hidden />
        <span>
          <strong>Hide this app</strong>
          <small>Leave it out of totals and lists. Find it again under Apps.</small>
        </span>
      </label>
      <div className={styles.actions}>
        <span className={styles.status}>
          {status ?? (name.trim() === "" ? `Shown as “${app.displayName}”` : "")}
        </span>
        <button type="submit" className={styles.primary} disabled={!dirty || saving}>
          Save
        </button>
      </div>
    </form>
  );
}

/** File types the picker offers; Windows decodes them (WebP if its codec is installed). */
const PICTURE_TYPES = ".png,.jpg,.jpeg,.ico,.bmp,.gif,.webp,.tif,.tiff";

/**
 * The app's icon, with a button to use a picture of your own instead (for
 * apps without an icon, or one you like better). Applies right away.
 */
function IconPicker({ app, onChanged }: { app: AppInfo; onChanged: () => void }) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = (task: Promise<AppInfo>) => {
    setBusy(true);
    setError(null);
    task
      .then((updated) => {
        upsertApp(updated);
        onChanged();
      })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  const picked = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = ""; // so picking the same file again still counts
    if (!file) return;
    run(file.arrayBuffer().then((buffer) => api.setAppIcon(app.appId, new Uint8Array(buffer))));
  };

  const ownIcon = app.iconVersion !== null && !app.customIcon;
  return (
    <div className={styles.field}>
      <span>Icon</span>
      <div className={styles.iconRow}>
        <AppIcon app={app} size={48} />
        <div className={styles.buttons}>
          <button
            type="button"
            className={styles.secondary}
            disabled={busy}
            onClick={() => input.current?.click()}
          >
            {busy ? "Saving…" : app.iconVersion === null ? "Add an icon…" : "Change icon…"}
          </button>
          {app.customIcon && (
            <button
              type="button"
              className={styles.secondary}
              disabled={busy}
              onClick={() => run(api.resetAppIcon(app.appId))}
            >
              Remove my icon
            </button>
          )}
        </div>
        <input ref={input} type="file" accept={PICTURE_TYPES} hidden onChange={picked} />
      </div>
      {error ? (
        <small className={`${styles.status} ${styles.error}`}>{error}</small>
      ) : (
        <small className={styles.note}>
          {ownIcon
            ? "Pick a picture (PNG, JPG, ICO…) to use instead of the app’s own icon."
            : app.customIcon
              ? "Your picture. Remove it to go back to the app’s own icon or its letters."
              : "This app has no icon of its own. Pick a picture: PNG, JPG, ICO…"}
        </small>
      )}
    </div>
  );
}
