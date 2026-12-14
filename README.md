# Who Lagged?

**Find out what made your game stutter.** Who Lagged? sits in the Windows tray, notices when you
start a game, and records the game's frame times next to what your PC was doing. When you close the
game, it opens a report that says in plain words what most likely caused the stutters, FPS drops or
crashes, and what to try.

[Leia em português](README.pt-BR.md)

> **Likely cause: Another app competing with the game** (high confidence).
> python.exe used about 31% of your GPU while you played.

From a real report: an AI tool was quietly generating in the background while Overwatch stuttered.

## What it catches

- **Stutters** (single long frames) and **FPS drops** (seconds of low FPS), each with a likely cause
  and the evidence behind it: GPU temperature, power limit, clock drops, video memory, RAM and page
  faults, disk load, CPU cores, and which other apps were using CPU, disk, GPU or video memory.
- **Crashes**: game crashes, driver resets ("display driver stopped responding"), hardware errors and
  PC restarts, read from the Windows event log.
- **Background apps** that steal the GPU or its memory, such as AI image or video generators.

Each report has a plain-language verdict at the top, advanced details below, and a **Copy for AI**
button that copies the diagnosis with a prompt you can paste into ChatGPT, Claude or another
assistant. Reports are in English or Brazilian Portuguese.

## Light on purpose

Who Lagged? is built to run next to heavy games on modest PCs:

- About 0.03–0.04% CPU and 60 MB of RAM in real sessions. Every report shows exactly how much it used.
- It reads frame timing from Windows' own event tracing, through Intel's
  [PresentMon](https://github.com/GameTechDev/PresentMon). It never touches the game's process or
  memory, so it is safe with anti-cheat (tested with Overwatch).
- Nothing is uploaded. Reports stay on your PC.

## Install

1. Download `WhoLagged-<version>-win64.zip` from the
   [latest release](https://github.com/santigolucass/who-lagged/releases/latest) (under **Assets**).
2. Unzip it to `C:\Program Files\WhoLagged`. The app runs with admin rights at every logon (Windows
   only lets admin programs read frame timing), so keep it in a folder only admins can change.
3. Run `who-lagged.exe` and click **Yes** on the admin prompt. This prompt appears only once: after
   that, Who Lagged? starts with Windows by itself.
4. Until code signing is approved (see below), Windows may say **"Windows protected your PC"**. Click
   **More info**, then **Run anyway**.

Then just play. The tray icon is grey while it waits, green while it records and yellow when paused.
Right-click it to pause, pick the game from your open apps, open the last report or your report
history, or change the language.

Reports and recordings live in `%LOCALAPPDATA%\WhoLagged`. The last 50 sessions are kept, up to 1 GB.

**Uninstall:** right-click the icon, untick **Start with Windows**, choose **Quit**, then delete the
app folder and `%LOCALAPPDATA%\WhoLagged`.

## Known gaps

- **NVIDIA graphics cards only.** AMD and Intel GPUs are not supported yet: the app still records
  frame times, CPU, RAM and disk, but has no GPU sensors on them. See
  [the AMD support issue](https://github.com/santigolucass/who-lagged/issues/1).
- **Windows 10 (22H2) and 11, 64-bit only.**
- **Not code-signed yet.** Windows SmartScreen warns on first run until the signing application
  below is approved.
- If a game shows no frames for 5 seconds or more, that time counts as alt-tabbed or minimized, not
  as a freeze, so a real freeze that long is not reported.
- Tested so far on one PC (Ryzen 7 9800X3D, RTX 5070 Ti). Reports from other hardware are welcome.

## Build from source

Rust stable. The analysis, report and recorder logic are cross-platform and tested on every OS; the
collectors and tray app are Windows-only.

```bash
cargo test --workspace                       # any OS
cargo build --release -p who-lagged          # on Windows
cargo xwin build --release -p who-lagged --target x86_64-pc-windows-msvc   # from macOS/Linux
scripts/package.sh /path/to/PresentMon-2.6.1-x64.exe                       # release zip in dist/
```

`cargo run -p wl-replay -- session.wlg -o report.html` rebuilds a report from a recording, which is
how detection is tuned with real sessions. Design notes are in `docs/superpowers/`.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org) (application pending).

- Release builds are produced only by the [Release workflow](.github/workflows/release.yml) on
  GitHub-hosted runners, from a version tag in this repository, and only those builds are signed.
- PresentMon is downloaded from Intel's official release and checked against its SHA-256 before it is
  packaged; it keeps Intel's own signature.
- Committers and reviewers: [@santigolucass](https://github.com/santigolucass). Approver of each
  signing request: [@santigolucass](https://github.com/santigolucass).

**Privacy:** this program does not send any information to other networked systems. Everything it
records stays in `%LOCALAPPDATA%\WhoLagged` on your PC unless you choose to share it.

## Licence

MIT. Who Lagged? bundles Intel PresentMon (MIT) and links the Rust crates listed in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
