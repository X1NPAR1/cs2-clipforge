<p align="center">
  <img src="public/brand/logo-dark.png" alt="CS2 ClipForge" width="360">
</p>

<p align="center">
  <b>Automated CS2 highlight & multi-POV clip generator</b><br>
  Turn a Counter-Strike 2 demo into finished clips — your POV, the POV of every enemy you killed, a whole-match recap, or a full frag movie.
</p>

<p align="center">
  <a href="https://github.com/X1NPAR1/cs2-clipforge/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/X1NPAR1/cs2-clipforge?label=download&color=7C4DFF"></a>
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows%2010%2F11-111">
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-111"></a>
</p>

<p align="center"><img src="docs/screenshots/home-dark.png" alt="Home: pick a match, choose any player, review the clip plan" width="100%"></p>

## What it does

1. **Import** a CS2 `.dem` (drag & drop, HLTV, FACEIT or your own matchmaking demo). Parsing takes about a second.
2. **Pick any player** in the match. You are preselected when your SteamID is set; otherwise the top fragger is.
3. **Review the clip plan.** Every detected moment is listed (2K–ACE, clutches, wallbangs, no-scopes, through-smoke, entry kills, trades) and can be ticked on or off.
4. **Start Clipping.** ClipForge records each moment frame-exact from the player's first-person view, and the matching **enemy POVs** of the victims, then validates every file (duration, resolution, black frames).
5. **Edit.** Trim clips, or build a **frag movie** in the montage editor.

## Features

| | |
|---|---|
| 🎯 **Multi-POV clips** | Killer POV plus each victim's POV, aligned to the same kills |
| 🧑‍🤝‍🧑 **Any player** | Clip yourself, a teammate or a pro from any demo |
| 🎬 **Match recap** | Every round, every player: kills, plants, defuses from the acting POV — dead time skipped, joined into one video |
| ✂️ **Montage editor** | Timeline, drag to reorder, per-clip in/out, slow motion (0.25×–2×), 16 transitions, music with volume/offset, colour looks, cinematic bars, fades, title card, one-click *frag movie* preset |
| 📊 **Detailed stats** | Rating 1.0, K/D/A, ADR, KAST, HS%, entries, trades, multi-kills, clutches, utility damage, flashes, plants/defuses — sortable per team |
| 🖥️ **HUD control** | Clean footage without HUD; kill feed hidden, normal or **persistent** (stays for the whole clip), optionally only the highlighted player's kills |
| 🗺️ **Map art** | Read at runtime from *your* CS2 install — no Valve assets are shipped |
| 🌐 **English / Türkçe** | Switch in Settings |
| 🔄 **Auto-update** | Checks GitHub Releases on every launch; updates are signature-verified |

## Screenshots

| Match library & scoreboard | Detailed stats |
|---|---|
| ![Matches](docs/screenshots/matches-dark.png) | ![Stats](docs/screenshots/stats-dark.png) |

| Montage editor | Clip library |
|---|---|
| ![Montage](docs/screenshots/montage-dark.png) | ![Clips](docs/screenshots/clips-dark.png) |

| Match recap plan | Light theme |
|---|---|
| ![Recap](docs/screenshots/recap-dark.png) | ![Light](docs/screenshots/home-light.png) |

| Settings | Türkçe |
|---|---|
| ![Settings](docs/screenshots/settings-dark.png) | ![Turkish](docs/screenshots/home-tr.png) |

## Install

1. Download **`CS2 ClipForge_x.y.z_x64-setup.exe`** from the [latest release](https://github.com/X1NPAR1/cs2-clipforge/releases/latest) and run it (per-user install, no admin rights needed).
2. On first start open **Settings → CS2 & tools** and click **Install tools** — this downloads [HLAE](https://github.com/advancedfx/advancedfx) and [FFmpeg](https://github.com/BtbN/FFmpeg-Builds) from their official GitHub releases.
3. Optionally enter your SteamID64 in Settings so you are preselected in every match.

New versions install themselves: the app checks this repository's releases on launch and offers *Install and restart*.

## Is it VAC-safe?

Recording never touches online play:

- CS2 is started as a **separate, offline instance** with `-insecure`. In this mode VAC-secured servers cannot be joined; the code refuses to build a launch command without `-insecure` or with any `connect` (enforced by tests).
- ClipForge **refuses to start while CS2 is already running**, so it never injects into your normal game session.
- Your CS2 settings are **backed up before and restored after** every recording (convars, binds, crosshair, video settings). If the app crashes mid-recording, the backup is restored before the next recording starts.

See [docs/adr/0003-capture-hlae.md](docs/adr/0003-capture-hlae.md) and [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Requirements

Windows 10/11 x64 · Counter-Strike 2 installed via Steam · ~2 GB free disk for tools and clips · a GPU encoder (NVENC/AMF/QSV) is used when available.

## Build from source

```bash
npm ci
npm run tauri dev        # run
cd src-tauri && cargo t  # Rust tests (domain, capture, app)
npm run tauri build      # NSIS installer in src-tauri/target/release/bundle/nsis
```

Stack: Tauri 2 (Rust) · React 19 + TypeScript + Tailwind · SQLite · [demoparser2](https://github.com/LaihoE/demoparser) · HLAE · FFmpeg. Architecture decisions live in [docs/adr](docs/adr).

### Releasing

Bump `version` in `src-tauri/tauri.conf.json` and `package.json`, then push a tag `vX.Y.Z`. The [release workflow](.github/workflows/release.yml) builds the signed installer and `latest.json` that the in-app updater reads.

## Credits & legal

Not affiliated with or endorsed by Valve. Counter-Strike and CS2 are trademarks of Valve Corporation. Map previews are read from your local game files and are never redistributed. HLAE (MIT) and FFmpeg (GPL builds) are downloaded from their official releases at your request and are not bundled.

Licensed under the [MIT License](LICENSE).
