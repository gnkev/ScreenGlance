import { type FormEvent, useState } from "react";
import { api } from "../lib/api";
import { CATEGORIES } from "../lib/categories";
import type { AppInfo, Category } from "../types/api";
import styles from "./AppEditForm.module.css";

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
