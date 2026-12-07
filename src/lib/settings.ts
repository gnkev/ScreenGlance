/**
 * App settings and the widget's options, shared by every screen and window.
 *
 * Each is loaded when first used, then kept current by events from Rust
 * (`settings:changed`, `widget:config`). So a change made in the dashboard
 * shows up in the widget right away, and the other way round.
 */
import { useEffect, useSyncExternalStore } from "react";
import type { AppSettings, SettingsPatch, WidgetOptions } from "../types/api";
import { api, events } from "./api";

/**
 * A value from Rust, with listeners. It starts loading and listening when
 * the first component uses it and stops when the last one unmounts.
 */
function createStore<T>(
  load: () => Promise<T>,
  listen: (handler: (value: T) => void) => Promise<() => void>,
) {
  let value: T | null = null;
  const listeners = new Set<() => void>();
  let users = 0;
  let stop: (() => void) | null = null;

  const set = (next: T) => {
    value = next;
    listeners.forEach((listener) => listener());
  };
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  };
  const begin = () => {
    users += 1;
    if (users === 1) {
      load()
        .then(set)
        .catch((e: unknown) => console.error("loading failed", e));
      const subscription = listen(set);
      stop = () => void subscription.then((unlisten) => unlisten());
    }
    return () => {
      users -= 1;
      if (users === 0) stop?.();
    };
  };
  const useValue = (): T | null => {
    useEffect(begin, []);
    return useSyncExternalStore(subscribe, () => value);
  };
  return { get: () => value, set, useValue };
}

const settingsStore = createStore(api.getSettings, events.onSettingsChanged);
const widgetStore = createStore(api.getWidgetConfig, events.onWidgetConfig);

/** The app settings; null until loaded. */
export const useSettings = settingsStore.useValue;

/** The widget's options; null until loaded. */
export const useWidgetConfig = widgetStore.useValue;

/** Saves a change. Resolves when saved; rejects with Rust's message if it's invalid. */
export async function updateSettings(patch: SettingsPatch): Promise<AppSettings> {
  const next = await api.updateSettings(patch);
  settingsStore.set(next);
  return next;
}

/** Changes widget options. Shown at once; Rust's answer (and event) confirms it. */
export function setWidgetOptions(options: WidgetOptions) {
  const current = widgetStore.get();
  if (current) widgetStore.set({ ...current, ...options });
  api
    .setWidgetOptions(options)
    .then(widgetStore.set)
    .catch((e: unknown) => console.error("set_widget_options failed", e));
}

export function showWidget(visible: boolean) {
  const current = widgetStore.get();
  if (current) widgetStore.set({ ...current, visible });
  api.showWidget(visible).catch((e: unknown) => console.error("show_widget failed", e));
}

/** For the widget's toolbar and the settings: what each size looks like. */
export const SIZE_LABELS = { small: "Small", medium: "Medium", large: "Large" } as const;

/** Choices for "dim after", in seconds (0 = never). */
export const DIM_AFTER_CHOICES: readonly { sec: number; label: string }[] = [
  { sec: 30, label: "30 sec" },
  { sec: 60, label: "1 min" },
  { sec: 120, label: "2 min" },
  { sec: 300, label: "5 min" },
  { sec: 600, label: "10 min" },
  { sec: 0, label: "Never" },
];
