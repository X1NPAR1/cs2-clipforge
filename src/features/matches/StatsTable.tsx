import clsx from "clsx";
import { ArrowDown, ExternalLink } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Spinner } from "../../components/ui";
import { t } from "../../lib/i18n";
import { api, errorMessage } from "../../lib/ipc";
import type { MatchDetail, PlayerStats, SteamId } from "../../lib/types";

type Col = { key: string; label: string; hint: string; get: (s: PlayerStats) => number; fmt?: (v: number) => string; good?: number; bad?: number };

const pct = (v: number) => `${Math.round(v)}%`;
const dec = (d: number) => (v: number) => v.toFixed(d);

const COLS: Record<string, Col> = {
  rating: { key: "rating", label: "Rating", hint: "HLTV Rating 1.0", get: (s) => s.rating, fmt: dec(2), good: 1.1, bad: 0.9 },
  k: { key: "k", label: "K", hint: "Kills", get: (s) => s.kills },
  d: { key: "d", label: "D", hint: "Deaths", get: (s) => -s.deaths, fmt: (v) => String(-v) },
  a: { key: "a", label: "A", hint: "Assists", get: (s) => s.assists },
  kd: { key: "kd", label: "K/D", hint: "Kills per death", get: (s) => s.kd, fmt: dec(2), good: 1.1, bad: 0.9 },
  adr: { key: "adr", label: "ADR", hint: "Average damage per round", get: (s) => s.adr, fmt: dec(1), good: 85, bad: 65 },
  kast: { key: "kast", label: "KAST", hint: "Rounds with a kill, assist, survival or trade", get: (s) => s.kast, fmt: pct, good: 75, bad: 65 },
  hs: { key: "hs", label: "HS%", hint: "Headshot kills", get: (s) => s.hs_pct, fmt: pct, good: 55, bad: 35 },
  kpr: { key: "kpr", label: "KPR", hint: "Kills per round", get: (s) => s.kpr, fmt: dec(2) },
  awp: { key: "awp", label: "AWP", hint: "AWP kills", get: (s) => s.awp_kills },
  wb: { key: "wb", label: "WB", hint: "Wallbang kills", get: (s) => s.wallbang_kills },
  ud: { key: "ud", label: "UD", hint: "Utility damage", get: (s) => s.utility_damage },
  ef: { key: "ef", label: "EF", hint: "Enemies flashed (≥ 0.7 s)", get: (s) => s.enemies_flashed },
  fa: { key: "fa", label: "FA", hint: "Flash assists", get: (s) => s.flash_assists },
  fd: { key: "fd", label: "Blind s", hint: "Total enemy blind time", get: (s) => s.flash_duration_s, fmt: dec(1) },
  ek: { key: "ek", label: "EK", hint: "Entry kills (first kill of the round)", get: (s) => s.entry_kills },
  ed: { key: "ed", label: "ED", hint: "Entry deaths", get: (s) => -s.entry_deaths, fmt: (v) => String(-v) },
  tk: { key: "tk", label: "Trades", hint: "Trade kills (5 s window)", get: (s) => s.trade_kills },
  k2: { key: "k2", label: "2K", hint: "Rounds with 2 kills", get: (s) => s.multi[1] },
  k3: { key: "k3", label: "3K", hint: "Rounds with 3 kills", get: (s) => s.multi[2] },
  k4: { key: "k4", label: "4K", hint: "Rounds with 4 kills", get: (s) => s.multi[3] },
  k5: { key: "k5", label: "ACE", hint: "Rounds with 5 kills", get: (s) => s.multi[4] },
  cl: { key: "cl", label: "1vX", hint: "Clutches won / played", get: (s) => s.clutches_won + s.clutches_played / 100, fmt: (v) => `${Math.floor(v)}/${Math.round((v % 1) * 100)}` },
  pl: { key: "pl", label: "Plants", hint: "Bomb plants", get: (s) => s.plants },
  df: { key: "df", label: "Defuses", hint: "Bomb defuses", get: (s) => s.defuses },
};

const CATEGORIES: { id: string; label: string; cols: string[] }[] = [
  { id: "overview", label: "Overview", cols: ["rating", "k", "d", "a", "kd", "adr", "kast", "hs"] },
  { id: "aim", label: "Aim", cols: ["hs", "k", "kpr", "awp", "wb", "adr"] },
  { id: "utility", label: "Utility", cols: ["ud", "ef", "fa", "fd"] },
  { id: "impact", label: "Impact", cols: ["ek", "ed", "tk", "k2", "k3", "k4", "k5", "cl"] },
  { id: "objective", label: "Objective", cols: ["pl", "df", "kast"] },
];

export function StatsTable({ detail, avatars, onProfile }: { detail: MatchDetail; avatars: Record<SteamId, string>; onProfile: (id: SteamId) => void }) {
  const [stats, setStats] = useState<PlayerStats[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cat, setCat] = useState("overview");
  const [sort, setSort] = useState("rating");

  useEffect(() => {
    setStats(null);
    api.matchStats(detail.id).then(setStats).catch((e) => setError(errorMessage(e)));
  }, [detail.id]);

  // Some demos (e.g. many tournament GOTV demos) carry no player_blind events.
  const noBlind = !!stats && stats.every((s) => s.enemies_flashed === 0);
  const category = CATEGORIES.find((c) => c.id === cat)!;
  const sortCol = COLS[category.cols.includes(sort) ? sort : category.cols[0]];
  const teams = useMemo(
    () =>
      (["ct", "t"] as const).map((side) => ({
        side,
        name: side === "ct" ? detail.team_a : detail.team_b,
        rows: (stats ?? []).filter((s) => s.start_side === side).sort((a, b) => sortCol.get(b) - sortCol.get(a)),
      })),
    [stats, sortCol, detail],
  );

  if (error) return <p className="text-[13px] text-danger">{error}</p>;
  if (!stats) return <Spinner label={t("Calculating stats…")} />;

  return (
    <div className="space-y-3">
      <div role="tablist" className="flex flex-wrap gap-1.5">
        {CATEGORIES.map((c) => (
          <button
            key={c.id}
            role="tab"
            aria-selected={c.id === cat}
            onClick={() => (setCat(c.id), setSort(c.cols[0]))}
            className={clsx("h-8 rounded-lg border px-3 text-[12px] font-medium transition-colors", c.id === cat ? "border-accent bg-accent-soft text-fg" : "border-line bg-s2 text-muted hover:text-fg")}
          >
            {t(c.label)}
          </button>
        ))}
      </div>
      {teams.map((team) => (
        <div key={team.side} className="overflow-hidden rounded-xl border border-line">
          <table className="w-full text-[13px]">
            <thead className="bg-s2 text-[11px] tracking-wide text-faint uppercase">
              <tr>
                <th className="px-3 py-2 text-left font-semibold text-fg">
                  <span className={clsx("mr-2 inline-block size-2 rounded-full", team.side === "ct" ? "bg-[#5d9cec]" : "bg-[#e8a33d]")} />
                  {team.name}
                </th>
                {category.cols.map((k) => (
                  <th key={k} title={t(COLS[k].hint)} className="w-16 px-1 text-right font-medium">
                    <button onClick={() => setSort(k)} className={clsx("inline-flex items-center gap-0.5 uppercase hover:text-fg", sortCol.key === k && "text-accent")}>
                      {sortCol.key === k && <ArrowDown className="size-3" />}
                      {t(COLS[k].label)}
                    </button>
                  </th>
                ))}
                <th className="w-3" />
              </tr>
            </thead>
            <tbody>
              {team.rows.map((s, i) => (
                <tr key={s.steamid} className="border-t border-line">
                  <td className="px-3 py-1.5">
                    <button onClick={() => onProfile(s.steamid)} title={t("Open Steam profile")} className="group flex min-w-0 items-center gap-2.5 text-left">
                      <span className="tabular w-4 text-[11px] text-faint">{i + 1}</span>
                      {avatars[s.steamid] ? (
                        <img src={avatars[s.steamid]} alt="" className="size-7 rounded-md border border-line object-cover" />
                      ) : (
                        <span className="grid size-7 place-items-center rounded-md border border-line bg-s2 text-[11px] font-semibold text-muted uppercase">{s.name.slice(0, 2)}</span>
                      )}
                      <span className="truncate font-medium group-hover:text-accent group-hover:underline">{s.name}</span>
                      <ExternalLink className="size-3 shrink-0 text-faint opacity-0 group-hover:opacity-100" />
                    </button>
                  </td>
                  {category.cols.map((k) => {
                    const c = COLS[k];
                    const v = c.get(s);
                    const tone = c.good !== undefined && v >= c.good ? "text-success" : c.bad !== undefined && v <= c.bad ? "text-danger" : "";
                    return (
                      <td key={k} className={clsx("tabular px-1 text-right", sortCol.key === k && "font-semibold", tone)}>
                        {noBlind && (k === "ef" || k === "fd") ? <span title={t("Not recorded in this demo")} className="text-faint">—</span> : c.fmt ? c.fmt(v) : v}
                      </td>
                    );
                  })}
                  <td />
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
      <p className="text-[11px] text-faint">{t("Rating is HLTV Rating 1.0 (public formula). Click a column to sort each team best to worst.")}</p>
    </div>
  );
}
