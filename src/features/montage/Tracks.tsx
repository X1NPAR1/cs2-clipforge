import clsx from "clsx";
import { ImageIcon, Music, Skull, Type } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { t } from "../../lib/i18n";
import type { TextLayer } from "../../lib/types";

interface MusicTrack {
  name: string;
  offset: number;
  start: number;
  end: number | null;
  /** Song length (s), once known. */
  dur: number | null;
}

type DragState = { kind: "music-move" | "music-left" | "music-right" | "text-move" | "text-right"; id?: string; x: number; orig: MusicTrack | TextLayer };

/**
 * Time-scaled lanes under the clip strip: clip boundaries, the music block (drag to move,
 * drag edges to trim the song) with its beats, and text layers (drag to move, right edge = length).
 */
export function Tracks({
  total,
  starts,
  pos,
  onSeek,
  music,
  onMusic,
  beats,
  marks,
  texts,
  selText,
  onSelText,
  onText,
  onMusicMenu,
  onTextMenu,
}: {
  total: number;
  starts: number[];
  pos: number;
  onSeek: (t: number) => void;
  music: MusicTrack | null;
  onMusic: (patch: { music_offset_s?: number; music_start_s?: number; music_end_s?: number | null }) => void;
  beats: { t: number; s: number }[];
  marks: { t: number; kind: "kill" | "death" }[];
  texts: TextLayer[];
  selText: string | null;
  onSelText: (id: string) => void;
  onText: (id: string, patch: Partial<TextLayer>) => void;
  onMusicMenu: (e: React.MouseEvent) => void;
  onTextMenu: (e: React.MouseEvent, id: string) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(600);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [zoom, setZoom] = useState(1);
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const [scrubbing, setScrubbing] = useState(false);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setW(el.clientWidth));
    ro.observe(el);
    // Ctrl + wheel zooms around the cursor (non-passive so the page itself does not zoom).
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const z0 = zoomRef.current;
      const z1 = Math.min(40, Math.max(1, z0 * (e.deltaY < 0 ? 1.25 : 0.8)));
      if (z1 === z0) return;
      const x = e.clientX - el.getBoundingClientRect().left;
      const at = (el.scrollLeft + x) / z0;
      setZoom(z1);
      requestAnimationFrame(() => (el.scrollLeft = at * z1 - x));
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      ro.disconnect();
      el.removeEventListener("wheel", wheel);
    };
  }, []);

  const mEnd = music ? (music.end ?? music.dur ?? music.start + total) : 0;
  const mLen = music ? Math.max(0, mEnd - music.start) : 0;
  const span = Math.max(total, music ? music.offset + mLen : 0, ...texts.map((x) => x.start_s + x.dur_s), 5) + 1;
  const pps = (w / span) * zoom;
  // Ruler step that keeps labels ~70 px apart.
  const step = [1, 2, 5, 10, 15, 30, 60].find((v) => v * pps >= 70) ?? 120;
  const seekAt = (clientX: number) => {
    const el = box.current!;
    const x = clientX - el.getBoundingClientRect().left + el.scrollLeft;
    onSeek(Math.max(0, Math.min(total, x / pps)));
  };
  const round = (v: number) => Math.round(v * 100) / 100;

  const move = (e: React.PointerEvent) => {
    if (scrubbing) return seekAt(e.clientX);
    if (!drag) return;
    const d = (e.clientX - drag.x) / pps;
    if (drag.kind.startsWith("music") && music) {
      const o = drag.orig as MusicTrack;
      const oEnd = o.end ?? o.dur ?? o.start + total;
      if (drag.kind === "music-move") onMusic({ music_offset_s: round(Math.max(0, o.offset + d)) });
      if (drag.kind === "music-left") {
        // Trim the song's start; the block's right edge stays put.
        const ns = Math.min(oEnd - 1, o.start + Math.max(d, -o.offset, -o.start));
        onMusic({ music_start_s: round(ns), music_offset_s: round(o.offset + (ns - o.start)) });
      }
      if (drag.kind === "music-right") {
        const ne = Math.max(o.start + 1, Math.min(o.dur ?? Infinity, oEnd + d));
        onMusic({ music_end_s: round(ne) });
      }
    } else if (drag.id) {
      const o = drag.orig as TextLayer;
      if (drag.kind === "text-move") onText(drag.id, { start_s: round(Math.max(0, o.start_s + d)) });
      if (drag.kind === "text-right") onText(drag.id, { dur_s: round(Math.max(0.3, o.dur_s + d)) });
    }
  };
  const grab = (e: React.PointerEvent, s: DragState) => {
    e.stopPropagation();
    box.current?.setPointerCapture(e.pointerId);
    setDrag(s);
  };
  const lane = "relative h-9 rounded-md bg-s2/60";

  return (
    <div
      ref={box}
      title={t("Click to jump · Ctrl + wheel to zoom")}
      className={clsx("relative overflow-x-auto overflow-y-hidden select-none", drag && "cursor-grabbing")}
      onPointerDown={(e) => {
        // Empty space anywhere on the timeline seeks (and scrubs while held).
        if (e.button !== 0) return;
        box.current?.setPointerCapture(e.pointerId);
        setScrubbing(true);
        seekAt(e.clientX);
      }}
      onPointerMove={move}
      onPointerUp={() => (setDrag(null), setScrubbing(false))}
      onPointerCancel={() => (setDrag(null), setScrubbing(false))}
    >
      <div className="relative cursor-pointer" style={{ width: Math.max(w, span * pps) }}>
      {/* Ruler */}
      <div className="relative mb-1 h-4 border-b border-line/60">
        {Array.from({ length: Math.ceil(span / step) + 1 }, (_, i) => (
          <span key={i} className="tabular absolute top-0 h-full border-l border-line/60 pl-1 text-[9px] leading-none text-faint" style={{ left: i * step * pps }}>
            {Math.floor((i * step) / 60)}:{String((i * step) % 60).padStart(2, "0")}
          </span>
        ))}
      </div>
      <div className="space-y-1">
        {/* Clip boundaries */}
        <div className={clsx(lane, "h-3")}>
          <div className="absolute inset-y-0 left-0 rounded-md bg-accent/25" style={{ width: total * pps }} />
          {starts.slice(1).map((s, i) => (
            <div key={i} className="absolute inset-y-0 w-px bg-accent" style={{ left: s * pps }} />
          ))}
        </div>
        {/* Kills (white skulls) and deaths (red skulls) */}
        <div className={clsx(lane, "h-6")}>
          {marks.map((k, i) => (
            <button
              key={i}
              type="button"
              title={`${k.kind === "kill" ? t("Kill") : t("Death")} · ${Math.floor(k.t / 60)}:${(k.t % 60).toFixed(1).padStart(4, "0")}`}
              onPointerDown={(e) => (e.stopPropagation(), onSeek(Math.max(0, k.t - 1)))}
              className="absolute top-1/2 grid size-5 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full bg-black/60 transition hover:scale-125"
              style={{ left: k.t * pps }}
            >
              <Skull className={clsx("size-3.5", k.kind === "kill" ? "text-white" : "text-red-500")} />
            </button>
          ))}
        </div>
        {/* Music */}
        <div className={lane}>
          {music ? (
            <div
              title={t("Drag to move the music; drag its edges to trim")}
              onPointerDown={(e) => e.button === 0 && grab(e, { kind: "music-move", x: e.clientX, orig: music })}
              onContextMenu={onMusicMenu}
              className="absolute inset-y-0.5 cursor-grab overflow-hidden rounded bg-success/25 ring-1 ring-success/60"
              style={{ left: music.offset * pps, width: Math.max(8, mLen * pps) }}
            >
              {beats.map((b, i) => (
                <div key={i} className="absolute bottom-0 w-px bg-success" style={{ left: (b.t - music.offset) * pps, height: `${25 + b.s * 75}%`, opacity: 0.35 + b.s * 0.65 }} />
              ))}
              <span className="pointer-events-none absolute top-0.5 left-3 flex items-center gap-1 truncate text-[10px] text-white/90">
                <Music className="size-3" /> {music.name}
              </span>
              <div onPointerDown={(e) => grab(e, { kind: "music-left", x: e.clientX, orig: music })} className="absolute inset-y-0 left-0 w-2 cursor-ew-resize bg-success/70" />
              <div onPointerDown={(e) => grab(e, { kind: "music-right", x: e.clientX, orig: music })} className="absolute inset-y-0 right-0 w-2 cursor-ew-resize bg-success/70" />
            </div>
          ) : (
            <span className="absolute inset-0 grid place-items-center text-[11px] text-faint">{t("Add a music track to place it on the timeline")}</span>
          )}
        </div>
        {/* Texts */}
        <div className={lane}>
          {texts.map((x) => (
            <div
              key={x.id}
              onContextMenu={(e) => (onSelText(x.id), onTextMenu(e, x.id))}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                onSelText(x.id);
                grab(e, { kind: "text-move", id: x.id, x: e.clientX, orig: x });
              }}
              className={clsx("absolute inset-y-0.5 cursor-grab overflow-hidden rounded bg-warning/25 ring-1", selText === x.id ? "ring-warning" : "ring-warning/40")}
              style={{ left: x.start_s * pps, width: Math.max(10, x.dur_s * pps) }}
            >
              <span className="pointer-events-none absolute top-0.5 left-1.5 flex items-center gap-1 truncate text-[10px] text-white/90">
                {x.image ? <ImageIcon className="size-3" /> : <Type className="size-3" />} {x.image ? x.image.split(/[\/]/).pop() : x.text || "…"}
              </span>
              <div onPointerDown={(e) => grab(e, { kind: "text-right", id: x.id, x: e.clientX, orig: x })} className="absolute inset-y-0 right-0 w-2 cursor-ew-resize bg-warning/70" />
            </div>
          ))}
          {!texts.length && <span className="absolute inset-0 grid place-items-center text-[11px] text-faint">{t("No text layers")}</span>}
        </div>
      </div>
      {/* Playhead */}
      <div className="pointer-events-none absolute top-0 bottom-0 w-0.5 bg-white/80" style={{ left: pos * pps }}>
        <div className="absolute -top-0.5 -left-[5px] size-3 rotate-45 rounded-[2px] bg-white" />
      </div>
      </div>
    </div>
  );
}
