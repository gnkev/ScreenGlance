# Disclaimer

**ScreenGlance** (the "Software") is **beta** software. Read this disclaimer before downloading,
building, installing or running it. By doing any of those things, you acknowledge that you have
read it and agree to use the Software entirely at your own risk. If you do not agree, do not use
the Software.

This disclaimer adds to the [MIT License](LICENSE) under which the Software is distributed. It
does not restrict any right the License grants.

## 1. No warranty

The Software is provided **"AS IS" and "AS AVAILABLE", without warranty of any kind**, express,
implied or statutory. This includes, without limitation, any warranty of merchantability, fitness
for a particular purpose, title, non-infringement, accuracy, reliability or compatibility. There is
also no warranty that the Software will be error-free, uninterrupted, secure, or that it will work
with your hardware, drivers or version of Windows.

## 2. Numbers are estimates

The screen time, idle time, launch counts and limits the Software shows are **estimates**. They
depend on how Windows reports the foreground window, keyboard and mouse input, sleep, lock and
running processes. They can be wrong, for example with fullscreen games, remote desktop, virtual
machines, several monitors, apps that run in other apps, or a clock or time zone change.

Do not rely on the Software for billing, timekeeping for work, legal, medical, safety or
parental-control purposes. Limits and strict mode are a nudge, not a lock: they can be bypassed,
and they never close apps or save your work.

## 3. What the Software does on your system, and your responsibility

While running, the Software:

- records which app is in front and for how long, how often apps are started, and when the PC is
  idle, locked or asleep. It stores app names, program paths and icons. It never records window
  titles, keystrokes, screenshots, web addresses or the contents of any app;
- reads local game library files (Steam, Epic, GOG, Xbox) only to show games under their real names;
- with **strict mode** on for a limit, minimizes the windows of other apps when that limit is used up;
- with **Start with Windows** on, adds a `ScreenGlance` entry under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`;
- keeps its own windows (the widget and limit alerts) on screen, including above other windows.

Everything it stores stays in `%AppData%\ScreenGlance` on your PC. It makes no network
connections. You are solely responsible for:

- deciding whether the Software is suitable for your system;
- backing up your data and settings;
- any consequences of running it, including running it on systems you do not own or administer,
  or to record someone else's use of a PC (check the law, and your employer's or organisation's
  policies, first).

## 4. Limitation of liability

**To the maximum extent permitted by applicable law**, in no event shall the author, copyright
holders or contributors be liable for any claim, damages or other liability. That includes any
direct, indirect, incidental, special, exemplary, punitive or consequential damages, and, without
limitation:

- loss of data or work, including unsaved work in an app minimized by strict mode;
- inaccurate or missing screen time records;
- system instability or misconfiguration;
- display damage, including burn-in;
- loss of profits, revenue or business opportunity;
- business interruption;
- cost of substitute goods or services.

This applies however caused and under any theory of liability, whether in contract, strict
liability or tort (including negligence or otherwise). It applies even if advised of the
possibility of such damages.

Some jurisdictions do not allow certain warranties to be excluded or certain liability to be
limited. In those jurisdictions, the exclusions and limitations above apply to the greatest extent
permitted by law.

## 5. No support or maintenance obligation

The author has no obligation to provide support, maintenance, updates, bug fixes or security
fixes. The Software may change, or development may stop, at any time without notice.

## 6. Unofficial software and trademarks

The Software is an independent project. It is **not affiliated with, endorsed by, or sponsored by**
Microsoft Corporation, Valve Corporation, Epic Games, GOG, or any app or game it shows. OLED care
does not guarantee protection against burn-in.

Microsoft, Windows and Xbox are trademarks of the Microsoft group of companies. Steam is a
trademark of Valve Corporation. All other product names and trademarks belong to their respective
owners and are used only to describe compatibility.

## 7. Unsigned binaries

Release binaries are not code-signed. Windows SmartScreen or antivirus software may warn about
them. Only download releases from this repository, verify the published SHA-256 checksum, or build
from source.
