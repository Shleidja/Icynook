# Icynook

A glass dock for Windows 11, with everything the taskbar used to hold, on every screen. Everything turns off in one move, and Windows comes back as it was.

- `Ctrl + Alt + Shift + M` turns it on or off, even if the dock no longer responds.
- Icy the snowflake, on the left, opens the menu and the settings.
- The wallpaper is never touched: Wallpaper Engine keeps managing it.
- `Alt + Space` searches applications, files and Windows settings.
- Panels for the sound of each application, the music, the network, the brightness, the calendar and the notifications.
- Everything sits in one piece of glass at the bottom centre. Or in three pieces, at both ends of the screen, or in a top bar: your choice.
- Nothing leaves the computer, except the search for updates, and the city you type if you want the weather (open-meteo.com).
- The interface speaks English and French.

## Install

Download `Icynook_x.y.z_x64-setup.exe` from the [latest version](https://github.com/Shleidja/Icynook/releases/latest) and run it. It installs for your account only, without administrator rights. Windows may show a warning, because the installer has no paid signature.

**Update:** nothing to download. Icynook looks for new versions every six hours and shows a pink dot on Icy. Settings > General installs them in one click, or lets them install by themselves.

The notes of each version are in [docs/CHANGELOG.md](docs/CHANGELOG.md), and in French in [docs/CHANGELOG.fr.md](docs/CHANGELOG.fr.md).

**Uninstall:** Windows Settings > Apps > Icynook. The Windows desktop is restored and the start with Windows removed. Your settings are kept, unless you tick the box that deletes the data.

## If something goes wrong

If the taskbar did not come back:

```powershell
& "$env:LOCALAPPDATA\Icynook\icynook.exe" --restore
```

## Code

Rust and Tauri 2, pages in plain HTML without a build step. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) says where everything is, how it fits together and what runs all the time.

| Where | What |
|---|---|
| `src-tauri/src/` | The program: `shell/` hides and gives back the taskbar, `dock/` draws docks and bars, `panels/` asks Windows |
| `ui/` | The pages; `flags/` holds the flags |
| `scripts/` | Builds and publishes the installer, checks the pull requests, measures the cost |
| `docs/` | Architecture and the notes of each version |

**Texts:** the code holds the English text, which is also the key. Translations are in `ui/locales/`; `--check` fails if one is missing.

**Checks:** `icynook.exe --check` tests the rules without touching the desktop, and `node scripts/search.test.mjs` the ranking of the search. `--selftest` hides and restores the taskbar ten times.

## Contribute, and make a version

Every pull request is checked, built and installed by GitHub Actions, and every new version merged into `main` is signed and published the same way. See [CONTRIBUTING.md](.github/CONTRIBUTING.md).

What comes next is in the [issues](https://github.com/Shleidja/Icynook/issues), grouped by milestone.

## License

[MIT](LICENSE). The flags of `ui/flags/` come from [country-flag-icons](https://www.npmjs.com/package/country-flag-icons) 1.6.20, also under the [MIT license](ui/flags/LICENSE).
