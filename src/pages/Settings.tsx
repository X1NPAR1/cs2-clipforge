import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { Download, FolderOpen, RotateCcw } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, NumberField, Select, Spinner, Switch } from "../components/ui";
import { AiSettings } from "../features/ai/AiSettings";
import { checkForUpdates, type UpdateStatus } from "../features/updater/updater";
import { api, errorMessage } from "../lib/ipc";
import { formatBytes } from "../lib/format";
import type { EnvironmentStatus } from "../lib/types";
import { t } from "../lib/i18n";

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 border-t border-line py-3 first:border-t-0">
      <div className="min-w-0">
        <p className="text-[13px] font-medium">{label}</p>
        {hint && <p className="text-[12px] text-muted">{hint}</p>}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}

export function Settings() {
  const settings = useApp((s) => s.settings);
  const update = useApp((s) => s.updateSettings);
  const [env, setEnv] = useState<EnvironmentStatus | null>(null);
  const [upd, setUpd] = useState<UpdateStatus | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);
  useEffect(() => {
    api.environment().then(setEnv).catch(() => setEnv(null));
    const un = listen<{ tool: string; received: number; total: number }>("tool-progress", (e) =>
      setInstalling(`${e.payload.tool}: ${formatBytes(e.payload.received)} / ${formatBytes(e.payload.total)}`),
    );
    return () => {
      un.then((u) => u());
    };
  }, []);
  if (!settings) return <Spinner label={t("Loading settings…")} />;
  const r = settings.render;
  const editsDir = r.edits_dir || `${r.output_dir}\\Edits`;
  const p = settings.plan;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle title={t("Settings")} subtitle={t("Changes are saved automatically.")} />
      <div className="grid min-h-0 flex-1 grid-cols-2 gap-4 overflow-y-auto pb-2">
        <Card className="p-4">
          <h2 className="mb-1 text-[15px] font-semibold">{t("General")}</h2>
          <Field label={t("Theme")}>
            <Select label={t("Theme")} className="w-36" value={settings.theme} onChange={(theme) => update((s) => ({ ...s, theme }))} options={[{ value: "dark", label: t("Dark") }, { value: "light", label: t("Light") }]} />
          </Field>
          <Field label={t("Language")} hint={t("Interface language")}>
            <Select label={t("Language")} className="w-36" value={settings.language} onChange={(language) => update((s) => ({ ...s, language }))} options={[{ value: "en", label: "English" }, { value: "tr", label: "Türkçe" }]} />
          </Field>
          <Field label={t("Your SteamID64")} hint={t("Used to preselect you in every match")}>
            <input
              value={settings.steam_id ?? ""}
              placeholder="7656119…"
              onChange={(e) => {
                const v = e.target.value.replace(/\D/g, "").slice(0, 17);
                update((s) => ({ ...s, steam_id: v || null }));
              }}
              className="tabular h-9 w-48 rounded-lg border border-line bg-s2 px-3 text-[13px] outline-none focus:border-accent"
            />
          </Field>
          <Field label={t("Check for updates on launch")} hint={t("Uses GitHub Releases; updates are signature-verified")}>
            <Switch label={t("Check for updates")} checked={settings.check_updates} onChange={(check_updates) => update((s) => ({ ...s, check_updates }))} />
          </Field>
          <Field label={t("Install updates automatically")} hint={t("When an update is found at launch it is downloaded and installed right away")}>
            <Switch label={t("Install updates automatically")} checked={!!settings.auto_update} onChange={(auto_update) => update((s) => ({ ...s, auto_update }))} />
          </Field>
          <Field label={t("Updates")} hint={upd ? upd.message : t("Current version {v}", { v: __APP_VERSION__ })}>
            {upd?.state === "available" ? (
              <Button size="sm" variant="primary" icon={Download} onClick={() => upd.install().catch((e) => setUpd({ state: "error", message: errorMessage(e) }))}>
                {t("Update now")}
              </Button>
            ) : (
              <Button size="sm" loading={upd?.state === "checking" || upd?.state === "downloading"} onClick={() => checkForUpdates(setUpd, true)}>
                {t("Check now")}
              </Button>
            )}
          </Field>
          {upd?.state === "downloading" && (
            <div className="h-1.5 overflow-hidden rounded bg-s2">
              <div className="h-full bg-accent" style={{ width: `${Math.round(upd.progress * 100)}%` }} />
            </div>
          )}
          {upd?.state === "available" && upd.notes && (
            <div className="mt-1 rounded-lg border border-line bg-s2 p-2.5 text-[12px] whitespace-pre-line">
              <p className="mb-1 font-medium">{t("What's new")}</p>
              {upd.notes}
            </div>
          )}
        </Card>
        <Card className="p-4">
          <h2 className="mb-1 text-[15px] font-semibold">{t("Timing")}</h2>
          {(
            [
              ["Player POV before first kill", "user_pre_s", 0, 30],
              ["Player POV after last kill", "user_post_s", 0, 30],
              ["Player POV after own death", "user_post_death_s", 0, 10],
              ["Enemy POV before death", "enemy_pre_s", 0.5, 30],
              ["Enemy POV after death", "enemy_post_s", 0, 10],
              ["Grouping interval", "grouping_interval_s", 0.5, 60],
            ] as const
          ).map(([label, key, min, max]) => (
            <Field key={key} label={t(label)}>
              <div className="w-28">
                <NumberField label={t(label)} value={p[key]} min={min} max={max} suffix="s" onChange={(v) => update((s) => ({ ...s, plan: { ...s.plan, [key]: v } }))} />
              </div>
            </Field>
          ))}
          <div className="pt-2">
            <Button size="sm" variant="ghost" icon={RotateCcw} onClick={() => update((s) => ({ ...s, plan: { ...s.plan, user_pre_s: 7, user_post_s: 5, user_post_death_s: 2, enemy_pre_s: 4, enemy_post_s: 1, grouping_interval_s: 8 } }))}>
              {t("Reset timing to defaults")}
            </Button>
          </div>
        </Card>
        <Card className="p-4">
          <h2 className="mb-1 text-[15px] font-semibold">{t("Video")}</h2>
          <Field label={t("Clips are saved to")} hint={r.output_dir}>
            <div className="flex gap-1.5">
              <Button size="sm" variant="ghost" icon={FolderOpen} onClick={() => api.openFolder(r.output_dir).catch(() => {})}>
                {t("Open")}
              </Button>
              <Button
                size="sm"
                onClick={async () => {
                  const dir = await open({ directory: true, defaultPath: r.output_dir });
                  if (typeof dir === "string") update((s) => ({ ...s, render: { ...s.render, output_dir: dir } }));
                }}
              >
                {t("Change")}
              </Button>
            </div>
          </Field>
          <Field label={t("Editor videos (montages, trims) are saved to")} hint={editsDir}>
            <div className="flex gap-1.5">
              <Button size="sm" variant="ghost" icon={FolderOpen} onClick={() => api.openFolder(editsDir).catch(() => {})}>
                {t("Open")}
              </Button>
              <Button
                size="sm"
                onClick={async () => {
                  const dir = await open({ directory: true, defaultPath: editsDir });
                  if (typeof dir === "string") update((s) => ({ ...s, render: { ...s.render, edits_dir: dir } }));
                }}
              >
                {t("Change")}
              </Button>
            </div>
          </Field>
          <Field label={t("Encoder")}>
            <Select
              label={t("Encoder")}
              className="w-44"
              value={r.encoder}
              onChange={(encoder) => update((s) => ({ ...s, render: { ...s.render, encoder } }))}
              options={[
                { value: "auto", label: "Auto (GPU if available)" },
                { value: "nvenc", label: "NVIDIA NVENC" },
                { value: "amf", label: "AMD AMF" },
                { value: "qsv", label: t("Intel Quick Sync") },
                { value: "software", label: "Software (x264/x265)" },
              ]}
            />
          </Field>
          <Field label={t("Quality (CRF / CQ)")} hint={t("Lower = better quality, bigger files")}>
            <div className="w-24">
              <NumberField label="CRF" value={r.crf} min={12} max={35} step={1} onChange={(crf) => update((s) => ({ ...s, render: { ...s.render, crf } }))} />
            </div>
          </Field>
          <Field label={t("Game audio")}>
            <Switch label={t("Record game audio")} checked={r.audio} onChange={(audio) => update((s) => ({ ...s, render: { ...s.render, audio } }))} />
          </Field>
          <Field label={t("Record in background")} hint={t("Only CS2's own picture and sound are recorded; you can keep using your PC")}>
            <Switch label={t("Record in background")} checked={r.background} onChange={(background) => update((s) => ({ ...s, render: { ...s.render, background } }))} />
          </Field>
          <Field label={t("Show HUD in clips")} hint={t("Off records clean footage without the HUD")}>
            <Switch label={t("Show HUD")} checked={r.show_hud} onChange={(show_hud) => update((s) => ({ ...s, render: { ...s.render, show_hud } }))} />
          </Field>
          <Field label={t("Kill feed")} hint={t("Persistent keeps every kill on screen until the clip ends")}>
            <Select label={t("Kill feed")} className="w-36" value={r.killfeed} onChange={(killfeed) => update((s) => ({ ...s, render: { ...s.render, killfeed } }))} options={[{ value: "persistent", label: t("Persistent") }, { value: "normal", label: t("Normal") }, { value: "hidden", label: t("Hidden") }]} />
          </Field>
          <Field label={t("Kill feed: only the highlighted player")} hint={t("Other players' kills are filtered out")}>
            <Switch label={t("Only highlighted player")} checked={r.killfeed_player_only} onChange={(killfeed_player_only) => update((s) => ({ ...s, render: { ...s.render, killfeed_player_only } }))} />
          </Field>
          <Field label={t("Slow motion on kills")} hint={t("From 2 s before each kill until 1 s after it, applied while recording")}>
            <div className="flex items-center gap-2">
              {r.kill_slowmo && (
                <Select
                  label={t("Slow-motion speed")}
                  className="w-24"
                  value={String(r.slowmo_speed)}
                  onChange={(v) => update((s) => ({ ...s, render: { ...s.render, slowmo_speed: Number(v) } }))}
                  options={["0.25", "0.5", "0.75"].map((v) => ({ value: v, label: `${v}×` }))}
                />
              )}
              <Switch label={t("Slow motion on kills")} checked={r.kill_slowmo} onChange={(v) => update((s) => ({ ...s, render: { ...s.render, kill_slowmo: v } }))} />
            </div>
          </Field>
          <Field label={t("Crosshair")} hint={(r.crosshair_mode ?? "default") === "default" ? "CSGO-o3bqw-waWsq-7HsDB-9FwfM-sPcAB" : (r.crosshair_mode === "pov" ? t("The recorded player's own crosshair") : t("Your share code below"))}>
            <div className="w-56">
              <Select
                label={t("Crosshair")}
                value={r.crosshair_mode ?? "default"}
                onChange={(v) => update((s) => ({ ...s, render: { ...s.render, crosshair_mode: v as "default" | "own" | "pov" } }))}
                options={[
                  { value: "default", label: t("Default (ClipForge)") },
                  { value: "own", label: t("My crosshair") },
                  { value: "pov", label: t("POV player's crosshair") },
                ]}
              />
            </div>
          </Field>
          {r.crosshair_mode === "own" && (
          <Field label={t("Crosshair share code")} hint={t("Your own crosshair in every clip")}>
            <input
              value={r.crosshair_code ?? ""}
              placeholder={t("CSGO-xxxxx-xxxxx-…")}
              onChange={(e) => update((s) => ({ ...s, render: { ...s.render, crosshair_code: e.target.value.trim() || null } }))}
              className="h-9 w-56 rounded-lg border border-line bg-s2 px-3 text-[13px] outline-none focus:border-accent"
            />
          </Field>
          )}
          <Field label={t("File name template")} hint="{date} {map} {round} {category} {pov} {player} {victim} {weapon}">
            <input
              value={r.filename_template}
              onChange={(e) => update((s) => ({ ...s, render: { ...s.render, filename_template: e.target.value } }))}
              className="h-9 w-56 rounded-lg border border-line bg-s2 px-3 text-[13px] outline-none focus:border-accent"
            />
          </Field>
        </Card>
        <Card className="p-4">
          <h2 className="mb-1 text-[15px] font-semibold">{t("CS2 & tools")}</h2>
          {!env ? (
            <Spinner label={t("Detecting…")} />
          ) : (
            <>
              {(
                [
                  ["Counter-Strike 2", env.cs2_path],
                  ["Steam", env.steam_path],
                  ["HLAE (capture)", env.hlae_path],
                  ["FFmpeg", env.ffmpeg_path],
                ] as const
              ).map(([label, path]) => (
                <Field key={label} label={label} hint={path ?? t("Not found")}>
                  <span className={path ? "text-[12px] text-success" : "text-[12px] text-danger"}>{path ? t("Ready") : t("Missing")}</span>
                </Field>
              ))}
              {(!env.hlae_path || !env.ffmpeg_path) && (
                <div className="mt-3 space-y-2">
                  <Button
                    variant="primary"
                    icon={Download}
                    loading={installing !== null}
                    onClick={async () => {
                      setInstallError(null);
                      setInstalling(t("Starting download…"));
                      try {
                        await api.installTools();
                        setEnv(await api.environment());
                      } catch (e) {
                        setInstallError(errorMessage(e));
                      } finally {
                        setInstalling(null);
                      }
                    }}
                  >
                    {t("Install tools (HLAE + FFmpeg from GitHub)")}
                  </Button>
                  {installing && <p className="tabular text-[12px] text-muted">{installing}</p>}
                  {installError && <p className="text-[12px] text-danger">{installError}</p>}
                </div>
              )}
              <p className="mt-3 rounded-lg border border-line bg-s2 p-3 text-[12px] text-muted">
                {t("Recording starts a separate, offline CS2 instance with")} <code>-insecure</code> (VAC-secured servers cannot be joined in this mode) and HLAE for frame-exact
                capture. It refuses to start while CS2 is already running, and restores your config afterwards.
              </p>
            </>
          )}
        </Card>
        <AiSettings />
      </div>
    </div>
  );
}
