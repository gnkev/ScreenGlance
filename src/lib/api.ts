import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AppDetail,
  AppEdit,
  AppInfo,
  HourBucket,
  LimitAlert,
  LimitInfo,
  LimitInput,
  RangeSummary,
  TimelineDay,
  TodaySummary,
  UsageTick,
} from "../types/api";

/** Typed wrappers around the Rust commands. Argument names are camelCase here
 *  and arrive in Rust as snake_case (`withBlocks` → `with_blocks`). */
export const api = {
  getTodaySummary: () => invoke<TodaySummary>("get_today_summary"),
  getHourlyTimeline: (day: string) => invoke<HourBucket[]>("get_hourly_timeline", { day }),
  getRangeSummary: (from: string, to: string) =>
    invoke<RangeSummary>("get_range_summary", { from, to }),
  getAppDetail: (appId: number, from: string, to: string) =>
    invoke<AppDetail>("get_app_detail", { appId, from, to }),
  getTimeline: (from: string, to: string, withBlocks: boolean) =>
    invoke<TimelineDay[]>("get_timeline", { from, to, withBlocks }),
  listApps: () => invoke<AppInfo[]>("list_apps"),
  updateApp: (appId: number, edit: AppEdit) => invoke<void>("update_app", { appId, ...edit }),
  listLimits: () => invoke<LimitInfo[]>("list_limits"),
  /** Creates or edits a limit; resolves to its id. */
  upsertLimit: (limit: LimitInput) => invoke<number>("upsert_limit", { limit }),
  deleteLimit: (limitId: number) => invoke<void>("delete_limit", { limitId }),
  /** Adds minutes to a limit for today. */
  snoozeLimit: (limitId: number, minutes: number) =>
    invoke<void>("snooze_limit", { limitId, minutes }),
  /** The alert this toast/popup window should show. */
  currentAlert: () => invoke<LimitAlert | null>("current_alert"),
};

/** Events pushed by Rust (SPEC §8). Each returns a function that unsubscribes. */
export const events = {
  onUsageTick: (handler: (tick: UsageTick) => void): Promise<UnlistenFn> =>
    listen<UsageTick>("usage:tick", (e) => handler(e.payload)),
  onAppNew: (handler: (app: AppInfo) => void): Promise<UnlistenFn> =>
    listen<AppInfo>("app:new", (e) => handler(e.payload)),
  /** A limit, or the time added to it, changed (in any window). */
  onLimitsChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen("limits:changed", () => handler()),
  /** A newer alert for this toast/popup window. */
  onAlertUpdate: (handler: (alert: LimitAlert) => void): Promise<UnlistenFn> =>
    getCurrentWindow().listen<LimitAlert>("alert:update", (e) => handler(e.payload)),
};
