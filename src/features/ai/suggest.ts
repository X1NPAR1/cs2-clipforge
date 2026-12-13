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
  /** How many clips of each highlight kind (3K, 4K, ACE, clutch …), most first. */
  counts?: { name: string; n: number }[];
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
    counts: count(clips.map((c) => c.category)).map((name) => ({ name, n: clips.filter((c) => c.category === name).length })),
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

/** Offline fallback when no AI key is set or every model failed: a structured, YouTube-ready text. */
export function templateSuggestion(f: MontageFacts, language: "en" | "tr"): { title: string; description: string } {
  const tr = language === "tr";
  const who = f.players[0] ?? "CS2";
  const mapsList = f.maps.map((m) => m.map);
  const maps = mapsList.join(" · ");
  const vs = f.maps.find((m) => m.teamA && m.teamB);
  const matchup = vs ? `${vs.teamA} vs ${vs.teamB}` : "";
  // The map where the player shone the most drives the headline.
  const best = [...f.maps].filter((m) => m.player).sort((a, b) => (b.player!.rating - a.player!.rating) || (b.player!.kills - a.player!.kills))[0];
  const big = (f.counts ?? []).find((c) => /^(ACE|5K|4K)$/i.test(c.name));
  let hook: string;
  if (best?.player) {
    const p = best.player;
    const stat = `${p.kills}-${p.deaths} ${best.map}${p.rating ? ` (${p.rating.toFixed(2)} Rating)` : ""}`;
    hook = tr ? `${who.toUpperCase()} ŞOV YAPTI! ${stat}` : `${who.toUpperCase()} WENT OFF! ${stat}`;
  } else if (big) {
    hook = tr ? `${who.toUpperCase()} ${big.name.toUpperCase()} ATTI!` : `${who.toUpperCase()} ${big.name.toUpperCase()}!`;
  } else {
    hook = tr ? `${who} – En İyi Anlar` : `${who} – Best Moments`;
  }
  const tail = matchup ? `${matchup} CS2 Highlights` : `${maps} | CS2 Highlights`;
  let title = `${hook} | ${tail}`;
  if (title.length > 100) title = `${hook} | CS2 Highlights`;

  const kills = f.kills ? (tr ? `${f.kills} kill` : `${f.kills} kills`) : "";
  const intro = tr
    ? `${who}${matchup ? `, ${matchup} karşılaşmasında` : ""} sahneyi tek başına kapattı! ${maps} ${mapsList.length > 1 ? "haritalarından" : "haritasından"} en iyi anlarını ${f.clips} klipte${kills ? ` ve ${kills} ile` : ""} tek montajda topladım.`
    : `${who} took over${matchup ? ` in ${matchup}` : ""}! The best moments from ${maps}, packed into ${f.clips} clips${kills ? ` and ${kills}` : ""}.`;
  const mapLines = f.maps.map((m) => {
    const score = m.teamA && m.teamB ? `${m.teamA} ${m.scoreA}–${m.scoreB} ${m.teamB}` : `${m.scoreA}–${m.scoreB}`;
    const p = m.player;
    const stat = p ? ` — ${p.name}: ${p.kills}/${p.deaths} K/D, ${tr ? "%" : ""}${p.hs}${tr ? "" : "%"} HS${p.rating ? `, ${p.rating.toFixed(2)} rating` : ""}` : "";
    return `• ${m.map}: ${score}${stat}`;
  });
  const highlights = [
    ...(f.counts ?? []).filter((c) => /^(ACE|[2-5]K)$/i.test(c.name) || /clutch/i.test(c.name)).slice(0, 4).map((c) => `${c.n}× ${c.name}`),
    ...f.weapons.slice(0, 3),
  ];
  const event = f.maps.find((m) => m.event)?.event;
  const date = f.maps.find((m) => m.date)?.date?.slice(0, 10);
  const tags = [
    `#${who.replace(/\W/g, "")}`,
    "#CS2",
    "#CounterStrike2",
    ...(vs ? [vs.teamA, vs.teamB].map((x) => `#${x.replace(/\W/g, "")}`) : []),
    ...mapsList.map((m) => `#${m.replace(/\W/g, "")}`),
    "#CS2Highlights",
    tr ? "#Montaj" : "#FragMovie",
  ].filter((x, i, a) => x.length > 1 && a.indexOf(x) === i);
  const L = tr
    ? { maps: "🗺️ Haritalar ve skorlar", hi: "🔥 Öne çıkanlar", ev: "🏆 Etkinlik", date: "📅 Tarih", cta: "👍 Beğenmeyi ve abone olmayı unutma, sıradaki montajda görüşürüz!" }
    : { maps: "🗺️ Maps & scores", hi: "🔥 Highlights", ev: "🏆 Event", date: "📅 Date", cta: "👍 Like and subscribe for more CS2 highlights!" };
  const description = [
    intro,
    "",
    L.maps,
    ...mapLines,
    ...(highlights.length ? ["", `${L.hi}: ${highlights.join(" · ")}`] : []),
    ...(event ? [`${L.ev}: ${event}`] : []),
    ...(date ? [`${L.date}: ${date}`] : []),
    "",
    L.cta,
    "",
    tags.join(" "),
  ].join("\n");
  return { title: title.slice(0, 100), description };
}

export function defaultFooter(language: "en" | "tr"): string {
  return language === "tr"
    ? `🎬 Bu montaj CS2 ClipForge ile hazırlandı — tamamen ücretsiz ve açık kaynak: ${APP_RELEASES}`
    : `🎬 Made with CS2 ClipForge — completely free and open source: ${APP_RELEASES}`;
}
