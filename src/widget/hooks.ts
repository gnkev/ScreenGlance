import { LogicalSize } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type RefObject, useEffect, useLayoutEffect, useState } from "react";
import { api } from "../lib/api";
import type { DailyMessage, WidgetConfig, WidgetOptions, WidgetSize } from "../types/api";

/** Transparent space around the card (matches `.stage` padding). */
export const MARGIN = 12;
const WIDTH: Record<WidgetSize, number> = { small: 264, medium: 344, large: 344 };
/** The message changes with the part of the day; checking every 5 min is plenty. */
const MESSAGE_EVERY_MS = 5 * 60_000;
/** OLED care: move a few px every 5 min, dim after 2 min without the mouse. */
const SHIFT_EVERY_MS = 5 * 60_000;
const DIM_AFTER_MS = 2 * 60_000;
const OFFSETS: readonly (readonly [number, number])[] = [
  [0, 0],
  [3, 2],
  [-2, 3],
  [-3, -2],
  [2, -3],
  [0, 3],
  [-3, 0],
];

/** The widget's size, mode and OLED setting, and a way to change them. */
export function useWidgetConfig() {
  const [config, setConfig] = useState<WidgetConfig | null>(null);
  useEffect(() => {
    api
      .getWidgetConfig()
      .then(setConfig)
      .catch((e: unknown) => console.error("get_widget_config failed", e));
  }, []);
  const change = (options: WidgetOptions) => {
    // Show the change at once; the answer from Rust confirms it.
    setConfig((c) => (c ? { ...c, ...options } : c));
    api
      .setWidgetOptions(options)
      .then(setConfig)
      .catch((e: unknown) => console.error("set_widget_options failed", e));
  };
  return [config, change] as const;
}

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

/** Keeps the window exactly as tall as the card (plus the margin). */
export function useFitWindow(card: RefObject<HTMLElement | null>, size: WidgetSize | undefined) {
  useLayoutEffect(() => {
    const element = card.current;
    if (!element || !size) return;
    const window = getCurrentWindow();
    let last = 0;
    const fit = () => {
      const height = Math.ceil(element.offsetHeight) + MARGIN * 2;
      if (height === last) return;
      last = height;
      void window.setSize(new LogicalSize(WIDTH[size], height));
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, [card, size]);
}

/**
 * OLED care. Returns the card's offset and whether it's dimmed, plus
 * `wake` for when the mouse comes back.
 */
export function useOled(on: boolean, hovered: boolean) {
  const [step, setStep] = useState(0);
  const [asleep, setAsleep] = useState(false);

  useEffect(() => {
    if (!on) return;
    const timer = window.setInterval(
      () => setStep((s) => (s + 1) % OFFSETS.length),
      SHIFT_EVERY_MS,
    );
    return () => window.clearInterval(timer);
  }, [on]);

  useEffect(() => {
    if (!on || hovered) return;
    const timer = window.setTimeout(() => setAsleep(true), DIM_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, [on, hovered]);

  const [x, y] = on ? OFFSETS[step] : OFFSETS[0];
  return { x, y, dim: on && !hovered && asleep, wake: () => setAsleep(false) };
}
