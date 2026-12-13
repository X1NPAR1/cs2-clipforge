import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import clsx from "clsx";
import { useEffect, useState } from "react";
import { mapName } from "../../lib/format";

/**
 * Map tile. Valve artwork is not shipped (licensing): the image is read at runtime from the
 * user's own CS2 install (see `mapimg.rs`). Without CS2 the tile falls back to a deterministic
 * gradient with the map's name.
 */
const cache = new Map<string, Promise<string | null>>();
export function mapImage(map: string): Promise<string | null> {
  let p = cache.get(map);
  if (!p) {
    p = invoke<string | null>("map_image", { map })
      .then((path) => (path ? convertFileSrc(path) : null))
      .catch(() => null);
    cache.set(map, p);
  }
  return p;
}

const HUES: Record<string, number> = {
  mirage: 32,
  inferno: 12,
  nuke: 200,
  ancient: 140,
  anubis: 45,
  dust2: 40,
  vertigo: 190,
  overpass: 160,
  train: 220,
  cache: 95,
  office: 230,
  italy: 20,
};

export function MapTile({ map, className }: { map: string; className?: string }) {
  const name = mapName(map);
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    mapImage(map).then((s) => live && setSrc(s));
    return () => {
      live = false;
    };
  }, [map]);
  const hue = HUES[name.toLowerCase()] ?? [...name].reduce((a, c) => a + c.charCodeAt(0), 0) % 360;
  return (
    <div
      aria-hidden
      className={clsx("relative shrink-0 overflow-hidden rounded-lg border border-line", className)}
      style={{ background: `linear-gradient(135deg, hsl(${hue} 45% 32%), hsl(${(hue + 40) % 360} 30% 12%))` }}
    >
      {src && <img src={src} alt="" draggable={false} className="absolute inset-0 size-full object-cover" onError={() => setSrc(null)} />}
      <div className="absolute inset-0 bg-gradient-to-t from-black/75 via-black/10 to-transparent" />
      <span className="absolute inset-x-0 bottom-1 truncate px-1.5 text-[11px] font-extrabold tracking-wide text-white uppercase italic drop-shadow">{name}</span>
    </div>
  );
}
