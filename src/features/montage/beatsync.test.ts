import { describe, expect, it } from "vitest";
import type { MontageItem } from "../../lib/types";
import { beatSync } from "./beatsync";

const item = (in_s: number, out_s: number, kills: number[]): MontageItem => ({ clip_id: "c", in_s, out_s, speed: 1, transition: "fade", transition_s: 0.4, kill_slowmo: false, kill_times: kills });
const h = { len: (it: MontageItem) => it.out_s - it.in_s, localOf: (it: MontageItem, k: number) => Math.max(0, k - it.in_s), dur: () => 20 };

describe("beatSync", () => {
  it("puts first kills on beats and cuts on strong beats", () => {
    // 120 BPM, every 4th beat strong.
    const beats = Array.from({ length: 80 }, (_, i) => ({ t: i * 0.5 + 0.13, s: i % 4 === 0 ? 1 : 0.3 }));
    const out = beatSync([item(0, 9, [5.2]), item(0, 8, [3.9, 4.6])], beats, h);
    let t0 = 0;
    for (const it of out) {
      expect(it.transition).toBe("cut");
      const kt = t0 + h.localOf(it, it.kill_times![0]);
      expect(beats.some((b) => Math.abs(b.t - kt) < 0.01)).toBe(true);
      t0 += h.len(it);
      expect(beats.some((b) => b.s === 1 && Math.abs(b.t - t0) < 0.01)).toBe(true);
    }
  });
});
