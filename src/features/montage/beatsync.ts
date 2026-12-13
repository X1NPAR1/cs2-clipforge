import type { MontageItem } from "../../lib/types";

export interface Beat {
  /** Montage time (s). */
  t: number;
  /** 0…1 */
  s: number;
}

interface Helpers {
  /** Output length of an item. */
  len: (it: MontageItem) => number;
  /** Output time of source second `k` inside the item. */
  localOf: (it: MontageItem, k: number) => number;
  /** Longest usable source length of the item's file. */
  dur: (it: MontageItem) => number;
}

/** Monotone search for x in [lo, hi] with f(x) ≈ target. */
function solve(f: (x: number) => number, target: number, lo: number, hi: number, increasing: boolean): number {
  for (let k = 0; k < 40; k++) {
    const mid = (lo + hi) / 2;
    const below = f(mid) < target;
    if (below === increasing) lo = mid;
    else hi = mid;
  }
  return (lo + hi) / 2;
}

function nearest(beats: Beat[], target: number, lo: number, hi: number): Beat | null {
  let best: Beat | null = null;
  let score = Infinity;
  for (const b of beats) {
    if (b.t < lo || b.t > hi) continue;
    // Prefer close beats, but a stronger hit may win over a slightly closer weak one.
    const sc = Math.abs(b.t - target) - 0.25 * b.s;
    if (sc < score) {
      score = sc;
      best = b;
    }
  }
  return best;
}

/**
 * Frag-movie cutting: every clip is trimmed so its first kill lands on a beat and the cut to the
 * next clip lands on a strong hit. Cuts are hard (no overlap) so the sync stays exact.
 */
export function beatSync(items: MontageItem[], beats: Beat[], h: Helpers): MontageItem[] {
  if (!beats.length) return items;
  const strong = beats.filter((b) => b.s >= 0.45);
  const out: MontageItem[] = [];
  let t0 = 0;
  for (const src of items) {
    let it: MontageItem = { ...src, transition: "cut", transition_s: 0.3 };
    const D = h.dur(it);
    const kills = (it.kill_times ?? []).filter((k) => k > it.in_s + 0.1 && k < it.out_s);
    if (kills.length) {
      const k = kills[0];
      const latest = h.localOf({ ...it, in_s: 0 }, k);
      const b = nearest(beats, t0 + h.localOf(it, k), t0 + 0.35, t0 + latest);
      if (b) {
        const inS = solve((x) => h.localOf({ ...it, in_s: x }, k), b.t - t0, 0, Math.max(0, k - 0.2), false);
        it = { ...it, in_s: Math.round(Math.max(0, inS) * 1000) / 1000 };
      }
    }
    const L = h.len(it);
    const lastKill = kills.length ? h.localOf(it, kills[kills.length - 1]) : 0;
    const maxL = h.len({ ...it, out_s: D });
    const lo = t0 + Math.max(lastKill + 0.45, 1.2);
    const hi = t0 + Math.min(maxL, L + 2.5);
    const b2 = nearest(strong.length ? strong : beats, t0 + L, lo, hi) ?? nearest(beats, t0 + L, lo, hi);
    if (b2) {
      const outS = solve((x) => h.len({ ...it, out_s: x }), b2.t - t0, it.in_s + 0.5, D, true);
      it = { ...it, out_s: Math.round(Math.min(D, outS) * 1000) / 1000 };
    }
    out.push(it);
    t0 += h.len(it);
  }
  return out;
}
