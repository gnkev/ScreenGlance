# ScreenGlance

A fun, privacy-first screen time tracker for Windows. It records how long each app is in the
foreground and how often you launch it, then shows it in a rounded, bubbly dashboard with time
limits and a desktop widget.

**All data stays on your PC.** No accounts, no telemetry, no network calls.

> Status: early development (Phase 5, desktop widget). See [SPEC.md](SPEC.md) for the full plan.

## Features

Working now:

- Per-app foreground time, with idle, lock and sleep detection
- Idle time recorded separately: 5 minutes without keyboard or mouse input counts as idle, not
  screen time (fullscreen games and videos never go idle)
- Launch counts, treating multi-process apps like Chrome or Discord as one launch
- Timeline of a day, week, month or year, with idle periods in orange; hover a block for details
- Tray icon: open the dashboard, show or hide the widget, pause tracking (15 min, 1 hour, until
  tomorrow), quit
- Real app names and icons. Games get their name from your Steam, Epic, GOG or Xbox library, so
  `Game-Win64-Shipping.exe` shows up as the game's actual title. Apps without an icon get a colored
  monogram.
- Categories (Games, Coding, Social, Browsing, Entertainment, Productivity, Other), guessed for
  well-known apps and games
- **Today:** screen time by category, top apps (re-ordering as you use them), hour-by-hour chart
  and the day's sessions. Numbers tick up live, once a second, while the dashboard is open.
- **Week:** day-by-day bars by category, comparison with the same days last week, top apps and
  categories, and a month/year history
- **Apps:** search and filter every app seen; each app has a 30-day history, launches per day,
  and settings to rename, recategorize or hide it (hidden apps are left out of all totals)
- **Limits:** daily time budgets for an app, a category or the whole PC, on the days you pick.
  Bars fill live (green, amber at 70%, coral at 90%); at 90% a toast says how much time is left,
  and at 100% a popup offers "5 more minutes", "Add 30 min" or "OK, I'm done". Strict mode
  minimizes the app whenever it's opened until you add time; it never closes anything.
- **Desktop widget:** a greeting and daily message, today's total (click it for the dashboard)
  and top apps with live limit bars; the large size adds category and whole-PC limits. Drag it
  anywhere; hover it for its toolbar (size, pinned to the desktop or always on top, OLED care,
  dashboard, hide). It remembers its place and size on each monitor.
- **Daily message:** picked from about 100 built-in templates to fit the time of day and your
  stats (your longest coding day this week, a third late night of the same game, a light day so
  far...). One per morning, afternoon, evening and night, never the same one twice within 3
  days. Made on your PC; nothing is sent anywhere.
- Animations respect Windows' "Animation effects" setting (off means quick fades only)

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

## How limits work

- Limits count active time only; idle time and hidden apps don't count.
- They're checked every second in the background, with or without the dashboard open.
- Each alert shows at most once per limit per day. Adding time brings the popup back when the
  extra time runs out. Editing a limit starts its alerts over for the day.
- The toast and popup stay on top but don't take the keyboard from what you're typing in.
- Strict mode is for app and category limits. Pausing tracking from the tray also pauses it.
- Games in exclusive fullscreen draw over every window, so alerts may only appear after alt-tab
  (strict mode still minimizes the game).

## The widget

- Shown on first run. Hide it from its toolbar or the tray; it stays hidden until you show it
  again from the tray. A hidden widget is closed, so it uses no memory.
- **Pinned to the desktop** keeps it behind your windows. Windows' "Show desktop" (Win+D) hides
  it along with everything else; click any window or show the widget from the tray to get it
  back. **Always on top** keeps it above other windows.
- **OLED care** moves the widget a few pixels every 5 minutes, dims it to 40% after 2 minutes
  without the mouse over it, and uses a pure-black background in dark mode.
- Positions are saved per monitor. If the monitor it was on is unplugged, it opens on the main
  monitor.

## Project layout

```
src/                     React + TypeScript front end
  screens/               Today, Week, Apps, Limits and App detail screens
  alerts/                the limit toast and popup (separate small windows)
  widget/                the desktop widget (its own window)
  components/            sidebar, cards, app rows, app icon (or monogram), app settings form,
                         limit bar and limit editor
  components/charts/     category ring and stacked bar chart (plain SVG/CSS)
  components/timeline/   day/week/month/year timeline and its tooltip
  lib/                   API wrappers, live usage and limits stores, navigation, formatting, dates,
                         categories, monograms, animation
  styles/                design tokens (colors, radii, spacing)
  types/api.ts           types shared with the Rust backend
src-tauri/src/           Rust backend (Tauri 2)
  tracker/               tracker thread, session state machine, day boundaries, batched writes
  identity/              app names, icons and categories, game library lookup
  platform/windows/      all Win32 calls (foreground hook, idle, lock/sleep, processes,
                         version info, registry, shell icons, PNG encoding)
  launches.rs            launch detection
  timeline.rs            builds timeline blocks for the dashboard
  summary.rs             hourly and daily totals by category
  limits.rs              which limits apply, how much is used, which alerts are due
  alerts.rs              creates and places the toast and popup windows
  widget.rs              the widget window: placement per monitor, pinned/on top, saved options
  messages/              daily message: templates, the stats they use, and the picker
  db/                    SQLite schema, migrations and queries (limits in db/limits.rs)
  commands.rs            commands the UI calls (it also listens to the `usage:tick` and
                         `app:new` events, sent only while the dashboard or widget is open)
  tray.rs, dashboard.rs  tray menu and the on-demand dashboard window
app-icon.png             source of the app icons (`npx tauri icon app-icon.png` regenerates
                         src-tauri/icons; tray.png is a hand-cut head-only version)
```

## Privacy

ScreenGlance stores usage data in a local SQLite database under `%APPDATA%\ScreenGlance`. It never
records window titles, keystrokes or screen contents, and it does not send anything over the network.

## License

TBD
