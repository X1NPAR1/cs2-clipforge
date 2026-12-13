# 0002 — Demo parser: demoparser2, vendored

**Context.** CS2 uses Source 2 demos (`PBDEMS2`). Candidates: demoparser2 (Rust core, MIT, pushed 2026-12-12), demoinfocs-golang v5 (Go; would need a sidecar).
**Decision.** demoparser2 at commit 2e83bd2, vendored under `src-tauri/vendor/demoparser` behind the `DemoParser` trait in `clipforge-demo`.
**Why vendored.** Its build scripts clone the latest protobufs at build time (non-deterministic; failed with protoc 37) and run a nested `cargo run` (deadlocks). Both removed; generated code is already in the repo. See VENDORED.md.
**Evidence.** 9 HLTV demos (cache, dust2×3, mirage, ancient×2, inferno, cache): all parsed, 10 players each, plausible scores, warm-up kills excluded via `round_announce_match_start`.
