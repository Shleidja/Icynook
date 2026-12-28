# Architecture

Icynook is one Rust program (Tauri 2) that draws its interface in WebView2 pages, plain HTML, CSS and JavaScript without a build step. It talks to Windows 11 directly: nothing is injected into other programs.

## Processes

| Process | Role |
|---|---|
| Icynook | The application: windows, settings, everything that reads Windows |
| Guard (`--watch`) | Holds `Ctrl + Alt + Shift + M` and restores the Windows desktop if the application dies or stops answering |
| WebView2 | Draws the pages; started by Windows for Icynook. One process draws them all (`BROWSER_ARGS`), which saves memory: a page that froze would freeze the others |

The mode only turns on once the guard is ready. Before the taskbar is touched, its state is written to `snapshot.json`; restoring deletes it once Windows confirms.

## Windows on screen

For each screen:

- a **dock** and a **bar** window: transparent WebView2 pages that let clicks through outside the zones the page reports;
- **glass panes** under them: native windows that Windows blurs and rounds (`dock/glass.rs`), placed where the page asks;
- a **widgets** window on the desktop, only if the search or the music is placed there.

The settings window exists only while open. Two hidden native windows stand in for the taskbar: one receives notification icons (`shell/tray.rs`), one the badges applications draw on their button (`shell/overlay.rs`). Icynook's own requests for the room of a dock go past the first one, straight to Explorer (`tray::aside`): through it, the room is never given back.

## Where the code is

| Folder or file | What |
|---|---|
| `src-tauri/src/main.rs` | Start, stop, command line, the list of commands the pages may call |
| `shell/` | Stands in for the Windows taskbar: hide and give back, guard (`mod.rs`), notification icons, badges |
| `dock/` | Docks and bars: state (`mod.rs`), icons and their order (`item.rs`), windows per screen (`screens.rs`), refresh (`refresh.rs`), what the pages ask (`actions.rs`), loops (`watch.rs`), glass, live previews, bar menus |
| `panels/` | One file per thing Windows is asked: sound, music, network, Wi-Fi, brightness, notifications, weather, start menu and search, status of the bar icons |
| `apps.rs` | Open windows, application icons, launching |
| `desktop.rs` | Keeps the desktop icons in place |
| `config.rs`, `settings.rs` | The settings file and its checks; the settings window and start with Windows |
| `update.rs`, `adopt.rs`, `i18n.rs` | Updates; take over from the 0.1 prototype; translations |
| `ui/<page>.html`, `.css`, `.js` | The four pages: `dock`, `bar`, `widgets`, `settings` |
| `ui/common.*`, `icons.js`, `symbols.js`, `search.js`, `icy.js` | Shared by the pages; the ranking of the search; the snowflake |

## How data moves

A page calls the program with `invoke('command', …)`. The program calls the page with `setState(…)` and a few other functions on `window`. `dock::refresh` builds what each page should show and sends it only when it differs from what was sent last. All shared state is behind one lock, `Docks`; nothing slow is done while holding it, and windows are only created or moved on the main thread.

## What runs all the time

| Loop | How often | What |
|---|---|---|
| `dock::watch_windows` | 300 ms | Open windows, full screen, screens, taskbars Explorer brought back |
| Status | 1.5 s | Volume and network; notifications, badges and music only if a screen shows them |
| Folders | 500 ms | What the File Explorer windows show, only if one is open |
| `dock::watch_mouse` | 15 ms while the mouse moves, 50 ms when still | Click-through, hidden docks, drags of desktop icons |
| `shell/tray.rs` | 100 ms | Stays the taskbar applications talk to |
| `desktop::watch` | 250 ms | Puts desktop icons back after the work area changed |
| Weather, updates | 30 min, 6 h | Network, off if not wanted |

When a full screen application covers every screen and no panel is open, windows are still watched, but folders and status are not read, pages receive nothing, and the mouse is read at 10 Hz. Keep it that way: **whatever nobody can see must not cost anything**.

To compare the cost of two builds, run `scripts/measure.ps1` with each, the computer left alone.
