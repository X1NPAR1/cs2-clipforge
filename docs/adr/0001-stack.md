# 0001 — Stack: Tauri 2 + React/TS + Rust core + SQLite

**Context.** Windows desktop app; long-running child processes (CS2/HLAE/FFmpeg); CPU-heavy demo parsing; small footprint.
**Options.** Tauri 2 vs Electron; Rust vs .NET vs Python sidecar for the core.
**Decision.** Tauri 2 with a Rust workspace (`domain`, `demo`, `cs2`) and React 18+/TypeScript strict + Tailwind v4 + Radix UI. SQLite (rusqlite, bundled) with `user_version` migrations.
**Consequences.** demoparser2 (Rust) runs in-process (~0.6–0.8 s per map, measured on 9 demos), no runtime to ship, ~10 MB installer before tools. UI ↔ core only through typed commands/events (`src/lib/ipc.ts`).
