import { motion } from "motion/react";
import type { ReactNode } from "react";
import { CATEGORY_COLORS } from "../lib/categories";
import type { AppInfo } from "../types/api";
import { AppIcon } from "./AppIcon";
import styles from "./AppRow.module.css";
import { CategoryChip } from "./CategoryChip";

interface Props {
  app: AppInfo;
  /** Main number on the right, e.g. the time. */
  value: ReactNode;
  /** Smaller text under the value, e.g. launches. */
  detail?: ReactNode;
  /** Bar length relative to the top row, 0–1; omit for no bar. */
  share?: number;
  /** Replaces the share bar, e.g. with a limit bar. */
  bar?: ReactNode;
  /** Second line under the name; defaults to the category chip. */
  subtitle?: ReactNode;
  onClick?: () => void;
}

/** One app in a list: icon, name, category, a usage bar and a number. */
export function AppRow({ app, value, detail, share, bar, subtitle, onClick }: Props) {
  return (
    <button type="button" className={styles.row} onClick={onClick} disabled={!onClick}>
      <AppIcon app={app} size={40} />
      <span className={styles.main}>
        <span className={styles.name}>
          <strong>{app.name}</strong>
          {subtitle ?? <CategoryChip category={app.category} />}
        </span>
        {bar}
        {bar === undefined && share !== undefined && (
          <span className={styles.track}>
            <motion.span
              className={styles.bar}
              style={{ background: CATEGORY_COLORS[app.category] }}
              initial={{ width: 0 }}
              animate={{ width: `${Math.max(share, 0.02) * 100}%` }}
            />
          </span>
        )}
      </span>
      <span className={styles.numbers}>
        <span className={styles.value}>{value}</span>
        {detail && <span className={styles.detail}>{detail}</span>}
      </span>
    </button>
  );
}
