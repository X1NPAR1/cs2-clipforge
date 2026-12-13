# Vendored: demoparser2 (LaihoE/demoparser)

- Upstream: https://github.com/LaihoE/demoparser — MIT (see LICENSE)
- Commit: 2e83bd2b0308d7e04e45067b476441b2026ad3c4 (2026-12-12)
- Included: `src/parser`, `src/csgoproto`
- Local changes:
  - Removed `csgoproto/build.rs` (re-cloned the latest GameTracking-CS2 protos on every build and failed with protoc 37; the generated `src/protobuf.rs` is already committed upstream).
  - Removed `parser/build.rs` (ran a nested `cargo run` in `../csgoproto`, which deadlocks on the outer cargo lock).
  - Removed `parser/test_demo.dem` (58 MB) and `parser/src/bin`.
- Update procedure: re-copy both folders at a new commit, re-apply the changes above, re-run `cargo test -p clipforge-demo`.
