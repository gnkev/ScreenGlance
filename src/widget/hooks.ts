import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type RefObject, useEffect, useLayoutEffect, useState } from "react";
import { api } from "../lib/api";
import type { DailyMessage, WidgetConfig } from "../types/api";

/** Transparent space around the card (matches `.stage` padding). */
export const MARGIN = 12;
const NARROW = 264;
const WIDE = 344;
/**
 * The message changes with the part of the day, and its numbers ("3h 50m and
 * counting") with your stats; once a minute keeps them in step with the total.
 */
const MESSAGE_EVERY_MS = 60_000;
/** OLED care: how often the widget drifts, and the offsets it cycles through. */
const SHIFT_EVERY_MS = 5 * 60_000;
const OFFSETS: readonly (readonly [number, number])[] = [
  [0, 0],
  [3, 2],
  [-2, 3],
  [-3, -2],
  [2, -3],
  [0, 3],
  [-3, 0],
];

export function useDailyMessage(): DailyMessage | null {
  const [message, setMessage] = useState<DailyMessage | null>(null);
  useEffect(() => {
    const load = () =>
      api
        .getDailyMessage()
        .then(setMessage)
        .catch((e: unknown) => console.error("get_daily_message failed", e));
    void load();
    const timer = window.setInterval(load, MESSAGE_EVERY_MS);
    return () => window.clearInterval(timer);
  }, []);
  return message;
}

/**
 * Keeps the window exactly as tall as the card (plus the margin). `wide`:
 * 344 px rather than the small size's 264 (the settings panel needs it).
 */
export function useFitWindow(card: RefObject<HTMLElement | null>, wide: boolean | null) {
  useLayoutEffect(() => {
    const element = card.current;
    if (!element || wide === null) return;
    const window = getCurrentWindow();
    let last = 0;
    const fit = () => {
      const height = Math.ceil(element.offsetHeight) + MARGIN * 2;
      if (height === last) return;
      last = height;
      void window.setSize(new LogicalSize(wide ? WIDE : NARROW, height));
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, [card, wide]);
}

/**
 * OLED care, following the widget's settings. Returns the card's offset,
 * its opacity, and `wake` for when the mouse comes back. `awake` (hovered,
 * or the settings panel open) keeps it at full brightness.
 */
export function useOled(config: WidgetConfig | null, awake: boolean) {
  const shift = !!config?.oled && config.oledShift;
  const dimAfterMs = config?.oled ? config.oledDimAfterSec * 1000 : 0;
  const [step, setStep] = useState(0);
  const [asleep, setAsleep] = useState(false);

  useEffect(() => {
    if (!shift) return;
    const timer = window.setInterval(
      () => setStep((s) => (s + 1) % OFFSETS.length),
      SHIFT_EVERY_MS,
    );
    return () => window.clearInterval(timer);
  }, [shift]);

  useEffect(() => {
    if (dimAfterMs <= 0 || awake) return;
    const timer = window.setTimeout(() => setAsleep(true), dimAfterMs);
    return () => window.clearTimeout(timer);
  }, [dimAfterMs, awake]);

  const [x, y] = shift ? OFFSETS[step] : OFFSETS[0];
  const dim = dimAfterMs > 0 && !awake && asleep;
  return {
    x,
    y,
    dim,
    opacity: dim ? (config?.oledDimPercent ?? 40) / 100 : 1,
    wake: () => setAsleep(false),
  };
}
