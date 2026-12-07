import { convertFileSrc } from "@tauri-apps/api/core";
import { useState } from "react";
import { initials, monogramColor } from "../lib/monogram";
import type { AppIconSource } from "../types/api";
import styles from "./AppIcon.module.css";

/**
 * The app's real icon, served by the Rust `appicon` protocol from the icon
 * cache; falls back to a monogram when there is no icon or it fails to load.
 */
export function AppIcon({ app, size = 32 }: { app: AppIconSource; size?: number }) {
  // `?v=` changes when the icon does, so the browser never shows a stale copy.
  const src =
    app.iconVersion === null
      ? null
      : `${convertFileSrc(String(app.appId), "appicon")}?v=${app.iconVersion}`;
  const [failedSrc, setFailedSrc] = useState<string | null>(null);

  if (src !== null && src !== failedSrc) {
    return (
      <img
        className={styles.image}
        src={src}
        width={size}
        height={size}
        alt=""
        draggable={false}
        onError={() => setFailedSrc(src)}
      />
    );
  }
  return (
    <span
      className={styles.monogram}
      aria-hidden
      style={{
        width: size,
        height: size,
        fontSize: size * (size < 24 ? 0.55 : 0.4),
        background: monogramColor(app.exeName || app.name),
      }}
    >
      {/* One letter when tiny, so it stays readable. */}
      {initials(app.name, size < 24 ? 1 : 2)}
    </span>
  );
}
