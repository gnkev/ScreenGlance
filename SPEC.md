# ScreenGlance — Project Spec & Handoff

> Paste this file into the project root as `SPEC.md`, then tell your coding assistant:
> "Read SPEC.md and start Phase 0. Propose a plan before writing code, and stop at the end of each phase for me to test."

## 1. What we're building

A fun, privacy-first Windows app that tracks screen time per app (time in foreground + number of launches), shows it in a rounded, bubbly dashboard with smooth spring animations, supports live-filling time limits, and has a draggable desktop widget with a daily personalized message.

All data stays local. No accounts, no telemetry.

## 2. Tech stack (fixed — don't change without asking)

- **Tauri 2** (Rust backend) + **React + TypeScript** (Vite) front end
- **Framer Motion** for animation; plain CSS modules or Tailwind for styling (pick one, stay consistent)
- **Rust `windows` crate** for Win32 APIs
- **SQLite** via `rusqlite` (bundled feature), stored in `%APPDATA%\ScreenGlance\data.db`
- Target: Windows 10 1809+ and Windows 11, x64

## 3. Architecture

```
┌──────────────── Tauri app (single process, starts hidden in tray) ───────────────┐
│ Rust core                                                                          │
│  ├─ tracker      foreground hook + idle/lock detection → sessions                  │
│  ├─ launches     detects new process instances → launch events                     │
│  ├─ icons        extracts real app icons → PNG cache                               │
│  ├─ limits       evaluates limits every tick → threshold events + notifications    │
│  ├─ messages     builds daily message from aggregated stats                        │
│  ├─ db           SQLite schema, migrations, queries                                │
│  └─ commands     #[tauri::command] API for the UI + emitted events                 │
│                                                                                    │
│ Windows: "main" (dashboard, created on demand)   "widget" (frameless, transparent) │
└────────────────────────────────────────────────────────────────────────────────────┘
```

Rules:
- Tracking and limit checks run in Rust and keep working when the dashboard window is closed.
- The dashboard window is destroyed when closed (not just hidden) to save RAM; the tray icon reopens it.
- Background budget: **< 1% CPU, ~30 MB RAM** with only tray + widget open.

## 4. Tracking (Rust)

### 4.1 Foreground time
- `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …, WINEVENT_OUTOFCONTEXT)` on a dedicated thread with a message loop.
- On each event: `GetWindowThreadProcessId` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `QueryFullProcessImageNameW` → exe path.
- Close the previous session, open a new one. Ignore our own process, the desktop (`Progman`/`WorkerW`), the lock screen, and `explorer.exe` taskbar focus (configurable ignore list).
- Also a 1-second tick that credits time to the current foreground app (used for live totals and as a safety net if a hook event is missed).
- UWP apps: if the exe is `ApplicationFrameHost.exe`, resolve the real app via the child window's process.

### 4.2 Idle / lock / sleep
- Idle: `GetLastInputInfo`; after **5 min** (configurable) of no input, pause the current session.
  - Exception: don't pause if the foreground window is fullscreen (covers monitor rect) — games/videos count.
- Lock/unlock: `WTSRegisterSessionNotification` → pause on `WTS_SESSION_LOCK`, resume on unlock.
- Sleep/resume: handle `WM_POWERBROADCAST` (`PBT_APMSUSPEND` / `PBT_APMRESUMEAUTOMATIC`).
- Never record a session spanning a gap > 60 s (clock jumps, sleep).

### 4.3 Launch counting
- Count a launch when a **new PID** for an exe appears that we haven't seen this run (poll process snapshot every 3 s via `CreateToolhelp32Snapshot`, diff PIDs). Only count apps with visible top-level windows, or apps already in the `apps` table, to avoid background-service noise.
- Treat multi-process apps (Chrome, Discord, Electron) as one launch: ignore new PIDs of an exe if another instance of it is already running.

### 4.4 Day boundary
- Day reset time configurable (default 00:00, user may pick e.g. 04:00). All "today" queries use this boundary. Split sessions that cross it.

## 5. App identity, names & icons

- **Display name**: from the exe's version info `FileDescription` (fallback `ProductName`, then exe filename without `.exe`, title-cased).
- **Real icon**: extract from the exe with `SHGetFileInfoW` / `IShellItemImageFactory::GetImage` at 256 px (fall back to 48/32), convert HICON → RGBA → PNG, cache at `%APPDATA%\ScreenGlance\icons\<sha1-of-path>.png`. UWP/Store apps: read the logo from the package's `AppxManifest.xml`.
- **Fallback icon** (no icon, extraction fails, or exe deleted): a rounded squircle with the app's first letter (or two initials), background color deterministically picked from a fixed pastel palette by hashing the exe name, so the same app always gets the same color. Render in the UI as a component (`<AppIcon app={…} />`) that shows the cached PNG and falls back automatically on load error.
- User can rename an app and pick a category in the UI.

## 6. Data model (SQLite)

```sql
apps(id INTEGER PK, exe_path TEXT UNIQUE, display_name TEXT, custom_name TEXT,
     icon_path TEXT, category TEXT, hidden INTEGER DEFAULT 0, created_at INTEGER)
sessions(id INTEGER PK, app_id INTEGER, start_ts INTEGER, end_ts INTEGER, active_sec INTEGER)
launches(id INTEGER PK, app_id INTEGER, ts INTEGER)
limits(id INTEGER PK, scope TEXT CHECK(scope IN ('app','category','total')),
       target TEXT, minutes INTEGER, days_mask INTEGER DEFAULT 127,
       mode TEXT CHECK(mode IN ('gentle','strict')) DEFAULT 'gentle', enabled INTEGER DEFAULT 1)
limit_events(id INTEGER PK, limit_id INTEGER, day TEXT, threshold INTEGER, ts INTEGER)  -- dedupe notifications
settings(key TEXT PK, value TEXT)
```
- Timestamps = Unix seconds UTC; convert to local in queries.
- Add indexes on `sessions(app_id, start_ts)` and `launches(app_id, ts)`.
- Use a simple versioned migration table.
- Write sessions in batches (flush every 30 s and on shutdown) — don't hit the disk every second.

Default categories: Games, Coding, Social, Browsing, Entertainment, Productivity, Other. Seed a small built-in mapping (e.g. `Discord.exe`→Social, `Code.exe`→Coding, Steam game folders→Games).

## 7. Limits

- Scopes: per app, per category, whole PC. Optional weekday mask.
- Evaluated every tick in Rust against live totals.
- Thresholds: **70%** (UI color change only), **90%** (toast: "15 min of Elden Ring left"), **100%** (friendly popup window with "5 more minutes", "Add 30 min", "OK, I'm done").
- Each threshold fires at most once per limit per day (`limit_events`).
- **Strict mode** (opt-in per limit): at 100%, minimize the app's windows; if reopened, show the popup again. Never force-kill processes. Always overridable.
- "5 more minutes" creates a one-day snooze extension.

## 8. Events & commands (Rust ↔ UI contract)

Events emitted (`app.emit`):
- `usage:tick` — every 1 s while any window is open: `{ foreground: {appId,name}, todayTotalSec, apps: [{appId, todaySec}] }` (only changed apps)
- `limit:threshold` — `{ limitId, scope, target, threshold, usedSec, limitSec }`
- `app:new` — first time an app is seen (so the UI can animate it in)

Commands (`#[tauri::command]`):
- `get_today_summary()`, `get_range_summary(from, to)`, `get_app_detail(app_id, range)`
- `get_hourly_timeline(day)`
- `list_apps()`, `update_app(id, custom_name?, category?, hidden?)`
- `list_limits()`, `upsert_limit(limit)`, `delete_limit(id)`, `snooze_limit(id, minutes)`
- `get_daily_message()`
- `get_settings()`, `set_setting(key, value)`
- `export_data()` (JSON/CSV), `delete_all_data()`

Define shared TypeScript types for every payload in `src/types/api.ts` and keep them in sync with the Rust structs (serde `camelCase`).

## 9. UI & design system

Feel: rounded, bubbly, playful, calm. Dark and light themes; follow the Windows theme by default.

- Radii: cards 20–24 px, app icons as 16 px squircles, bars/buttons/badges fully pill-shaped.
- Rounded font: Nunito (or Quicksand/Fredoka), bundled locally.
- Color: soft pastels for categories; limit bars go green → amber (≥70%) → coral/red (≥90%).
- Motion (Framer Motion):
  - Springs everywhere: default `{ type: "spring", stiffness: 300, damping: 20 }`.
  - Lists enter staggered (40 ms).
  - Numbers count up on change.
  - Bars animate width with slight overshoot; card does a scale bounce (1.03) when crossing a threshold.
  - Use `AnimatePresence` for toasts/popups; layout animations for reordering the "top apps" list as live totals change.
  - Respect `prefers-reduced-motion` / Windows "Animation effects" off → swap springs for quick fades.
- Never animate on every 1 s tick with a full re-render; update only changed values.

Screens:
1. **Today**: big total ring/bar, top apps list (icon, name, time, launches, mini limit bar), hour-by-hour timeline.
2. **Week**: stacked bars by category per day, comparison to last week.
3. **App detail**: usage history, launches per day, limit editor, rename/category.
4. **Limits**: list of limits with live bars, add/edit sheet.
5. **Settings**: idle timeout, day reset time, ignore list, start with Windows, widget options, theme, export/delete data.

## 10. Desktop widget

- Separate Tauri window: frameless, transparent, no taskbar entry, rounded 24 px.
- Draggable and resizable (small / medium / large layouts). Save position + size per monitor (key by monitor device name); if that monitor is gone, move onto the primary monitor.
- Modes: pinned to desktop (stays behind other windows) or always on top.
- Content: greeting + daily message, today's total, top 3 apps with icons, mini limit bars (live).
- **OLED mode** (setting): shift position by a few px every 5 min, dim to 40% after 2 min without hover, pure-black background in dark theme.

## 11. Daily message

- Generated locally from templates (no network). Pick based on time of day + stats:
  - "Morning! Yesterday you spent 3h 12m in VS Code. That's your longest coding day this week."
  - "Late-night Elden Ring again? Third night in a row."
  - "Light day so far: 47 minutes total. Nice."
- Template engine: list of templates with conditions (requires stat X, time window Y), weighted random, no repeat within 3 days.
- Phase 5 (optional, opt-in): rephrase via an AI API using **only aggregated numbers** — never window titles. API key from user settings, stored with Windows Credential Manager.

## 12. Tray

- Tray icon with: Open dashboard, Show/hide widget, Pause tracking (15 min / 1 h / until tomorrow), Quit.
- Start with Windows via the Tauri autostart plugin (setting, default on after first-run prompt).
- Single instance (Tauri single-instance plugin).

## 13. Phases (stop after each for testing)

**Phase 0 — Scaffold**: Tauri 2 + React + TS + Vite project, Framer Motion, lint/format (eslint, prettier, clippy, rustfmt), `.gitignore`, README skeleton, GitHub Actions CI building on `windows-latest` (cargo clippy, cargo test, npm run build).

**Phase 1 — Tracker core**: foreground hook, idle/lock/sleep handling, launch counting, SQLite schema + migrations, batched writes, tray with pause/quit. A debug command that dumps today's totals. *Done when:* a full day of my real use produces believable per-app totals (compare against my own sense of the day) at < 1% CPU.

**Phase 2 — Icons & identity**: name resolution, icon extraction + cache, fallback monogram icons, categories with built-in mapping.

**Phase 3 — Dashboard**: Today, Week, App detail screens with the design system + animations, live updates via `usage:tick`.

**Phase 4 — Limits**: CRUD, live bars, thresholds, toasts, popup window, snooze, strict mode.

**Phase 5 — Widget + daily message**: widget window, per-monitor position memory, OLED mode, template message engine.

**Phase 6 — Polish & ship**: settings screen, export/delete, first-run onboarding, reduced-motion support, app icon/branding, signed installer (MSI/NSIS), Tauri updater, GitHub Releases, README with GIFs.

**Later ideas**: weekly/yearly "Wrapped" animated recap, achievements/streaks, focus sessions, Steam game name lookup, browser-extension per-site tracking.

## 14. Quality bar

- Rust: no `unwrap()` in tracker paths; errors logged (to `%APPDATA%\ScreenGlance\logs`), tracker never crashes the app.
- Unit tests for: session splitting at day boundary, idle pause logic, limit threshold dedupe, launch de-duplication, message template selection.
- Clean shutdown flushes pending sessions.
- Keep Win32 calls in a `platform/windows` module behind a small trait so logic is testable without Windows APIs.

## 15. Working agreement

- Before each phase: short plan (files to create/change, crates/packages to add). Wait for my OK.
- After each phase: tell me exactly how to run and test it, and what to look for.
- Ask before adding dependencies not listed here.
- I'm on Windows with an OLED + a second monitor; I'm comfortable with Python/C++/React, newer to Rust and TypeScript — explain Rust-specific patterns briefly when you introduce them.
