# ScreenGlance

A fun, privacy-first screen time tracker for Windows. It records how long each app is in the
foreground and how often you launch it, then shows it in a rounded, bubbly dashboard with time
limits and a desktop widget.

**All data stays on your PC.** No accounts, no telemetry, no network calls.

> Status: early development (Phase 1, tracker core). See [SPEC.md](SPEC.md) for the full plan.

## Features

Working now:

- Per-app foreground time, with idle, lock and sleep detection
- Idle time recorded separately: 5 minutes without keyboard or mouse input counts as idle, not
  screen time (fullscreen games and videos never go idle)
- Launch counts, treating multi-process apps like Chrome or Discord as one launch
- Timeline of a day, week, month or year, with idle periods in orange; hover a block for details
- Tray icon: open the dashboard, pause tracking (15 min, 1 hour, until tomorrow), quit

Planned:

- Real app names and icons, categories
- Polished Today and Week dashboards with live updates
- Per-app, per-category and whole-PC time limits with gentle or strict mode
- Draggable desktop widget with a daily personalized message and an OLED-friendly mode

## Requirements

- Windows 10 1809+ or Windows 11 (x64)
- [Node.js](https://nodejs.org/) 24+
- [Rust](https://rustup.rs/) (stable, MSVC toolchain)
- Visual Studio Build Tools with the "Desktop development with C++" workload
- WebView2 runtime (preinstalled on Windows 11)

## Development

```sh
npm install          # install front-end dependencies
npm run tauri dev    # run the app with hot reload
```

The app starts in the system tray. In development builds the dashboard also opens automatically.
Closing the dashboard keeps tracking running; use **Quit** in the tray menu to stop.

| Command               | What it does                                                |
| --------------------- | ----------------------------------------------------------- |
| `npm run tauri dev`   | Run the desktop app in development mode                     |
| `npm run tauri build` | Build a release installer (NSIS + MSI)                      |
| `npm run build`       | Type-check and build the front end into `dist/`             |
| `npm run lint`        | ESLint                                                      |
| `npm run format`      | Format with Prettier                                        |
| `npm run check:rust`  | `cargo fmt --check`, Clippy (warnings as errors), and tests |
| `npm run check`       | Everything CI runs                                          |

## Where things live

| Path                                           | What                                           |
| ---------------------------------------------- | ---------------------------------------------- |
| `%APPDATA%\ScreenGlance\data.db`               | SQLite database (sessions, idle periods, apps) |
| `%APPDATA%\ScreenGlance\logs\screenglance.log` | Log file, rotated at 2 MB, last 5 kept         |

Until the Settings screen exists (Phase 6), settings can be changed in the `settings` table and take
effect on restart:

| Key                | Default    | Meaning                                                      |
| ------------------ | ---------- | ------------------------------------------------------------ |
| `idle_timeout_sec` | `300`      | Seconds without input before time counts as idle (60–3600)   |
| `day_reset`        | `00:00`    | When a new day starts, e.g. `04:00` for night owls           |
| `ignore_exes`      | shell apps | JSON array of exe names that never count, e.g. `["Foo.exe"]` |

## Project layout

```
src/                     React + TypeScript front end
  components/timeline/   day/week/month/year timeline and its tooltip
  lib/                   API wrappers, formatting, date math, animation presets
  styles/                design tokens (colors, radii, spacing)
  types/api.ts           types shared with the Rust backend
src-tauri/src/           Rust backend (Tauri 2)
  tracker/               tracker thread, session state machine, day boundaries, batched writes
  platform/windows/      all Win32 calls (foreground hook, idle, lock/sleep, processes)
  launches.rs            launch detection
  timeline.rs            builds timeline blocks for the dashboard
  db/                    SQLite schema, migrations and queries
  commands.rs            commands the UI calls
  tray.rs, dashboard.rs  tray menu and the on-demand dashboard window
```

## Privacy

ScreenGlance stores usage data in a local SQLite database under `%APPDATA%\ScreenGlance`. It never
records window titles, keystrokes or screen contents, and it does not send anything over the network.

## License

TBD
