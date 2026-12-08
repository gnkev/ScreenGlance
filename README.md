# ScreenGlance

A fun, privacy-first screen time tracker for Windows 10 and 11.

**It records how long each app is in front and how often you open it, then shows that in a
rounded, bubbly dashboard with daily limits and a desktop widget.** Everything stays on your PC:
no accounts, no telemetry, no network connections.

> **Status: beta (v0.8.1-beta).** Works day-to-day on the author's Windows 11 setup, but it
> hasn't been tested widely (Windows 10, other hardware, many apps and games). The numbers need
> testing over time to confirm they're accurate; treat them as estimates. See
> [Known limitations](#known-limitations).
>
> **Use at your own risk.** The software is provided "as is", without warranty, and the author
> accepts no liability for its use. Read the [DISCLAIMER](DISCLAIMER.md) before using it.

## Screenshots

![The Today dashboard: 4h 55m of screen time split by category, and top apps with their time and launch counts](docs/screenshots/today.png)

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/widget.png" alt="The desktop widget: a greeting, a daily message, today's total and the top three apps"><br>
      <sub><b>Desktop widget.</b> A daily message, today's total and your top apps, right on the desktop.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/limit-popup.png" alt="The time's-up popup with buttons for 5 more minutes, add 30 minutes, or OK, I'm done"><br>
      <sub><b>Time's up.</b> At 100% of a limit you choose: 5 more minutes, 30 more, or call it a day.</sub>
    </td>
  </tr>
</table>

![The Limits screen: a strict daily limit for Google Chrome with its bar almost full](docs/screenshots/limits.png)

<p align="center">
  <img src="docs/screenshots/limit-toast.png" alt="A toast notification: 3 min of Google Chrome left" width="460"><br>
  <sub><b>Heads-up at 90%.</b> A toast tells you how much time is left before the limit.</sub>
</p>

## Install

1. Download `ScreenGlance-<version>-win-x64.zip` from the repository's **Releases** page, check its
   SHA-256 against the release notes, and extract it anywhere (for example
   `%LocalAppData%\Programs\ScreenGlance`).
2. Run `ScreenGlance.exe`. The binary isn't code-signed, so SmartScreen may warn you the first
   time ("More info" → "Run anyway").
3. On first launch you're asked to accept the disclaimer. Nothing is recorded until you do. Then
   choose whether to start with Windows and show the widget.

ScreenGlance needs the Microsoft Edge **WebView2 runtime**. It's part of Windows 11 and of most
up-to-date Windows 10 PCs; if the app doesn't open, install the
[Evergreen WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

**Upgrading:** quit ScreenGlance from the tray, replace `ScreenGlance.exe`, and start it again.
Your data and settings are kept. If you move the folder, the next start updates the "Start with
Windows" entry to the new place.

## Features

- **Tracking.** Time per app while it's in front, with idle, lock and sleep detection. After 5
  minutes without keyboard or mouse input (you can change this) time counts as idle, not screen
  time; fullscreen games and videos never go idle. Launch counts treat multi-process apps like
  Chrome or Discord as one launch.
- **Real app names and icons.** Games get their name from your Steam, Epic, GOG or Xbox library,
  so `Game-Win64-Shipping.exe` shows up as the game's title. Apps are sorted into categories
  (Games, Coding, Social, Browsing, Entertainment, Productivity, Other) that you can change.
- **Today:** screen time by category, top apps, an hour-by-hour chart and a timeline of the day.
  Numbers tick up live while the dashboard is open.
- **PC on:** how long the computer was on each day, whatever was open. Idle and locked time
  count; sleep, shut-down and paused time don't. It's a tally of its own, shown on Today and
  Week (and in each day's tooltip); app screen time is never taken from it.
- **Week:** day-by-day bars by category, comparison with last week, top apps and categories, and
  a month and year history.
- **Apps:** every app seen, with a 30-day history and options to rename, recategorize, hide it
  (hidden apps are left out of all totals) or give it an icon of your own: any PNG, JPG, ICO,
  BMP or GIF picture, handy for apps that have no icon.
- **Limits:** daily time budgets for an app, a category or the whole PC, on the days you pick.
  At 90% a toast says how much time is left; at 100% a popup offers "5 more minutes", "Add 30
  min" or "OK, I'm done". Strict mode minimizes the app whenever it's opened until you add time.
  It never closes anything.
- **Desktop widget:** a greeting and a daily message, today's total and your top apps with live
  limit bars. It comes in three sizes; the large one adds category and whole-PC limits. Hover it
  for its toolbar (size, keep on top, ⚙ settings, dashboard, hide). It remembers its place and
  size on each monitor.
- **OLED care** for the widget: it drifts a few pixels every 5 minutes, dims after a while without
  the mouse over it, and uses a pure-black background in dark mode. Each part can be turned off or
  tuned.
- **Daily message:** picked from about 100 built-in templates to fit the time of day and your
  stats (your longest coding day this week, a third late night of the same game, a light day so
  far...). Made on your PC; nothing is sent anywhere.
- **Settings:** everything the tray menu does plus idle timeout, when a new day starts, theme
  (system, light, dark), start with Windows, apps never to track, export and delete.
- Animations follow Windows' "Animation effects" setting (off means quick fades only).

## Usage

ScreenGlance lives in the system tray. Closing the dashboard keeps tracking running.

**Tray menu:**

- **Open dashboard.** Also opens on a left click of the icon.
- **Show widget.** Shows or hides the desktop widget.
- **Pause tracking.** For 15 minutes, 1 hour or until tomorrow; then **Resume**. Pausing also
  pauses limits and strict mode.
- **Settings.** Opens the dashboard's Settings screen.
- **Quit.** Stops tracking until you start the app again.

**Settings screen:**

| Section     | What's there                                                                      |
| ----------- | --------------------------------------------------------------------------------- |
| Tracking    | Pause and resume, idle timeout (1–60 min), when a new day starts (00:00–06:00)    |
| Widget      | Show it, size, keep on top, daily message, how many top apps, OLED care in detail |
| General     | Start with Windows, theme                                                         |
| Don't track | Apps whose time never counts, picked from the apps seen or typed as `name.exe`    |
| Your data   | Export to JSON and CSV, open the data folder, delete everything                   |
| About       | Version, log folder                                                               |

The widget's ⚙ button shows the same widget options inside the widget itself.

**Export** writes a folder named `ScreenGlance export <date> <time>` to your Downloads folder and
opens it in Explorer:

- `screenglance.json`: everything (apps, sessions, idle periods, launches, limits, settings).
- `sessions.csv`: one row per session, with app, category, start, end and seconds.
- `daily.csv`: active and idle seconds and launches per app per day.

**Delete all data** asks you to type `DELETE`, then wipes the database and cached icons and
restarts the app. You can choose to reset your settings too.

## What it changes on your system

| What                                                 | When                                 | How to undo                                                       |
| ---------------------------------------------------- | ------------------------------------ | ----------------------------------------------------------------- |
| `%AppData%\ScreenGlance` (database, icons, logs)     | Always                               | Delete the folder                                                 |
| `%LocalAppData%\com.screenglance.desktop` (WebView2) | Always                               | Delete the folder                                                 |
| `HKCU\…\CurrentVersion\Run\ScreenGlance`             | Only with "Start with Windows" on    | Turn it off in Settings                                           |
| Other apps' windows                                  | Only with strict mode on for a limit | They're minimized, never closed; add time or turn strict mode off |

No administrator rights are needed. Nothing is installed and no system settings are changed.

### Uninstall

1. Turn off **Start with Windows** in Settings (or choose **Delete all data** with "also reset
   settings", which turns it off too).
2. **Quit** from the tray.
3. Delete the folder you extracted, `%AppData%\ScreenGlance` and
   `%LocalAppData%\com.screenglance.desktop`.

## Privacy

ScreenGlance makes **no network connections** and collects no telemetry. Everything it writes stays
on your PC:

- `%AppData%\ScreenGlance\data.db`: app names, program paths and categories; when each app was in
  front, idle periods, launches, when the PC was on, limits, and your settings.
- `%AppData%\ScreenGlance\icons\`: app icons, copied from the programs, and in `custom\`
  the pictures you picked as icons.
- `%AppData%\ScreenGlance\logs\screenglance.log` (rotated at 2 MB, last 5 kept): diagnostics,
  including app names and program paths. Review it before sharing it in a bug report.

It **never** records window titles, keystrokes, screenshots, web addresses or what's inside any
app. It reads local game library files (Steam, Epic, GOG, Xbox) only to show games under their
real names.

## How it works

- **Tracking.** A background thread listens for foreground-window changes
  (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`) and checks input idle time with `GetLastInputInfo`
  every few seconds. Lock, unlock, sleep and resume end and start sessions. Sessions are kept in
  memory and written to SQLite in batches, so the disk stays quiet. Background CPU use stays well
  under 1%.
- **Days.** A new day starts at midnight, or at the time you set (for example 04:00 for night
  owls). A session running across that time is split between the two days.
- **App names** come from the first of these that has one: your rename, a few built-in fixes,
  the game libraries on this PC, the Start menu name of Store apps, the exe's description, the
  "Apps & features" list, and finally the file name. All of it is read locally.
- **Limits** count active time only; idle time and hidden apps don't count. They're checked every
  second in the background. Each alert shows at most once per limit per day, and adding time
  brings the popup back when the extra time runs out. The toast and popup stay on top but don't
  take the keyboard from what you're typing in.
- **The widget** is its own small window. Off "keep on top", it drops behind your other windows
  whenever you click one of them. Positions are saved per monitor; if that monitor is unplugged it
  opens on the main one. A hidden widget is closed, so it uses no memory.

## Known limitations

- **The numbers are estimates.** They follow what Windows reports as the foreground window. Remote
  desktop, virtual machines, apps hosted in other apps, and clock or time zone changes can make
  them wrong. This beta is about confirming accuracy over time; please report anything that looks
  off.
- **Memory.** The dashboard and widget are web views (WebView2). With only the tray and widget open,
  the app uses about 175 MB, almost all of it WebView2; the tracker itself is about 10 MB. A
  closed dashboard and a hidden widget use no memory.
- **Show desktop (Win+D) hides the widget** when it isn't kept on top, along with every other
  window. Click any window, or show it from the tray, to bring it back.
- **Exclusive fullscreen games** draw over every window, so limit alerts may only appear after you
  alt-tab. Strict mode still minimizes the game.
- **Apps running as administrator** may not be minimized by strict mode, because Windows doesn't
  let a normal app control an elevated one.
- **Changing when a new day starts** applies after a restart (the Settings screen offers one).
- **Tested mainly on Windows 11** with two monitors, one of them OLED. Windows 10 is untested.

## Build

Requires:

- [Node.js](https://nodejs.org/) 24+
- [Rust](https://rustup.rs/) (stable, MSVC toolchain)
- Visual Studio Build Tools with the "Desktop development with C++" workload
- The WebView2 runtime

```sh
npm install          # front-end dependencies
npm run tauri dev    # run with hot reload (the dashboard opens on start)
```

| Command                 | What it does                                                    |
| ----------------------- | --------------------------------------------------------------- |
| `npm run tauri dev`     | Run the app in development mode                                 |
| `npm run check`         | Prettier, ESLint, TypeScript, `cargo fmt`, Clippy and the tests |
| `.\scripts\release.ps1` | Build the portable release zip and print its SHA-256 hashes     |

`release.ps1` runs `npx tauri build --no-bundle`, then puts `ScreenGlance.exe`, this README, the
LICENSE and the DISCLAIMER into `release\ScreenGlance-<version>-win-x64.zip`.

### Project layout

```
src/                     React + TypeScript front end
  screens/               Today, Week, Apps, Limits, App detail and Settings
  onboarding/            first-run disclaimer and setup
  alerts/                the limit toast and popup (separate small windows)
  widget/                the desktop widget (its own window)
  components/            cards, app rows, icons, forms, toggles, limit bars, charts, timeline
  lib/                   API wrappers, stores (live usage, limits, settings), navigation,
                         formatting, dates, categories
  styles/                design tokens (colors, radii, spacing)
  types/api.ts           types shared with the Rust backend
src-tauri/src/           Rust backend (Tauri 2)
  tracker/               tracker thread, sessions, day boundaries, batched writes
  identity/              app names, icons and categories, game library lookup
  platform/windows/      all Win32 calls
  messages/              daily message templates, the stats they use, and the picker
  db/                    SQLite schema, migrations and queries
  limits.rs, alerts.rs   limit checks and the alert windows
  widget.rs              the widget window and its options
  control.rs             settings, pause, widget, export and delete commands
  export.rs              JSON and CSV export
  commands.rs            dashboard data commands
  tray.rs, dashboard.rs  tray menu and the on-demand dashboard window
```

## Manual test checklist

1. **First run.** Start with no `%AppData%\ScreenGlance`. The dashboard opens on the disclaimer;
   "Don't accept and quit" exits. Accept, pick the options, and finish.
2. **Tracking.** Use two or three apps for a few minutes each. Today shows each one within a few
   seconds of the real time (compare with a clock).
3. **Idle.** Leave the PC alone past the idle timeout. That time appears as idle (orange), not as
   the app's time. Play a fullscreen video for the same time: it stays active.
4. **Lock and sleep.** Lock the PC (Win+L) for a minute, and sleep and wake it. No time is counted
   while locked or asleep.
5. **Day reset.** Set "New day starts at" to a time a few minutes ahead and restart. A session
   running across it is split between the two days.
6. **Limits.** Add a 2-minute limit for an app. The toast appears at 90% and the popup at 100%.
   With strict mode on, reopening the app minimizes it until you add time.
7. **Widget.** Drag it to each monitor and change its size; quit and restart, and it comes back in
   the same place. Toggle keep on top. Open ⚙ and change OLED care; the Settings screen shows the
   same values, and the other way round.
8. **Pause.** Pause for 15 minutes from Settings. The tray shows the pause too; nothing is counted
   until you resume.
9. **Theme.** Switch between light, dark and system. The dashboard and widget follow right away.
10. **Export.** Export your data. The folder opens in Explorer; the CSV files open in Excel.
11. **Start with Windows.** Turn it on, sign out and back in. ScreenGlance starts in the tray
    without opening the dashboard.
12. **Delete.** Delete all data. The app restarts with empty stats.

## License

Copyright (c) 2026 Kevin Guzman.

Released under the [MIT License](LICENSE).

## Disclaimer

**Beta software, provided "AS IS", without warranty of any kind. Use at your own risk.** To the
maximum extent permitted by law, the author and contributors are not liable for any damage or loss
arising from its use, including lost work, inaccurate records or system instability. Screen time
numbers are estimates, and limits are a nudge, not a lock.

The full terms are in **[DISCLAIMER.md](DISCLAIMER.md)**, which adds to the
[MIT License](LICENSE). The app asks you to accept them on first launch.

This is an independent project. It is not affiliated with, endorsed by, or sponsored by Microsoft
Corporation, Valve, Epic Games, GOG or any other company. Microsoft and Windows are trademarks of
the Microsoft group of companies. Other product names are used only to describe compatibility and
belong to their respective owners.
