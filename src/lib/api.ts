import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AppDetail,
  AppSettings,
  AppEdit,
  AppInfo,
  DailyMessage,
  HourBucket,
  LimitAlert,
  LimitInfo,
  LimitInput,
  PauseKind,
  RangeSummary,
  SettingsPatch,
  TimelineDay,
  TodaySummary,
  UsageTick,
  WidgetConfig,
  WidgetOptions,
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
  /** The picture file's bytes go as the raw request body, not JSON. */
  setAppIcon: (appId: number, picture: Uint8Array) =>
    invoke<AppInfo>("set_app_icon", picture, { headers: { "app-id": String(appId) } }),
  resetAppIcon: (appId: number) => invoke<AppInfo>("reset_app_icon", { appId }),
  listLimits: () => invoke<LimitInfo[]>("list_limits"),
  /** Creates or edits a limit; resolves to its id. */
  upsertLimit: (limit: LimitInput) => invoke<number>("upsert_limit", { limit }),
  deleteLimit: (limitId: number) => invoke<void>("delete_limit", { limitId }),
  /** Adds minutes to a limit for today. */
  snoozeLimit: (limitId: number, minutes: number) =>
    invoke<void>("snooze_limit", { limitId, minutes }),
  /** The alert this toast/popup window should show. */
  currentAlert: () => invoke<LimitAlert | null>("current_alert"),
  /** Greeting and message for this part of the day. */
  getDailyMessage: () => invoke<DailyMessage>("get_daily_message"),
  getWidgetConfig: () => invoke<WidgetConfig>("get_widget_config"),
  /** Resolves to the widget's config after the change. */
  setWidgetOptions: (options: WidgetOptions) =>
    invoke<WidgetConfig>("set_widget_options", { options }),
  showWidget: (visible: boolean) => invoke<void>("show_widget", { visible }),
  /** Opens the dashboard, at a section such as "settings" if given. */
  openDashboard: (section?: string) => invoke<void>("open_dashboard", { section: section ?? null }),
  /** The section the dashboard was opened for (asked once on load). */
  takeDashboardSection: () => invoke<string | null>("take_dashboard_section"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  /** Resolves to the settings after the change; rejects with a message if invalid. */
  updateSettings: (patch: SettingsPatch) => invoke<AppSettings>("update_settings", { patch }),
  restartApp: () => invoke<void>("restart_app"),
  quitApp: () => invoke<void>("quit_app"),
  pauseTracking: (pause: PauseKind) => invoke<void>("pause_tracking", { pause }),
  /** Resolves to the export folder (also shown in Explorer). */
  exportData: () => invoke<string>("export_data"),
  /** Deletes everything, then ScreenGlance restarts. */
  deleteAllData: (resetSettings: boolean) => invoke<void>("delete_all_data", { resetSettings }),
  openFolder: (which: "data" | "logs") => invoke<void>("open_folder", { which }),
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
  onSettingsChanged: (handler: (settings: AppSettings) => void): Promise<UnlistenFn> =>
    listen<AppSettings>("settings:changed", (e) => handler(e.payload)),
  onWidgetConfig: (handler: (config: WidgetConfig) => void): Promise<UnlistenFn> =>
    listen<WidgetConfig>("widget:config", (e) => handler(e.payload)),
  /** Asks the dashboard to show a section (from the widget or the tray). */
  onDashboardNavigate: (handler: (section: string) => void): Promise<UnlistenFn> =>
    getCurrentWindow().listen<string>("dashboard:navigate", (e) => handler(e.payload)),
};
