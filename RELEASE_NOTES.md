## 🦀❄️ J.A.R.V.I.S v2.1.0 — Classic + Christmas HUD, Lock In Mode & 25 Bug Fixes

> 🔄 **Automatic Pre-Launch Update:** Existing `v2.0.0` installations will automatically download, SHA-256 verify, and silently update to `v2.1.0` before the main window opens on next launch.

### 🎨 UI & Visual Overhaul
- **Classic `ui.py` Cyber HUD Restored:** Brought back the exact classic JARVIS interface layout (`ui.py`) with customizable UI accent color (`HueWheel` + theme presets).
- **Rebuilt Christmas Theme:** Uses the exact classic UI structure wrapped in holiday snow caps, crystalline snowflakes around every panel, twinkling fairy lights, and smooth uncapped-FPS falling snow physics.
- **New Skill — Lock In Mode:** Say `"Jarvis, enter lock in mode"` (even with commas or hyphens) to turn the entire HUD full red while JARVIS replies *"At your service, sir."*

### 🛠️ 25 Bug Fixes & Reliability Hardening
1. **Live Time Tool (`get_current_time`):** Added dedicated live local time/date/timezone tool & prompt routing so JARVIS always reports the actual current time instead of the session boot timestamp.
2. **Audio Idle State & Resampler:** Fixed `OutputResampler` (`frac = 1.0`) falsely setting `is_playing = true` on silence, added `clear()` sample-tail reset, capped output queue at 60s, reset mic accumulator on mute, and added `I32`/`U16` mic capture formats.
3. **Home Sandbox Traversal:** Fixed `is_within_home()` lexical `..` normalization and UNC prefix stripping so non-existent traversal paths cannot escape the home directory.
4. **Python Stub Detection:** Fixed `find_python()` skipping Microsoft Store `WindowsApps` aliases and verifying `Python X.Y` output.
5. **Identity Protection in Long-Term Memory:** Excluded `sessions`/`monitors` size from `trim_to_limit()` and protected user `identity` from eviction.
6. **Remote Web Dashboard Security & Sync:** Enforced canonical `uploads_dir` containment and sanitized `Content-Disposition`, cleared `tokens`/`token_keys` on device revoke, set `current_file` on phone uploads, and dynamically refreshed local IP.
7. **`open_app` Matching & Launcher Hardening:** Replaced loose substring matching (`wordpad` → Word) with exact/whole-word matching (`>= 3` chars) and removed `cmd /C start` shell interpretation.
8. **Clipboard Preservation & Audio Controls:** Restored previous clipboard contents around `paste_text()` with self-clipboard popup suppression, added COM `CoUninitialize` RAII, explicit `set_master_mute()`, media/lock keys, and multi-monitor `mouse_drag`.
9. **System Monitor Metrics:** Enabled dead-process cleanup (`remove_dead_processes = true`) to stop memory growth/inflated `PROC` counts and wired `sysinfo::Components` for live `TMP` temperature readings & alerts.
10. **Screen & Webcam Capture:** Eliminated GDI handle leaks on `BitBlt`/`GetDIBits` failure and gave webcam captures unique PID/timestamp filenames.
11. **Task Scheduler Reminders:** Quoted `<Command>` paths with spaces, escaped PowerShell single-quoted toast literals safely, parsed `H:MM` & `HH:MM:SS` times, and replaced tofu `✅` with `[OK]`.
12. **Computer Control:** Replaced blocking `thread::sleep` in async handlers with `tokio::time::sleep`, checked `focus_window` results accurately, and used UTF-8 character counts instead of byte length.
13. **Web Search Entity Decoding:** Decoded `&#39;`, `&apos;`, `&rsquo;`, `&ldquo;`, `&mdash;`, and numeric/hex HTML entities cleanly.
14. **File Controller:** Blocked path separators/`..` in `rename`, added cross-drive (`EXDEV`) copy+delete fallback for `move`, and replaced emoji glyphs with `[DIR]`/`[FILE]`.
15. **Browser CDP Control:** Assigned isolated per-browser CDP ports (`9222–9227`), pruned closed browser processes via `try_wait()`, and used `Target.createTarget` for `new_tab`.
16. **Desktop Wallpaper:** Saved `wallpaper_url` downloads persistently under `%LOCALAPPDATA%\Jarvis` instead of deleting the file immediately, enforced home-dir checks, and removed tofu emojis.
17. **Steam & Epic Game Updater:** Decoded Steam `StateFlags` bitmasks cleanly (`1024`/`2`/`512`/`4`), prevented 1-char query false-matches, and eliminated double-speaking.
18. **Background Topic Monitor:** Replaced broad `"coin"`/`"token"` substrings with word-boundary financial/crypto matching and collision-free Unicode slugs.
19. **Flight Finder:** Removed the hardcoded Istanbul→London `tfs=` URL parameter, compared decimal `f64` prices accurately, and sanitized export filenames.
20. **YouTube Transcripts & Metadata:** Replaced non-greedy `captionTracks` regex with a balanced JSON array parser and scoped `get_info` to `videoDetails`.
21. **Code Helper & Dev Agent:** Added async subprocess timeouts (`20s`/`25s`/`90s` pip) with `.kill_on_drop(true)`, rejected LLM path traversal in project files, and removed duplicate speech calls.
22. **Computer Settings:** Wired explicit mute/unmute, parsed `"80%"` volume strings, accepted boolean `confirmed: true` for power actions, and moved sleeps to `tokio::time::sleep`.
23. **File Processor:** Fixed CSV numeric `gt`/`lt` comparison rejecting non-numeric cells, sorted PPTX slides numerically (`slide2` before `slide10`), enforced home-dir check on ZIP extract, and fixed line/char counters.
24. **UI Frame Caching & Registry Cleanup:** Cached camera preview textures by `camera_seq` instead of re-decoding every frame, reverted unapplied Customize previews cleanly on `Escape`, suppressed clipboard popups during internal pastes, and cleaned up legacy `JARVIS_AI` autostart entries.
25. **Phone Mic-Gate Race:** Replaced the 120ms `phone_active` reset race with a 600ms recency timestamp so local mic audio stays muted cleanly while speaking from the phone dashboard.
