import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { api, events } from "../lib/api";
import { formatDuration } from "../lib/format";
import type { LimitAlert } from "../types/api";

/** The alert this window shows: asked for once, then kept up to date. */
export function useAlert(): LimitAlert | null {
  const [alert, setAlert] = useState<LimitAlert | null>(null);
  useEffect(() => {
    let cancelled = false;
    api
      .currentAlert()
      .then((current) => {
        if (!cancelled && current) setAlert((shown) => shown ?? current);
      })
      .catch((e: unknown) => console.error("current_alert failed", e));
    const subscription = events.onAlertUpdate(setAlert);
    return () => {
      cancelled = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, []);
  return alert;
}

export function closeWindow() {
  void getCurrentWindow().close();
}

/** "Elden Ring", "Games" or "screen time". */
export const subject = (alert: LimitAlert) =>
  alert.scope === "total" ? "screen time" : (alert.name ?? "this app");

/** Time left, as "15 min" (or "1h 30m" for long limits). */
export function timeLeft(alert: LimitAlert): string {
  const left = Math.max(0, alert.limitSec - alert.usedSec);
  return left < 3600 ? `${Math.max(1, Math.ceil(left / 60))} min` : formatDuration(left);
}
