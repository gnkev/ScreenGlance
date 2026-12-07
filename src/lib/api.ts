import { invoke } from "@tauri-apps/api/core";
import type { AppEdit, AppInfo, DebugTodayTotals, TimelineDay } from "../types/api";

/** Typed wrappers around the Rust commands. Argument names are camelCase here
 *  and arrive in Rust as snake_case (`withBlocks` → `with_blocks`). */
export const api = {
  debugTodayTotals: () => invoke<DebugTodayTotals>("debug_today_totals"),
  getTimeline: (from: string, to: string, withBlocks: boolean) =>
    invoke<TimelineDay[]>("get_timeline", { from, to, withBlocks }),
  listApps: () => invoke<AppInfo[]>("list_apps"),
  updateApp: (appId: number, edit: AppEdit) => invoke<void>("update_app", { appId, ...edit }),
};
