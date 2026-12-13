# Tooling

## claude-usage-guard (binding)
Source: https://github.com/X1NPAR1/claude-usage-guard (MIT), installed at `.claude/skills/usage-guard/`.

Rules applied to this project:
- Check session usage with `powershell -NoProfile -File .claude/skills/usage-guard/scripts/cli-usage.ps1` at the start of every phase, before/after long steps (builds, tests, renders, uploads), and every few minutes during long edit stretches.
- `OK n%` → continue; from 90 % take small steps and check after each.
- `STOP <resume-at> <seconds>` → finish the current atomic step, commit, update `docs/PROGRESS.md`, start `sleep <seconds>; echo "Kaldığın yerden profesyonel bir şekilde devam et"` in the background, end the turn. On wake-up: re-read PROGRESS, re-check, continue.
- `UNKNOWN` → report it in one line, keep steps small, never guess.

Evidence (2026-12-13): `OK 7% resets Dec 13, 8:30pm`.

**Local patch:** on Windows PowerShell 5.1, `claude -p` output is decoded as ANSI, so the `·` separator arrives as `Â·`; `Â` is a word character and the upstream regex `used\W+resets` failed (`UNKNOWN`). Changed to `used[^\r\n]*?resets`. Worth upstreaming.

## Claude Code Templates (aitmpl.com, v1.34.2)
| Component | Type | Why | How it is used |
|---|---|---|---|
| `development-tools/code-reviewer` | agent | Independent review before each phase is closed | Review diffs of core crates |
| `programming-languages/rust-engineer` | agent | Rust/Tauri core is the riskiest code | Consult on async, process control, FFI |
| `development-team/ui-ux-designer` | agent | Translate `örnek1.png` into a design system | Design review of screens |
| `browser_automation/playwright-mcp-server` (`@executeautomation/playwright-mcp-server@1.0.12`, pinned) | MCP | Required visual verification + README screenshots | Screenshot every screen in both themes |

Rejected: TypeScript/React specialists, architect, test-automator, security-auditor, perf, docs agents (overlap with the above or with the main session; no added value), GitHub MCP (`gh` CLI is already authenticated), hooks (a commit hook would block WIP commits required by usage-guard).

## Runtime tools (downloaded in Phase 1, not committed)
FFmpeg (GPL build, external process only), HLAE (MIT) — see `docs/LIMITATIONS.md` / `THIRD_PARTY.md`.
