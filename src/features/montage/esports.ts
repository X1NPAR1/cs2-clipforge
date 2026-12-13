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

let BG: HTMLImageElement | null = null;
/** Seconds into the scene being drawn; Infinity = final, fully built frame. */
let TIME = Infinity;
const ENTER_S = 0.6;
const ease = (k: number) => 1 - Math.pow(1 - k, 3);
type Dir = "up" | "down" | "left" | "right";
/** Draws `fn` sliding in from `dir` (and fading in), starting `delay` s into the scene. */
function enter(g: CanvasRenderingContext2D, delay: number, dir: Dir, fn: () => void) {
  const k = ease(Math.max(0, Math.min(1, (TIME - delay) / ENTER_S)));
  if (k <= 0) return;
  const d = (dir === "left" || dir === "right" ? 160 : 90) * (1 - k);
  const [dx, dy] = dir === "up" ? [0, d] : dir === "down" ? [0, -d] : dir === "left" ? [-d, 0] : [d, 0];
  g.save();
  g.globalAlpha *= k;
  g.translate(dx, dy);
  fn();
  g.restore();
}
const bgCache = new Map<string, HTMLCanvasElement>();

function canvas(label: string): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const out = document.createElement("canvas");
  out.width = W;
  out.height = H;
  const og = out.getContext("2d")!;
  const key = `${label}|${BG?.src ?? ""}`;
  let bg = bgCache.get(key);
  if (!bg) {
    bg = background(label);
    bgCache.set(key, bg);
  }
  og.drawImage(bg, 0, 0);
  return [out, og];
}

function background(label: string): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const g = c.getContext("2d")!;
  g.fillStyle = "#06070c";
  g.fillRect(0, 0, W, H);
  if (BG) {
    // Map artwork, blurred and dimmed, as a cover background.
    const k = Math.max(W / BG.width, H / BG.height) * 1.08;
    const iw = BG.width * k;
    const ih = BG.height * k;
    g.save();
    g.filter = "blur(22px) brightness(0.38) saturate(1.25)";
    g.drawImage(BG, (W - iw) / 2, (H - ih) / 2, iw, ih);
    g.restore();
  }
  const shade = g.createLinearGradient(0, 0, 0, H);
  shade.addColorStop(0, "rgba(6,7,12,0.55)");
  shade.addColorStop(0.5, "rgba(6,7,12,0.35)");
  shade.addColorStop(1, "rgba(6,7,12,0.92)");
  g.fillStyle = shade;
  g.fillRect(0, 0, W, H);
  const glow = (x: number, y: number, r: number, col: string) => {
    const gr = g.createRadialGradient(x, y, 0, x, y, r);
    gr.addColorStop(0, col);
    gr.addColorStop(1, "rgba(0,0,0,0)");
    g.fillStyle = gr;
    g.fillRect(0, 0, W, H);
  };
  glow(260, 80, 900, "rgba(139,92,246,0.30)");
  glow(W - 200, H - 60, 800, "rgba(34,211,238,0.14)");
  // Fine grid.
  g.strokeStyle = "rgba(255,255,255,0.025)";
  g.lineWidth = 1;
  for (let x = 0; x < W; x += 64) {
    g.beginPath();
    g.moveTo(x + 0.5, 0);
    g.lineTo(x + 0.5, H);
    g.stroke();
  }
  for (let y = 0; y < H; y += 64) {
    g.beginPath();
    g.moveTo(0, y + 0.5);
    g.lineTo(W, y + 0.5);
    g.stroke();
  }
  // Header strip.
  const bar = g.createLinearGradient(120, 0, 520, 0);
  bar.addColorStop(0, ACCENT);
  bar.addColorStop(1, "rgba(139,92,246,0)");
  g.fillStyle = bar;
  g.fillRect(120, 34, 400, 3);
  g.font = font(18, 800);
  g.fillStyle = "rgba(255,255,255,0.75)";
  g.textAlign = "left";
  if ("letterSpacing" in g) (g as unknown as { letterSpacing: string }).letterSpacing = "4px";
  g.fillText("CS2 CLIPFORGE", 120, 70);
  g.textAlign = "right";
  g.fillStyle = "rgba(255,255,255,0.5)";
  g.fillText(label.toUpperCase(), W - 120, 70);
  if ("letterSpacing" in g) (g as unknown as { letterSpacing: string }).letterSpacing = "0px";
  return c;
}

/** Glass panel: translucent fill, hairline border, light top edge. */
function panel(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number, fill = "rgba(255,255,255,0.05)") {
  g.save();
  g.shadowColor = "rgba(0,0,0,0.35)";
  g.shadowBlur = 24;
  g.shadowOffsetY = 8;
  g.fillStyle = fill;
  rr(g, x, y, w, h, r);
  g.fill();
  g.restore();
  g.strokeStyle = "rgba(255,255,255,0.09)";
  g.lineWidth = 1;
  rr(g, x + 0.5, y + 0.5, w - 1, h - 1, r);
  g.stroke();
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

/** Scene 1: CS2 TAB-style scoreboard for one map. */
function scoreboard(r: MapResult, highlight: string | null, idx: number, count: number): HTMLCanvasElement {
  const d = r.detail;
  const [c, g] = canvas(`${count > 1 ? `${t("Map")} ${idx + 1} · ` : ""}${mapName(d.map)} · ${t("Scoreboard")}`);
  const tWon = d.score_t > d.score_ct;
  const ctWon = d.score_ct > d.score_t;
  enter(g, 0, "down", () => {
    text(g, String(d.score_t), W / 2 - 40, 165, 88, tWon ? WIN : ctWon ? LOSE : "#fff", "right", 800);
    text(g, ":", W / 2, 160, 88, "rgba(255,255,255,0.4)", "center", 800);
    text(g, String(d.score_ct), W / 2 + 40, 165, 88, ctWon ? WIN : tWon ? LOSE : "#fff", "left", 800);
  });
  enter(g, 0.1, "right", () => text(g, teamName(d, "t"), W / 2 - 170, 150, 40, "#fff", "right", 700));
  enter(g, 0.1, "left", () => text(g, teamName(d, "ct"), W / 2 + 170, 150, 40, "#fff", "left", 700));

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
  const drawTeam = (side: "ct" | "t", top: number, t0: number, dir: Dir) => {
    const x0 = 120;
    const x1 = W - 120;
    const color = side === "t" ? T_COL : CT_COL;
    enter(g, t0, dir, () => {
    panel(g, x0, top, x1 - x0, 62, 12, "rgba(255,255,255,0.07)");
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
    });
    let y = top + 70;
    const team = r.stats.filter((p) => p.start_side === side).sort((a, b) => kda(b) - kda(a) || b.kills - a.kills);
    team.forEach((p, i) => {
      const me = highlight !== null && p.name === highlight;
      const yy = y;
      enter(g, t0 + 0.12 + i * 0.07, dir, () => {
      const y = yy;
      panel(g, x0, y, x1 - x0, 54, 10, me ? "rgba(139,92,246,0.30)" : "rgba(255,255,255,0.045)");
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
      });
      y += 59;
    });
  };
  drawTeam("t", 230, 0.2, "left");
  drawTeam("ct", 620, 0.45, "right");
  return c;
}

/** Scene 2: who won, every map's score, date and length. */
function result(maps: MapResult[]): HTMLCanvasElement {
  const [c, g] = canvas(t("Result"));
  const wins = new Map<string, number>();
  for (const m of maps) {
    const w = winnerOf(m.detail);
    if (w) wins.set(w, (wins.get(w) ?? 0) + 1);
  }
  const ranked = [...wins.entries()].sort((a, b) => b[1] - a[1]);
  const champion = ranked[0]?.[0] ?? "";
  const series = maps.length > 1 && ranked.length ? ` ${ranked[0][1]}–${maps.length - ranked[0][1]}` : "";
  enter(g, 0, "down", () => text(g, t("WINNER").toUpperCase(), W / 2, 230, 34, "rgba(255,255,255,0.55)", "center", 700));
  enter(g, 0.12, "up", () => text(g, `${champion}${series}`, W / 2, 340, 110, WIN, "center", 800));
  let y = 470;
  const rowH = Math.min(150, 480 / maps.length);
  maps.forEach((m, i) => {
    const d = m.detail;
    const yy = y;
    enter(g, 0.35 + i * 0.12, i % 2 ? "right" : "left", () => {
    const y = yy;
    panel(g, 360, y, W - 720, rowH - 20, 16, "rgba(255,255,255,0.06)");
    const mid = y + (rowH - 20) / 2;
    text(g, `${maps.length > 1 ? `${t("Map")} ${i + 1} · ` : ""}${mapName(d.map)}`, 400, mid - 6, 34, "#fff", "left", 700);
    const sub = [fmtDate(d.demo_date), d.duration_s ? fmtMin(d.duration_s) : ""].filter(Boolean).join(" · ");
    if (sub) text(g, sub, 400, mid + 30, 22, "rgba(255,255,255,0.5)", "left", 500);
    const w = winnerOf(d);
    const hi = Math.max(d.score_ct, d.score_t);
    const lo = Math.min(d.score_ct, d.score_t);
    text(g, `${w ?? t("Draw")}  ${hi}–${lo}`, W - 400, mid + 12, 40, w === champion ? WIN : "#fff", "right", 800);
    });
    y += rowH;
  });
  return c;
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
function mvp(maps: MapResult[]): HTMLCanvasElement {
  const [c, g] = canvas(t("Most valuable player"));
  const best = aggregate(maps)[0];
  if (!best) return c;
  enter(g, 0, "down", () => text(g, "MVP", W / 2, 250, 64, ACCENT, "center", 800));
  enter(g, 0.12, "up", () => text(g, best.name, W / 2, 420, 150, "#fff", "center", 800));
  enter(g, 0.24, "up", () => text(g, best.team, W / 2, 490, 36, "rgba(255,255,255,0.6)", "center", 600));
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
    enter(g, 0.4 + i * 0.06, "up", () => {
      panel(g, x + 10, 590, cw - 20, 170, 16, "rgba(255,255,255,0.07)");
      text(g, val, x + cw / 2, 690, 60, label === "RATING" ? WIN : "#fff", "center", 800);
      text(g, label, x + cw / 2, 735, 20, "rgba(255,255,255,0.5)", "center", 700);
    });
  });
  if (maps.length > 1) enter(g, 0.9, "up", () => text(g, t("Over {n} maps", { n: maps.length }), W / 2, 840, 26, "rgba(255,255,255,0.5)", "center", 500));
  return c;
}

/** Scene 4: top 10 over every map, green (1st) → red (10th). */
function top10(maps: MapResult[]): HTMLCanvasElement {
  const [c, g] = canvas(t("Player ranking"));
  const list = aggregate(maps).slice(0, 10);
  enter(g, 0, "down", () => text(g, maps.length > 1 ? t("Top 10 players · {n} maps", { n: maps.length }) : t("Top 10 players"), W / 2, 122, 44, "#fff", "center", 800));
  const cols: [string, number, (a: Agg) => string][] = [
    ["K", 1000, (a) => String(a.kills)],
    ["D", 1100, (a) => String(a.deaths)],
    ["A", 1200, (a) => String(a.assists)],
    ["KDA", 1320, (a) => kda(a).toFixed(2)],
    ["HS%", 1450, (a) => `${Math.round((a.hs / Math.max(1, a.kills)) * 100)}%`],
    ["ADR", 1570, (a) => (a.dmg / Math.max(1, a.rounds)).toFixed(0)],
    ["RATING", 1720, (a) => rating(a).toFixed(2)],
  ];
  enter(g, 0.1, "down", () => {
    for (const [h, x] of cols) text(g, h, x, 180, 20, "rgba(255,255,255,0.45)", "center", 700);
  });
  const rowH = 82;
  list.forEach((a, i) => {
    const y = 198 + i * rowH;
    // Hue 130 (green) for 1st → 0 (red) for 10th.
    const hue = Math.round(130 - (130 * i) / Math.max(1, 9));
    enter(g, 0.2 + i * 0.07, i % 2 ? "right" : "left", () => {
    const band = g.createLinearGradient(150, 0, W - 150, 0);
    band.addColorStop(0, `hsla(${hue}, 75%, 45%, 0.42)`);
    band.addColorStop(1, `hsla(${hue}, 75%, 45%, 0.08)`);
    panel(g, 150, y, W - 300, rowH - 12, 14, "rgba(255,255,255,0.03)");
    g.fillStyle = band;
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
  });
  return c;
}

function loadImage(src: string | null): Promise<HTMLImageElement | null> {
  if (!src) return Promise.resolve(null);
  return new Promise((res) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => res(img);
    img.onerror = () => res(null);
    img.src = src;
  });
}

/** An animated end scene: `frame(t)` draws it `t` seconds in (Infinity = final frame). */
export interface Scene {
  frame: (t: number) => HTMLCanvasElement;
}

function scene(bg: HTMLImageElement | null, draw: () => HTMLCanvasElement): Scene {
  let art = bg;
  return {
    frame: (t: number) => {
      BG = art;
      TIME = t;
      try {
        const c = draw();
        c.getContext("2d")!.getImageData(0, 0, 1, 1); // throws if the map art tainted the canvas
        return c;
      } catch {
        art = null; // draw without the artwork from now on
        BG = null;
        return draw();
      } finally {
        BG = null;
        TIME = Infinity;
      }
    },
  };
}

/** `art(map)` returns a URL of the map's artwork (or null). */
export async function buildEsportsScenes(maps: MapResult[], highlight: string | null, art?: (map: string) => Promise<string | null>): Promise<Scene[]> {
  if (!maps.length) return [];
  const imgs = await Promise.all(maps.map((m) => (art ? art(m.detail.map).then(loadImage) : Promise.resolve(null))));
  const last = imgs[imgs.length - 1];
  return [
    ...maps.map((m, i) => scene(imgs[i], () => scoreboard(m, highlight, i, maps.length))),
    // Summary scenes use the last map's art (the decider).
    scene(last, () => result(maps)),
    scene(last, () => mvp(maps)),
    scene(last, () => top10(maps)),
  ];
}

/** Final frames as PNG data URLs (thumbnails, tests). */
export async function renderEsportsScenes(maps: MapResult[], highlight: string | null, art?: (map: string) => Promise<string | null>): Promise<string[]> {
  return (await buildEsportsScenes(maps, highlight, art)).map((sc) => sc.frame(Infinity).toDataURL("image/png"));
}

/** Records a scene's entrance animation in real time as a WebM clip of `seconds`. */
export function recordScene(sc: Scene, seconds: number, fps = 60): Promise<Blob> {
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const g = c.getContext("2d")!;
  g.drawImage(sc.frame(0), 0, 0);
  const stream = c.captureStream(fps);
  const type = ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"].find((m) => MediaRecorder.isTypeSupported(m)) ?? "video/webm";
  const rec = new MediaRecorder(stream, { mimeType: type, videoBitsPerSecond: 20_000_000 });
  const chunks: Blob[] = [];
  rec.ondataavailable = (e) => e.data.size && chunks.push(e.data);
  return new Promise((resolve, reject) => {
    rec.onstop = () => resolve(new Blob(chunks, { type: "video/webm" }));
    rec.onerror = () => reject(new Error("Recording the end scene failed."));
    rec.start();
    const t0 = performance.now();
    const tick = () => {
      const t = (performance.now() - t0) / 1000;
      g.drawImage(sc.frame(t), 0, 0);
      if (t < seconds + 0.1) requestAnimationFrame(tick);
      else rec.stop();
    };
    requestAnimationFrame(tick);
  });
}
