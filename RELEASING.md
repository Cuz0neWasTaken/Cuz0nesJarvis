# Releasing a new version

1. Change `APP_VERSION` in `src/core/version.rs` (and `version` in `Cargo.toml`, e.g. `2.0.1`).
2. Update `RELEASE_NOTES.md` with the new changes.
3. Commit, then tag and push: `git tag v2.0.1 && git push && git push --tags`
4. GitHub Actions builds `Jarvis.exe` + `Jarvis-source.zip` and publishes the release.
5. Everyone's Jarvis automatically updates silently before the main window opens on next launch.

Tags must look like `v2.0.1`. A tag like `Jarvis` is ignored by the updater.

Manual alternative: run `build.bat` on Windows, then create a GitHub release with
a `vX.Y.Z` tag and attach both files from `dist/`.

Never commit `config/api_keys.json`, `config/certs/` or `memory/long_term.json`.
