import clsx from "clsx";
import { Clock, Crosshair, Eye, EyeOff, Layers, MonitorDown, Play, Skull, Swords, UsersRound, type LucideIcon } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useApp } from "../../app/store";
import { Button, Card, CardHeader, ErrorBanner, NumberField, Select, Spinner, Switch, Tag } from "../../components/ui";
import { formatDuration, mapName, tagLabel } from "../../lib/format";
import { api, errorMessage, onHltvDone } from "../../lib/ipc";
import type { ClipMode, ClipPlan, MatchDetail, PlanSettings, PovSelection, RenderSettings, SteamId } from "../../lib/types";
import { MapTile } from "../matches/MapTile";
import { PlayerPicker } from "./PlayerPicker";
import { t } from "../../lib/i18n";

const MODES: { value: ClipMode; label: string }[] = [
  { value: "multi_kills", label: "Multi-kill highlights (2K+)" },
  { value: "all_kills", label: "All kills (one clip each)" },
  { value: "best_moments", label: "Best moments" },
  { value: "every_eligible", label: "Every eligible kill (mixed)" },
  { value: "custom", label: "Custom rules" },
  { value: "match_recap", label: "Match recap (all players, key moments)" },
  { value: "full_match", label: "Full match (broadcast director)" },
];

const RESOLUTIONS: [string, string][] = [
  ["3840x2160", "4K · 2160p"],
  ["2560x1440", "1440p (QHD)"],
  ["1920x1080", "1080p (Full HD)"],
  ["1600x900", "900p"],
  ["1440x1080", "1440 × 1080 (4:3 stretched)"],
  ["1280x960", "1280 × 960 (4:3)"],
  ["1280x1024", "1280 × 1024 (5:4)"],
  ["1024x768", "1024 × 768 (4:3)"],
  ["1280x720", "720p (HD)"],
  ["854x480", "480p"],
  ["640x360", "360p"],
  ["426x240", "240p"],
  ["256x144", "144p"],
];

function Row({ icon: Icon, title, hint, children }: { icon: LucideIcon; title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 rounded-xl border border-line bg-s2 px-3 py-2.5">
      <span className="grid size-9 shrink-0 place-items-center rounded-lg border border-line bg-s1">
        <Icon className="size-[18px] text-muted" strokeWidth={1.75} />
      </span>
      <div className="min-w-0 flex-1">
        <p className="text-[13px] font-medium">{title}</p>
        {hint && <p className="truncate text-[11px] text-muted">{hint}</p>}
      </div>
      {children}
    </div>
  );
}

function Label({ children }: { children: ReactNode }) {
  return <p className="mb-1.5 text-[12px] text-muted">{children}</p>;
}

function HltvRow({ matchId }: { matchId: string }) {
  const [url, setUrl] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  useEffect(() => {
    const un = onHltvDone((r) => setMsg(r.ok ? `${t("HLTV data saved")} (${r.matched ?? 0} ${t("players matched")})` : r.error ?? "HLTV"));
    return () => {
      un.then((f) => f());
    };
  }, []);
  return (
    <div className="flex flex-col gap-1.5 rounded-md bg-s1 p-2">
      <div className="text-xs text-muted">{t("HLTV match link (logos, photos, flags)")}</div>
      <div className="flex gap-2">
        <input className="min-w-0 flex-1 rounded-md bg-s2 px-2 py-1 text-sm" placeholder="https://www.hltv.org/matches/..." value={url} onChange={(e) => setUrl(e.target.value)} />
        <Button
          size="sm"
          onClick={() => {
            setMsg(t("Opening HLTV…"));
            api.hltvFetch(matchId, url.trim()).catch((e) => setMsg(errorMessage(e)));
          }}
        >
          {t("Get from HLTV")}
        </Button>
      </div>
      {msg && <div className="text-xs text-muted">{msg}</div>}
    </div>
  );
}

export function GeneratePanel({ match }: { match: MatchDetail | null }) {
  const settings = useApp((s) => s.settings);
  const updateSettings = useApp((s) => s.updateSettings);
  const upsertJob = useApp((s) => s.upsertJob);
  const go = useApp((s) => s.go);

  const [player, setPlayer] = useState<SteamId | null>(null);
  const [plan, setPlan] = useState<ClipPlan | null>(null);
  const [planError, setPlanError] = useState<string | null>(null);
  const [planning, setPlanning] = useState(false);
  const [starting, setStarting] = useState(false);
  const [startError, setStartError] = useState<string | null>(null);
  // Moments the user unticked in the plan. Per match + player, so never persisted.
  const [excluded, setExcluded] = useState<string[]>([]);

  useEffect(() => {
    setPlayer(match?.default_player ?? null);
    setPlan(null);
    setExcluded([]);
  }, [match?.id, match?.default_player]);
  useEffect(() => setExcluded([]), [player]);

  const basePlan = settings?.plan;
  const planSettings = useMemo(() => (basePlan ? { ...basePlan, excluded } : undefined), [basePlan, excluded]);
  useEffect(() => {
    if (!match || !player || !planSettings) return;
    let cancelled = false;
    setPlanning(true);
    const t = setTimeout(() => {
      api
        .planClips(match.id, player, planSettings)
        .then((p) => !cancelled && (setPlan(p), setPlanError(null)))
        .catch((e) => !cancelled && setPlanError(errorMessage(e)))
        .finally(() => !cancelled && setPlanning(false));
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [match, player, planSettings]);

  const victims = useMemo(() => {
    const seen = new Map<SteamId, string>();
    plan?.sequences.forEach((s) => s.kills.forEach((k) => seen.set(k.victim, k.victim_name)));
    return [...seen.entries()];
  }, [plan]);

  if (!settings) return <Card className="h-full"><Spinner label={t("Loading settings…")} /></Card>;
  const p = settings.plan;
  const r = settings.render;
  const setPlanS = (patch: Partial<PlanSettings>) => updateSettings((s) => ({ ...s, plan: { ...s.plan, ...patch } }));
  const setRender = (patch: Partial<RenderSettings>) => updateSettings((s) => ({ ...s, render: { ...s.render, ...patch } }));
  const enemyOn = p.enemy_pov.type !== "none";
  const full = p.mode === "full_match";
  const recap = full || p.mode === "match_recap";
  const dir = p.director ?? { lead_kill_s: 2, lead_death_s: 0.7, min_shot_s: 1.2 };
  const setDir = (patch: Partial<typeof dir>) => setPlanS({ director: { ...dir, ...patch } });
  const userClips = plan?.clips.filter((c) => c.pov === "user").length ?? 0;
  const enemyClips = plan?.clips.filter((c) => c.pov === "enemy").length ?? 0;

  async function start() {
    if (!match || !player || !settings) return;
    setStarting(true);
    setStartError(null);
    try {
      const job = await api.startJob(match.id, player, { ...settings.plan, excluded }, settings.render);
      upsertJob(job);
      go("queue");
    } catch (e) {
      setStartError(errorMessage(e));
    } finally {
      setStarting(false);
    }
  }

  return (
    <Card className="flex h-full min-h-0 flex-col">
      <CardHeader title={t("Clip Settings")} subtitle={match ? undefined : t("Select a match to configure clips")} />
      <div className="@container min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-4 pb-4">
        {match && (
          <div className="relative mb-5 h-28 overflow-hidden rounded-xl border border-line">
            <div className="absolute inset-0"><MapTile map={match.map} className="size-full rounded-none border-0 [&>span]:hidden" /></div>
            <div className="absolute inset-0 bg-gradient-to-r from-black/85 via-black/50 to-black/10" />
            <div className="relative flex h-full items-end justify-between gap-4 p-4 text-white">
              <div className="min-w-0">
                <p className="text-[11px] font-semibold tracking-[0.18em] text-white/60 uppercase">{mapName(match.map)} · {match.source.toUpperCase()}</p>
                <p className="mt-1 truncate text-[18px] font-bold">
                  {match.team_a} <span className="font-normal text-white/50">vs</span> {match.team_b}
                </p>
              </div>
              <div className="tabular flex shrink-0 items-baseline gap-2 text-[30px] leading-none font-extrabold">
                <span>{match.score_ct}</span>
                <span className="text-[18px] text-white/40">:</span>
                <span>{match.score_t}</span>
              </div>
            </div>
          </div>
        )}
        {!match ? (
          <p className="py-10 text-center text-[13px] text-muted">{t("Import or select a match on the left.")}</p>
        ) : (
          <div className="grid grid-cols-1 gap-5 @5xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)] [&>*]:min-w-0">
            <div className="space-y-5">
              {full ? (
                <section className="space-y-3 rounded-xl border border-accent/40 bg-accent-soft p-3">
                  <p className="text-[13px] font-semibold">{t("Full match (broadcast director)")}</p>
                  <p className="text-[12px] text-muted">
                    {t("Every round from the end of freeze time to the round end, like watching an e-sports broadcast. The camera moves to a player before they get a kill, and to the killer just before the watched player dies. All rounds are joined into one video.")}
                  </p>
                  {(
                    [
                      ["lead_kill_s", t("Switch to the killer before a kill"), 0.5, 4],
                      ["lead_death_s", t("Switch to the killer before the watched player dies"), 0.2, 2],
                      ["min_shot_s", t("Shortest shot"), 0.5, 4],
                    ] as const
                  ).map(([k, label, min, max]) => (
                    <label key={k} className="block text-[12px]">
                      <span className="flex justify-between">
                        <span>{label}</span>
                        <span className="tabular text-muted">{dir[k].toFixed(1)} s</span>
                      </span>
                      <input type="range" min={min} max={max} step={0.1} value={dir[k]} onChange={(e) => setDir({ [k]: Number(e.target.value) })} className="w-full accent-[var(--accent)]" />
                    </label>
                  ))}
                </section>
              ) : recap ? (
                <section className="rounded-xl border border-accent/40 bg-accent-soft p-3">
                  <p className="text-[13px] font-semibold">{t("Match recap")}</p>
                  <p className="mt-1 text-[12px] text-muted">
                    {t("Every round, every player: kills (with headshot, wallbang, noscope, through-smoke tags), bomb plants and defuses — each from the acting player's POV. Time without action is skipped, and all parts are joined into one recap video.")}
                  </p>
                </section>
              ) : (
                <section>
                  <h3 className="mb-2 text-[15px] font-semibold">{t("Player")}</h3>
                  <PlayerPicker match={match} value={player} onChange={setPlayer} />
                </section>
              )}
              <section className="space-y-2">
                <h3 className="mb-2 text-[15px] font-semibold">{t("Clip Rules")}</h3>
                <div className="rounded-xl border border-line bg-s2 px-3 py-2.5">
                  <div className="mb-2 flex items-center gap-3">
                    <span className="grid size-9 shrink-0 place-items-center rounded-lg border border-line bg-s1">
                      <Layers className="size-[18px] text-muted" strokeWidth={1.75} />
                    </span>
                    <div>
                      <p className="text-[13px] font-medium">{t("Mode")}</p>
                      <p className="text-[11px] text-muted">{t("Which moments become clips")}</p>
                    </div>
                  </div>
                  <Select label={t("Clip mode")} value={p.mode} onChange={(mode) => setPlanS({ mode })} options={MODES.map((m) => ({ ...m, label: t(m.label) }))} />
                </div>
                {!recap && (
                <>
                <Row icon={Swords} title={t("Your POV")} hint={t("{pre}s before – {post}s after (death +{death}s)", { pre: p.user_pre_s, post: p.user_post_s, death: p.user_post_death_s })}>
                  <Switch label={t("Include player POV")} checked={p.user_pov} onChange={(user_pov) => setPlanS({ user_pov })} />
                </Row>
                <Row icon={UsersRound} title={t("Enemy POV")} hint={t("{pre}s before – {post}s after death", { pre: p.enemy_pre_s, post: p.enemy_post_s })}>
                  <Switch
                    label={t("Include enemy POVs")}
                    checked={enemyOn}
                    onChange={(on) => setPlanS({ enemy_pov: on ? { type: "all_enemies" } : { type: "none" } })}
                  />
                </Row>
                {enemyOn && (
                  <div className="ml-12 space-y-2">
                    <Select<PovSelection["type"]>
                      label={t("Enemy POV selection")}
                      value={p.enemy_pov.type}
                      onChange={(t) =>
                        setPlanS({ enemy_pov: t === "picked" ? { type: "picked", victims: victims.map(([id]) => id) } : ({ type: t } as PovSelection) })
                      }
                      options={[
                        { value: "all_enemies", label: t("All eliminated enemies") },
                        { value: "first_eliminated", label: t("First eliminated only") },
                        { value: "picked", label: t("Hand-pick enemies") },
                      ]}
                    />
                    {p.enemy_pov.type === "picked" && (
                      <div className="flex flex-wrap gap-1.5">
                        {victims.length === 0 && <span className="text-[12px] text-muted">{t("No victims in the current plan.")}</span>}
                        {victims.map(([id, name]) => {
                          const on = p.enemy_pov.type === "picked" && p.enemy_pov.victims.includes(id);
                          return (
                            <button
                              key={id}
                              aria-pressed={on}
                              onClick={() => {
                                if (p.enemy_pov.type !== "picked") return;
                                const v = on ? p.enemy_pov.victims.filter((x) => x !== id) : [...p.enemy_pov.victims, id];
                                setPlanS({ enemy_pov: { type: "picked", victims: v } });
                              }}
                              className={clsx("h-7 rounded-md border px-2 text-[12px]", on ? "border-accent bg-accent-soft" : "border-line bg-s2 text-muted")}
                            >
                              {name}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}
                </>
                )}
                <Row icon={MonitorDown} title={t("Record in background")} hint={r.background ? t("CS2 stays behind your windows and is muted on your speakers; its own picture and sound are recorded") : t("CS2 opens in front while recording")}>
                  <Switch label={t("Record in background")} checked={r.background} onChange={(background) => setRender({ background })} />
                </Row>
                <Row icon={r.show_hud ? Eye : EyeOff} title={t("Show HUD")} hint={r.show_hud ? t("HUD visible in clips") : t("Clean clips — HUD hidden while recording")}>
                  <Switch label={t("Show HUD in clips")} checked={r.show_hud} onChange={(show_hud) => setRender({ show_hud })} />
                </Row>
                <Row icon={Layers} title={t("Broadcast HUD")} hint={t("E-sports style overlay: minimap, score bar, team panels, watched player")}>
                  <Switch label={t("Broadcast HUD")} checked={!!r.broadcast_hud} onChange={(broadcast_hud) => setRender({ broadcast_hud })} />
                </Row>
                {r.broadcast_hud && match && <HltvRow matchId={match.id} />}
                <Row icon={Skull} title={t("Kill feed")} hint={r.killfeed === "persistent" ? t("Kills stay on screen for the whole clip") : r.killfeed === "normal" ? t("Kills fade like in-game") : t("No kill feed")}>
                  <div className="w-36 shrink-0">
                  <Select
                    label={t("Kill feed")}
                    value={r.killfeed}
                    onChange={(killfeed) => setRender({ killfeed })}
                    options={[
                      { value: "persistent", label: t("Persistent") },
                      { value: "normal", label: t("Normal") },
                      { value: "hidden", label: t("Hidden") },
                    ]}
                  />
                  </div>
                </Row>
                {r.killfeed !== "hidden" && !recap && (
                  <Row icon={Crosshair} title={t("Only this player's kills")} hint={t("Hide other players' kills from the feed")}>
                    <Switch label={t("Only this player's kills")} checked={r.killfeed_player_only} onChange={(killfeed_player_only) => setRender({ killfeed_player_only })} />
                  </Row>
                )}
                <Row icon={Clock} title={t("Grouping interval")} hint={t("Max gap between kills in one highlight")}>
                  <div className="w-24">
                    <NumberField label={t("Grouping interval")} value={p.grouping_interval_s} min={0.5} max={60} onChange={(v) => setPlanS({ grouping_interval_s: v })} suffix="s" />
                  </div>
                </Row>
              </section>
            </div>
            <div className="space-y-5">
              <section>
                <h3 className="mb-2 text-[15px] font-semibold">{t("Advanced")}</h3>
                <div className="space-y-3 rounded-xl border border-line bg-s2 p-3">
                  <div>
                    <Label>{t("Resolution")}</Label>
                    <Select
                      label={t("Resolution")}
                      value={`${r.width}x${r.height}`}
                      onChange={(v) => {
                        const [width, height] = v.split("x").map(Number);
                        setRender({ width, height });
                      }}
                      options={RESOLUTIONS.map(([v, l]) => ({ value: v, label: l }))}
                    />
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <div>
                      <Label>{t("FPS")}</Label>
                      <Select label="FPS" value={String(r.fps)} onChange={(v) => setRender({ fps: Number(v) })} options={["30", "60", "120", "144", "165", "240"].map((v) => ({ value: v, label: `${v} fps` }))} />
                    </div>
                    <div>
                      <Label>{t("Codec")}</Label>
                      <Select label={t("Codec")} value={r.codec} onChange={(codec) => setRender({ codec })} options={[{ value: "h264", label: "H.264" }, { value: "h265", label: "H.265" }]} />
                    </div>
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <div>
                      <Label>{t("Your pre-roll")}</Label>
                      <NumberField label={t("User pre-roll")} value={p.user_pre_s} min={0} max={30} onChange={(v) => setPlanS({ user_pre_s: v })} suffix="s" />
                    </div>
                    <div>
                      <Label>{t("Enemy pre-roll")}</Label>
                      <NumberField label={t("Enemy pre-roll")} value={p.enemy_pre_s} min={0.5} max={30} onChange={(v) => setPlanS({ enemy_pre_s: v })} suffix="s" />
                    </div>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 text-[13px]">
                      <Crosshair className="size-4 text-muted" /> {t("Crosshair")}
                    </span>
                    <span className="truncate text-[12px] text-muted">{r.crosshair_code ? r.crosshair_code : t("Demo player’s / CS2 default")}</span>
                  </div>
                </div>
              </section>
              <section>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-[15px] font-semibold">{t("Clip Plan")}</h3>
                  {planning && <span className="text-[11px] text-muted">{t("Updating…")}</span>}
                </div>
                {planError && <ErrorBanner message={planError} />}
                {plan && (
                  <div className="space-y-1.5">
                    {recap && (
                      <div className="space-y-1">
                        {plan.clips.map((c) => (
                          <div key={c.id} className="flex items-center gap-2 rounded-lg border border-line bg-s2 px-3 py-1.5 text-[12px]">
                            <span className="tabular w-9 text-muted">R{c.round}</span>
                            <span className="w-12 font-semibold">{c.category === "plant" ? t("Plant") : c.category === "defuse" ? t("Defuse") : full ? "" : c.category}</span>
                            <span className="min-w-0 flex-1 truncate">{full ? `${c.switches?.length ?? 1} ${t("camera shots")} · ${[...new Set((c.switches ?? []).map((x) => x.name))].slice(0, 4).join(", ")}` : c.pov_name}</span>
                            {c.tags.slice(0, 3).map((tg) => <Tag key={tg}>{tagLabel(tg)}</Tag>)}
                            <span className="tabular text-muted">{c.duration_s.toFixed(1)}s</span>
                          </div>
                        ))}
                      </div>
                    )}
                    {!recap && plan.sequences.length === 0 && <p className="rounded-xl border border-line bg-s2 p-3 text-[13px] text-muted">{t("No moments match these rules for {name}.", { name: plan.player_name })}</p>}
                    {plan.sequences.length > 0 && (
                      <div className="flex items-center justify-between pb-1 text-[12px] text-muted">
                        <span>{t("{n} of {total} moments selected", { n: plan.sequences.length - excluded.length, total: plan.sequences.length })}</span>
                        <span className="flex gap-3">
                          <button className="hover:text-fg" onClick={() => setExcluded([])}>{t("Select all")}</button>
                          <button className="hover:text-fg" onClick={() => setExcluded(plan.sequences.map((s) => s.id))}>{t("Select none")}</button>
                        </span>
                      </div>
                    )}
                    {plan.sequences.map((s) => {
                      const on = !excluded.includes(s.id);
                      return (
                      <label key={s.id} className={clsx("block cursor-pointer rounded-lg border px-3 py-2 transition-colors", on ? "border-line bg-s2" : "border-line/50 bg-transparent opacity-55")}>
                        <div className="flex items-center gap-2">
                          <input
                            type="checkbox"
                            className="size-4 accent-[var(--accent)]"
                            checked={on}
                            onChange={() => setExcluded((x) => (on ? [...x, s.id] : x.filter((i) => i !== s.id)))}
                          />
                          <span className="tabular w-9 text-[12px] text-muted">R{s.round}</span>
                          <span className="text-[13px] font-semibold">{s.kind === "single" ? "1K" : s.kind === "ace" ? "ACE" : `${s.kills.length}K`}</span>
                          <span className="min-w-0 flex-1 truncate text-[12px] text-muted">{s.kills.map((k) => k.victim_name).join(", ")}</span>
                        </div>
                        {s.tags.length > 0 && (
                          <div className="mt-1.5 flex flex-wrap gap-1">
                            {s.tags.map((tg) => (
                              <Tag key={tg.tag} tone={tg.provenance === "confirmed" ? "accent" : "neutral"} title={tg.provenance === "inferred" ? t("Inferred: {rule}", { rule: tg.rule ?? "" }) : t("Confirmed from demo data")}>
                                {tagLabel(tg.tag)}
                                {tg.provenance === "inferred" && "*"}
                              </Tag>
                            ))}
                          </div>
                        )}
                      </label>
                      );
                    })}
                  </div>
                )}
              </section>
            </div>
          </div>
        )}
      </div>
      <div className="border-t border-line p-4">
        {startError && <div className="mb-3"><ErrorBanner message={startError} /></div>}
        <div className="mb-3 flex items-center justify-between gap-3 rounded-lg border border-line px-3 py-2">
          <div className="flex min-w-0 items-center gap-2">
            <Eye size={16} className="shrink-0 text-muted" />
            <div className="min-w-0">
              <div className="text-[13px] font-medium">{t("X-ray")}</div>
              <div className="truncate text-[12px] text-muted">{t("See players through walls while recording")}</div>
            </div>
          </div>
          <Switch label={t("X-ray")} checked={!!r.xray} onChange={(xray) => setRender({ xray })} />
        </div>
        <Button variant="primary" size="lg" icon={Play} className="w-full" disabled={!plan || plan.clips.length === 0} loading={starting} onClick={start}>
          {t("Start Clipping")}
        </Button>
        <p className="tabular mt-2 text-center text-[12px] text-muted">
          {plan ? t("{n} clips · {u} player POV + {e} enemy POV · ~{d} of footage", { n: plan.clips.length, u: userClips, e: enemyClips, d: formatDuration(plan.total_duration_s) }) : "—"}
        </p>
      </div>
    </Card>
  );
}
