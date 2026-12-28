# Contributing

Read [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md) first: where the code is and what runs all the time.

## A pull request

1. Work on a branch, open a pull request to `main`, fill in its three sections.
2. GitHub Actions posts one comment, kept up to date: **Ready to merge** or **Not ready to merge**, with the whole checklist.
3. Something is red: open *details*, fix, push. After changing only the description, *Re-run failed jobs* is enough.
4. Merge when it is ready. GitHub refuses the merge until then.

## What is checked for you

| Check | What it proves |
|---|---|
| Guidelines | Version and notes agree in both languages, no key in the files, comments in English, description filled in, search ranking |
| Build | It compiles from `Cargo.lock` without a warning, the installer is made, `icynook.exe --check` passes: rules, settings, a French text for every English one |
| Install, on Windows 11 | The published version installs, the new one replaces it and keeps the settings, starts and quits, then uninstalls |

The comment links to the installer that was built, to try it before merging. It is a test build: Settings > General shows its date, and once the same version is published, Icynook offers it as an update.

**What it cannot see:** how it looks, two screens, desktop icons staying in place, games, Bluetooth, real audio outputs. Say in the description what you tried by hand.

## Guidelines

- Code, comments and commits in English. A text of the interface is written in English in the code, and translated in `ui/locales/`.
- Windows must come back as it was: whatever changes the taskbar or the desktop also undoes it, even after a crash.
- The smallest change that works, and a check in `check_rules` for logic that could break.
- Icynook runs all day, beside games. A new loop or a new question to Windows runs only while something shows its answer; say its rate in the architecture notes.
- One folder per subject: what stands in for the taskbar in `shell/`, docks and bars in `dock/`, what is asked of Windows for a panel in `panels/`. A page keeps its markup, style and script in three files of the same name.
- A new file with texts of the interface is added to the list in `i18n.rs`, which checks their translations.

## Rules of the interface

1. **One button per thing, in one place.**
2. **Everything can be moved and sized**: position, size, shape, colour, visibility.
3. **Our panels stay simple**, and do the everyday things without opening those of Windows. Each one ends with a link to the full Windows settings.
4. **Everything moves smoothly.**
5. **Going back to Windows is always possible**, and Wallpaper Engine keeps the wallpaper.

| Thing | Its only place |
|---|---|
| Applications, settings, sleep, shutting down | Start menu, on Icy |
| Search | With Icy, with the clock, in the dock or on the desktop |
| Sound, network, brightness, music, applications in the background | One icon each, next to the clock unless moved to the dock |
| Date, weather, calendar, notifications | The clock |
| Pinned and open applications, File Explorer, chosen folders, recycle bin | Dock, in the order the user dragged them |
| What shows on a dock or a bar, where, and how it looks | Settings > Elements |

## On your computer

You need Rust, Node and the Visual Studio Build Tools.

```powershell
node scripts/release.mjs
```

It builds the installer and prints its path. `scripts/measure.ps1` shows the processor and memory Icynook uses. `icynook.exe --check` tests the rules without touching the desktop; `--selftest` hides and restores the taskbar ten times.

## Publish a version

Icynook stays in 0.x until it is well tried. Small fixes raise the last number (0.7.1), a new set of features the middle one (0.8.0).

1. In a pull request, change `version` in `src-tauri/Cargo.toml`, run `cargo check` to update `Cargo.lock`, and add the notes at the top of `docs/CHANGELOG.md` and `docs/CHANGELOG.fr.md`.
2. The comment then says **Merging publishes version x.y.z**.
3. Merge. The installer that was just checked is signed, verified with the key installed copies trust, and published.

The signing key is the secret `TAURI_SIGNING_PRIVATE_KEY` of the repository; pull requests never receive it. The owner sets it once:

```powershell
Get-Content -Raw "$env:USERPROFILE\.tauri\icynook.key" | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo Shleidja/Icynook
```

GitHub never shows a secret again: **the file must still be backed up**. Without it, installed copies refuse every update.
