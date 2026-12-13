import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import {
  ArrowLeft,
  ArrowRight,
  Clapperboard,
  Copy,
  Film,
  FolderOpen,
  Music,
  Pause,
  Play,
  Plus,
  Sparkles,
  Square,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useApp } from "../../app/store";
import { Button, ErrorBanner, IconButton, Progress, Select, Switch, Tag } from "../../components/ui";
import { formatDuration, mapName, tagLabel } from "../../lib/format";
import { t } from "../../lib/i18n";
import { api, errorMessage } from "../../lib/ipc";
import type { Clip, Montage, MontageItem } from "../../lib/types";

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
});

function loadDraft(): Montage {
  try {
    const raw = localStorage.getItem(DRAFT_KEY);
    return raw ? { ...blank(), ...JSON.parse(raw) } : blank();
  } catch {
    return blank();
  }
}

const itemLen = (i: MontageItem) => (i.out_s - i.in_s) / i.speed;
function totalLength(m: Montage): number {
  return m.items.reduce((acc, it, i) => {
    const len = itemLen(it);
    if (i === 0) return len;
    const ov = it.transition === "cut" ? 0 : Math.min(Math.max(it.transition_s, 0.1), 2, Math.min(itemLen(m.items[i - 1]), len) / 2);
    return acc + len - ov;
  }, 0);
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

function Section({ title, icon: Icon, children }: { title: string; icon: typeof Film; children: ReactNode }) {
  return (
    <section className="space-y-2.5">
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

export function MontageEditor() {
  const clips = useApp((s) => s.clips);
  const addClip = useApp((s) => s.addClip);
  const ready = useMemo(() => (clips ?? []).filter((c) => c.status === "completed" && c.category !== "montage"), [clips]);
  const byId = useMemo(() => new Map((clips ?? []).map((c) => [c.id, c])), [clips]);

  const [m, setM] = useState<Montage>(loadDraft);
  const [sel, setSel] = useState<number | null>(null);
  const [filter, setFilter] = useState("");
  const [exporting, setExporting] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<Clip | null>(null);
  const [previewing, setPreviewing] = useState<number | null>(null);
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const video = useRef<HTMLVideoElement>(null);

  // Drop items whose clip was deleted from the library.
  const items = m.items.filter((i) => byId.has(i.clip_id));
  useEffect(() => {
    try {
      localStorage.setItem(DRAFT_KEY, JSON.stringify(m));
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

  const set = (patch: Partial<Montage>) => setM((x) => ({ ...x, ...patch }));
  const setItem = (i: number, patch: Partial<MontageItem>) => setM((x) => ({ ...x, items: x.items.map((it, j) => (j === i ? { ...it, ...patch } : it)) }));
  const add = (c: Clip) => {
    setM((x) => ({
      ...x,
      items: [...x.items, { clip_id: c.id, in_s: 0, out_s: Math.round(c.duration_s * 100) / 100, speed: 1, transition: x.items.length ? "fade" : "cut", transition_s: 0.4 }],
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
  const total = totalLength({ ...m, items });

  // Preview: plays the selected item between its in/out points at its speed, or the whole
  // timeline in sequence (cuts only — transitions are rendered on export).
  const playItem = (i: number) => {
    const it = items[i];
    const c = it && byId.get(it.clip_id);
    const v = video.current;
    if (!it || !c || !v) return setPreviewing(null);
    setSel(i);
    setPreviewing(i);
    const src = convertFileSrc(c.path);
    const start = () => {
      v.currentTime = it.in_s;
      v.playbackRate = it.speed;
      v.play().catch(() => {});
    };
    if (v.src !== src) {
      v.src = src;
      v.onloadedmetadata = start;
    } else start();
  };
  const stop = () => {
    video.current?.pause();
    setPreviewing(null);
  };

  const fragPreset = () =>
    setM((x) => ({
      ...x,
      look: "cinematic",
      letterbox: true,
      fade_in_s: 1,
      fade_out_s: 2,
      music_volume: x.music ? 0.9 : x.music_volume,
      game_volume: x.music ? 0.55 : 1,
      items: x.items.map((it, i) => ({ ...it, transition: i === 0 ? "cut" : ["fadeblack", "zoomin", "fadewhite", "smoothleft"][i % 4], transition_s: i % 4 === 2 ? 0.25 : 0.5 })),
    }));

  async function exportMontage() {
    setError(null);
    setDone(null);
    setExporting(0);
    try {
      const clip = await api.renderMontage({ ...m, items });
      addClip(clip);
      setDone(clip);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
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
        <div className="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-line bg-black">
          <video
            ref={video}
            className="size-full object-contain"
            // Approximate the colour grade live; the export uses the exact FFmpeg filters.
            style={{
              filter: `saturate(${m.saturation}) contrast(${m.contrast}) brightness(${1 + m.brightness}) sepia(${Math.max(0, m.temperature) / 250}) hue-rotate(${Math.min(0, m.temperature) / 8}deg)`,
            }}
            onTimeUpdate={(e) => {
              if (previewing === null) return;
              const it = items[previewing];
              if (it && e.currentTarget.currentTime >= it.out_s) {
                if (previewing + 1 < items.length && sel === previewing) playItem(previewing + 1);
                else stop();
              }
            }}
          />
          {items.length === 0 && (
            <div className="absolute inset-0 grid place-items-center text-center">
              <div>
                <Clapperboard className="mx-auto size-10 text-white/30" />
                <p className="mt-2 text-[13px] text-white/60">{t("Add clips from the media bin to start your montage.")}</p>
              </div>
            </div>
          )}
          {m.letterbox && items.length > 0 && (
            <>
              <div className="pointer-events-none absolute inset-x-0 top-0 h-[11%] bg-black" />
              <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[11%] bg-black" />
            </>
          )}
        </div>
        <div className="flex items-center gap-2">
          <Button size="sm" icon={previewing !== null ? Pause : Play} disabled={!items.length} onClick={() => (previewing !== null ? stop() : playItem(sel ?? 0))}>
            {previewing !== null ? t("Stop") : t("Preview")}
          </Button>
          <span className="tabular text-[12px] text-muted">
            {items.length} {t("clips")} · {formatDuration(total)}
          </span>
          <span className="flex-1" />
          <Button size="sm" variant="ghost" icon={Wand2} disabled={!items.length} onClick={fragPreset}>
            {t("Frag movie preset")}
          </Button>
          <Button size="sm" variant="ghost" icon={X} disabled={!items.length} onClick={() => (setM(blank()), setSel(null))}>
            {t("Clear")}
          </Button>
        </div>
        {/* Timeline */}
        <div className="overflow-x-auto rounded-xl border border-line bg-s1 p-3">
          <div className="flex min-h-[92px] items-stretch gap-0">
            {items.map((it, i) => {
              const c = byId.get(it.clip_id)!;
              const w = Math.max(90, Math.min(260, itemLen(it) * 18));
              return (
                <div key={`${it.clip_id}-${i}`} className="flex items-stretch">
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
                    draggable
                    onDragStart={() => setDragFrom(i)}
                    onDragOver={(e) => e.preventDefault()}
                    onDrop={() => (dragFrom !== null && move(dragFrom, i), setDragFrom(null), setSel(i))}
                    onClick={() => setSel(i)}
                    style={{ width: w }}
                    className={clsx(
                      "relative shrink-0 cursor-pointer overflow-hidden rounded-lg border-2 bg-black",
                      sel === i ? "border-accent" : "border-transparent hover:border-line",
                      previewing === i && "ring-2 ring-success",
                    )}
                  >
                    {c.thumbnail && <img src={convertFileSrc(c.thumbnail)} alt="" draggable={false} className="absolute inset-0 size-full object-cover opacity-80" />}
                    <div className="absolute inset-0 bg-gradient-to-t from-black/85 to-transparent" />
                    <div className="relative flex h-full flex-col justify-end p-1.5 text-white">
                      <p className="truncate text-[11px] font-semibold">{c.pov_name}</p>
                      <p className="tabular text-[10px] text-white/70">
                        {formatDuration(itemLen(it))}
                        {it.speed !== 1 && <span className="ml-1 rounded bg-accent px-1">{it.speed}×</span>}
                      </p>
                    </div>
                  </div>
                </div>
              );
            })}
            {items.length === 0 && <p className="self-center px-2 text-[12px] text-muted">{t("Timeline is empty. Click a clip in the media bin, then drag to reorder.")}</p>}
          </div>
        </div>
      </div>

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
                  <IconButton icon={Trash2} label={t("Remove")} onClick={() => (setM((x) => ({ ...x, items: x.items.filter((_, j) => j !== sel) })), setSel(null))} />
                </div>
              </div>
              <div className="flex flex-wrap gap-1">
                {selClip.tags.slice(0, 4).map((tg) => (
                  <Tag key={tg} tone="neutral">{tagLabel(tg)}</Tag>
                ))}
              </div>
              <Slider label={t("In")} min={0} max={selClip.duration_s} step={0.05} value={selected.in_s} fmt={(v) => `${v.toFixed(2)}s`} onChange={(v) => setItem(sel!, { in_s: Math.min(v, selected.out_s - 0.5) })} />
              <Slider label={t("Out")} min={0} max={selClip.duration_s} step={0.05} value={selected.out_s} fmt={(v) => `${v.toFixed(2)}s`} onChange={(v) => setItem(sel!, { out_s: Math.max(v, selected.in_s + 0.5) })} />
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

          <Section title={t("Music")} icon={Music}>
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
                <Slider label={t("Music fade in")} min={0} max={10} step={0.25} value={m.music_fade_in_s} fmt={(v) => `${v}s`} onChange={(v) => set({ music_fade_in_s: v })} />
                <Slider label={t("Music fade out")} min={0} max={10} step={0.25} value={m.music_fade_out_s} fmt={(v) => `${v}s`} onChange={(v) => set({ music_fade_out_s: v })} />
              </>
            )}
            <Slider label={t("Game audio")} min={0} max={2} step={0.05} value={m.game_volume} fmt={(v) => `${Math.round(v * 100)}%`} onChange={(v) => set({ game_volume: v })} />
          </Section>

          <Section title={t("Style")} icon={Sparkles}>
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
            <Field label={t("Cinematic bars")}>
              <Switch label={t("Cinematic bars")} checked={m.letterbox} onChange={(letterbox) => set({ letterbox })} />
            </Field>
            <Slider label={t("Fade in")} min={0} max={5} step={0.25} value={m.fade_in_s} fmt={(v) => `${v}s`} onChange={(v) => set({ fade_in_s: v })} />
            <Slider label={t("Fade out")} min={0} max={5} step={0.25} value={m.fade_out_s} fmt={(v) => `${v}s`} onChange={(v) => set({ fade_out_s: v })} />
            <div>
              <p className="mb-1 text-[12px] text-muted">{t("Title card")}</p>
              <input
                value={m.intro_text}
                maxLength={80}
                onChange={(e) => set({ intro_text: e.target.value })}
                placeholder={t("e.g. fame — Mirage highlights")}
                className="h-8 w-full rounded-lg border border-line bg-s2 px-2.5 text-[12px] outline-none focus:border-accent"
              />
            </div>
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
        </div>
        <div className="space-y-2 border-t border-line p-4">
          {error && <ErrorBanner message={error} />}
          {done && (
            <div className="flex items-center justify-between gap-2 rounded-lg border border-success/40 bg-success/10 px-3 py-2 text-[12px]">
              <span className="truncate">{t("Saved to Clip Library")}</span>
              <Button size="sm" icon={FolderOpen} onClick={() => api.revealClip(done.id)}>{t("Show in folder")}</Button>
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
