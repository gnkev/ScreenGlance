import type { CSSProperties } from "react";
import { CATEGORY_COLORS } from "../lib/categories";
import type { Category } from "../types/api";
import styles from "./CategoryChip.module.css";

export function CategoryChip({ category }: { category: Category }) {
  return (
    <span className={styles.chip} style={{ "--chip": CATEGORY_COLORS[category] } as CSSProperties}>
      {category}
    </span>
  );
}
