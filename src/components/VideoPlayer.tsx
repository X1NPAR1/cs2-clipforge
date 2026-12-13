import clsx from "clsx";
import { Maximize, Minimize, Pause, Play, RotateCcw, RotateCw, Volume2, VolumeX } from "lucide-react";
import { forwardRef, useEffect, useImperativeHandle, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { t } from "../lib/i18n";

export const fmtClock = (s: number) => {
  if (!Number.isFinite(s) || s < 0) s = 0;
  const m = Math.floor(s / 60);
  const sec = Math.floor(s % 60);
  return `${m}:${String(sec).padStart(2, "0")}`;
};

const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2];

/**
 * Seek bar used by the player and the montage preview: progress, hover time, drag to scrub,
 * optional marked range (trim in/out) and markers (clip boundaries).
 */
export function SeekBar({
  value,
  duration,
  onSeek,
  range,
  markers,
  className,
}: {
  value: number;
  duration: number;
  onSeek: (t: number) => void;
  range?: [number, number];
  markers?: number[];
  className?: string;
}) {
  const bar = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<number | null>(null);
  const [dragging, setDragging] = useState(false);
  const at = (clientX: number) => {
    const r = bar.current!.getBoundingClientRect();
    return Math.min(1, Math.max(0, (clientX - r.left) / r.width)) * duration;
  };
  const pct = (v: number) => (duration > 0 ? Math.min(100, Math.max(0, (v / duration) * 100)) : 0);
  return (
    <div
      ref={bar}
      role="slider"
      tabIndex={0}
      aria-label={t("Seek")}
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={value}
      className={clsx("group relative flex h-4 cursor-pointer touch-none items-center", className)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        onSeek(at(e.clientX));
      }}
      onPointerMove={(e) => {
        setHover(at(e.clientX));
        if (dragging) onSeek(at(e.clientX));
      }}
      onPointerUp={() => setDragging(false)}
      onPointerLeave={() => setHover(null)}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") onSeek(Math.max(0, value - 5));
        if (e.key === "ArrowRight") onSeek(Math.min(duration, value + 5));
      }}
    >
      <div className={clsx("relative w-full rounded-full bg-white/25 transition-[height]", dragging ? "h-1.5" : "h-1 group-hover:h-1.5")}>
        {range && <div className="absolute inset-y-0 bg-white/35" style={{ left: `${pct(range[0])}%`, width: `${pct(range[1]) - pct(range[0])}%` }} />}
        {hover !== null && <div className="absolute inset-y-0 left-0 rounded-full bg-white/30" style={{ width: `${pct(hover)}%` }} />}
        <div className="absolute inset-y-0 left-0 rounded-full bg-accent" style={{ width: `${pct(value)}%` }} />
        {markers?.map((m, i) => (
          <div key={i} className="absolute inset-y-0 w-0.5 bg-black/70" style={{ left: `${pct(m)}%` }} />
        ))}
      </div>
      <div
        className={clsx("absolute size-3.5 -translate-x-1/2 rounded-full bg-accent shadow transition-transform", dragging ? "scale-100" : "scale-0 group-hover:scale-100")}
        style={{ left: `${pct(value)}%` }}
      />
      {hover !== null && (
        <div className="tabular pointer-events-none absolute bottom-5 -translate-x-1/2 rounded bg-black/85 px-1.5 py-0.5 text-[11px] text-white" style={{ left: `${pct(hover)}%` }}>
          {fmtClock(hover)}
        </div>
      )}
    </div>
  );
}

export function PlayerButton({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" title={label} aria-label={label} onClick={onClick} className="grid size-8 place-items-center rounded-md text-white/90 hover:bg-white/15 hover:text-white">
      {children}
    </button>
  );
}

export interface VideoPlayerHandle {
  video: HTMLVideoElement | null;
  seek: (t: number) => void;
}

/**
 * YouTube-style player: seek bar with hover time, current / total time, play, ±5 s, volume,
 * speed and fullscreen. Keys: Space/K play, ←/→ or J/L ±5 s, ,/. frame step, M mute, F fullscreen.
 */
export const VideoPlayer = forwardRef<
  VideoPlayerHandle,
  {
    src: string;
    className?: string;
    videoStyle?: CSSProperties;
    range?: [number, number];
    onTime?: (t: number) => void;
    autoPlay?: boolean;
  }
>(function VideoPlayer({ src, className, videoStyle, range, onTime, autoPlay }, ref) {
  const box = useRef<HTMLDivElement>(null);
  const v = useRef<HTMLVideoElement>(null);
  const [time, setTime] = useState(0);
  const [dur, setDur] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(false);
  const [volume, setVolume] = useState(1);
  const [rate, setRate] = useState(1);
  const [full, setFull] = useState(false);
  const [idle, setIdle] = useState(false);

  const seek = (s: number) => {
    const el = v.current;
    if (!el) return;
    el.currentTime = Math.min(Math.max(0, s), el.duration || s);
    setTime(el.currentTime);
  };
  useImperativeHandle(ref, () => ({ video: v.current, seek }));

  useEffect(() => {
    const on = () => setFull(document.fullscreenElement === box.current);
    document.addEventListener("fullscreenchange", on);
    return () => document.removeEventListener("fullscreenchange", on);
  }, []);
  useEffect(() => {
    if (!playing) return setIdle(false);
    const id = setTimeout(() => setIdle(true), 2200);
    return () => clearTimeout(id);
  }, [playing, time]);

  const toggle = () => {
    const el = v.current;
    if (!el) return;
    if (el.paused) {
      if (range && (el.currentTime >= range[1] - 0.05 || el.currentTime < range[0])) el.currentTime = range[0];
      else if (el.ended) el.currentTime = 0;
      el.play().catch(() => {});
    } else el.pause();
  };
  const fullscreen = () => (document.fullscreenElement ? document.exitFullscreen() : box.current?.requestFullscreen())?.catch(() => {});

  return (
    <div
      ref={box}
      tabIndex={0}
      className={clsx("group/player relative overflow-hidden rounded-lg bg-black outline-none", idle && "cursor-none", className)}
      onMouseMove={() => setIdle(false)}
      onKeyDown={(e) => {
        const k = e.key.toLowerCase();
        const step = 1 / 60;
        if (k === " " || k === "k") toggle();
        else if (k === "arrowleft" || k === "j") seek(time - 5);
        else if (k === "arrowright" || k === "l") seek(time + 5);
        else if (k === ",") (v.current?.pause(), seek(time - step));
        else if (k === ".") (v.current?.pause(), seek(time + step));
        else if (k === "m") setMuted((x) => ((v.current!.muted = !x), !x));
        else if (k === "f") fullscreen();
        else return;
        e.preventDefault();
      }}
    >
      <video
        ref={v}
        src={src}
        autoPlay={autoPlay}
        className="size-full object-contain"
        style={videoStyle}
        onClick={toggle}
        onDoubleClick={fullscreen}
        onLoadedMetadata={(e) => {
          setDur(e.currentTarget.duration);
          if (range) e.currentTarget.currentTime = range[0];
        }}
        onDurationChange={(e) => setDur(e.currentTarget.duration)}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onTimeUpdate={(e) => {
          const ct = e.currentTarget.currentTime;
          setTime(ct);
          onTime?.(ct);
          if (range && ct >= range[1] && !e.currentTarget.paused) e.currentTarget.pause();
        }}
      />
      {!playing && (
        <button type="button" aria-label={t("Play")} onClick={toggle} className="absolute top-1/2 left-1/2 grid size-16 -translate-1/2 place-items-center rounded-full bg-black/55 text-white backdrop-blur hover:bg-accent">
          <Play className="ml-1 size-7" fill="currentColor" />
        </button>
      )}
      <div
        className={clsx(
          "absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/40 to-transparent px-3 pt-8 pb-1.5 transition-opacity",
          playing && idle ? "opacity-0" : "opacity-100",
        )}
      >
        <SeekBar value={time} duration={dur} onSeek={seek} range={range} />
        <div className="flex items-center gap-1 text-white">
          <PlayerButton label={playing ? t("Pause") : t("Play")} onClick={toggle}>
            {playing ? <Pause className="size-4.5" fill="currentColor" /> : <Play className="size-4.5" fill="currentColor" />}
          </PlayerButton>
          <PlayerButton label={t("Back 5 s")} onClick={() => seek(time - 5)}>
            <RotateCcw className="size-4" />
          </PlayerButton>
          <PlayerButton label={t("Forward 5 s")} onClick={() => seek(time + 5)}>
            <RotateCw className="size-4" />
          </PlayerButton>
          <div className="group/vol flex items-center">
            <PlayerButton label={muted ? t("Unmute") : t("Mute")} onClick={() => setMuted((x) => ((v.current!.muted = !x), !x))}>
              {muted || volume === 0 ? <VolumeX className="size-4" /> : <Volume2 className="size-4" />}
            </PlayerButton>
            <input
              type="range"
              aria-label={t("Volume")}
              min={0}
              max={1}
              step={0.02}
              value={muted ? 0 : volume}
              onChange={(e) => {
                const x = Number(e.target.value);
                setVolume(x);
                setMuted(x === 0);
                if (v.current) (v.current.volume = x), (v.current.muted = x === 0);
              }}
              className="w-0 accent-white opacity-0 transition-all group-hover/vol:w-20 group-hover/vol:opacity-100 focus:w-20 focus:opacity-100"
            />
          </div>
          <span className="tabular ml-1 text-[12px] text-white/90">
            {fmtClock(time)} / {fmtClock(dur)}
          </span>
          <span className="flex-1" />
          <select
            aria-label={t("Speed")}
            value={rate}
            onChange={(e) => {
              const x = Number(e.target.value);
              setRate(x);
              if (v.current) v.current.playbackRate = x;
            }}
            className="h-7 cursor-pointer rounded-md bg-transparent px-1 text-[12px] text-white/90 outline-none hover:bg-white/15 [&>option]:bg-neutral-900"
          >
            {SPEEDS.map((s) => (
              <option key={s} value={s}>
                {s === 1 ? t("Normal") : `${s}×`}
              </option>
            ))}
          </select>
          <PlayerButton label={full ? t("Exit full screen") : t("Full screen")} onClick={fullscreen}>
            {full ? <Minimize className="size-4" /> : <Maximize className="size-4" />}
          </PlayerButton>
        </div>
      </div>
    </div>
  );
});
