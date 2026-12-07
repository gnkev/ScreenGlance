import { CATEGORY_COLORS } from "../lib/categories";
import type { Category, LimitInfo } from "../types/api";
import { AppIcon } from "./AppIcon";
import styles from "./LimitIcon.module.css";

/** An app's icon, a category's coloured badge, or a screen for the whole PC. */
export function LimitIcon({
  limit,
  size = 40,
}: {
  limit: Pick<LimitInfo, "scope" | "target" | "app">;
  size?: number;
}) {
  if (limit.scope === "app" && limit.app) return <AppIcon app={limit.app} size={size} />;
  const box = { width: size, height: size, borderRadius: size * 0.3 };
  if (limit.scope === "category" && limit.target) {
    const color = CATEGORY_COLORS[limit.target as Category] ?? "var(--track)";
    return (
      <span className={styles.badge} style={{ ...box, background: color, fontSize: size * 0.45 }}>
        {limit.target.charAt(0)}
      </span>
    );
  }
  return (
    <span className={styles.badge} data-pc style={box}>
      <svg
        viewBox="0 0 24 24"
        width={size * 0.55}
        height={size * 0.55}
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden
      >
        <path d="M3 5h18v11H3zM8 20h8M12 16v4" />
      </svg>
    </span>
  );
}
