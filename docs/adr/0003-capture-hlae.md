# 0003 — Capture: HLAE (AfxHookSource2) in an isolated offline session

**Context.** FFmpeg cannot turn a demo into footage; CS2 must play the demo. Options: CS2 native + OBS (no injection, imprecise start/stop, frame pacing tied to real time, audio drift), HLAE `mirv_streams` (frame-exact host_framerate capture, per-take audio), CS Demo Manager's custom server plugin (not reusable).
**User constraint.** Use HLAE only if it cannot cause a VAC ban; otherwise native + OBS.
**Decision.** HLAE, with enforced isolation: `-insecure +sv_lan 1`, demo playback only, never `connect`, refuse while cs2.exe runs, `quit` after the last segment, user config backed up/restored. `assert_insecure` makes a secure launch impossible in code (unit-tested). VAC does not run in `-insecure` mode; HLAE's own guidance is that watching demos is fine and the only risk is joining servers, which this app never does.
**Consequences.** Frame-exact clips (±1 frame measured). Requires HLAE + FFmpeg on disk (downloaded from their official GitHub releases on first use). Users are told in Settings what the session does.
