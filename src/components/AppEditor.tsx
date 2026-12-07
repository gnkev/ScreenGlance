import { motion } from "motion/react";
import { type FormEvent, useState } from "react";
import { api } from "../lib/api";
import { CATEGORIES } from "../lib/categories";
import type { AppInfo, Category } from "../types/api";
import styles from "./AppEditor.module.css";

interface Props {
  app: AppInfo;
  onDone: (saved: boolean) => void;
}

/**
 * Rename / recategorize an app. A stopgap until the App detail screen
 * (Phase 3); clearing the name goes back to the automatic one.
 */
export function AppEditor({ app, onDone }: Props) {
  const [name, setName] = useState(app.customName ?? "");
  const [category, setCategory] = useState<Category>(app.category);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const save = (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    api
      .updateApp(app.appId, { customName: name.trim(), category })
      .then(() => onDone(true))
      .catch((e: unknown) => {
        setError(String(e));
        setSaving(false);
      });
  };

  return (
    <motion.form
      className={styles.editor}
      onSubmit={save}
      initial={{ opacity: 0, height: 0 }}
      animate={{ opacity: 1, height: "auto" }}
      exit={{ opacity: 0, height: 0 }}
    >
      <div className={styles.fields}>
        <label className={styles.field}>
          <span>Name</span>
          <input
            autoFocus
            value={name}
            maxLength={80}
            placeholder={app.displayName}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && onDone(false)}
          />
        </label>
        <label className={styles.field}>
          <span>Category</span>
          <select value={category} onChange={(e) => setCategory(e.target.value as Category)}>
            {CATEGORIES.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>
        </label>
        <div className={styles.actions}>
          <button type="button" className={styles.secondary} onClick={() => onDone(false)}>
            Cancel
          </button>
          <button type="submit" className={styles.primary} disabled={saving}>
            Save
          </button>
        </div>
      </div>
      <p className={styles.hint}>{error ?? `Leave the name empty to use “${app.displayName}”.`}</p>
    </motion.form>
  );
}
