# Style reference (from `örnek1.png`)

- **Layout:** fixed left sidebar (~220 px) with logo on top, nav list, account status card and version at the bottom. Top bar: wide search field left, theme toggle + window controls right (frameless window). Home is a 3-column work area: source/match list · clip settings · queue.
- **Density:** comfortable-compact. Rows 56–72 px, controls 36–40 px high, 12–16 px card padding, 8 px rhythm (gaps 8/12/16/24).
- **Typography:** geometric sans (Inter). Section titles 18–20 px semibold, card titles 14–15 px medium, secondary 12 px muted, numbers tabular.
- **Radii:** cards 10–12 px, inputs/buttons 8 px, pills fully rounded, thumbnails 6 px.
- **Borders:** 1 px low-contrast borders separate surfaces; selection = 1.5 px accent border + accent check badge.
- **Cards:** surfaces one step lighter than the page; no heavy shadows; nested cards one more step.
- **Icons:** 1.5 px stroke outline icons (Lucide family), 18–20 px, muted until active.
- **Lists/tables:** thumbnail + title + meta line, status pills on right, radio/check at far right.
- **Accent usage:** only for the active nav item (tinted fill + accent border), primary CTA (one per view), toggles, progress, selection and POV tags. Danger = muted red.
- **Tags:** small pill, tinted accent background, accent text (e.g. "Your POV + Enemies").

## Theme mapping (Section 12.1 overrides the reference's navy tint)
| Token | Dark | Light |
|---|---|---|
| bg | #000000 | #FFFFFF |
| surface-1 | #0B0B0D | #F5F5F7 |
| surface-2 | #141417 | #EDEDF0 |
| border | #24242A | #DCDCE2 |
| text | #FFFFFF | #000000 |
| text-muted | #A1A1AA | #52525B |
| accent | #7C4DFF (from logo #6D35F5–#A98AFF) | #6D35F5 |

Accent is taken from `logo.png` (gradient #A98AFF → #6D35F5); the reference uses the same hue, so there is no conflict. The light theme uses `assets/brand/logo-light-theme.png`, which is derived from `logo.png` by recolouring only the near-white "Clip" wordmark so it stays readable.
