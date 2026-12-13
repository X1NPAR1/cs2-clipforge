import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import {
  Pencil,
  Redo2,
  Undo2,
  ArrowLeft,
  ArrowRight,
  AudioLines,
  Clapperboard,
  ImagePlus,
  Type,
  Copy,
  Film,
  FolderOpen,
  Music,
  Pause,
  Play,
  Plus,
  Sparkles,
  Square,
  GripVertical,
  Trash2,
  Scissors,
  Wand2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useApp } from "../../app/store";
import { Button, ErrorBanner, IconButton, Progress, Select, Switch, Tag } from "../../components/ui";
import { fmtClock, PlayerButton, SeekBar } from "../../components/VideoPlayer";
import { formatDuration, mapName, tagLabel } from "../../lib/format";
import { t } from "../../lib/i18n";
import { api, errorMessage } from "../../lib/ipc";
import type { Clip, ExtMedia, Montage, MontageItem, TextLayer } from "../../lib/types";
import { beatSync } from "./beatsync";
import { Tracks } from "./Tracks";
import { ContextMenu, type MenuItem, type MenuState } from "./ContextMenu";
import { mapImage } from "../matches/MapTile";
import { buildEsportsScenes, recordScene, type MapResult, type Scene } from "./esports";
import { YoutubeSuggest } from "../ai/YoutubeSuggest";

const TRANSITIONS = [
  "cut",
  "fade",
  "fadeblack",
  "fadewhite",
  "dissolve",
  "wipeleft",
  "wiperight",
  "slideleft",
  "slideright",
  "smoothleft",
  "circleopen",
  "circleclose",
  "radial",
  "zoomin",
  "pixelize",
  "hblur",
] as const;
const TRANSITION_LABEL: Record<string, string> = {
  cut: "Cut",
  fade: "Crossfade",
  fadeblack: "Dip to black",
  fadewhite: "Flash (white)",
  dissolve: "Dissolve",
  wipeleft: "Wipe left",
  wiperight: "Wipe right",
  slideleft: "Slide left",
  slideright: "Slide right",
  smoothleft: "Smooth slide",
  circleopen: "Circle open",
  circleclose: "Circle close",
  radial: "Radial",
  zoomin: "Zoom in",
  pixelize: "Pixelize",
  hblur: "Blur",
};
const LOOKS = [
  ["none", "Original"],
  ["vivid", "Vivid"],
  ["cinematic", "Cinematic"],
  ["teal_orange", "Teal & orange"],
  ["warm", "Warm"],
  ["cold", "Cold"],
  ["contrast", "High contrast"],
  ["bw", "Black & white"],
] as const;
const SPEEDS = ["0.25", "0.5", "0.75", "1", "1.25", "1.5", "2"] as const;
export const QUALITIES = [
  ["3840x2160", "4K · 2160p"],
  ["2560x1440", "1440p (QHD)"],
  ["1920x1080", "1080p (Full HD)"],
  ["1280x720", "720p (HD)"],
  ["854x480", "480p"],
  ["640x360", "360p"],
  ["426x240", "240p"],
  ["256x144", "144p"],
  ["1080x1920", "1080×1920 (9:16 Shorts/TikTok)"],
] as const;
type PresetId = "hype" | "cinematic" | "clean";
const PRESETS: [PresetId, string, string][] = [
  ["hype", "Frag movie", "Punchy colour (160 % saturation), cuts on the music's beats, cinematic bars, music up"],
  ["cinematic", "Cinematic", "Film look, soft crossfades, slower fades, teal & orange"],
  ["clean", "Clean", "Natural colour, quick cuts, short fades"],
];

const newId = () => Math.random().toString(36).slice(2, 10);
/** Fade-in / fade-out of a layer (same rule as the exporter). */
export function layerFades(l: TextLayer): [number, number] {
  const auto = Math.min(l.dur_s / 4, 0.4);
  const half = l.dur_s / 2;
  return [Math.min(half, Math.max(0, l.fade_in_s ?? auto)), Math.min(half, Math.max(0, l.fade_out_s ?? auto))];
}
export const titleLayer = (text: string): TextLayer => ({ id: newId(), text, start_s: 0, dur_s: 3.2, x: 0.5, y: 0.5, size: 0.085, color: "#ffffff" });
/** Keeps the user's text layers; adds a title card when there is none. */
const withTitle = (x: Montage, title: string): TextLayer[] => (x.texts?.length ? x.texts : title ? [titleLayer(title)] : []);

/** Applies a complete, ready-to-export style to the montage. */
function applyPreset(x: Montage, id: PresetId, clipOf: (it: MontageItem) => Clip | undefined): Montage {
  const n = x.items.length;
  const hasMusic = !!x.music;
  const first = x.items[0] && clipOf(x.items[0]);
  const title = x.texts?.[0]?.text || (first && first.map ? `${first.pov_name} — ${mapName(first.map)}` : "");
  if (id === "hype") {
    // Rhythm: flash on the hit, zoom punch, smooth slide, dip to black; the last cut always dips.
    const rhythm: [string, number][] = [
      ["fadewhite", 0.22],
      ["zoomin", 0.35],
      ["smoothleft", 0.4],
      ["fadeblack", 0.45],
    ];
    return {
      ...x,
      look: "none",
      saturation: 1.6,
      contrast: 1.18,
      brightness: 0.02,
      temperature: 6,
      letterbox: true,
      fade_in_s: 0.8,
      fade_out_s: 2.5,
      intro_text: "",
      texts: withTitle(x, title),
      music_volume: hasMusic ? 1 : x.music_volume,
      game_volume: hasMusic ? 0.45 : 1,
      music_fade_in_s: 1.5,
      music_fade_out_s: 3,
      slowmo_speed: 0.5,
      items: x.items.map((it, i) => {
        const [tr, d] = i === 0 ? ["cut", 0.4] : i === n - 1 && n > 2 ? ["fadeblack", 0.6] : rhythm[(i - 1) % rhythm.length];
        // Kill slow motion and clip speed stay as the user set them (slow motion is opt-in).
        const kt = clipOf(it)?.kill_times ?? [];
        return { ...it, transition: tr, transition_s: d, kill_times: kt };
      }),
    };
  }
  if (id === "cinematic") {
    return {
      ...x,
      look: "teal_orange",
      saturation: 1.1,
      contrast: 1.08,
      brightness: 0,
      temperature: -8,
      letterbox: true,
      fade_in_s: 1.5,
      fade_out_s: 3,
      intro_text: "",
      texts: withTitle(x, title),
      music_volume: hasMusic ? 0.9 : x.music_volume,
      game_volume: hasMusic ? 0.5 : 1,
      music_fade_in_s: 2.5,
      music_fade_out_s: 4,
      items: x.items.map((it, i) => ({ ...it, transition: i === 0 ? "cut" : i % 2 ? "fade" : "dissolve", transition_s: 0.8, speed: 1 })),
    };
  }
  return {
    ...x,
    look: "none",
    saturation: 1.15,
    contrast: 1.05,
    brightness: 0,
    temperature: 0,
    letterbox: false,
    fade_in_s: 0.3,
    fade_out_s: 1,
    music_fade_in_s: 0.5,
    music_fade_out_s: 1.5,
    items: x.items.map((it, i) => ({ ...it, transition: i === 0 ? "cut" : "fade", transition_s: 0.25, speed: 1 })),
  };
}

export const FPS_OPTIONS = ["30", "60", "120", "144", "165", "240"] as const;
const DRAFT_KEY = "clipforge.montage.v1";

const blank = (): Montage => ({
  title: "",
  items: [],
  music: null,
  music_start_s: 0,
  music_end_s: null,
  music_fade_in_s: 1,
  music_fade_out_s: 2,
  temperature: 0,
  saturation: 1,
  contrast: 1,
  brightness: 0,
  music_volume: 0.8,
  game_volume: 1,
  look: "none",
  letterbox: false,
  fade_in_s: 0.5,
  fade_out_s: 1.5,
  intro_text: "",
  width: 1920,
  height: 1080,
  fps: 60,
  slowmo_speed: 0.5,
  scoreboards: [],
  scoreboard_on: false,
  scoreboard_s: 3,
  music_offset_s: 0,
  texts: [],
  media: [],
});

export const DEFAULT_DRAFT = DRAFT_KEY;
function loadDraft(key: string): Montage {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return blank();
    const d: Montage = { ...blank(), ...JSON.parse(raw) };
    // Older drafts kept the title card in `intro_text`; it is a text layer now.
    if (d.intro_text.trim() && !d.texts.length) return { ...d, texts: [titleLayer(d.intro_text.trim())], intro_text: "" };
    return d;
  } catch {
    return blank();
  }
}

const PRE_S = 2;
const POST_S = 1;
/** Same split as the exporter: slow inside [kill − 2 s, kill + 1 s] windows, normal elsewhere. */
function speedSegments(it: MontageItem, slow: number): [number, number, number][] {
  const kills = it.kill_slowmo ? (it.kill_times ?? []) : [];
  const wins = kills
    .map((k) => [Math.max(it.in_s, k - PRE_S), Math.min(it.out_s, k + POST_S)] as [number, number])
    .filter(([a, b]) => b - a > 0.05)
    .sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const w of wins) {
    const l = merged[merged.length - 1];
    if (l && w[0] <= l[1]) l[1] = Math.max(l[1], w[1]);
    else merged.push([...w]);
  }
  const out: [number, number, number][] = [];
  let t = it.in_s;
  for (const [a, b] of merged) {
    if (a - t > 0.05) out.push([t, a, 1]);
    out.push([Math.max(a, t), b, slow]);
    t = b;
  }
  if (it.out_s - t > 0.05 || !out.length) out.push([t, it.out_s, 1]);
  const tail = Math.min(it.tail_slow_s ?? 0, (it.out_s - it.in_s) / 2);
  if (tail <= 0.05) return out;
  // Slow-motion outro: the last `tail` source seconds at 0.5×.
  const cut = it.out_s - tail;
  return out.flatMap(([a, b, sp]): [number, number, number][] =>
    b <= cut ? [[a, b, sp]] : a >= cut ? [[a, b, Math.min(sp, 0.5)]] : [[a, cut, sp], [cut, b, Math.min(sp, 0.5)]],
  );
}
let SLOW = 0.5;
const itemLen = (i: MontageItem) => speedSegments(i, SLOW).reduce((acc, [a, b, s]) => acc + (b - a) / s, 0) / i.speed;
/** Source time and playback rate at `local` seconds into the item's output. */
function sourceAt(it: MontageItem, local: number): [number, number] {
  let acc = 0;
  for (const [a, b, s] of speedSegments(it, SLOW)) {
    const d = (b - a) / (s * it.speed);
    if (local <= acc + d) return [a + (local - acc) * s * it.speed, s * it.speed];
    acc += d;
  }
  return [it.out_s, it.speed];
}
/** Output seconds from the item's start to source second `k`. */
function localOf(it: MontageItem, k: number): number {
  let acc = 0;
  for (const [a, b, s] of speedSegments(it, SLOW)) {
    if (k <= a) break;
    acc += (Math.min(b, k) - a) / s;
  }
  return acc / it.speed;
}
function totalLength(m: Montage): number {
  return m.items.reduce((acc, it, i) => {
    const len = itemLen(it);
    if (i === 0) return len;
    const ov = it.transition === "cut" ? 0 : Math.min(Math.max(it.transition_s, 0.1), 2, Math.min(itemLen(m.items[i - 1]), len) / 2);
    return acc + len - ov;
  }, 0);
}

const overlapOf = (items: MontageItem[], i: number) =>
  i === 0 || items[i].transition === "cut" ? 0 : Math.min(Math.max(items[i].transition_s, 0.1), 2, Math.min(itemLen(items[i - 1]), itemLen(items[i])) / 2);

/** Start of every item on the montage timeline (transitions overlap neighbours). */
function startsOf(items: MontageItem[]): number[] {
  const out: number[] = [];
  items.forEach((_, i) => out.push(i === 0 ? 0 : out[i - 1] + itemLen(items[i - 1]) - overlapOf(items, i)));
  return out;
}

/** Which item is on screen at montage time `t` (switches in the middle of a transition). */
function itemAt(items: MontageItem[], starts: number[], t: number): number {
  let idx = 0;
  for (let i = 1; i < items.length; i++) if (t >= starts[i] + overlapOf(items, i) / 2) idx = i;
  return idx;
}

/** Fade envelope 0…1 for a fade-in of `fi` s and a fade-out of `fo` s over `total` s. */
function envelope(t: number, total: number, fi: number, fo: number) {
  let g = 1;
  if (fi > 0 && t < fi) g = Math.min(g, t / fi);
  if (fo > 0 && t > total - fo) g = Math.min(g, Math.max(0, (total - t) / fo));
  return Math.max(0, Math.min(1, g));
}

/** Overlay colour/opacity that imitates the transitions and fades in the live preview. */
function overlayAt(m: Montage, items: MontageItem[], starts: number[], t: number, total: number, clipsEnd: number | null): { color: string; a: number } {
  const fi = Math.min(m.fade_in_s, total / 3);
  let black: number;
  if (clipsEnd !== null) {
    // Ending: gameplay fades to black, then the scenes fade in from black.
    const fo = Math.min(m.fade_out_s, clipsEnd / 3);
    black = t < clipsEnd ? 1 - envelope(t, clipsEnd, fi, fo) : Math.max(0, 1 - (t - clipsEnd) / 0.6);
    black = Math.max(black, 1 - envelope(t, total, 0, Math.min(m.fade_out_s, 1)));
  } else black = 1 - envelope(t, total, fi, Math.min(m.fade_out_s, total / 3));
  let white = 0;
  for (let i = 1; i < items.length; i++) {
    const ov = overlapOf(items, i);
    if (!ov) continue;
    const mid = starts[i] + ov / 2;
    const k = Math.max(0, 1 - Math.abs(t - mid) / (ov / 2));
    if (!k) continue;
    if (items[i].transition === "fadewhite") white = Math.max(white, k);
    else if (items[i].transition === "fadeblack") black = Math.max(black, k);
    else black = Math.max(black, k * 0.35);
  }
  return white > black ? { color: "#fff", a: white } : { color: "#000", a: black };
}

/** "2:31" or "151" → seconds; null when empty/invalid. */
function parseTime(s: string): number | null {
  const v = s.trim();
  if (!v) return null;
  const parts = v.split(":").map(Number);
  if (parts.some((n) => !Number.isFinite(n) || n < 0)) return null;
  return parts.reduce((acc, n) => acc * 60 + n, 0);
}
const fmtTime = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}${s % 1 ? (s % 1).toFixed(1).slice(1) : ""}`;

function TimeInput({ value, onChange, label, placeholder }: { value: number | null; onChange: (v: number | null) => void; label: string; placeholder: string }) {
  const [text, setText] = useState(value === null ? "" : fmtTime(value));
  useEffect(() => setText(value === null ? "" : fmtTime(value)), [value]);
  const bad = text.trim() !== "" && parseTime(text) === null;
  return (
    <input
      aria-label={label}
      value={text}
      placeholder={placeholder}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => onChange(parseTime(text))}
      className={clsx("tabular h-8 w-20 rounded-lg border bg-s2 px-2 text-center text-[12px] outline-none focus:border-accent", bad ? "border-danger" : "border-line")}
    />
  );
}

function Section({ title, icon: Icon, children, id }: { title: string; icon: typeof Film; children: ReactNode; id?: string }) {
  return (
    <section id={id} className="space-y-2.5">
      <h3 className="flex items-center gap-2 text-[12px] font-semibold tracking-wide text-muted uppercase">
        <Icon className="size-3.5" /> {title}
      </h3>
      {children}
    </section>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex items-center justify-between gap-3 text-[12px]">
      <span className="text-muted">{label}</span>
      <span className="shrink-0">{children}</span>
    </label>
  );
}

function Slider({ value, min, max, step, onChange, label, fmt }: { value: number; min: number; max: number; step: number; onChange: (v: number) => void; label: string; fmt?: (v: number) => string }) {
  return (
    <div>
      <div className="flex justify-between text-[12px]">
        <span className="text-muted">{label}</span>
        <span className="tabular">{fmt ? fmt(value) : value}</span>
      </div>
      <input type="range" aria-label={label} min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} className="mt-1 w-full accent-[var(--accent)]" />
    </div>
  );
}

/** Clip trim bar: drag the left/right handles (or the kept region) to set in/out points. */
function TrimBar({
  duration,
  value,
  kills,
  playhead,
  onChange,
  onCommit,
}: {
  duration: number;
  value: [number, number];
  kills: number[];
  playhead: number | null;
  onChange: (v: [number, number], edge: "in" | "out") => void;
  onCommit: () => void;
}) {
  const bar = useRef<HTMLDivElement>(null);
  const drag = useRef<{ edge: "in" | "out" | "move"; x: number; v: [number, number] } | null>(null);
  const MIN = 0.5;
  const pct = (t: number) => (duration > 0 ? (t / duration) * 100 : 0);
  const toTime = (dx: number) => (dx / (bar.current?.getBoundingClientRect().width || 1)) * duration;
  const round = (t: number) => Math.round(t * 20) / 20;
  const start = (edge: "in" | "out" | "move") => (e: React.PointerEvent) => {
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag.current = { edge, x: e.clientX, v: value };
  };
  const moveTo = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const dt = toTime(e.clientX - d.x);
    let [a, b] = d.v;
    if (d.edge === "in") a = Math.min(Math.max(0, a + dt), b - MIN);
    else if (d.edge === "out") b = Math.max(Math.min(duration, b + dt), a + MIN);
    else {
      const len = b - a;
      a = Math.min(Math.max(0, a + dt), duration - len);
      b = a + len;
    }
    onChange([round(a), round(b)], d.edge === "out" ? "out" : "in");
  };
  const end = () => {
    if (drag.current) onCommit();
    drag.current = null;
  };
  const handle = "absolute inset-y-0 z-[2] grid w-3 cursor-ew-resize place-items-center bg-accent text-white";
  return (
    <div id="trim-bar">
      <p className="mb-1 text-[12px] text-muted">{t("Trim: drag the purple handles")}</p>
      <div ref={bar} className="relative h-11 touch-none select-none rounded-md bg-s2 ring-1 ring-line" onPointerMove={moveTo} onPointerUp={end} onPointerCancel={end}>
        {kills.map((k, i) => (
          <div key={i} title={t("Kill")} className="absolute inset-y-1 w-0.5 rounded bg-danger/80" style={{ left: `${pct(k)}%` }} />
        ))}
        <div className="absolute inset-y-0 left-0 rounded-l-md bg-black/55" style={{ width: `${pct(value[0])}%` }} />
        <div className="absolute inset-y-0 right-0 rounded-r-md bg-black/55" style={{ width: `${100 - pct(value[1])}%` }} />
        <div
          className="absolute inset-y-0 z-[1] cursor-grab border-y-2 border-accent active:cursor-grabbing"
          style={{ left: `${pct(value[0])}%`, width: `${pct(value[1]) - pct(value[0])}%` }}
          onPointerDown={start("move")}
        />
        <div className={clsx(handle, "rounded-l-md")} style={{ left: `calc(${pct(value[0])}% - 6px)` }} onPointerDown={start("in")} role="slider" aria-label={t("In")} aria-valuenow={value[0]}>
          <span className="h-4 w-0.5 rounded bg-white/90" />
        </div>
        <div className={clsx(handle, "rounded-r-md")} style={{ left: `calc(${pct(value[1])}% - 6px)` }} onPointerDown={start("out")} role="slider" aria-label={t("Out")} aria-valuenow={value[1]}>
          <span className="h-4 w-0.5 rounded bg-white/90" />
        </div>
        {playhead !== null && <div className="pointer-events-none absolute inset-y-0 z-[3] w-0.5 bg-white" style={{ left: `${pct(playhead)}%` }} />}
      </div>
    </div>
  );
}

function extClip(x: ExtMedia): Clip {
  return {
    id: x.id, match_id: "", job_id: "", path: x.path, thumbnail: x.kind === "image" ? x.path : null, pov: "enemy", pov_name: x.name,
    map: "", round: 0, category: x.kind, weapon: "", tags: ["external"], kill_times: [], duration_s: x.duration_s, width: 0, height: 0,
    fps: 0, size_bytes: 0, created_at: "", status: "completed", error: null,
  };
}

export function MontageEditor({ draftKey = DRAFT_KEY }: { draftKey?: string }) {
  const clips = useApp((s) => s.clips);
  const addClip = useApp((s) => s.addClip);
  const ready = useMemo(() => (clips ?? []).filter((c) => c.status === "completed" && c.category !== "montage"), [clips]);
  const libById = useMemo(() => new Map((clips ?? []).map((c) => [c.id, c])), [clips]);

  const [m, setM] = useState<Montage>(() => loadDraft(draftKey));
  // Outside footage behaves like a library clip everywhere in the editor.
  const byId = useMemo(() => {
    const map = new Map(libById);
    for (const x of m.media ?? []) map.set(x.id, extClip(x));
    return map;
  }, [libById, m.media]);
  const [selText, setSelText] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const openMenu = (e: React.MouseEvent, items: MenuItem[]) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu({ x: e.clientX, y: e.clientY, items });
  };
  // Undo / redo: snapshots of the montage; quick successive edits (a drag) form one step.
  const hist = useRef<{ past: Montage[]; future: Montage[]; prev: Montage; at: number; restoring: boolean }>({ past: [], future: [], prev: m, at: 0, restoring: false });
  const [, bumpHist] = useState(0);
  useEffect(() => {
    const h = hist.current;
    if (h.prev === m) return;
    if (h.restoring) h.restoring = false;
    else {
      const now = Date.now();
      if (now - h.at > 600) {
        h.past.push(h.prev);
        if (h.past.length > 200) h.past.shift();
      }
      h.at = now;
      h.future = [];
    }
    h.prev = m;
    bumpHist((n) => n + 1);
  }, [m]);
  const undo = () => {
    const h = hist.current;
    const x = h.past.pop();
    if (!x) return;
    h.future.push(h.prev);
    h.restoring = true;
    h.at = 0;
    setM(x);
  };
  const redo = () => {
    const h = hist.current;
    const x = h.future.pop();
    if (!x) return;
    h.past.push(h.prev);
    h.restoring = true;
    h.at = 0;
    setM(x);
  };
  const removeText = (id: string) => {
    setM((x) => ({ ...x, texts: x.texts.filter((y) => y.id !== id) }));
    setSelText((s) => (s === id ? null : s));
  };
  const dupText = (id: string) =>
    setM((x) => {
      const l = x.texts.find((y) => y.id === id);
      return l ? { ...x, texts: [...x.texts, { ...l, id: newId(), start_s: l.start_s + l.dur_s }] } : x;
    });
  const [beatsRaw, setBeatsRaw] = useState<{ path: string; b: [number, number][] } | null>(null);
  const [beatBusy, setBeatBusy] = useState(false);
  const [musicDur, setMusicDur] = useState<number | null>(null);
  const stage = useRef<HTMLDivElement>(null);
  const playingRef = useRef(false);
  const [sel, setSel] = useState<number | null>(null);
  const [filter, setFilter] = useState("");
  const [exporting, setExporting] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<Clip | null>(null);
  const [playing, setPlaying] = useState(false);
  const [pos, setPos] = useState(0);
  const [drag, setDrag] = useState<{ from: number; to: number; x: number; moved: boolean } | null>(null);
  const video = useRef<HTMLVideoElement>(null);
  const audio = useRef<HTMLAudioElement>(null);
  const clock = useRef({ t: 0, at: 0 });
  const tiles = useRef<(HTMLDivElement | null)[]>([]);

  // Drop items whose clip was deleted from the library.
  // With the e-sports ending, the last clip's final seconds play at 0.5× while fading out.
  const items = useMemo(() => {
    const xs = m.items.filter((i) => byId.has(i.clip_id));
    if (!m.scoreboard_on || !xs.length) return xs;
    const last = xs[xs.length - 1];
    return [...xs.slice(0, -1), { ...last, tail_slow_s: Math.max(1.5, Math.min(m.fade_out_s, 10)) / 2 }];
  }, [m.items, byId, m.scoreboard_on, m.fade_out_s]);
  useEffect(() => {
    try {
      localStorage.setItem(draftKey, JSON.stringify(m));
    } catch {
      /* storage unavailable: the draft just is not kept */
    }
  }, [m]);
  useEffect(() => {
    const un = listen<number>("montage-progress", (e) => setExporting(e.payload));
    return () => {
      un.then((u) => u());
    };
  }, []);

  useEffect(() => {
    if (clips && m.items.some((i) => !byId.has(i.clip_id))) setM((x) => ({ ...x, items: x.items.filter((i) => byId.has(i.clip_id)) }));
  }, [clips, byId, m.items]);
  const remove = (i: number) => {
    setM((x) => ({ ...x, items: x.items.filter((_, j) => j !== i) }));
    setSel((s) => (s === null ? null : s === i ? (items.length > 1 ? Math.min(i, items.length - 2) : null) : s > i ? s - 1 : s));
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement;
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if (mod && (k === "z" || k === "y")) {
        // Text fields keep their own undo.
        if (el.closest("input[type=text], input:not([type]), textarea, [contenteditable]")) return;
        e.preventDefault();
        if (k === "y" || e.shiftKey) redo();
        else undo();
        return;
      }
      if (el.closest("input, textarea, select, [contenteditable]")) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        if (selText) {
          e.preventDefault();
          removeText(selText);
        } else if (sel !== null && sel < items.length) {
          e.preventDefault();
          remove(sel);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  SLOW = m.slowmo_speed ?? 0.5;
  const set = (patch: Partial<Montage>) => setM((x) => ({ ...x, ...patch }));
  const setItem = (i: number, patch: Partial<MontageItem>) => setM((x) => ({ ...x, items: x.items.map((it, j) => (j === i ? { ...it, ...patch } : it)) }));
  const add = (c: Clip) => {
    setM((x) => ({
      ...x,
      items: [
        ...x.items,
        {
          clip_id: c.id,
          in_s: 0,
          out_s: Math.round(c.duration_s * 100) / 100,
          speed: 1,
          transition: x.items.length ? "fade" : "cut",
          transition_s: 0.4,
          kill_slowmo: false,
          kill_times: c.kill_times ?? [],
        },
      ],
    }));
    setSel(m.items.length);
  };
  const move = (from: number, to: number) =>
    setM((x) => {
      if (to < 0 || to >= x.items.length) return x;
      const next = [...x.items];
      const [it] = next.splice(from, 1);
      next.splice(to, 0, it);
      return { ...x, items: next };
    });

  const selected = sel !== null ? items[sel] : undefined;
  const selClip = selected ? byId.get(selected.clip_id) : undefined;
  const clipsTotal = totalLength({ ...m, items });

  // End-of-montage scoreboards: one per map, in the order the maps appear in the timeline.
  const matchOrder = useMemo(() => {
    const ids: string[] = [];
    for (const it of items) {
      const id = byId.get(it.clip_id)?.match_id;
      if (id && !ids.includes(id)) ids.push(id);
    }
    return ids;
  }, [items, byId]);
  const [boards, setBoards] = useState<string[]>([]);
  const [scenes, setScenes] = useState<Scene[]>([]);
  const [scenePrep, setScenePrep] = useState<string | null>(null);
  const boardCanvas = useRef<HTMLCanvasElement>(null);
  const matchKey = matchOrder.join(",");
  useEffect(() => {
    if (!m.scoreboard_on || !matchOrder.length) {
      setScenes([]);
      return setBoards([]);
    }
    let live = true;
    (async () => {
      const maps: MapResult[] = [];
      for (const id of matchOrder) {
        try {
          const [detail, stats] = await Promise.all([api.getMatch(id), api.matchStats(id)]);
          maps.push({ detail, stats });
        } catch {
          /* match removed from the library: no scenes for it */
        }
      }
      // Highlight the player whose POV appears most in the montage.
      const names = items.map((it) => byId.get(it.clip_id)).filter((c) => c?.match_id && c.pov === "user").map((c) => c!.pov_name);
      const top = names.sort((a, b) => names.filter((n) => n === b).length - names.filter((n) => n === a).length)[0] ?? null;
      const built = await buildEsportsScenes(maps, top, mapImage);
      if (!live) return;
      setScenes(built);
      setBoards(built.map((sc) => sc.frame(Infinity).toDataURL("image/png")));
    })();
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [m.scoreboard_on, matchKey]);
  const boardStep = m.scoreboard_s - 0.6;
  const total = clipsTotal + (m.scoreboard_on ? boards.length * boardStep : 0);
  const boardIdx = m.scoreboard_on && boards.length && pos > clipsTotal - 0.3 ? Math.min(boards.length - 1, Math.floor(Math.max(0, pos - clipsTotal) / boardStep)) : -1;

  useEffect(() => {
    const c = boardCanvas.current;
    if (boardIdx < 0 || !c || !scenes[boardIdx]) return;
    const local = Math.max(0, pos - clipsTotal - boardIdx * boardStep);
    c.getContext("2d")!.drawImage(scenes[boardIdx].frame(local), 0, 0);
  }, [boardIdx, pos, scenes, clipsTotal, boardStep]);
  const starts = useMemo(() => startsOf(items), [items]);
  // Kill / death moments of every clip, placed on the montage timeline.
  const marks = useMemo(() => {
    const out: { t: number; kind: "kill" | "death" }[] = [];
    items.forEach((it, i) => {
      const c = byId.get(it.clip_id);
      const put = (ks: number[] | undefined, kind: "kill" | "death") =>
        (ks ?? []).filter((k) => k >= it.in_s && k <= it.out_s).forEach((k) => out.push({ t: starts[i] + localOf(it, k), kind }));
      put(c?.kill_times, "kill");
      put(c?.death_times, "death");
    });
    return out;
  }, [items, starts, byId]);
  const cur = items.length ? itemAt(items, starts, Math.min(pos, total)) : -1;
  const overlay = items.length ? overlayAt(m, items, starts, pos, total, m.scoreboard_on && boards.length ? clipsTotal : null) : { color: "#000", a: 0 };
  const musicUrl = m.music ? convertFileSrc(m.music) : undefined;

  /** Puts the video (and music) at montage time `t`. */
  const sync = (t: number, force = false) => {
    const v = video.current;
    const i = itemAt(items, starts, t);
    const it = items[i];
    const c = it && byId.get(it.clip_id);
    syncMusic(t, force);
    if (!v || !it || !c) return;
    if (c.category === "image") {
      v.pause();
      v.dataset.clip = `${i}:${c.id}`;
      return;
    }
    const [want, rate] = sourceAt(it, Math.max(0, t - starts[i]));
    const src = convertFileSrc(c.path);
    if (v.dataset.clip !== `${i}:${c.id}`) {
      v.dataset.clip = `${i}:${c.id}`;
      if (v.getAttribute("src") !== src) v.src = src;
      force = true;
    }
    if (Math.abs(v.playbackRate - rate) > 0.001) v.playbackRate = rate;
    if (force || Math.abs(v.currentTime - want) > 0.3) {
      if (v.readyState >= 1) v.currentTime = want;
      else v.onloadedmetadata = () => ((v.currentTime = want), (v.onloadedmetadata = null));
    }
    const g = m.scoreboard_on && boards.length ? envelope(t, clipsTotal, Math.min(m.fade_in_s, clipsTotal / 3), Math.max(0.3, Math.min(m.fade_out_s, clipsTotal / 3))) : envelope(t, total, Math.min(m.fade_in_s, total / 3), Math.min(m.fade_out_s, total / 3));
    v.volume = Math.max(0, Math.min(1, m.game_volume * g));
  };
  /** Music follows the timeline: silent before its position, then the chosen song range. */
  const syncMusic = (t: number, force = false) => {
    const a = audio.current;
    if (!a || !m.music) return;
    const off = m.music_offset_s ?? 0;
    const lt = t - off;
    const range = m.music_end_s !== null ? m.music_end_s - m.music_start_s : Infinity;
    const mlen = Math.min(range, (m.scoreboard_on && boards.length ? clipsTotal : total) - off);
    if (lt < 0 || lt >= mlen) {
      if (!a.paused) a.pause();
      a.volume = 0;
      return;
    }
    const mg = envelope(lt, mlen, Math.min(m.music_fade_in_s, mlen / 2), Math.min(m.music_fade_out_s, mlen / 2));
    a.volume = Math.max(0, Math.min(1, m.music_volume * mg));
    const mt = m.music_start_s + lt;
    if (force || Math.abs(a.currentTime - mt) > 0.3) a.currentTime = mt;
    if (playingRef.current && a.paused) a.play().catch(() => {});
  };

  const seekTo = (t: number) => {
    const x = Math.max(0, Math.min(total, t));
    clock.current = { t: x, at: performance.now() };
    setPos(x);
    sync(x, true);
  };
  const play = () => {
    if (!items.length) return;
    const from = pos >= total - 0.05 ? 0 : pos;
    clock.current = { t: from, at: performance.now() };
    sync(from, true);
    video.current?.play().catch(() => {});
    playingRef.current = true;
    syncMusic(from, true);
    setPlaying(true);
  };
  const pause = () => {
    video.current?.pause();
    audio.current?.pause();
    playingRef.current = false;
    setPlaying(false);
  };
  // Drives the preview from one clock so video, music, fades and transitions stay in sync.
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    const tick = () => {
      const t = clock.current.t + (performance.now() - clock.current.at) / 1000;
      if (t >= total) {
        setPos(total);
        pause();
        return;
      }
      setPos(t);
      if (t >= clipsTotal) {
        video.current?.pause();
        syncMusic(t);
      } else sync(t);
      const v = video.current;
      const onImage = byId.get(items[itemAt(items, starts, t)]?.clip_id ?? "")?.category === "image";
      if (t < clipsTotal && !onImage && v?.paused && v.readyState >= 2) v.play().catch(() => {});
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, total, starts, m]);
  // Show the selected clip's first frame when not playing.
  useEffect(() => {
    if (!playing && items.length) sync(Math.min(pos, total), true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items.length, m.items]);

  const jumpTo = (i: number) => {
    setSel(i);
    seekTo(starts[i] ?? 0);
  };

  // Pointer-based reordering (HTML drag & drop is taken by the window's file drop).
  const dropIndex = (x: number) => {
    let to = 0;
    tiles.current.forEach((el, j) => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      if (x > r.left + r.width / 2) to = j + 1;
    });
    return to;
  };
  const endDrag = () => {
    if (drag && !drag.moved) jumpTo(drag.from);
    if (drag?.moved) {
      const to = drag.to > drag.from ? drag.to - 1 : drag.to;
      if (to !== drag.from) {
        move(drag.from, to);
        setSel(to);
      }
    }
    setDrag(null);
  };

  useEffect(() => {
    setMusicDur(null);
    if (!m.music || beatsRaw?.path === m.music) return;
    let live = true;
    setBeatBusy(true);
    api
      .musicBeats(m.music)
      .then((b) => live && setBeatsRaw({ path: m.music!, b }))
      .catch(() => live && setBeatsRaw(null))
      .finally(() => live && setBeatBusy(false));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [m.music]);
  /** Beats in montage time (inside the chosen song range). */
  const beatsFor = (x: Montage) =>
    beatsRaw && beatsRaw.path === x.music
      ? beatsRaw.b
          .filter(([b]) => b >= x.music_start_s && (x.music_end_s === null || b <= x.music_end_s))
          .map(([b, s]) => ({ t: (x.music_offset_s ?? 0) + b - x.music_start_s, s }))
      : [];
  const beats = beatsFor(m);
  const syncToBeats = (x: Montage): Montage => {
    const bs = beatsFor(x);
    if (!bs.length) return x;
    const live = x.items.filter((i) => byId.has(i.clip_id));
    return {
      ...x,
      items: beatSync(live, bs, {
        len: itemLen,
        localOf,
        dur: (it) => {
          const c = byId.get(it.clip_id);
          return c?.category === "image" ? 30 : Math.max(it.out_s, c?.duration_s ?? it.out_s);
        },
      }),
    };
  };
  // The frag movie preset also cuts to the music's beats when a track is loaded.
  const preset = (id: PresetId) =>
    setM((x) => {
      const y = applyPreset(x, id, (it) => byId.get(it.clip_id));
      return id === "hype" && x.music ? syncToBeats(y) : y;
    });
  const setText = (id: string, patch: Partial<TextLayer>) => setM((x) => ({ ...x, texts: x.texts.map((l) => (l.id === id ? { ...l, ...patch } : l)) }));
  const addText = () => {
    const l = { ...titleLayer(t("Your text")), start_s: Math.round(pos * 10) / 10, y: 0.82, size: 0.06 };
    setM((x) => ({ ...x, texts: [...x.texts, l] }));
    setSelText(l.id);
  };
  const addImageLayer = async () => {
    const f = await open({ multiple: false, filters: [{ name: t("Image"), extensions: ["png", "jpg", "jpeg", "webp", "bmp"] }] });
    if (typeof f !== "string") return;
    const l: TextLayer = { ...titleLayer(""), image: f, start_s: Math.round(pos * 10) / 10, dur_s: 4, x: 0.5, y: 0.5, size: 0.3, fade_in_s: 0.5, fade_out_s: 0.5 };
    setM((x) => ({ ...x, texts: [...x.texts, l] }));
    setSelText(l.id);
  };
  const addMedia = async () => {
    const f = await open({ multiple: true, filters: [{ name: t("Video or image"), extensions: ["mp4", "mov", "mkv", "webm", "avi", "png", "jpg", "jpeg", "webp", "bmp"] }] });
    const files = Array.isArray(f) ? f : typeof f === "string" ? [f] : [];
    for (const path of files) {
      try {
        const info = await api.probeMedia(path);
        const x: ExtMedia = { id: `ext-${newId()}`, path, kind: info.kind, name: path.split(/[\\/]/).pop() ?? path, duration_s: info.duration_s };
        const len = Math.round((info.kind === "image" ? 3 : info.duration_s) * 100) / 100;
        setM((mm) => ({
          ...mm,
          media: [...(mm.media ?? []), x],
          items: [...mm.items, { clip_id: x.id, in_s: 0, out_s: len, speed: 1, transition: mm.items.length ? "fade" : "cut", transition_s: 0.4, kill_slowmo: false, kill_times: [] }],
        }));
      } catch (e) {
        setError(errorMessage(e));
      }
    }
  };

  async function exportMontage() {
    pause();
    setError(null);
    setDone(null);
    setExporting(0);
    try {
      // End scenes are recorded (with their entrance animation) one after another.
      const scoreboards: string[] = [];
      if (m.scoreboard_on) {
        for (let i = 0; i < scenes.length; i++) {
          setScenePrep(t("Recording end scene {i}/{n}…", { i: i + 1, n: scenes.length }));
          const blob = await recordScene(scenes[i], m.scoreboard_s);
          const url = await new Promise<string>((res, rej) => {
            const r = new FileReader();
            r.onload = () => res(String(r.result));
            r.onerror = () => rej(r.error);
            r.readAsDataURL(blob);
          });
          scoreboards.push(await api.saveScoreboard(url));
        }
        setScenePrep(null);
      }
      const clip = await api.renderMontage({ ...m, items, scoreboards });
      addClip(clip);
      setDone(clip);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setScenePrep(null);
      setExporting(null);
    }
  }

  const visible = ready.filter((c) => !filter || `${c.pov_name} ${c.map} ${c.category} ${c.weapon}`.toLowerCase().includes(filter.toLowerCase()));

  return (
    <div className="grid min-h-0 flex-1 grid-cols-[260px_minmax(0,1fr)_300px] gap-4">
      {/* Media bin */}
      <div className="flex min-h-0 flex-col rounded-xl border border-line bg-s1">
        <div className="border-b border-line p-3">
          <p className="text-[13px] font-semibold">{t("Media")}</p>
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={t("Filter clips")}
            className="mt-2 h-8 w-full rounded-lg border border-line bg-s2 px-2.5 text-[12px] outline-none focus:border-accent"
          />
        </div>
        <div className="border-b border-line p-2">
          <Button size="sm" icon={ImagePlus} className="w-full" onClick={addMedia}>
            {t("Add video / image")}
          </Button>
        </div>
        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-2">
          {visible.length === 0 && <p className="p-3 text-center text-[12px] text-muted">{t("Generate clips first; they appear here.")}</p>}
          {visible.map((c) => (
            <button key={c.id} onClick={() => add(c)} className="group flex w-full items-center gap-2 rounded-lg border border-line bg-s2 p-1.5 text-left hover:border-accent">
              <span className="relative h-10 w-16 shrink-0 overflow-hidden rounded-md bg-black">
                {c.thumbnail && <img src={convertFileSrc(c.thumbnail)} alt="" className="size-full object-cover" />}
                <span className="tabular absolute right-0.5 bottom-0.5 rounded bg-black/70 px-1 text-[9px] text-white">{formatDuration(c.duration_s)}</span>
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[12px] font-medium">{c.pov_name}</span>
                <span className="block truncate text-[11px] text-muted">
                  {mapName(c.map)} · R{c.round} · {c.category}
                </span>
              </span>
              <Plus className="size-4 shrink-0 text-muted group-hover:text-accent" />
            </button>
          ))}
        </div>
      </div>

      {/* Preview + timeline */}
      <div className="flex min-h-0 flex-col gap-3">
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-black">
        <div className="relative grid min-h-0 flex-1 place-items-center [container-type:size]">
          {/* Stage in the export's aspect ratio, so bars, title and fades sit on the picture like in the export. */}
          <div ref={stage} className="relative [container-type:size]" style={{ aspectRatio: `${m.width} / ${m.height}`, width: `min(100cqw, 100cqh * ${m.width} / ${m.height})` }}>
          <video
            ref={video}
            playsInline
            onClick={() => (playing ? pause() : play())}
            className="size-full object-cover"
            // Approximate the colour grade live; the export uses the exact FFmpeg filters.
            style={{
              filter: `saturate(${m.saturation}) contrast(${m.contrast}) brightness(${1 + m.brightness}) sepia(${Math.max(0, m.temperature) / 250}) hue-rotate(${Math.min(0, m.temperature) / 8}deg)`,
            }}
          />
          {cur >= 0 && byId.get(items[cur].clip_id)?.category === "image" && (
            <img src={convertFileSrc(byId.get(items[cur].clip_id)!.path)} alt="" className="absolute inset-0 size-full bg-black object-contain" />
          )}
          {musicUrl && <audio ref={audio} src={musicUrl} preload="auto" onLoadedMetadata={(e) => setMusicDur(e.currentTarget.duration || null)} />}
          {boardIdx >= 0 && <canvas ref={boardCanvas} width={1920} height={1080} aria-label={t("Final scoreboard")} className="absolute inset-0 size-full object-contain" />}
          <div className="pointer-events-none absolute inset-0" style={{ background: overlay.color, opacity: overlay.a }} />
          {items.length > 0 &&
            (m.texts ?? []).map((l) => {
              const lt = pos - l.start_s;
              if ((!l.image && !l.text.trim()) || lt < 0 || lt > l.dur_s) return null;
              const [fi, fo] = layerFades(l);
              const op = Math.max(0, Math.min(1, fi && lt < fi ? lt / fi : fo && lt > l.dur_s - fo ? (l.dur_s - lt) / fo : 1));
              return (
                <div
                  key={l.id}
                  title={t("Drag to move")}
                  onClick={(e) => e.stopPropagation()}
                  onContextMenu={(e) =>
                    openMenu(e, [
                      { label: t("Edit"), icon: Pencil, run: () => setSelText(l.id) },
                      { label: t("Duplicate"), icon: Copy, run: () => dupText(l.id) },
                      { label: t("Delete"), icon: Trash2, danger: true, hint: "Del", run: () => removeText(l.id) },
                    ])
                  }
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    setSelText(l.id);
                    e.currentTarget.setPointerCapture(e.pointerId);
                  }}
                  onPointerMove={(e) => {
                    if (!e.currentTarget.hasPointerCapture(e.pointerId) || !stage.current) return;
                    const r = stage.current.getBoundingClientRect();
                    const cl = (v: number) => Math.round(Math.max(0, Math.min(1, v)) * 1000) / 1000;
                    setText(l.id, { x: cl((e.clientX - r.left) / r.width), y: cl((e.clientY - r.top) / r.height) });
                  }}
                  className={clsx(
                    "absolute -translate-x-1/2 -translate-y-1/2 cursor-move px-1 text-center leading-none font-bold whitespace-pre [text-shadow:0_0_3px_#000,0_2px_8px_rgba(0,0,0,.8)]",
                    selText === l.id && "outline-1 outline-white/60 outline-dashed",
                  )}
                  style={{ left: `${l.x * 100}%`, top: `${l.y * 100}%`, fontSize: `${l.size * 100}cqh`, color: l.color, opacity: op }}
                >
                  {l.image ? <img src={convertFileSrc(l.image)} alt="" draggable={false} style={{ height: `${l.size * 100}cqh` }} className="max-w-none" /> : l.text}
                </div>
              );
            })}
          {items.length === 0 && (
            <div className="absolute inset-0 grid place-items-center text-center">
              <div>
                <Clapperboard className="mx-auto size-10 text-white/30" />
                <p className="mt-2 text-[13px] text-white/60">{t("Add clips from the media bin to start your montage.")}</p>
              </div>
            </div>
          )}
          {m.letterbox && items.length > 0 && boardIdx < 0 && (
            <>
              <div className="pointer-events-none absolute inset-x-0 top-0 h-[11%] bg-black" />
              <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[11%] bg-black" />
            </>
          )}
          </div>
        </div>
          {items.length > 0 && (
            <div className="shrink-0 border-t border-line/60 bg-s1/60 px-3 pt-2 pb-1.5">
              <SeekBar value={pos} duration={total} onSeek={(t) => (seekTo(t), setSel(itemAt(items, starts, t)))} markers={starts.slice(1)} />
              <div className="flex items-center gap-1 text-white">
                <PlayerButton label={playing ? t("Pause") : t("Play")} onClick={() => (playing ? pause() : play())}>
                  {playing ? <Pause className="size-4.5" fill="currentColor" /> : <Play className="size-4.5" fill="currentColor" />}
                </PlayerButton>
                <PlayerButton label={t("Previous clip")} onClick={() => jumpTo(Math.max(0, cur - (pos - starts[cur] > 1 ? 0 : 1)))}>
                  <ArrowLeft className="size-4" />
                </PlayerButton>
                <PlayerButton label={t("Next clip")} onClick={() => cur + 1 < items.length && jumpTo(cur + 1)}>
                  <ArrowRight className="size-4" />
                </PlayerButton>
                <span className="tabular ml-1 text-[12px] text-white/90">
                  {fmtClock(pos)} / {fmtClock(total)}
                </span>
                <span className="ml-2 truncate text-[11px] text-white/60">
                  {cur >= 0 && `${t("Clip")} ${cur + 1}/${items.length} · ${byId.get(items[cur].clip_id)?.pov_name ?? ""}`}
                </span>
              </div>
            </div>
          )}
        </div>
        <div className="flex items-center gap-2">
          <span className="tabular text-[12px] text-muted">
            {items.length} {t("clips")} · {formatDuration(total)}
          </span>
          <span className="text-[11px] text-faint">{t("Preview approximates transitions; the export renders them exactly.")}</span>
          <span className="flex-1" />
          <IconButton icon={Undo2} label={`${t("Undo")} (Ctrl+Z)`} disabled={!hist.current.past.length} onClick={undo} />
          <IconButton icon={Redo2} label={`${t("Redo")} (Ctrl+Y)`} disabled={!hist.current.future.length} onClick={redo} />
          <Button size="sm" variant="primary" icon={Wand2} disabled={!items.length} onClick={() => preset("hype")}>
            {t("Frag movie preset")}
          </Button>
          <Button size="sm" variant="ghost" icon={X} disabled={!items.length} onClick={() => (pause(), setM(blank()), setSel(null), setPos(0))}>
            {t("Clear")}
          </Button>
        </div>
        {/* Timeline */}
        <div className="min-w-0 rounded-xl border border-line bg-s1 p-3">
          <div className="overflow-x-auto">
          <div
            className={clsx("flex min-h-[92px] items-stretch gap-0", drag?.moved && "cursor-grabbing select-none")}
            onPointerMove={(e) => {
              if (!drag) return;
              const moved = drag.moved || Math.abs(e.clientX - drag.x) > 6;
              setDrag({ ...drag, moved, to: dropIndex(e.clientX) });
            }}
            onPointerUp={endDrag}
            onPointerCancel={() => setDrag(null)}
          >
            {items.map((it, i) => {
              const c = byId.get(it.clip_id)!;
              const w = Math.max(90, Math.min(260, itemLen(it) * 18));
              return (
                <div key={`${it.clip_id}-${i}`} className="relative flex items-stretch">
                  {drag?.moved && drag.to === i && drag.from !== i && drag.from !== i - 1 && <div className="absolute inset-y-0 -left-1 z-10 w-1 rounded bg-accent" />}
                  {drag?.moved && i === items.length - 1 && drag.to === items.length && drag.from !== i && <div className="absolute inset-y-0 -right-1 z-10 w-1 rounded bg-accent" />}
                  {i > 0 && (
                    <button
                      title={t(TRANSITION_LABEL[it.transition])}
                      onClick={() => setSel(i)}
                      className={clsx("mx-1 grid w-7 place-items-center self-center rounded-md border text-[10px]", it.transition === "cut" ? "border-line text-faint" : "border-accent bg-accent-soft text-accent")}
                    >
                      {it.transition === "cut" ? "|" : "⟷"}
                    </button>
                  )}
                  <div
                    ref={(el) => {
                      tiles.current[i] = el;
                    }}
                    onPointerDown={(e) => {
                      if (e.button !== 0) return;
                      e.currentTarget.parentElement?.parentElement?.setPointerCapture(e.pointerId);
                      setDrag({ from: i, to: i, x: e.clientX, moved: false });
                    }}
                    onContextMenu={(e) =>
                      openMenu(e, [
                        { label: t("Edit"), icon: Pencil, run: () => setSel(i) },
                        { label: t("Go to clip"), icon: Play, run: () => (setSel(i), seekTo(starts[i])) },
                        { label: t("Duplicate"), icon: Copy, run: () => setM((x) => ({ ...x, items: [...x.items.slice(0, i + 1), { ...x.items[i] }, ...x.items.slice(i + 1)] })) },
                        { label: t("Delete"), icon: Trash2, danger: true, hint: "Del", run: () => remove(i) },
                      ])
                    }
                    style={{ width: w }}
                    className={clsx(
                      "relative shrink-0 cursor-grab touch-none overflow-hidden rounded-lg border-2 bg-black",
                      sel === i ? "border-accent" : "border-transparent hover:border-line",
                      cur === i && "ring-2 ring-success",
                      drag?.moved && drag.from === i && "opacity-40",
                    )}
                  >
                    <GripVertical className="absolute top-1 left-1 z-[1] size-3.5 text-white/70" />
                    <div className="absolute top-1 right-1 z-[2] flex gap-1">
                      <button
                        type="button"
                        title={t("Trim")}
                        aria-label={t("Trim")}
                        onPointerDown={(e) => e.stopPropagation()}
                        onClick={(e) => {
                          e.stopPropagation();
                          jumpTo(i);
                          document.getElementById("trim-bar")?.scrollIntoView({ behavior: "smooth", block: "center" });
                        }}
                        className="grid size-6 place-items-center rounded-md bg-black/70 text-white hover:bg-accent"
                      >
                        <Scissors className="size-3.5" />
                      </button>
                      <button
                        type="button"
                        title={t("Remove from timeline")}
                        aria-label={t("Remove from timeline")}
                        onPointerDown={(e) => e.stopPropagation()}
                        onClick={(e) => {
                          e.stopPropagation();
                          remove(i);
                        }}
                        className="grid size-6 place-items-center rounded-md bg-black/70 text-white hover:bg-danger"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </div>
                    {c.thumbnail && <img src={convertFileSrc(c.thumbnail)} alt="" draggable={false} className="absolute inset-0 size-full object-cover opacity-80" />}
                    <div className="absolute inset-0 bg-gradient-to-t from-black/85 to-transparent" />
                    <div className="relative flex h-full flex-col justify-end p-1.5 text-white">
                      <p className="truncate text-[11px] font-semibold">{c.pov_name}</p>
                      <p className="tabular text-[10px] text-white/70">
                        {formatDuration(itemLen(it))}
                        {it.speed !== 1 && <span className="ml-1 rounded bg-accent px-1">{it.speed}×</span>}
                        {it.kill_slowmo && <span className="ml-1 rounded bg-warning/80 px-1 text-black">{t("Slow-mo")}</span>}
                      </p>
                    </div>
                  </div>
                </div>
              );
            })}
            {items.length === 0 && <p className="self-center px-2 text-[12px] text-muted">{t("Timeline is empty. Click a clip in the media bin, then drag to reorder.")}</p>}
          </div>
          </div>
          {items.length > 0 && (
            <div className="mt-3 border-t border-line pt-2">
              <Tracks
                total={total}
                starts={starts}
                pos={pos}
                onSeek={(x) => (seekTo(x), setSel(itemAt(items, starts, x)))}
                music={m.music ? { name: m.music.split(/[\\/]/).pop() ?? "", offset: m.music_offset_s ?? 0, start: m.music_start_s, end: m.music_end_s, dur: musicDur } : null}
                onMusic={(p) => set(p)}
                beats={beats}
                marks={marks}
                texts={m.texts ?? []}
                selText={selText}
                onMusicMenu={(e) =>
                  openMenu(e, [
                    { label: t("Edit"), icon: Pencil, run: () => document.getElementById("music-section")?.scrollIntoView({ behavior: "smooth", block: "center" }) },
                    { label: t("Reset music trim"), icon: Undo2, run: () => set({ music_offset_s: 0, music_start_s: 0, music_end_s: null }) },
                    { label: t("Remove music"), icon: Trash2, danger: true, run: () => set({ music: null }) },
                  ])
                }
                onTextMenu={(e, id) =>
                  openMenu(e, [
                    { label: t("Edit"), icon: Pencil, run: () => setSelText(id) },
                    { label: t("Duplicate"), icon: Copy, run: () => dupText(id) },
                    { label: t("Delete"), icon: Trash2, danger: true, hint: "Del", run: () => removeText(id) },
                  ])
                }
                onSelText={setSelText}
                onText={setText}
              />
            </div>
          )}
        </div>
      </div>

      <ContextMenu menu={menu} onClose={() => setMenu(null)} />
      {/* Inspector */}
      <div className="flex min-h-0 flex-col rounded-xl border border-line bg-s1">
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4">
          {selected && selClip ? (
            <Section title={t("Selected clip")} icon={Film}>
              <div className="flex items-center justify-between gap-2">
                <p className="truncate text-[13px] font-semibold">{selClip.pov_name}</p>
                <div className="flex shrink-0 gap-1">
                  <IconButton icon={ArrowLeft} label={t("Move left")} onClick={() => (move(sel!, sel! - 1), setSel(Math.max(0, sel! - 1)))} />
                  <IconButton icon={ArrowRight} label={t("Move right")} onClick={() => (move(sel!, sel! + 1), setSel(Math.min(items.length - 1, sel! + 1)))} />
                  <IconButton icon={Copy} label={t("Duplicate")} onClick={() => setM((x) => ({ ...x, items: [...x.items.slice(0, sel! + 1), { ...selected }, ...x.items.slice(sel! + 1)] }))} />
                  <IconButton icon={Trash2} label={t("Remove from timeline")} onClick={() => remove(sel!)} />
                </div>
              </div>
              <div className="flex flex-wrap gap-1">
                {selClip.tags.slice(0, 4).map((tg) => (
                  <Tag key={tg} tone="neutral">{tagLabel(tg)}</Tag>
                ))}
              </div>
              <TrimBar
                duration={selClip.duration_s}
                value={[selected.in_s, selected.out_s]}
                kills={selClip.kill_times ?? []}
                playhead={cur === sel ? sourceAt(selected, Math.max(0, pos - (starts[sel!] ?? 0)))[0] : null}
                onChange={([a, b], edge) => {
                  setItem(sel!, { in_s: a, out_s: b });
                  // Show the frame at the edge being dragged.
                  const v = video.current;
                  if (v && !playing && cur === sel) v.currentTime = edge === "in" ? a : b;
                }}
                onCommit={() => seekTo(starts[sel!] ?? 0)}
              />
              <div className="flex items-center justify-between text-[11px]">
                <span className="tabular text-muted">
                  {fmtClock(selected.in_s)}.{String(Math.round((selected.in_s % 1) * 10))} – {fmtClock(selected.out_s)}.{String(Math.round((selected.out_s % 1) * 10))} · {formatDuration(itemLen(selected))}
                </span>
                <span className="flex gap-2">
                  <button className="text-accent-text hover:underline" onClick={() => (jumpTo(sel!), play())}>
                    {t("Play selection")}
                  </button>
                  {(selected.in_s > 0 || selected.out_s < selClip.duration_s - 0.01) && (
                    <button className="text-muted hover:text-fg" onClick={() => setItem(sel!, { in_s: 0, out_s: Math.round(selClip.duration_s * 100) / 100 })}>
                      {t("Reset")}
                    </button>
                  )}
                </span>
              </div>
              {(() => {
                const kt = selClip.kill_times ?? [];
                const baked = selClip.tags.includes("slowmo");
                return (
                  <Field label={t("Slow motion on kills")}>
                    <Switch
                      label={t("Slow motion on kills")}
                      checked={!!selected.kill_slowmo}
                      disabled={!kt.length || baked}
                      onChange={(v) => setItem(sel!, { kill_slowmo: v, kill_times: kt })}
                    />
                  </Field>
                );
              })()}
              {(selClip.tags.includes("slowmo") || !(selClip.kill_times ?? []).length) && (
                <p className="text-[11px] text-faint">
                  {selClip.tags.includes("slowmo") ? t("This clip was recorded with kill slow motion already.") : t("Kill moments are known for clips recorded with ClipForge 0.1.3 or newer.")}
                </p>
              )}
              <Field label={t("Speed")}>
                <Select label={t("Speed")} className="w-28" value={String(selected.speed)} onChange={(v) => setItem(sel!, { speed: Number(v) })} options={SPEEDS.map((s) => ({ value: s, label: Number(s) < 1 ? `${s}× ${t("slow-mo")}` : `${s}×` }))} />
              </Field>
              {sel! > 0 && (
                <>
                  <Field label={t("Transition in")}>
                    <Select label={t("Transition in")} className="w-40" value={selected.transition} onChange={(v) => setItem(sel!, { transition: v })} options={TRANSITIONS.map((tr) => ({ value: tr, label: t(TRANSITION_LABEL[tr]) }))} />
                  </Field>
                  {selected.transition !== "cut" && (
                    <Slider label={t("Transition length")} min={0.1} max={2} step={0.05} value={selected.transition_s} fmt={(v) => `${v.toFixed(2)}s`} onChange={(v) => setItem(sel!, { transition_s: v })} />
                  )}
                </>
              )}
            </Section>
          ) : (
            <p className="rounded-lg border border-line bg-s2 p-3 text-[12px] text-muted">{t("Select a clip on the timeline to trim it, change its speed or its transition.")}</p>
          )}

          <Section id="music-section" title={t("Music")} icon={Music}>
            {m.music ? (
              <div className="flex items-center gap-2 rounded-lg border border-line bg-s2 px-2.5 py-2">
                <Music className="size-4 shrink-0 text-accent" />
                <span className="min-w-0 flex-1 truncate text-[12px]">{m.music.split(/[\\/]/).pop()}</span>
                <IconButton icon={X} label={t("Remove music")} onClick={() => set({ music: null })} />
              </div>
            ) : (
              <Button
                size="sm"
                icon={FolderOpen}
                className="w-full"
                onClick={async () => {
                  const f = await open({ multiple: false, filters: [{ name: "Audio", extensions: ["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"] }] });
                  if (typeof f === "string") set({ music: f, game_volume: Math.min(m.game_volume, 0.6) });
                }}
              >
                {t("Add music track")}
              </Button>
            )}
            {m.music && (
              <>
                <Slider label={t("Music volume")} min={0} max={2} step={0.05} value={m.music_volume} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => set({ music_volume: v })} />
                <div>
                  <p className="mb-1 text-[12px] text-muted">{t("Music range (m:ss)")}</p>
                  <div className="flex items-center gap-2">
                    <TimeInput label={t("Music start")} placeholder="0:00" value={m.music_start_s} onChange={(v) => set({ music_start_s: v ?? 0 })} />
                    <span className="text-muted">–</span>
                    <TimeInput label={t("Music end")} placeholder={t("end")} value={m.music_end_s} onChange={(v) => set({ music_end_s: v })} />
                    {m.music_end_s !== null && m.music_end_s > m.music_start_s && <span className="tabular text-[11px] text-muted">{fmtTime(m.music_end_s - m.music_start_s)}</span>}
                  </div>
                  {m.music_end_s !== null && m.music_end_s - m.music_start_s < total && (
                    <p className="mt-1 text-[11px] text-warning">{t("The range is shorter than the montage; music ends early.")}</p>
                  )}
                </div>
                <div className="flex items-center gap-2 text-[12px]">
                  <span className="text-muted">{t("Starts on the timeline at")}</span>
                  <TimeInput label={t("Music position")} placeholder="0:00" value={m.music_offset_s ?? 0} onChange={(v) => set({ music_offset_s: v ?? 0 })} />
                </div>
                <Button size="sm" variant="primary" icon={AudioLines} className="w-full" loading={beatBusy} disabled={!items.length || !beats.length} onClick={() => setM((x) => syncToBeats(x))}>
                  {t("Cut clips to the beat")}
                </Button>
                <p className="text-[11px] text-faint">
                  {beatBusy ? t("Analysing the music…") : beats.length ? t("{n} beats found. Kills and cuts are moved onto the hits.", { n: beats.length }) : t("No beats found in the chosen range.")}
                </p>
                <Slider label={t("Music fade in")} min={0} max={10} step={0.25} value={m.music_fade_in_s} fmt={(v) => `${v}s`} onChange={(v) => set({ music_fade_in_s: v })} />
                <Slider label={t("Music fade out")} min={0} max={10} step={0.25} value={m.music_fade_out_s} fmt={(v) => `${v}s`} onChange={(v) => set({ music_fade_out_s: v })} />
              </>
            )}
            <Slider label={t("Game audio")} min={0} max={2} step={0.05} value={m.game_volume} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => set({ game_volume: v })} />
          </Section>

          <Section title={t("Text")} icon={Type}>
            <Button size="sm" icon={Plus} className="w-full" disabled={!items.length} onClick={addText}>
              {t("Add text at playhead")}
            </Button>
            <Button size="sm" icon={ImagePlus} className="w-full" disabled={!items.length} onClick={addImageLayer}>
              {t("Add image at playhead")}
            </Button>
            {(m.texts ?? []).map((l) => (
              <div key={l.id} className={clsx("rounded-lg border p-2", selText === l.id ? "border-accent" : "border-line")} onClick={() => setSelText(l.id)}>
                <div className="flex items-center gap-1.5">
                  {l.image ? (
                    <span className="flex h-8 min-w-0 flex-1 items-center gap-1.5 truncate text-[12px]">
                      <ImagePlus className="size-3.5 shrink-0 text-muted" /> {l.image.split(/[\/]/).pop()}
                    </span>
                  ) : (
                    <>
                  <input
                    value={l.text}
                    maxLength={200}
                    onChange={(e) => setText(l.id, { text: e.target.value })}
                    className="h-8 min-w-0 flex-1 rounded-lg border border-line bg-s2 px-2.5 text-[12px] outline-none focus:border-accent"
                  />
                  <input type="color" aria-label={t("Color")} value={l.color} onChange={(e) => setText(l.id, { color: e.target.value })} className="h-8 w-8 shrink-0 cursor-pointer rounded border border-line bg-s2" />
                                      </>
                  )}
                  <IconButton icon={Trash2} label={t("Remove text")} onClick={(e) => (e.stopPropagation(), removeText(l.id))} />
                </div>
                {selText === l.id && (
                  <div className="mt-2 space-y-2">
                    <div className="flex items-center gap-2 text-[12px]">
                      <span className="text-muted">{t("From")}</span>
                      <TimeInput label={t("Text start")} placeholder="0:00" value={l.start_s} onChange={(v) => setText(l.id, { start_s: v ?? 0 })} />
                      <span className="text-muted">{t("for")}</span>
                      <TimeInput label={t("Text length")} placeholder="3" value={l.dur_s} onChange={(v) => setText(l.id, { dur_s: Math.max(0.3, v ?? 3) })} />
                    </div>
                    <Slider label={t("Fade in")} min={0} max={5} step={0.1} value={layerFades(l)[0]} fmt={(v) => `${v.toFixed(1)}s`} onChange={(v) => setText(l.id, { fade_in_s: v })} />
                    <Slider label={t("Fade out")} min={0} max={5} step={0.1} value={layerFades(l)[1]} fmt={(v) => `${v.toFixed(1)}s`} onChange={(v) => setText(l.id, { fade_out_s: v })} />
                    <Slider label={t("Size")} min={0.02} max={l.image ? 1 : 0.3} step={0.005} value={l.size} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => setText(l.id, { size: v })} />
                    <Slider label={t("Horizontal position")} min={0} max={1} step={0.01} value={l.x} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => setText(l.id, { x: v })} />
                    <Slider label={t("Vertical position")} min={0} max={1} step={0.01} value={l.y} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => setText(l.id, { y: v })} />
                    <p className="text-[11px] text-faint">{t("Tip: drag the text on the preview to place it.")}</p>
                  </div>
                )}
              </div>
            ))}
          </Section>

          <Section title={t("Style")} icon={Sparkles}>
            <div className="grid gap-1.5">
              {PRESETS.map(([id, label, hint]) => (
                <button
                  key={id}
                  disabled={!items.length}
                  onClick={() => preset(id)}
                  className="rounded-lg border border-line bg-s2 px-2.5 py-2 text-left hover:border-accent disabled:opacity-50"
                >
                  <span className="block text-[12px] font-semibold">{t(label)}</span>
                  <span className="block text-[11px] text-muted">{t(hint)}</span>
                </button>
              ))}
            </div>
            <Field label={t("Color look")}>
              <Select label={t("Color look")} className="w-40" value={m.look} onChange={(look) => set({ look })} options={LOOKS.map(([v, l]) => ({ value: v, label: t(l) }))} />
            </Field>
            <Slider label={t("Temperature")} min={-100} max={100} step={1} value={m.temperature} fmt={(v) => (v > 0 ? `+${v} ${t("warm")}` : v < 0 ? `${v} ${t("cold")}` : "0")} onChange={(v) => set({ temperature: v })} />
            <Slider label={t("Saturation")} min={0} max={2} step={0.01} value={m.saturation} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => set({ saturation: v })} />
            <Slider label={t("Contrast")} min={0.5} max={1.5} step={0.01} value={m.contrast} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => set({ contrast: v })} />
            <Slider label={t("Brightness")} min={-0.3} max={0.3} step={0.01} value={m.brightness} fmt={(v) => `${v > 0 ? "+" : ""}${Math.round(v * 100)}`} onChange={(v) => set({ brightness: v })} />
            {(m.temperature !== 0 || m.saturation !== 1 || m.contrast !== 1 || m.brightness !== 0) && (
              <button className="text-[11px] text-muted hover:text-fg" onClick={() => set({ temperature: 0, saturation: 1, contrast: 1, brightness: 0 })}>
                {t("Reset color")}
              </button>
            )}
            <Field label={t("Slow motion on kills (all clips)")}>
              <Switch
                label={t("Slow motion on kills (all clips)")}
                checked={items.length > 0 && items.every((it) => it.kill_slowmo || !(byId.get(it.clip_id)?.kill_times ?? []).length || byId.get(it.clip_id)?.tags.includes("slowmo"))}
                onChange={(v) =>
                  setM((x) => ({
                    ...x,
                    items: x.items.map((it) => {
                      const c = byId.get(it.clip_id);
                      const kt = c?.kill_times ?? [];
                      return { ...it, kill_times: kt, kill_slowmo: v && kt.length > 0 && !c?.tags.includes("slowmo") };
                    }),
                  }))
                }
              />
            </Field>
            <Field label={t("Slow-motion speed")}>
              <Select label={t("Slow-motion speed")} className="w-24" value={String(m.slowmo_speed ?? 0.5)} onChange={(v) => set({ slowmo_speed: Number(v) })} options={["0.25", "0.5", "0.75"].map((v) => ({ value: v, label: `${v}×` }))} />
            </Field>
            <Field label={t("E-sports ending (scoreboards, result, MVP, top 10)")}>
              <Switch label={t("E-sports ending (scoreboards, result, MVP, top 10)")} checked={!!m.scoreboard_on} onChange={(v) => set({ scoreboard_on: v })} />
            </Field>
            {m.scoreboard_on && (
              <>
                <Slider label={t("Each scene stays")} min={3} max={10} step={0.5} value={m.scoreboard_s} fmt={(v) => `${v}s`} onChange={(v) => set({ scoreboard_s: v })} />
                <p className="text-[11px] text-muted">
                  {matchOrder.length
                    ? t("{n} map(s) in timeline order: {maps}", { n: matchOrder.length, maps: matchOrder.map((id) => mapName(items.map((it) => byId.get(it.clip_id)).find((c) => c?.match_id === id)?.map ?? "")).join(" → ") })
                    : t("Add clips from imported matches to show their scoreboards.")}
                </p>
                {boards[0] && <img src={boards[0]} alt="" className="w-full rounded-md border border-line" />}
              </>
            )}
            <Field label={t("Cinematic bars")}>
              <Switch label={t("Cinematic bars")} checked={m.letterbox} onChange={(letterbox) => set({ letterbox })} />
            </Field>
            {m.letterbox && (
              <Field label={t("Bar style")}>
                <Select
                  label={t("Bar style")}
                  className="w-44"
                  value={m.letterbox_mode === "bars" ? "bars" : "wide"}
                  onChange={(v) => set({ letterbox_mode: v })}
                  options={[
                    { value: "wide", label: t("Wide frame (default)") },
                    { value: "bars", label: t("16:9 with black bars") },
                  ]}
                />
              </Field>
            )}
            <Slider label={t("Fade in")} min={0} max={10} step={0.25} value={m.fade_in_s} fmt={(v) => `${v}s`} onChange={(v) => set({ fade_in_s: v })} />
            <Slider label={t("Fade out")} min={0} max={10} step={0.25} value={m.fade_out_s} fmt={(v) => `${v}s`} onChange={(v) => set({ fade_out_s: v })} />
          </Section>

          <Section title={t("Export")} icon={Square}>
            <div>
              <p className="mb-1 text-[12px] text-muted">{t("File name")}</p>
              <input
                value={m.title}
                maxLength={80}
                onChange={(e) => set({ title: e.target.value })}
                placeholder="Montage"
                className="h-8 w-full rounded-lg border border-line bg-s2 px-2.5 text-[12px] outline-none focus:border-accent"
              />
            </div>
            <div className="grid grid-cols-2 gap-2">
              <Select
                label={t("Resolution")}
                value={`${m.width}x${m.height}`}
                onChange={(v) => {
                  const [w, h] = v.split("x").map(Number);
                  set({ width: w, height: h });
                }}
                options={QUALITIES.map(([v, l]) => ({ value: v, label: l }))}
              />
              <Select label="FPS" value={String(m.fps)} onChange={(v) => set({ fps: Number(v) })} options={FPS_OPTIONS.map((v) => ({ value: v, label: `${v} fps` }))} />
            </div>
          </Section>

          <Section title={t("YouTube")} icon={Sparkles}>
            <YoutubeSuggest items={items} byId={byId} onFileName={(title) => set({ title })} />
          </Section>
        </div>
        <div className="space-y-2 border-t border-line p-4">
          {scenePrep && <p className="text-[12px] text-muted">{scenePrep}</p>}
          {error && <ErrorBanner message={error} />}
          {done && (
            <div className="space-y-2 rounded-lg border border-success/40 bg-success/10 px-3 py-2 text-[12px]">
              <p className="font-medium text-success">{t("Export finished")}</p>
              <p className="truncate text-muted" title={done.path}>
                {done.path}
              </p>
              <Button size="sm" variant="primary" icon={FolderOpen} className="w-full" onClick={() => api.revealClip(done.id).catch((e) => setError(errorMessage(e)))}>
                {t("Go to video")}
              </Button>
            </div>
          )}
          {exporting !== null ? (
            <div className="space-y-2">
              <Progress value={exporting} />
              <div className="flex items-center justify-between text-[12px]">
                <span className="tabular text-muted">{t("Rendering…")} {Math.round(exporting * 100)}%</span>
                <Button size="sm" variant="ghost" onClick={() => api.cancelMontage()}>{t("Cancel")}</Button>
              </div>
            </div>
          ) : (
            <Button variant="primary" size="lg" icon={Clapperboard} className="w-full" disabled={!items.length} onClick={exportMontage}>
              {t("Export montage")} {items.length > 0 && `· ${formatDuration(total)}`}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
