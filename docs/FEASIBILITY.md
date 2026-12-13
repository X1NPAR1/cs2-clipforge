# Phase 1 — Rendering feasibility (go/no-go)

**Decision: GO.** Verified on 2026-12-13 with CS2 (patch 14200 demos), HLAE 2.193.2 and FFmpeg N-129944, on Windows 10 with Steam running and CS2 closed beforehand.

Test demo: PGL Major Singapore 2026, G2 vs 1win, map 1 (de_mirage), HLTV demo 114662.
Test moment: HeavyGod's MP7 3K in round 7. Kills at ticks 50285 (nafany), 50363 (fame) and 50510 (ArtFr0st); HeavyGod dies at tick 50833.

| # | Requirement | Status | Method / evidence |
|---|---|---|---|
| 1 | Launch CS2 into demo playback programmatically | **Achievable** | `HLAE.exe -noGui -autoStart -noConfig -afxDisableSteamStorage -customLoader -hookDllPath …\x64\AfxHookSource2.dll -programPath …\cs2.exe -cmdLine "-insecure +sv_lan 1 -novid -sw -noborder -width W -height H +exec clipforge_<id>_init"`; the init cfg runs `playdemo "<path>"`. Passing `+playdemo` on the command line failed: the escaped quotes broke and CS2 stayed in the main menu. |
| 2 | Seek to an exact tick | **Achievable** | `demo_gototick <start − 2 s>`, scheduled with `mirv_cmd addAtTick`. |
| 3 | Lock first-person on a given player (both teams) | **Achievable** | `spec_mode 1; spec_player "<name>"`, issued twice before the start tick. Verified on a CT player (HeavyGod) and on T players (nafany, fame). |
| 4 | Player POV faithful (angles, viewmodel, HUD) | **Achievable** | The frame at tick 50278 shows HeavyGod's first-person view with his StatTrak MP7 and nafany in his crosshair. |
| 5 | Victim pre-death POV and death-tick behaviour | **Partial** | The frame at tick 50259 shows nafany's POV (MAC-10). After the death tick, CS2 switches to the chase/death camera, so the 1 s tail shows the death cam (third person). The tail is labelled in the clip metadata, and the "end at death tick" option avoids it. |
| 6 | Crosshair | **Partial** | Demos do not contain players' crosshair settings. CS2's spectator crosshair is drawn; a user share code can be applied via `apply_crosshair_code`. See LIMITATIONS. |
| 7 | Start/stop capture at precise ticks | **Achievable** | Planned 993 ticks = 15.516 s → ffprobe 15.533 s (932 frames @ 60 fps, +1 frame). Planned 320 ticks = 5.000 s → 5.017 s (301 frames). |
| 8 | Audio in sync | **Achievable** | HLAE `startMovieWav` writes audio.wav per take; WAV duration 15.523 s vs video 15.533 s (Δ 10 ms). Muxed by FFmpeg. |
| 9 | Repeatable without intervention | **Achievable** | 3 unattended sessions so far (82 s, 44 s and 32 s for 2 clips each); the job queue retries on failure. The 5-run reliability series is in `tests/e2e`. |
| 10 | No config pollution | **Achievable** | All `cs2_user_*` files in `game/csgo/cfg` and `userdata/*/730/local/cfg` are backed up and restored. `cs2_user_convars_0_slot0.vcfg` md5 was `623222d2…` both before and after a session. Only `clipforge_*.cfg` files are written, and they are deleted afterwards. |

Demo UI: `demoui` (run once after load) hides the playback bar. `spec_show_xray 0` removes the x-ray outlines and `cl_trueview_show_status 0` removes the TrueView label. HUD off is done with `cl_draw_only_deathnotices 1`, which keeps the crosshair and kill feed.

## Chosen pipeline
Parse (demoparser2, in-process) → plan (pure domain) → one offline CS2 session per job (HLAE `mirv_streams`, x264 into `take0000/video.mp4` plus `audio.wav`, chained per-segment cfgs) → FFmpeg mux/transcode to the user's codec and encoder → validation (ffprobe duration ±1 frame, resolution, fps, codec, audio, blackdetect) → library.

## Safety
See ADR 0003. HLAE injects only into an offline CS2 process that:
- is started with `-insecure +sv_lan 1`
- loads a demo and never connects anywhere
- is closed with `quit` at the end

Launch is refused while cs2.exe is running. HLAE's changelog says it directly: "Watching demos is fine."
