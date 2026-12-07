# ScreenGlance

A fun, privacy-first screen time tracker for Windows. It records how long each app is in the
foreground and how often you launch it, then shows it in a rounded, bubbly dashboard with time
limits and a desktop widget.

**All data stays on your PC.** No accounts, no telemetry, no network calls.

> Status: early development (Phase 2, app names, icons and categories). See [SPEC.md](SPEC.md) for the full plan.

## Features

Working now:

- Per-app foreground time, with idle, lock and sleep detection
- Idle time recorded separately: 5 minutes without keyboard or mouse input counts as idle, not
  screen time (fullscreen games and videos never go idle)
- Launch counts, treating multi-process apps like Chrome or Discord as one launch
- Timeline of a day, week, month or year, with idle periods in orange; hover a block for details
- Tray icon: open the dashboard, pause tracking (15 min, 1 hour, until tomorrow), quit
- Real app names and icons. Games get their name from your Steam, Epic, GOG or Xbox library, so
  `Game-Win64-Shipping.exe` shows up as the game's actual title. Apps without an icon get a colored
  monogram.
- Categories (Games, Coding, Social, Browsing, Entertainment, Productivity, Other), guessed for
  well-known apps and games; rename or recategorize any app with the pencil button

Planned:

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
| `%APPDATA%\ScreenGlance\icons\<app id>.png`    | Cached app icons; safe to delete, re-extracted |
| `%APPDATA%\ScreenGlance\logs\screenglance.log` | Log file, rotated at 2 MB, last 5 kept         |

Until the Settings screen exists (Phase 6), settings can be changed in the `settings` table and take
effect on restart:

| Key                | Default    | Meaning                                                      |
| ------------------ | ---------- | ------------------------------------------------------------ |
| `idle_timeout_sec` | `300`      | Seconds without input before time counts as idle (60–3600)   |
| `day_reset`        | `00:00`    | When a new day starts, e.g. `04:00` for night owls           |
| `ignore_exes`      | shell apps | JSON array of exe names that never count, e.g. `["Foo.exe"]` |

## How app names are chosen

The first of these that gives a name wins:

1. Your own rename
2. A few built-in fixes (Steam's window is `steamwebhelper.exe`; Explorer is "File Explorer")
3. Game libraries on this PC: Steam, Epic, GOG and the Xbox app
4. Store (MSIX) apps: the name Windows shows in the Start menu
5. The exe's own description (Properties → Details)
6. The "Apps & features" list
7. The exe's file name

Names are checked again at every start, so a game installed later through a launcher still gets
its real name. All of this is read locally; nothing is looked up online.

## Project layout

```
src/                     React + TypeScript front end
  components/            AppIcon (icon or monogram), today's apps list and editor
  components/timeline/   day/week/month/year timeline and its tooltip
  lib/                   API wrappers, formatting, dates, categories, monograms, animation
  styles/                design tokens (colors, radii, spacing)
  types/api.ts           types shared with the Rust backend
src-tauri/src/           Rust backend (Tauri 2)
  tracker/               tracker thread, session state machine, day boundaries, batched writes
  identity/              app names, icons and categories, game library lookup
  platform/windows/      all Win32 calls (foreground hook, idle, lock/sleep, processes,
                         version info, registry, shell icons, PNG encoding)
  launches.rs            launch detection
  timeline.rs            builds timeline blocks for the dashboard
  db/                    SQLite schema, migrations and queries
  commands.rs            commands the UI calls
  tray.rs, dashboard.rs  tray menu and the on-demand dashboard window
app-icon.png             source of the app icons (`npx tauri icon app-icon.png` regenerates
                         src-tauri/icons; tray.png is a hand-cut head-only version)
```

## Privacy

ScreenGlance stores usage data in a local SQLite database under `%APPDATA%\ScreenGlance`. It never
records window titles, keystrokes or screen contents, and it does not send anything over the network.

## License

TBD
