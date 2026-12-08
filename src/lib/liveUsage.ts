/**
 * Today's live usage, shared by every screen.
 *
 * Loaded once with `get_today_summary`, then kept current by `usage:tick`
 * events (every second while the dashboard is open). Components read slices
 * with `useLive(selector)`; a tick only re-renders components whose slice
 * actually changed, because unchanged values keep the same object identity.
 */
import { useSyncExternalStore } from "react";
import type {
  AppInfo,
  ForegroundApp,
  TodaySummary,
  TrackerStatus,
  Usage,
  UsageTick,
} from "../types/api";
import { api, events } from "./api";

export interface LiveState {
  /** "YYYY-MM-DD" of today (respects the day reset time); null until loaded. */
  day: string | null;
  startTs: number;
  endTs: number;
  totals: Usage;
  /** How long the PC has been on today (idle and locked included). */
  pcOnSec: number;
  /** Today's usage per app id. */
  usage: ReadonlyMap<number, Usage>;
  /** App ids with any usage today, most used first. */
  order: readonly number[];
  /** Names, icons and categories of every known app. */
  apps: ReadonlyMap<number, AppInfo>;
  foreground: ForegroundApp | null;
  status: TrackerStatus | null;
  error: string | null;
}

const EMPTY_USAGE: Usage = { activeSec: 0, idleSec: 0, launches: 0 };

let state: LiveState = {
  day: null,
  startTs: 0,
  endTs: 0,
  totals: EMPTY_USAGE,
  pcOnSec: 0,
  usage: new Map(),
  order: [],
  apps: new Map(),
  foreground: null,
  status: null,
  error: null,
};

const listeners = new Set<() => void>();

function update(patch: Partial<LiveState>) {
  state = { ...state, ...patch };
  listeners.forEach((listener) => listener());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const hasUsage = (u: Usage) => u.activeSec > 0 || u.idleSec > 0 || u.launches > 0;

/** Most active first, then most launched; keeps the old array if unchanged. */
function orderOf(usage: ReadonlyMap<number, Usage>, previous: readonly number[]) {
  const next = [...usage.entries()]
    .filter(([, u]) => hasUsage(u))
    .sort(([a, ua], [b, ub]) => ub.activeSec - ua.activeSec || ub.launches - ua.launches || a - b)
    .map(([id]) => id);
  const same = next.length === previous.length && next.every((id, i) => id === previous[i]);
  return same ? previous : next;
}

function sumUsage(usage: ReadonlyMap<number, Usage>): Usage {
  const totals = { ...EMPTY_USAGE };
  for (const u of usage.values()) {
    totals.activeSec += u.activeSec;
    totals.idleSec += u.idleSec;
    totals.launches += u.launches;
  }
  return totals;
}

function sameUsage(a: Usage, b: Usage) {
  return a.activeSec === b.activeSec && a.idleSec === b.idleSec && a.launches === b.launches;
}

function applySummary(summary: TodaySummary) {
  const apps = new Map(state.apps);
  const usage = new Map<number, Usage>();
  for (const total of summary.apps) {
    const { activeSec, idleSec, launches, ...info } = total;
    apps.set(info.appId, info);
    usage.set(info.appId, { activeSec, idleSec, launches });
  }
  update({
    day: summary.day,
    startTs: summary.startTs,
    endTs: summary.endTs,
    usage,
    apps,
    order: orderOf(usage, state.order),
    totals: sumUsage(usage),
    pcOnSec: summary.pcOnSec,
    status: summary.status,
    error: null,
  });
}

let refreshingApps = false;

function refreshApps() {
  if (refreshingApps) return;
  refreshingApps = true;
  api
    .listApps()
    .then((list) => update({ apps: new Map(list.map((a) => [a.appId, a])) }))
    .catch((e: unknown) => console.error("list_apps failed", e))
    .finally(() => {
      refreshingApps = false;
    });
}

function applyTick(tick: UsageTick) {
  if (tick.day !== state.day) {
    // New day (or not loaded yet): start over from the database.
    void reload();
    return;
  }
  const patch: Partial<LiveState> = { status: tick.status };
  if (tick.pcOnSec !== state.pcOnSec) patch.pcOnSec = tick.pcOnSec;
  if (
    tick.foreground?.appId !== state.foreground?.appId ||
    tick.foreground?.name !== state.foreground?.name
  ) {
    patch.foreground = tick.foreground;
  }
  if (tick.apps.length > 0) {
    const usage = new Map(state.usage);
    let unknownApp = false;
    for (const { appId, ...u } of tick.apps) {
      const old = usage.get(appId);
      if (!old || !sameUsage(old, u)) usage.set(appId, u);
      if (!state.apps.has(appId)) unknownApp = true;
    }
    patch.usage = usage;
    patch.order = orderOf(usage, state.order);
    const totals = sumUsage(usage);
    if (!sameUsage(totals, state.totals)) patch.totals = totals;
    if (unknownApp) refreshApps();
  }
  update(patch);
}

/** Loads today's numbers from the database (also used after a rename). */
export function reload(): Promise<void> {
  return api
    .getTodaySummary()
    .then(applySummary)
    .catch((e: unknown) => update({ error: String(e) }));
}

/** Merges an edited or newly seen app into the store. */
export function upsertApp(app: AppInfo) {
  update({ apps: new Map(state.apps).set(app.appId, app) });
}

/** Starts listening; returns a cleanup function. Call once from the app root. */
export function startLiveUsage(): () => void {
  void reload();
  const subscriptions = [events.onUsageTick(applyTick), events.onAppNew(upsertApp)];
  return () => {
    for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten());
  };
}

/** Reads a slice of the live state; re-renders only when that slice changes. */
export function useLive<T>(selector: (state: LiveState) => T): T {
  return useSyncExternalStore(subscribe, () => selector(state));
}

export const selectApp = (appId: number) => (s: LiveState) => s.apps.get(appId);
export const selectUsage = (appId: number) => (s: LiveState) => s.usage.get(appId) ?? EMPTY_USAGE;
