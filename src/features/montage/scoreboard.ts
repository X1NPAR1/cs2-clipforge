import { mapName } from "../../lib/format";
import { t } from "../../lib/i18n";
import type { MatchDetail, PlayerStats } from "../../lib/types";

const W = 1920;
const H = 1080;
const CT = "#5d9cec";
const TT = "#e0a33b";
const WIN = "#3ecf8e";
const LOSE = "#ff5d5d";
const HIGHLIGHT = "#8b5cf6";

/**
 * Draws an end-of-map scoreboard in the style of CS2's TAB screen: final score with halves,
 * then both teams with K / D / A / +/- / ADR / HS% / KAST / Rating. The montage player's row
 * (matched by name) is highlighted. Returns a PNG data URL (1920×1080).
 */
export function renderScoreboard(match: MatchDetail, stats: PlayerStats[], highlight: string | null): string {
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const g = c.getContext("2d")!;
  const font = (px: number, weight = 600) => `${weight} ${px}px "Segoe UI", "Inter", system-ui, sans-serif`;

  // Background: deep gradient with a soft vignette.
  const bg = g.createLinearGradient(0, 0, W, H);
  bg.addColorStop(0, "#0b0d14");
  bg.addColorStop(1, "#151826");
  g.fillStyle = bg;
  g.fillRect(0, 0, W, H);
  const glow = g.createRadialGradient(W / 2, 0, 50, W / 2, 0, 900);
  glow.addColorStop(0, "rgba(139,92,246,0.22)");
  glow.addColorStop(1, "rgba(139,92,246,0)");
  g.fillStyle = glow;
  g.fillRect(0, 0, W, H);

  // Header: map + final score.
  const aWon = match.score_ct > match.score_t;
  const bWon = match.score_t > match.score_ct;
  g.textAlign = "center";
  g.fillStyle = "rgba(255,255,255,0.55)";
  g.font = font(26, 600);
  g.fillText(mapName(match.map).toUpperCase(), W / 2, 70);
  g.font = font(88, 800);
  g.fillStyle = aWon ? WIN : bWon ? LOSE : "#fff";
  g.textAlign = "right";
  g.fillText(String(match.score_ct), W / 2 - 40, 165);
  g.fillStyle = "rgba(255,255,255,0.4)";
  g.textAlign = "center";
  g.fillText(":", W / 2, 160);
  g.fillStyle = bWon ? WIN : aWon ? LOSE : "#fff";
  g.textAlign = "left";
  g.fillText(String(match.score_t), W / 2 + 40, 165);
  g.font = font(40, 700);
  g.fillStyle = "#fff";
  g.textAlign = "right";
  g.fillText(match.team_a, W / 2 - 160, 150);
  g.textAlign = "left";
  g.fillText(match.team_b, W / 2 + 160, 150);
  if (match.halves.length) {
    g.textAlign = "center";
    g.font = font(22, 500);
    g.fillStyle = "rgba(255,255,255,0.5)";
    g.fillText(match.halves.map(([a, b]) => `${a}:${b}`).join("   ·   "), W / 2, 205);
  }

  // Tables.
  const cols: [string, number, (p: PlayerStats) => string][] = [
    ["K", 980, (p) => String(p.kills)],
    ["D", 1080, (p) => String(p.deaths)],
    ["A", 1180, (p) => String(p.assists)],
    ["+/-", 1290, (p) => (p.kills - p.deaths > 0 ? "+" : "") + (p.kills - p.deaths)],
    ["ADR", 1410, (p) => p.adr.toFixed(0)],
    ["HS%", 1530, (p) => `${Math.round(p.hs_pct)}%`],
    ["KAST", 1650, (p) => `${Math.round(p.kast)}%`],
    ["RATING", 1790, (p) => p.rating.toFixed(2)],
  ];
  const team = (side: "ct" | "t") => stats.filter((p) => p.start_side === side).sort((x, y) => y.rating - x.rating || y.kills - x.kills);
  const drawTeam = (side: "ct" | "t", name: string, score: number, won: boolean, top: number) => {
    const color = side === "ct" ? CT : TT;
    const x0 = 140;
    const x1 = W - 140;
    g.fillStyle = "rgba(255,255,255,0.04)";
    roundRect(g, x0, top, x1 - x0, 62, 12);
    g.fill();
    g.fillStyle = color;
    g.fillRect(x0, top, 8, 62);
    g.textAlign = "left";
    g.font = font(30, 700);
    g.fillStyle = "#fff";
    g.fillText(name, x0 + 32, top + 42);
    g.font = font(30, 800);
    g.fillStyle = won ? WIN : LOSE;
    const nameW = g.measureText(name).width;
    g.font = font(30, 700);
    g.fillText(String(score), x0 + 52 + nameW, top + 42);
    g.font = font(20, 700);
    g.fillStyle = "rgba(255,255,255,0.45)";
    g.textAlign = "center";
    for (const [h, x] of cols) g.fillText(h, x, top + 40);
    let y = top + 72;
    for (const p of team(side)) {
      const me = highlight !== null && p.name === highlight;
      g.fillStyle = me ? "rgba(139,92,246,0.28)" : "rgba(255,255,255,0.025)";
      roundRect(g, x0, y, x1 - x0, 56, 10);
      g.fill();
      if (me) {
        g.strokeStyle = HIGHLIGHT;
        g.lineWidth = 3;
        roundRect(g, x0, y, x1 - x0, 56, 10);
        g.stroke();
      }
      g.textAlign = "left";
      g.font = font(28, me ? 800 : 600);
      g.fillStyle = "#fff";
      g.fillText(ellipsize(g, p.name, 700), x0 + 32, y + 38);
      g.textAlign = "center";
      g.font = font(28, 600);
      for (const [h, x, val] of cols) {
        const v = val(p);
        g.fillStyle = h === "+/-" ? (p.kills >= p.deaths ? WIN : LOSE) : h === "RATING" ? (p.rating >= 1 ? WIN : "#fff") : "rgba(255,255,255,0.92)";
        g.fillText(v, x, y + 38);
      }
      y += 62;
    }
  };
  drawTeam("ct", match.team_a, match.score_ct, aWon, 250);
  drawTeam("t", match.team_b, match.score_t, bWon, 640);

  g.textAlign = "right";
  g.font = font(18, 500);
  g.fillStyle = "rgba(255,255,255,0.3)";
  g.fillText(t("Final scoreboard"), W - 140, H - 28);
  return c.toDataURL("image/png");
}

function roundRect(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  g.beginPath();
  g.moveTo(x + r, y);
  g.arcTo(x + w, y, x + w, y + h, r);
  g.arcTo(x + w, y + h, x, y + h, r);
  g.arcTo(x, y + h, x, y, r);
  g.arcTo(x, y, x + w, y, r);
  g.closePath();
}

function ellipsize(g: CanvasRenderingContext2D, s: string, max: number) {
  if (g.measureText(s).width <= max) return s;
  let out = s;
  while (out.length > 1 && g.measureText(`${out}…`).width > max) out = out.slice(0, -1);
  return `${out}…`;
}
