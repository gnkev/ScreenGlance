/**
 * Shared types for the Rust ↔ UI contract (SPEC §8).
 *
 * Every command result and event payload gets a type here, matching the Rust
 * struct field-for-field. Rust structs use `#[serde(rename_all = "camelCase")]`
 * so `today_sec` in Rust arrives as `todaySec` here. Timestamps are Unix
 * seconds; days are "YYYY-MM-DD" strings that respect the day reset time.
 */

/** Rust: `tracker::TrackerStatus` */
export interface TrackerStatus {
  /** Display name of the app being tracked right now. */
  foreground: string | null;
  idle: boolean;
  locked: boolean;
  pausedUntil: number | null;
}

/** One of the categories in `lib/categories.ts`. Rust: `identity::categories::ALL` */
export type Category =
  "Games" | "Coding" | "Social" | "Browsing" | "Entertainment" | "Productivity" | "Other";

/** What `<AppIcon>` needs to draw an app. */
export interface AppIconSource {
  appId: number;
  name: string;
  /** Exe file name, e.g. `Code.exe`; picks the monogram colour. */
  exeName: string;
  /** Changes whenever the cached icon does; `null` = no icon, show a monogram. */
  iconVersion: number | null;
}

/** Rust: `db::queries::AppInfo` (command `list_apps`) */
export interface AppInfo extends AppIconSource {
  exePath: string;
  /** Resolved automatically (game library, Store, version info or file name). */
  displayName: string;
  /** The user's rename; `name` is this when set, else `displayName`. */
  customName: string | null;
  category: Category;
  hidden: boolean;
  /** The icon is a picture the user picked (`set_app_icon`). */
  customIcon: boolean;
}

/** Fields of `update_app`. Omitted = unchanged; `""` = back to automatic. */
export interface AppEdit {
  customName?: string;
  category?: Category | "";
  hidden?: boolean;
}

/** Rust: `db::queries::AppTotal` */
export interface AppTotal extends AppInfo {
  activeSec: number;
  idleSec: number;
  launches: number;
}

/** Rust: `db::queries::Usage` */
export interface Usage {
  activeSec: number;
  idleSec: number;
  launches: number;
}

/** Rust: `commands::TodaySummary` (command `get_today_summary`) */
export interface TodaySummary {
  day: string;
  startTs: number;
  endTs: number;
  totalActiveSec: number;
  totalIdleSec: number;
  totalLaunches: number;
  /** How long the PC has been on today: idle and locked time included,
      whatever was open. Separate from (never subtracted from) app time. */
  pcOnSec: number;
  /** Apps used today, most used first; hidden apps left out. */
  apps: AppTotal[];
  status: TrackerStatus;
}

/** Rust: `summary::CategorySec` */
export interface CategorySec {
  category: Category;
  sec: number;
}

/** Rust: `summary::HourBucket` (command `get_hourly_timeline`) */
export interface HourBucket {
  startTs: number;
  endTs: number;
  activeSec: number;
  idleSec: number;
  /** Active time by category, largest first. */
  categories: CategorySec[];
}

/** Rust: `summary::DaySummary` */
export interface DaySummary {
  day: string;
  startTs: number;
  endTs: number;
  activeSec: number;
  idleSec: number;
  launches: number;
  /** Active time by category, in the fixed category order. */
  categories: CategorySec[];
}

/** Rust: `commands::RangeSummary` (command `get_range_summary`) */
export interface RangeSummary {
  totalActiveSec: number;
  totalIdleSec: number;
  totalLaunches: number;
  /** How long the PC was on over the range (see `TodaySummary.pcOnSec`). */
  totalPcOnSec: number;
  /** The same per day, in the order of `days`; null before it was recorded. */
  pcOn: (number | null)[];
  days: DaySummary[];
  categories: CategorySec[];
  apps: AppTotal[];
}

/** Rust: `commands::AppDetail` (command `get_app_detail`) */
export interface AppDetail {
  app: AppInfo;
  firstSeenTs: number;
  totalActiveSec: number;
  totalIdleSec: number;
  totalLaunches: number;
  days: DaySummary[];
}

/** Rust: `tracker::ForegroundApp` */
export interface ForegroundApp {
  appId: number;
  name: string;
}

/** Rust: `tracker::AppUsage` */
export interface AppUsage extends Usage {
  appId: number;
}

/**
 * Rust: `tracker::UsageTick` (event `usage:tick`, every second while the
 * dashboard is open). `apps` holds only apps whose numbers changed.
 */
export interface UsageTick {
  day: string;
  totalActiveSec: number;
  totalIdleSec: number;
  pcOnSec: number;
  foreground: ForegroundApp | null;
  apps: AppUsage[];
  status: TrackerStatus;
}

/** Rust: `timeline::BlockKind` */
export type BlockKind = "active" | "idle";

/** Rust: `timeline::BlockApp` */
export interface BlockApp extends AppIconSource {
  sec: number;
}

/** Rust: `timeline::TimelineBlock` */
export interface TimelineBlock {
  kind: BlockKind;
  startTs: number;
  endTs: number;
  /** Seconds actually active (or idle) inside the block. */
  sec: number;
  /** Top apps by time, at most three. */
  apps: BlockApp[];
  /** How many more apps were used in the block. */
  moreApps: number;
}

/** Rust: `timeline::TimelineDay` (command `get_timeline`) */
export interface TimelineDay {
  day: string;
  startTs: number;
  endTs: number;
  activeSec: number;
  idleSec: number;
  /** Empty when requested without blocks (year view). */
  blocks: TimelineBlock[];
}

/** What a limit counts: one app, one category, or the whole PC. */
export type LimitScope = "app" | "category" | "total";
/** Strict: at 100% the app is minimized whenever it's opened again. */
export type LimitMode = "gentle" | "strict";

/** Rust: `commands::LimitInfo` (from `list_limits`) */
export interface LimitInfo {
  id: number;
  scope: LimitScope;
  /** App id (as text), category name, or null for the whole PC. */
  target: string | null;
  /** For app limits: the app. */
  app: AppInfo | null;
  minutes: number;
  /** Minutes added today with "5 more minutes" / "Add 30 min". */
  extraMinutes: number;
  /** Monday is bit 0, Sunday bit 6. */
  daysMask: number;
  mode: LimitMode;
  enabled: boolean;
}

/** Rust: `commands::LimitInput` (for `upsert_limit`); `id` null = new. */
export interface LimitInput {
  id: number | null;
  scope: LimitScope;
  target: string | null;
  minutes: number;
  daysMask: number;
  mode: LimitMode;
  enabled: boolean;
}

/** Rust: `limits::LimitAlert` (`limit:threshold` event and alert windows) */
export interface LimitAlert {
  limitId: number;
  scope: LimitScope;
  target: string | null;
  /** The app's name or the category; null for the whole PC. */
  name: string | null;
  app: AppInfo | null;
  /** 90 (toast) or 100 (popup). */
  threshold: number;
  usedSec: number;
  limitSec: number;
  strict: boolean;
  /** The app was just minimized (strict mode). */
  blocked: boolean;
}

/** Rust: `messages::DailyMessage` (`get_daily_message`) */
export interface DailyMessage {
  /** "Good morning", "Good evening", ... */
  greeting: string;
  text: string;
  slot: "morning" | "afternoon" | "evening" | "night";
}

export type WidgetSize = "small" | "medium" | "large";
/** Pinned to the desktop (behind other windows) or always on top. */
export type WidgetMode = "desktop" | "top";

/** Rust: `widget::WidgetConfig` (`widget:config` event) */
export interface WidgetConfig {
  visible: boolean;
  size: WidgetSize;
  mode: WidgetMode;
  showMessage: boolean;
  /** Top apps on the medium and large sizes, 1–5. */
  topApps: number;
  /** OLED care on/off; the options below apply while it's on. */
  oled: boolean;
  /** Move a few px every 5 minutes. */
  oledShift: boolean;
  /** Dim after this long without the mouse over it; 0 = never. */
  oledDimAfterSec: number;
  /** Opacity when dimmed, in percent. */
  oledDimPercent: number;
  /** Pure-black background in dark mode. */
  oledBlack: boolean;
}

/** For `set_widget_options`: leave out what stays the same. */
export type WidgetOptions = Partial<Omit<WidgetConfig, "visible">>;

export type Theme = "system" | "light" | "dark";

/** Rust: `control::SettingsView` (`settings:changed` event) */
export interface AppSettings {
  idleTimeoutSec: number;
  /** "HH:MM" */
  dayReset: string;
  /** Apps not tracked, by exe name (on top of Windows' own shell parts). */
  ignoreExes: string[];
  theme: Theme;
  startWithWindows: boolean;
  disclaimerAccepted: boolean;
  onboarded: boolean;
  /** The day reset changed and applies after a restart. */
  restartNeeded: boolean;
  version: string;
  dataDir: string;
}

/** For `update_settings`: leave out what stays the same. */
export interface SettingsPatch {
  idleTimeoutSec?: number;
  dayReset?: string;
  ignoreExes?: string[];
  theme?: Theme;
  startWithWindows?: boolean;
  acceptDisclaimer?: boolean;
  onboarded?: boolean;
}

/** As in the tray menu. */
export type PauseKind = "15m" | "1h" | "tomorrow" | "resume";
