# Who Lagged? Windows test checklist

For Lucas's PC (RTX 5070-class, 16 threads). Unzip `WhoLagged-<version>-win64.zip` to
`C:\Program Files\WhoLagged`. Note anything odd next to the step, with a screenshot if it helps.

1. [ ] **First run.** Run `who-lagged.exe`. You get one UAC prompt and a grey tray icon. Task Scheduler (`taskschd.msc`) lists a task called "Who Lagged".
2. [ ] **Autostart.** Reboot. The grey icon is back with no UAC prompt. In an admin terminal, `schtasks /Query /TN "Who Lagged" /XML` shows `<DisallowStartIfOnBatteries>false` and `<ExecutionTimeLimit>PT0S`.
   - [ ] **Second copy.** Double-click `who-lagged.exe` again. A box says it's already running, and there is still only one icon.
   - [ ] **Explorer restart.** In Task Manager, right-click Windows Explorer → Restart. The icon comes back within a few seconds.
3. [ ] **Detection.** Start Overwatch and wait at the main menu. Within about 15 s the icon turns green, and hovering shows "Recording Overwatch: N min". Alt-tab to the desktop for 30 s, then back. It stays green the whole time.
3b. [ ] **Pick an app.** Right-click the icon → Record an open app. Only real app windows are listed, each with its icon (no background processes). Pick Overwatch: the icon turns green at once. Picking another app switches the recording to it.
4. [ ] **Pause.** Right-click the icon and choose Pause recording. The icon turns yellow. After 30 s, choose Resume recording. In the report, that range is greyed out on the timeline.
5. [ ] **Normal exit.** Quit Overwatch normally. The report opens in your browser within about 10 s, with no crash section. Then in an admin terminal, `logman query -ets` does not list `WhoLagged`.
6. [ ] **Killed game.** Start a game, play for 2 min, then end it in Task Manager. The report still opens, and `logman query -ets` again does not list `WhoLagged`.
7. [ ] **Overhead on a heavy game.** Play Phantom Blade Zero for 30 min. In Task Manager → Details, add the CPU and Memory (active private working set) columns and watch `who-lagged.exe` and `PresentMon.exe`. Note rough averages. The report's line "Who Lagged? used X% CPU and Y MB" should agree within 0.5 points and stay under 1% CPU and 40 MB.
8. [ ] **Weak-PC pass.** In Task Manager → Details, right-click the game → Set affinity → keep only CPUs 0–3. Play a 1080p YouTube video in a browser on the side. Repeat step 7 for 15 min, and note whether you felt any extra stutter.
9. [ ] **Portuguese Windows.** Switch Windows' display language to Português (Brasil), sign out and back in, then play 5 min. The tray menu and report are in Portuguese, and the CPU, RAM and disk charts in Advanced details have real data (not flat zero).
10. [ ] **No PresentMon.** Rename `PresentMon.exe` to `PresentMon.off` and play 2 min. The report opens and says there wasn't enough frame data. Rename it back afterwards.
11. [ ] **PC crash.** During a session, hold the power button or press reset. After you log back in, a report for that session appears in Report history with "Your PC crashed or restarted".
12. [ ] **AI video stress test.** Play for 10 min while an AI video generator runs on the GPU. The report names the generator app ("… used about N% of your GPU") instead of telling you to lower settings.
12b. [ ] **Video memory holder.** Leave an AI tool (e.g. ComfyUI) open with a model loaded, then play 5 min. The report says "python.exe kept about N GB of your video memory in use".
12c. [ ] **Frame timing.** In any report, the FPS chart has data from the first seconds of play and the average FPS matches what the game showed (frames are now stamped with Windows' own clock).
12d. [ ] **Shutdown mid-game.** With a game recording, shut Windows down without closing the game. After you log back in, that session's report appears in Report history (with no "PC crashed").
12e. [ ] **High-resolution screen.** At 150% or 200% Windows scaling, the tray icon is a crisp circle, not blurry.
13. [ ] **Send back recordings.** Zip the `session.wlg` files from steps 7, 8 and 12. They're in `%LOCALAPPDATA%\WhoLagged\sessions\<date>_<game>\`. I'll use them to tune detection on the Mac.
