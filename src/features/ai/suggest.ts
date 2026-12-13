import { mapName } from "../../lib/format";
import { api } from "../../lib/ipc";
import type { Clip, MatchDetail, MontageItem, PlayerStats } from "../../lib/types";

export const APP_RELEASES = "https://github.com/X1NPAR1/cs2-clipforge/releases/latest";

/** Everything the montage is about, in timeline order. */
export interface MontageFacts {
  players: string[];
  maps: { map: string; teamA: string; teamB: string; scoreA: number; scoreB: number; event: string; date: string | null; player?: { name: string; kills: number; deaths: number; hs: number; rating: number } }[];
  clips: number;
  kills: number;
  categories: string[];
  weapons: string[];
}

export async function gatherFacts(items: MontageItem[], byId: Map<string, Clip>): Promise<MontageFacts> {
  const clips = items.map((it) => byId.get(it.clip_id)).filter((c): c is Clip => !!c);
  const count = (xs: string[]) => [...new Set(xs)].sort((a, b) => xs.filter((x) => x === b).length - xs.filter((x) => x === a).length);
  const players = count(clips.filter((c) => c.pov === "user").map((c) => c.pov_name));
  const matchIds = [...new Set(clips.map((c) => c.match_id))];
  const maps: MontageFacts["maps"] = [];
  for (const id of matchIds) {
    let d: MatchDetail | null = null;
    let stats: PlayerStats[] = [];
    try {
      [d, stats] = await Promise.all([api.getMatch(id), api.matchStats(id)]);
    } catch {
      /* removed match: fall back to the clip's map */
    }
    const p = stats.find((s) => s.name === players[0]);
    const map = d?.map ?? clips.find((c) => c.match_id === id)!.map;
    maps.push({
      map: mapName(map),
      teamA: d?.team_a ?? "",
      teamB: d?.team_b ?? "",
      scoreA: d?.score_ct ?? 0,
      scoreB: d?.score_t ?? 0,
      event: d?.server_name ?? "",
      date: d?.demo_date ?? null,
      player: p && { name: p.name, kills: p.kills, deaths: p.deaths, hs: Math.round(p.hs_pct), rating: Math.round(p.rating * 100) / 100 },
    });
  }
  return {
    players,
    maps,
    clips: clips.length,
    kills: clips.reduce((n, c) => n + (c.kill_times?.length ?? 0), 0),
    categories: count(clips.map((c) => c.category)).slice(0, 6),
    weapons: count(clips.map((c) => c.weapon).filter(Boolean)).slice(0, 6),
  };
}

export function buildPrompt(f: MontageFacts, language: "en" | "tr"): string {
  return [
    `Language: ${language === "tr" ? "Turkish" : "English"}`,
    `Featured player(s): ${f.players.join(", ") || "unknown"}`,
    `Clips: ${f.clips}${f.kills ? `, kills shown: ${f.kills}` : ""}`,
    `Highlights: ${f.categories.join(", ")}`,
    f.weapons.length ? `Main weapons: ${f.weapons.join(", ")}` : "",
    "Maps in montage order:",
    ...f.maps.map(
      (m, i) =>
        `${i + 1}. ${m.map}: ${m.teamA || "Team A"} ${m.scoreA}-${m.scoreB} ${m.teamB || "Team B"}` +
        (m.event ? ` | server/event: ${m.event}` : "") +
        (m.date ? ` | date: ${m.date.slice(0, 10)}` : "") +
        (m.player ? ` | ${m.player.name}: ${m.player.kills}K/${m.player.deaths}D, ${m.player.hs}% HS, rating ${m.player.rating}` : ""),
    ),
  ]
    .filter(Boolean)
    .join("\n");
}

/** Offline fallback when no AI key is set or every model failed. */
export function templateSuggestion(f: MontageFacts, language: "en" | "tr"): { title: string; description: string } {
  const who = f.players[0] ?? "CS2";
  const teamOf = (m: MontageFacts["maps"][number]) => m.teamA && m.teamB;
  const vs = f.maps.find(teamOf);
  const maps = f.maps.map((m) => m.map).join(" & ");
  const tr = language === "tr";
  const title = vs
    ? `${who} vs ${vs.teamB.toLowerCase().includes(who.toLowerCase()) ? vs.teamA : `${vs.teamA} / ${vs.teamB}`} — ${maps} ${tr ? "Killleri" : "Highlights"} | CS2`
    : `${who} — ${maps} ${tr ? "Kill Montajı" : "Frag Movie"} | CS2`;
  const lines = f.maps.map((m) => `• ${m.map}: ${m.teamA} ${m.scoreA}–${m.scoreB} ${m.teamB}`.trim());
  const tags = ["#CS2", "#CounterStrike2", `#${who.replace(/\W/g, "")}`, ...f.maps.map((m) => `#${m.map.replace(/\W/g, "")}`), tr ? "#Montaj" : "#FragMovie", "#Highlights"];
  const description = tr
    ? `${who} oyuncusunun ${maps} maçlarındaki en iyi anları: ${f.clips} klip${f.kills ? `, ${f.kills} kill` : ""}.\n\nHaritalar:\n${lines.join("\n")}\n\n${tags.join(" ")}`
    : `The best moments of ${who} on ${maps}: ${f.clips} clips${f.kills ? `, ${f.kills} kills` : ""}.\n\nMaps:\n${lines.join("\n")}\n\n${tags.join(" ")}`;
  return { title: title.slice(0, 100), description };
}

export function defaultFooter(language: "en" | "tr"): string {
  return language === "tr"
    ? `🎬 Bu montaj CS2 ClipForge ile hazırlandı — tamamen ücretsiz ve açık kaynak: ${APP_RELEASES}`
    : `🎬 Made with CS2 ClipForge — completely free and open source: ${APP_RELEASES}`;
}
