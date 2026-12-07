/**
 * Limits for the dashboard: the list from `list_limits`, reloaded whenever
 * a limit or its added time changes (`limits:changed`, from any window).
 * How much of each limit is used comes from the live usage store, so bars
 * fill every second without asking Rust.
 */
import { useSyncExternalStore } from "react";
import type { LimitInfo } from "../types/api";
import { api, events } from "./api";
import { formatDuration } from "./format";
import type { LiveState } from "./liveUsage";

let limits: readonly LimitInfo[] | null = null;
const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function reloadLimits(): Promise<void> {
  return api
    .listLimits()
    .then((list) => {
      limits = list;
      listeners.forEach((listener) => listener());
    })
    .catch((e: unknown) => console.error("list_limits failed", e));
}

/** Starts listening; returns a cleanup function. Call once from the app root. */
export function startLimits(): () => void {
  void reloadLimits();
  const subscription = events.onLimitsChanged(() => void reloadLimits());
  return () => void subscription.then((unlisten) => unlisten());
}

/** Every limit; null until loaded. */
export function useLimits(): readonly LimitInfo[] | null {
  return useSyncExternalStore(subscribe, () => limits);
}

/** The limit on one app, if it has one. */
export function useAppLimit(appId: number): LimitInfo | undefined {
  return useSyncExternalStore(subscribe, () =>
    limits?.find((l) => l.scope === "app" && l.target === String(appId)),
  );
}

/** Seconds counted toward a limit today, read from the live store. */
export const selectUsed = (limit: LimitInfo) => (s: LiveState) => {
  switch (limit.scope) {
    case "app":
      return s.usage.get(Number(limit.target))?.activeSec ?? 0;
    case "category": {
      let sum = 0;
      for (const [id, usage] of s.usage) {
        if (s.apps.get(id)?.category === limit.target) sum += usage.activeSec;
      }
      return sum;
    }
    case "total":
      return s.totals.activeSec;
  }
};

/** Today's length of a limit in seconds, including time added today. */
export const limitSec = (limit: LimitInfo) => (limit.minutes + limit.extraMinutes) * 60;

/** Bit for a "YYYY-MM-DD" day in a days mask (Monday = bit 0). */
export function dayBit(day: string): number {
  const weekday = new Date(`${day}T12:00:00`).getDay(); // 0 = Sunday
  return 1 << ((weekday + 6) % 7);
}

export const appliesOn = (limit: LimitInfo, day: string | null) =>
  limit.enabled && day !== null && (limit.daysMask & dayBit(day)) !== 0;

export const EVERY_DAY = 0b111_1111;
const WEEKDAYS = 0b001_1111;
const WEEKEND = 0b110_0000;
const DAY_NAMES = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** 127 → "Every day", 31 → "Weekdays", 0b101 → "Mon, Wed". */
export function daysText(mask: number): string {
  if (mask === EVERY_DAY) return "Every day";
  if (mask === WEEKDAYS) return "Weekdays";
  if (mask === WEEKEND) return "Weekends";
  return DAY_NAMES.filter((_, i) => mask & (1 << i)).join(", ");
}

/** What a limit is on, for headings: the app, the category or "Whole PC". */
export function limitName(limit: Pick<LimitInfo, "scope" | "target" | "app">): string {
  if (limit.scope === "total") return "Whole PC";
  if (limit.scope === "app") return limit.app?.name ?? "Unknown app";
  return limit.target ?? "";
}

/** "15m left", "Time's up" or "5m over". */
export function remainingText(usedSec: number, limitSec: number): string {
  const left = limitSec - usedSec;
  if (left > 0) return `${formatDuration(left)} left`;
  if (left > -60) return "Time's up";
  return `${formatDuration(-left)} over`;
}
