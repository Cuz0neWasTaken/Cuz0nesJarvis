# Releasing a new version

1. Change `APP_VERSION` in `core/version.py` (e.g. `1.0.1`).
2. Commit, then tag and push: `git tag v1.0.1 && git push && git push --tags`
3. GitHub Actions builds `Jarvis.exe` + `Jarvis-source.zip` and publishes the release.
4. Everyone's Jarvis offers the update the next time it starts.

Tags must look like `v1.0.1`. A tag like `Jarvis` is ignored by the updater.

Manual alternative: run `build.bat` on Windows, then create a GitHub release with
a `vX.Y.Z` tag and attach both files from `dist/`.

Never commit `config/api_keys.json`, `config/certs/` or `memory/long_term.json`.
