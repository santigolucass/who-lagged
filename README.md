# Who Lagged?

Who Lagged? finds out what made your game lag. It sits next to the clock, notices when you start a
game, and records the game's frame times along with what your PC was doing. When you close the
game, it opens a report that says in plain words what most likely caused the stutters, FPS drops or
crashes. Examples: "GPU overheating", "RAM full, Windows swapping to disk", "Chrome using 40% CPU".

[Leia em português](README.pt-BR.md)

- **Light.** It uses well under 1% CPU and about 20 MB of RAM. Every report shows exactly how much it used.
- **Safe with anti-cheat.** It never touches the game's process. Frame timing comes from Windows'
  own event tracing, through Intel's PresentMon.
- **Private.** Nothing is uploaded. Reports stay on your PC.
- NVIDIA graphics cards only, for now. Windows 10 (22H2) and 11, 64-bit.

## Install

1. Download `WhoLagged-<version>-win64.zip` from Releases and unzip it to
   `C:\Program Files\WhoLagged` (Windows asks for admin permission to copy there). The app runs
   with admin rights at every logon, so keep it in a folder that only admins can change.
2. Run `who-lagged.exe` and click **Yes** on the Windows admin prompt. Windows only lets admin
   programs read frame timing. This prompt appears only this once: after that, Who Lagged starts
   with Windows by itself.
3. **"Windows protected your PC"?** The app isn't code-signed yet. Click **More info**, then
   **Run anyway**.

Then just play. The icon is grey while it waits, green while it records and yellow when paused.
Right-click it to pause, open the last report, see your report history or change the language.

## Where things are

Reports and recordings live in `%LOCALAPPDATA%\WhoLagged`. The last 50 sessions are kept, up to 1 GB.

## Uninstall

Right-click the icon, untick **Start with Windows**, and choose **Quit**. Then delete the app folder
and `%LOCALAPPDATA%\WhoLagged`.

## Develop

```bash
cargo test                                                   # cross-platform crates (macOS, Linux, Windows)
cargo xwin build --release --target x86_64-pc-windows-msvc   # Windows build from macOS
scripts/package.sh /path/to/PresentMon-2.6.1-x64.exe         # release zip in dist/
```

Design: `docs/superpowers/specs/`. Plans: `docs/superpowers/plans/`. Windows test checklist:
`docs/windows-test-checklist.md`.

Licence: MIT. Bundles Intel PresentMon (MIT). See `THIRD_PARTY_LICENSES.md`.
