# Icynook

A glass dock and top bar for Windows 11, on every screen. Everything turns off in one move, and Windows comes back as it was.

- `Ctrl + Alt + Shift + M` turns it on or off, even if the dock no longer responds.
- Icy the snowflake, at the top left, opens the menu and the settings.
- The wallpaper is never touched: Wallpaper Engine keeps managing it.
- `Alt + Space` searches applications, files and Windows settings.
- Panels for the sound of each application, the music, the network, the brightness, the calendar and the notifications.
- The bar sits at the top, or on both sides of the dock.
- Nothing leaves the computer, except the search for updates, and the city you type if you want the weather (open-meteo.com).
- The interface speaks English and French.

## Install

Run `Icynook_x.y.z_x64-setup.exe`. It installs for your account only, without administrator rights. Windows may show a warning, because the installer has no paid signature.

**Update:** nothing to download. Icynook looks for new versions every six hours and shows a pink dot on Icy. Settings > Updates installs them in one click, or lets them install by themselves. While the repository is private, this needs [GitHub CLI](https://cli.github.com) signed in to an account that can read it.

The notes of each version are in [CHANGELOG.md](CHANGELOG.md), and in French in [CHANGELOG.fr.md](CHANGELOG.fr.md).

**Uninstall:** Windows Settings > Apps > Icynook. The Windows desktop is restored and the start with Windows removed. Your settings are kept, unless you tick the box that deletes the data.

## If something goes wrong

If the taskbar did not come back:

```powershell
& "$env:LOCALAPPDATA\Icynook\icynook.exe" --restore
```

## Code

| Where | What |
|---|---|
| `icynook/src-tauri/src/shell.rs` | Hides the Windows taskbar, gives it back, and the guard process that does so if the application dies |
| `dock.rs`, `bar.rs`, `glass.rs` | The windows of the dock and bar, what they show, the glass behind them |
| `desktop.rs` | Keeps the desktop icons in place |
| `config.rs`, `settings.rs` | Settings: file, checks, window |
| `launcher.rs` | Start menu, search, shortcuts, power |
| `audio.rs`, `music.rs`, `network.rs`, `display.rs`, `notices.rs`, `weather.rs` | One file per panel |
| `update.rs` | Looks for updates, checks their signature, installs them |
| `icynook/ui/` | The pages, plain HTML without a build step. `icy.js` draws the snowflake |

**Texts:** the code holds the English text, which is also the key. Translations are in `icynook/ui/locales/`; `--check` fails if one is missing.

**Checks:** `icynook.exe --check` tests the rules without touching the desktop, and `node icynook/search.test.mjs` the ranking of the search. `--selftest` hides and restores the taskbar ten times.

## Make a version

You need Rust, Node and the Visual Studio Build Tools.

1. Change `version` in `icynook/src-tauri/Cargo.toml`.
2. Write its notes in `CHANGELOG.md` and `CHANGELOG.fr.md`.
3. Run `node icynook/release.mjs`. With `--publish`, it also creates the release on GitHub.

The installer is signed with `~/.tauri/icynook.key`. **This key is not in the repository and must be backed up**: without it, installed copies refuse every update.

What comes next is in [TODO.md](TODO.md), and the reasons behind the choices in [PLAN.md](PLAN.md) (both in French).
