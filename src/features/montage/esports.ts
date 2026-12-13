import { mapName } from "../../lib/format";
import { t } from "../../lib/i18n";
import type { MatchDetail, PlayerStats } from "../../lib/types";

/**
 * E-sports ending: a sequence of 1920×1080 scenes shown after the clips.
 *  1. One CS2-style scoreboard per map (T-start team on top, CT-start team below, halves, KDA order)
 *  2. Result: series winner, every map's winner and score, date and length
 *  3. MVP of the maps in the montage
 *  4. Top 10 over all maps, ranked green → red
 */
export interface MapResult {
  detail: MatchDetail;
  stats: PlayerStats[];
}

const W = 1920;
const H = 1080;
const ACCENT = "#8b5cf6";
const WIN = "#3ecf8e";
const LOSE = "#ff5d5d";
const T_COL = "#e0a33b";
const CT_COL = "#5d9cec";
const font = (px: number, weight = 600) => `${weight} ${px}px "Segoe UI", "Inter", system-ui, sans-serif`;

function canvas(): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const g = c.getContext("2d")!;
  const bg = g.createLinearGradient(0, 0, W, H);
  bg.addColorStop(0, "#090b12");
  bg.addColorStop(1, "#161a2a");
  g.fillStyle = bg;
  g.fillRect(0, 0, W, H);
  const glow = g.createRadialGradient(W / 2, 0, 50, W / 2, 0, 1000);
  glow.addColorStop(0, "rgba(139,92,246,0.25)");
  glow.addColorStop(1, "rgba(139,92,246,0)");
  g.fillStyle = glow;
  g.fillRect(0, 0, W, H);
  return [c, g];
}

function rr(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  g.beginPath();
  g.moveTo(x + r, y);
  g.arcTo(x + w, y, x + w, y + h, r);
  g.arcTo(x + w, y + h, x, y + h, r);
  g.arcTo(x, y + h, x, y, r);
  g.arcTo(x, y, x + w, y, r);
  g.closePath();
}

function text(g: CanvasRenderingContext2D, s: string, x: number, y: number, px: number, color = "#fff", align: CanvasTextAlign = "left", weight = 600) {
  g.font = font(px, weight);
  g.fillStyle = color;
  g.textAlign = align;
  g.fillText(s, x, y);
}

const kda = (p: { kills: number; deaths: number; assists: number }) => (p.kills + p.assists) / Math.max(1, p.deaths);
const teamName = (d: MatchDetail, side: "ct" | "t") => (side === "ct" ? d.team_a || "CT" : d.team_b || "T");
const scoreOf = (d: MatchDetail, side: "ct" | "t") => (side === "ct" ? d.score_ct : d.score_t);
const winnerOf = (d: MatchDetail) => (d.score_ct === d.score_t ? null : d.score_ct > d.score_t ? teamName(d, "ct") : teamName(d, "t"));
const fmtDate = (s: string | null) => (s ? new Date(s).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" }) : "");
const fmtMin = (sec: number) => `${Math.round(sec / 60)} ${t("min")}`;

function footer(g: CanvasRenderingContext2D, label: string) {
  text(g, label, W - 120, H - 36, 18, "rgba(255,255,255,0.3)", "right", 500);
}

/** Scene 1: CS2 TAB-style scoreboard for one map. */
function scoreboard(r: MapResult, highlight: string | null, idx: number, count: number): string {
  const [c, g] = canvas();
  const d = r.detail;
  text(g, `${count > 1 ? `${t("Map")} ${idx + 1} · ` : ""}${mapName(d.map).toUpperCase()}`, W / 2, 68, 26, "rgba(255,255,255,0.55)", "center");
  const tWon = d.score_t > d.score_ct;
  const ctWon = d.score_ct > d.score_t;
  text(g, String(d.score_t), W / 2 - 40, 165, 88, tWon ? WIN : ctWon ? LOSE : "#fff", "right", 800);
  text(g, ":", W / 2, 160, 88, "rgba(255,255,255,0.4)", "center", 800);
  text(g, String(d.score_ct), W / 2 + 40, 165, 88, ctWon ? WIN : tWon ? LOSE : "#fff", "left", 800);
  text(g, teamName(d, "t"), W / 2 - 170, 150, 40, "#fff", "right", 700);
  text(g, teamName(d, "ct"), W / 2 + 170, 150, 40, "#fff", "left", 700);

  const cols: [string, number, (p: PlayerStats) => string][] = [
    ["K", 900, (p) => String(p.kills)],
    ["D", 990, (p) => String(p.deaths)],
    ["A", 1080, (p) => String(p.assists)],
    ["KDA", 1190, (p) => kda(p).toFixed(2)],
    ["+/-", 1300, (p) => (p.kills - p.deaths > 0 ? "+" : "") + (p.kills - p.deaths)],
    ["ADR", 1410, (p) => p.adr.toFixed(0)],
    ["HS%", 1520, (p) => `${Math.round(p.hs_pct)}%`],
    ["KAST", 1630, (p) => `${Math.round(p.kast)}%`],
    ["RATING", 1760, (p) => p.rating.toFixed(2)],
  ];
  // Halves are (team_a = CT start, team_b = T start); overtime halves are summed.
  const half = (side: "ct" | "t", i: number) => d.halves[i]?.[side === "ct" ? 0 : 1] ?? 0;
  const ot = (side: "ct" | "t") => d.halves.slice(2).reduce((n, h) => n + h[side === "ct" ? 0 : 1], 0);
  const drawTeam = (side: "ct" | "t", top: number) => {
    const x0 = 120;
    const x1 = W - 120;
    const color = side === "t" ? T_COL : CT_COL;
    g.fillStyle = "rgba(255,255,255,0.05)";
    rr(g, x0, top, x1 - x0, 62, 12);
    g.fill();
    g.fillStyle = color;
    g.fillRect(x0, top, 8, 62);
    text(g, teamName(d, side), x0 + 30, top + 42, 30, "#fff", "left", 700);
    g.font = font(30, 700);
    const nw = g.measureText(teamName(d, side)).width;
    const won = scoreOf(d, side) > scoreOf(d, side === "ct" ? "t" : "ct");
    text(g, String(scoreOf(d, side)), x0 + 48 + nw, top + 42, 30, won ? WIN : LOSE, "left", 800);
    const halves = `${side === "t" ? "T" : "CT"} · ${t("1st half")} ${half(side, 0)} · ${t("2nd half")} ${half(side, 1)}${d.halves.length > 2 ? ` · ${t("OT")} ${ot(side)}` : ""}`;
    text(g, halves, x0 + 70 + nw + 40, top + 40, 18, "rgba(255,255,255,0.55)", "left", 600);
    for (const [h, x] of cols) text(g, h, x, top + 40, 18, "rgba(255,255,255,0.45)", "center", 700);
    let y = top + 70;
    const team = r.stats.filter((p) => p.start_side === side).sort((a, b) => kda(b) - kda(a) || b.kills - a.kills);
    for (const p of team) {
      const me = highlight !== null && p.name === highlight;
      g.fillStyle = me ? "rgba(139,92,246,0.28)" : "rgba(255,255,255,0.03)";
      rr(g, x0, y, x1 - x0, 54, 10);
      g.fill();
      if (me) {
        g.strokeStyle = ACCENT;
        g.lineWidth = 3;
        rr(g, x0, y, x1 - x0, 54, 10);
        g.stroke();
      }
      text(g, p.name, x0 + 30, y + 37, 27, "#fff", "left", me ? 800 : 600);
      for (const [h, x, val] of cols) {
        const col = h === "+/-" ? (p.kills >= p.deaths ? WIN : LOSE) : h === "RATING" ? (p.rating >= 1 ? WIN : "#fff") : "rgba(255,255,255,0.92)";
        text(g, val(p), x, y + 37, 26, col, "center", 600);
      }
      y += 59;
    }
  };
  drawTeam("t", 230);
  drawTeam("ct", 620);
  footer(g, t("Scoreboard"));
  return c.toDataURL("image/png");
}

/** Scene 2: who won, every map's score, date and length. */
function result(maps: MapResult[]): string {
  const [c, g] = canvas();
  const wins = new Map<string, number>();
  for (const m of maps) {
    const w = winnerOf(m.detail);
    if (w) wins.set(w, (wins.get(w) ?? 0) + 1);
  }
  const ranked = [...wins.entries()].sort((a, b) => b[1] - a[1]);
  const champion = ranked[0]?.[0] ?? "";
  const series = maps.length > 1 && ranked.length ? ` ${ranked[0][1]}–${maps.length - ranked[0][1]}` : "";
  text(g, t("WINNER").toUpperCase(), W / 2, 230, 34, "rgba(255,255,255,0.55)", "center", 700);
  text(g, `${champion}${series}`, W / 2, 340, 110, WIN, "center", 800);
  let y = 470;
  const rowH = Math.min(150, 480 / maps.length);
  maps.forEach((m, i) => {
    const d = m.detail;
    g.fillStyle = "rgba(255,255,255,0.05)";
    rr(g, 360, y, W - 720, rowH - 20, 16);
    g.fill();
    const mid = y + (rowH - 20) / 2;
    text(g, `${maps.length > 1 ? `${t("Map")} ${i + 1} · ` : ""}${mapName(d.map)}`, 400, mid - 6, 34, "#fff", "left", 700);
    const sub = [fmtDate(d.demo_date), d.duration_s ? fmtMin(d.duration_s) : ""].filter(Boolean).join(" · ");
    if (sub) text(g, sub, 400, mid + 30, 22, "rgba(255,255,255,0.5)", "left", 500);
    const w = winnerOf(d);
    const hi = Math.max(d.score_ct, d.score_t);
    const lo = Math.min(d.score_ct, d.score_t);
    text(g, `${w ?? t("Draw")}  ${hi}–${lo}`, W - 400, mid + 12, 40, w === champion ? WIN : "#fff", "right", 800);
    y += rowH;
  });
  footer(g, t("Result"));
  return c.toDataURL("image/png");
}

interface Agg {
  name: string;
  team: string;
  kills: number;
  deaths: number;
  assists: number;
  hs: number;
  rounds: number;
  dmg: number;
  ratingRounds: number;
  kastRounds: number;
}

function aggregate(maps: MapResult[]): Agg[] {
  const by = new Map<string, Agg>();
  for (const m of maps) {
    for (const p of m.stats) {
      const a = by.get(p.steamid) ?? { name: p.name, team: teamName(m.detail, p.start_side ?? "ct"), kills: 0, deaths: 0, assists: 0, hs: 0, rounds: 0, dmg: 0, ratingRounds: 0, kastRounds: 0 };
      a.kills += p.kills;
      a.deaths += p.deaths;
      a.assists += p.assists;
      a.hs += p.headshot_kills;
      a.rounds += p.rounds;
      a.dmg += p.adr * p.rounds;
      a.ratingRounds += p.rating * p.rounds;
      a.kastRounds += p.kast * p.rounds;
      by.set(p.steamid, a);
    }
  }
  return [...by.values()].sort((a, b) => b.ratingRounds / Math.max(1, b.rounds) - a.ratingRounds / Math.max(1, a.rounds) || b.kills - a.kills);
}
const rating = (a: Agg) => a.ratingRounds / Math.max(1, a.rounds);

/** Scene 3: MVP. */
function mvp(maps: MapResult[]): string {
  const [c, g] = canvas();
  const best = aggregate(maps)[0];
  if (!best) return c.toDataURL("image/png");
  text(g, "MVP", W / 2, 250, 64, ACCENT, "center", 800);
  text(g, best.name, W / 2, 420, 150, "#fff", "center", 800);
  text(g, best.team, W / 2, 490, 36, "rgba(255,255,255,0.6)", "center", 600);
  const cells: [string, string][] = [
    [t("Kills"), String(best.kills)],
    [t("Deaths"), String(best.deaths)],
    [t("Assists"), String(best.assists)],
    ["KDA", kda(best).toFixed(2)],
    ["HS%", `${Math.round((best.hs / Math.max(1, best.kills)) * 100)}%`],
    ["ADR", (best.dmg / Math.max(1, best.rounds)).toFixed(0)],
    ["RATING", rating(best).toFixed(2)],
  ];
  const cw = 210;
  const x0 = W / 2 - (cells.length * cw) / 2;
  cells.forEach(([label, val], i) => {
    const x = x0 + i * cw;
    g.fillStyle = "rgba(255,255,255,0.06)";
    rr(g, x + 10, 590, cw - 20, 170, 16);
    g.fill();
    text(g, val, x + cw / 2, 690, 60, label === "RATING" ? WIN : "#fff", "center", 800);
    text(g, label, x + cw / 2, 735, 20, "rgba(255,255,255,0.5)", "center", 700);
  });
  if (maps.length > 1) text(g, t("Over {n} maps", { n: maps.length }), W / 2, 840, 26, "rgba(255,255,255,0.5)", "center", 500);
  footer(g, t("Most valuable player"));
  return c.toDataURL("image/png");
}

/** Scene 4: top 10 over every map, green (1st) → red (10th). */
function top10(maps: MapResult[]): string {
  const [c, g] = canvas();
  const list = aggregate(maps).slice(0, 10);
  text(g, maps.length > 1 ? t("Top 10 players · {n} maps", { n: maps.length }) : t("Top 10 players"), W / 2, 90, 44, "#fff", "center", 800);
  const cols: [string, number, (a: Agg) => string][] = [
    ["K", 1000, (a) => String(a.kills)],
    ["D", 1100, (a) => String(a.deaths)],
    ["A", 1200, (a) => String(a.assists)],
    ["KDA", 1320, (a) => kda(a).toFixed(2)],
    ["HS%", 1450, (a) => `${Math.round((a.hs / Math.max(1, a.kills)) * 100)}%`],
    ["ADR", 1570, (a) => (a.dmg / Math.max(1, a.rounds)).toFixed(0)],
    ["RATING", 1720, (a) => rating(a).toFixed(2)],
  ];
  for (const [h, x] of cols) text(g, h, x, 160, 20, "rgba(255,255,255,0.45)", "center", 700);
  const rowH = 84;
  list.forEach((a, i) => {
    const y = 180 + i * rowH;
    // Hue 130 (green) for 1st → 0 (red) for 10th.
    const hue = Math.round(130 - (130 * i) / Math.max(1, 9));
    g.fillStyle = `hsla(${hue}, 70%, 45%, 0.28)`;
    rr(g, 150, y, W - 300, rowH - 12, 14);
    g.fill();
    g.fillStyle = `hsl(${hue}, 70%, 50%)`;
    rr(g, 150, y, 12, rowH - 12, 6);
    g.fill();
    const mid = y + (rowH - 12) / 2 + 11;
    text(g, `${i + 1}.`, 210, mid, 34, `hsl(${hue}, 75%, 62%)`, "center", 800);
    text(g, a.name, 260, mid - 4, 30, "#fff", "left", 700);
    text(g, a.team, 260, mid + 22, 17, "rgba(255,255,255,0.5)", "left", 500);
    for (const [h, x, v] of cols) text(g, v(a), x, mid, 28, h === "RATING" ? `hsl(${hue}, 75%, 65%)` : "rgba(255,255,255,0.92)", "center", 700);
  });
  footer(g, t("Player ranking"));
  return c.toDataURL("image/png");
}

export function renderEsportsScenes(maps: MapResult[], highlight: string | null): string[] {
  if (!maps.length) return [];
  return [...maps.map((m, i) => scoreboard(m, highlight, i, maps.length)), result(maps), mvp(maps), top10(maps)];
}
