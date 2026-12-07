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

/** Rust: `db::queries::AppTotal` */
export interface AppTotal {
  appId: number;
  exePath: string;
  name: string;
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
export interface BlockApp {
  appId: number;
  name: string;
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
