# 0004 — Distribution & auto-update

**Decision.** NSIS installer built by `tauri build`; GitHub Releases on the public repo host installers and `latest.json`. The Tauri updater plugin checks on every launch (toggle in Settings) and installs only packages signed with the project's minisign key (public key in `tauri.conf.json`, private key in the `TAURI_SIGNING_PRIVATE_KEY` repo secret). A GitHub Actions workflow builds and publishes on `v*` tags.
