> [!WARNING]
> **Beta software. Use at your own risk.** Provided "AS IS", without warranty of any kind. To the maximum
> extent permitted by law, the author is not liable for any damage or loss arising from its use, including
> lost work, inaccurate records or system instability. Screen time numbers are **estimates**, and limits are
> a nudge, not a lock.
> Full terms: [DISCLAIMER.md](https://github.com/gnkev/ScreenGlance/blob/v0.8.0-beta/DISCLAIMER.md) and
> [LICENSE](https://github.com/gnkev/ScreenGlance/blob/v0.8.0-beta/LICENSE) (MIT). The app asks you to accept
> them on first launch and records nothing until you do.

First public-facing build of **ScreenGlance**: a fun, privacy-first screen time tracker for Windows 10/11.
It records how long each app is in front and how often you open it, and shows that in a bubbly dashboard
with daily limits and a desktop widget. It's numbered 0.8 because the features are in place, but the
numbers still need testing over time to confirm they're accurate.

## Highlights

- **Per-app screen time** with idle, lock and sleep detection. Idle time is kept apart from screen time,
  and fullscreen games and videos never go idle.
- **Real app names and icons.** Games are named from your Steam, Epic, GOG or Xbox library, so
  `Game-Win64-Shipping.exe` shows up as the game's title.
- **Dashboard:** Today (categories, top apps, hourly chart, timeline), Week (by day and category,
  compared with last week, plus month and year history) and Apps (30-day history, rename, recategorize, hide).
- **Daily limits** for an app, a category or the whole PC: a toast at 90%, a popup at 100%, and an optional
  strict mode that minimizes the app until you add time. It never closes anything.
- **Desktop widget** in three sizes, with a daily message, today's total, top apps and live limit bars.
  Its ⚙ button holds its settings, including **OLED care** (drift, dim after a while, pure black).
- **Settings:** pause and resume, idle timeout, when a new day starts, theme, start with Windows, apps
  never to track, **export to JSON and CSV**, and delete all data.
- **Private.** No network access, no telemetry. Everything stays in `%AppData%\ScreenGlance`. It never
  records window titles, keystrokes, screenshots or web addresses.

## Requirements

- Windows 10 or 11, x64
- Microsoft Edge WebView2 runtime (part of Windows 11 and most up-to-date Windows 10 PCs)
- No administrator rights needed

## Install

1. Download `ScreenGlance-0.8.0-beta-win-x64.zip` below and check its SHA-256 (see Checksums).
2. Extract it anywhere and run `ScreenGlance.exe`. It isn't code-signed, so SmartScreen may warn the first time.
3. Accept the disclaimer, then choose whether to start with Windows and show the widget.

## Known limitations

- The numbers are estimates based on what Windows reports as the foreground window. Remote desktop,
  virtual machines and clock changes can make them wrong. Please report anything that looks off.
- About 175 MB of memory with the widget open, almost all of it WebView2. The tracker itself is about 10 MB.
- Show desktop (Win+D) hides the widget when it isn't kept on top.
- Exclusive fullscreen games draw over limit alerts until you alt-tab.
- Mainly tested on Windows 11 with two monitors. Windows 10 is untested.

The full list is in the [README](https://github.com/gnkev/ScreenGlance/blob/v0.8.0-beta/README.md#known-limitations).
To remove the app, see [Uninstall](https://github.com/gnkev/ScreenGlance/blob/v0.8.0-beta/README.md#uninstall).

## Checksums (SHA-256)

| File                                  | SHA-256                                                            |
| ------------------------------------- | ------------------------------------------------------------------ |
| `ScreenGlance-0.8.0-beta-win-x64.zip` | `71547c03f9367e30276228eec2f1c9e96b93fb561380fcc2757245aff7db6c87` |
| `ScreenGlance.exe` (inside the zip)   | `caef7ff2138c699e4f4d8a69ddebcc37886bc0189901bbd29229baacf64e6ecb` |

Verify in PowerShell: `Get-FileHash .\ScreenGlance-0.8.0-beta-win-x64.zip -Algorithm SHA256`
