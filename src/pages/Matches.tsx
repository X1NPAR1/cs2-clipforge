import clsx from "clsx";
import { FileUp, Sparkles, Swords, Trash2 } from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, EmptyState, ErrorBanner, IconButton, Spinner, Tag } from "../components/ui";
import { MapTile } from "../features/matches/MapTile";
import { StatsTable } from "../features/matches/StatsTable";
import { matchesFilter, useImport } from "../features/matches/MatchList";
import { formatDate, formatDuration, mapName } from "../lib/format";
import { api, errorMessage } from "../lib/ipc";
import { useMatchDetail } from "./Home";
import { t } from "../lib/i18n";
import type { MatchDetail, SteamId } from "../lib/types";

function useAvatars(detail: MatchDetail | null) {
  const [map, setMap] = useState<Record<SteamId, string>>({});
  useEffect(() => {
    if (!detail) return;
    let live = true;
    api
      .steamAvatars(detail.players.map((p) => p.steamid))
      .then((rows) => live && setMap(Object.fromEntries(rows.filter(([, p]) => p).map(([id, p]) => [id, convertFileSrc(p!)]))))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [detail?.id]);
  return map;
}

function Avatar({ src, name }: { src?: string; name: string }) {
  const [failed, setFailed] = useState(false);
  return src && !failed ? (
    <img src={src} alt="" onError={() => setFailed(true)} className="size-7 shrink-0 rounded-md border border-line object-cover" />
  ) : (
    <span className="grid size-7 shrink-0 place-items-center rounded-md border border-line bg-s2 text-[11px] font-semibold text-muted uppercase">{name.slice(0, 2)}</span>
  );
}

function ScoreHeader({ detail, onGenerate }: { detail: MatchDetail; onGenerate: () => void }) {
  const a = detail.score_ct;
  const b = detail.score_t;
  const tone = (mine: number, other: number) => (mine === other ? "text-fg" : mine > other ? "text-success" : "text-danger");
  const halfName = (i: number) => (i === 0 ? t("1st half") : i === 1 ? t("2nd half") : t("OT {n}", { n: i - 1 }));
  return (
    <div className="relative overflow-hidden rounded-xl border border-line">
      <div className="absolute inset-0"><MapTile map={detail.map} className="size-full rounded-none border-0 [&>span]:hidden" /></div>
      <div className="absolute inset-0 bg-black/70" />
      <div className="relative p-4 text-white">
        <div className="flex items-center justify-between gap-3">
          <p className="text-[11px] font-semibold tracking-[0.18em] text-white/60 uppercase">
            {mapName(detail.map)} · {detail.rounds} {t("rounds")} · {detail.tick_rate} tick
          </p>
          <Button variant="primary" size="sm" icon={Sparkles} onClick={onGenerate}>{t("Generate")}</Button>
        </div>
        <div className="mt-3 grid grid-cols-[1fr_auto_1fr] items-center gap-4">
          <p className="truncate text-right text-[16px] font-semibold">{detail.team_a}</p>
          <p className="tabular text-[36px] leading-none font-extrabold">
            <span className={tone(a, b)}>{a}</span>
            <span className="mx-2 text-white/40">:</span>
            <span className={tone(b, a)}>{b}</span>
          </p>
          <p className="truncate text-[16px] font-semibold">{detail.team_b}</p>
        </div>
        {detail.halves.length > 0 && (
          <div className="mt-3 flex flex-wrap justify-center gap-2">
            {detail.halves.map(([x, y], i) => (
              <span key={i} className="tabular rounded-md border border-white/15 bg-white/10 px-2 py-0.5 text-[11px]">
                <span className="text-white/60">{halfName(i)}</span> <span className={tone(x, y)}>{x}</span>–<span className={tone(y, x)}>{y}</span>
              </span>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

export function Matches() {
  const matches = useApp((s) => s.matches);
  const selected = useApp((s) => s.selectedMatchId);
  const select = useApp((s) => s.selectMatch);
  const reload = useApp((s) => s.loadMatches);
  const search = useApp((s) => s.search);
  const go = useApp((s) => s.go);
  const imp = useImport();
  const { detail, error } = useMatchDetail(selected);
  const avatars = useAvatars(detail);
  const [tab, setTab] = useState<"board" | "stats">("board");
  const profile = (id: SteamId) => api.openSteamProfile(id).catch(() => {});
  const [removeError, setRemoveError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  const visible = matches?.filter((m) => matchesFilter(m, search)) ?? [];

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle
        title={t("Match Library")}
        subtitle={t("Imported demos. Demo files stay where they are; only metadata is stored.")}
        actions={<Button variant="primary" icon={FileUp} loading={imp.busy} onClick={imp.pick}>{t("Import demos")}</Button>}
      />
      {(imp.error || removeError) && <div className="mb-3"><ErrorBanner message={imp.error ?? removeError ?? ""} /></div>}
      <div className={clsx("grid min-h-0 flex-1 gap-4", tab === "stats" ? "grid-cols-[minmax(0,0.75fr)_minmax(0,1.6fr)]" : "grid-cols-[1.3fr_1fr]")}>
        <Card className="min-h-0 overflow-y-auto">
          {!matches ? (
            <Spinner label={t("Loading…")} />
          ) : matches.length === 0 ? (
            <EmptyState icon={Swords} title={t("No matches imported")} body={t("Import .dem files from CS2, FACEIT or HLTV.")} />
          ) : (
            <table className="w-full text-[13px]">
              <thead className="sticky top-0 bg-s1 text-left text-[11px] tracking-wide text-faint uppercase">
                <tr>
                  <th className="px-4 py-3 font-medium">{t("Map")}</th>
                  <th className="px-2 py-3 font-medium">{t("Teams")}</th>
                  <th className="px-2 py-3 font-medium">{t("Score")}</th>
                  <th className="px-2 py-3 font-medium">{t("Length")}</th>
                  <th className="px-2 py-3 font-medium">{t("Source")}</th>
                  <th className="px-2 py-3 font-medium">{t("Imported")}</th>
                  <th className="w-10" />
                </tr>
              </thead>
              <tbody>
                {visible.map((m) => (
                  <tr
                    key={m.id}
                    onClick={() => select(m.id)}
                    className={clsx("cursor-pointer border-t border-line", m.id === selected ? "bg-accent-soft" : "hover:bg-s2")}
                  >
                    <td className="px-4 py-2.5">
                      <div className="flex items-center gap-3">
                        <MapTile map={m.map} className="h-9 w-14" />
                        <span className="font-medium">{mapName(m.map)}</span>
                      </div>
                    </td>
                    <td className="max-w-48 truncate px-2">{m.team_a} vs {m.team_b}</td>
                    <td className="tabular px-2 font-semibold whitespace-nowrap"><span className={m.score_ct > m.score_t ? "text-success" : m.score_ct < m.score_t ? "text-danger" : ""}>{m.score_ct}</span> – <span className={m.score_t > m.score_ct ? "text-success" : m.score_t < m.score_ct ? "text-danger" : ""}>{m.score_t}</span></td>
                    <td className="tabular px-2 text-muted">{formatDuration(m.duration_s)}</td>
                    <td className="px-2"><Tag tone="neutral">{m.source.toUpperCase()}</Tag></td>
                    <td className="px-2 text-muted">{formatDate(m.imported_at)}</td>
                    <td className="pr-2">
                      {confirming === m.id ? (
                        <Button
                          size="sm"
                          variant="danger"
                          onClick={async (e) => {
                            e.stopPropagation();
                            try {
                              await api.removeMatch(m.id);
                              setConfirming(null);
                              await reload();
                            } catch (err) {
                              setRemoveError(errorMessage(err));
                            }
                          }}
                        >
                          {t("Remove?")}
                        </Button>
                      ) : (
                        <IconButton icon={Trash2} label={t("Remove from library (keeps the .dem file)")} onClick={(e) => (e.stopPropagation(), setConfirming(m.id))} />
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>
        <Card className="min-h-0 overflow-y-auto p-4">
          {error && <ErrorBanner message={error} />}
          {!selected && <p className="py-10 text-center text-[13px] text-muted">{t("Select a match to see the scoreboard.")}</p>}
          {selected && !detail && !error && <Spinner label={t("Loading match…")} />}
          {detail && (
            <div className="space-y-4">
              <ScoreHeader detail={detail} onGenerate={() => go("home")} />
              <div role="tablist" className="flex gap-1 rounded-lg border border-line bg-s2 p-1">
                {(["board", "stats"] as const).map((k) => (
                  <button
                    key={k}
                    role="tab"
                    aria-selected={tab === k}
                    onClick={() => setTab(k)}
                    className={clsx("h-8 flex-1 rounded-md text-[13px] font-medium", tab === k ? "bg-s1 text-fg shadow" : "text-muted hover:text-fg")}
                  >
                    {k === "board" ? t("Scoreboard") : t("Detailed stats")}
                  </button>
                ))}
              </div>
              {tab === "stats" && <StatsTable detail={detail} avatars={avatars} onProfile={profile} />}
              {tab === "board" && (["ct", "t"] as const).map((side) => {
                const won = side === "ct" ? detail.score_ct > detail.score_t : detail.score_t > detail.score_ct;
                const draw = detail.score_ct === detail.score_t;
                return (
                <table key={side} className="w-full overflow-hidden rounded-xl text-[13px]">
                  <thead className="text-left text-[11px] tracking-wide uppercase">
                    <tr className={clsx(draw ? "bg-s2 text-muted" : won ? "bg-success/15 text-success" : "bg-danger/15 text-danger")}>
                      <th className="px-3 py-2 font-semibold">
                        <span className={clsx("mr-2 inline-block size-2 rounded-full", side === "ct" ? "bg-[#5d9cec]" : "bg-[#e8a33d]")} />
                        {side === "ct" ? detail.team_a : detail.team_b}
                        <span className="ml-2 font-normal opacity-70">{draw ? t("Draw") : won ? t("Winner") : t("Loser")}</span>
                      </th>
                      <th className="w-12 text-right font-medium">K</th>
                      <th className="w-12 text-right font-medium">D</th>
                      <th className="w-16 pr-3 text-right font-medium">HS%</th>
                    </tr>
                  </thead>
                  <tbody>
                    {detail.players
                      .filter((p) => p.start_side === side)
                      .sort((a, b) => b.kills - a.kills)
                      .map((p) => (
                        <tr key={p.steamid} className="border-t border-line">
                          <td className="px-3 py-1.5">
                            <span className="flex items-center gap-2.5">
                              <Avatar src={avatars[p.steamid]} name={p.name} />
                              <button onClick={() => profile(p.steamid)} title={t("Open Steam profile")} className="truncate font-medium hover:text-accent hover:underline">{p.name}</button>
                              {p.steamid === detail.default_player && detail.default_player_is_you && <Tag>{t("You")}</Tag>}
                            </span>
                          </td>
                          <td className="tabular text-right">{p.kills}</td>
                          <td className="tabular text-right text-muted">{p.deaths}</td>
                          <td className="tabular pr-3 text-right text-muted">{p.kills ? Math.round((p.headshot_kills / p.kills) * 100) : 0}%</td>
                        </tr>
                      ))}
                  </tbody>
                </table>
                );
              })}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
