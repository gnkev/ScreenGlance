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

/** Rust: `commands::DebugTodayTotals` (command `debug_today_totals`) */
export interface DebugTodayTotals {
  day: string;
  totalActiveSec: number;
  totalIdleSec: number;
  apps: AppTotal[];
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
