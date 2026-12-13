# Known limitations (honest list)

1. **Enemy POV tail after death.** CS2 switches to the death/chase camera at the death tick. The default 1 s tail therefore shows the third-person death cam, not first person. Set "Enemy POV after death" to 0 s to end exactly at the death tick.
2. **Crosshair.** CS2 demos do not store players' crosshair settings. Clips show CS2's spectator crosshair unless you set a crosshair share code in Settings → Video, which is then applied to every POV. Enemy POVs are never presented as using the victim's own crosshair.
3. **Clutch / trade / round-winning tags are inferred.** They are computed from alive counts and assume 5v5; they are marked with `*` in the UI and carry their rule.
4. **One CS2 session at a time.** Capture needs exclusive use of CS2. A job is refused while CS2 is running, and jobs run sequentially.
5. **Recording is real-time.** Footage is captured at playback speed, plus about 20 s of game start-up per job.
6. **Steam/FACEIT integrations.** Steam OpenID sign-in and FACEIT match history and downloads are not in this version. FACEIT's Downloads API requires per-application approval. Use manual import (file picker or drag & drop).
7. **Wallbang flag** comes from `penetrated > 0` on the kill event. Through-smoke, no-scope and blind flags also come straight from demo data.
8. **Map artwork** is typographic: Valve map images are not redistributed.
