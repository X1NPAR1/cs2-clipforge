import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AiConfig,
  AiProvider,
  AiSuggestion,
  AppSettings,
  Clip,
  ClipPlan,
  EnvironmentStatus,
  FaceitProfile,
  LocalDemo,
  Job,
  MatchDetail,
  MatchSummary,
  Montage,
  PlanSettings,
  PlayerStats,
  RenderSettings,
  SteamId,
  SteamHistory,
  SteamTab,
} from "./types";

/** Typed wrappers around Tauri commands. The UI never calls `invoke` directly. */
export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),
  environment: () => invoke<EnvironmentStatus>("environment_status"),

  importDemos: (paths: string[]) => invoke<MatchSummary[]>("import_demos", { paths }),
  listMatches: () => invoke<MatchSummary[]>("list_matches"),
  getMatch: (id: string) => invoke<MatchDetail>("get_match", { id }),
  removeMatch: (id: string) => invoke<void>("remove_match", { id }),
  hltvFetch: (matchId: string, url: string) => invoke<void>("hltv_fetch", { matchId, url }),
  faceitOpenRoom: (matchId: string) => invoke<void>("faceit_open_room", { matchId }),
  faceitImportDownloaded: (matchId: string) => invoke<MatchSummary>("faceit_import_downloaded", { matchId }),

  planClips: (matchId: string, player: SteamId, plan: PlanSettings) =>
    invoke<ClipPlan>("plan_clips_cmd", { matchId, player, plan }),
  startJob: (matchId: string, player: SteamId, plan: PlanSettings, render: RenderSettings) =>
    invoke<Job>("start_job", { matchId, player, plan, render }),
  listJobs: () => invoke<Job[]>("list_jobs"),
  cancelJob: (id: string) => invoke<void>("cancel_job", { id }),
  retryJob: (id: string) => invoke<Job>("retry_job", { id }),
  removeJob: (id: string) => invoke<void>("remove_job", { id }),

  listClips: () => invoke<Clip[]>("list_clips"),
  renameClip: (id: string, name: string) => invoke<Clip>("rename_clip", { id, name }),
  deleteClips: (ids: string[]) => invoke<void>("delete_clips", { ids }),
  trimClip: (id: string, startS: number, endS: number) => invoke<Clip>("trim_clip", { id, startS, endS }),
  revealClip: (id: string) => invoke<void>("reveal_clip", { id }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  probeMedia: (path: string) => invoke<{ kind: "video" | "image"; duration_s: number; has_audio: boolean }>("probe_media", { path }),
  musicBeats: (path: string) => invoke<[number, number][]>("music_beats", { path }),
  saveScoreboard: (dataUrl: string) => invoke<string>("save_scoreboard", { dataUrl }),
  installTools: () => invoke<void>("install_tools"),
  renderMontage: (montage: Montage) => invoke<Clip>("render_montage", { montage }),
  cancelMontage: () => invoke<void>("cancel_montage"),
  aiProviders: () => invoke<AiProvider[]>("ai_providers"),
  aiSetKey: (provider: string, key: string) => invoke<void>("ai_set_key", { provider, key }),
  aiListModels: (provider: string) => invoke<string[]>("ai_list_models", { provider }),
  aiGetConfig: () => invoke<AiConfig>("ai_get_config"),
  aiSetConfig: (config: AiConfig) => invoke<void>("ai_set_config", { config }),
  aiSuggest: (prompt: string) => invoke<AiSuggestion>("ai_suggest", { prompt }),
  faceitHasKey: () => invoke<boolean>("faceit_has_key"),
  faceitSetKey: (key: string) => invoke<void>("faceit_set_key", { key }),
  faceitProfile: (nickname: string) => invoke<FaceitProfile>("faceit_profile", { nickname }),
  faceitDownload: (matchId: string) => invoke<MatchSummary>("faceit_download", { matchId }),
  localDemos: () => invoke<LocalDemo[]>("local_demos"),
  steamLogin: () => invoke<void>("steam_login"),
  steamLogout: () => invoke<void>("steam_logout"),
  steamMatches: (tab: SteamTab, continueToken?: string | null) => invoke<SteamHistory>("steam_matches", { tab, continueToken: continueToken ?? null }),
  steamDownload: (url: string) => invoke<MatchSummary>("steam_download", { url }),
  matchStats: (id: string) => invoke<PlayerStats[]>("match_stats", { id }),
  openSteamProfile: (steamid: SteamId) => invoke<void>("open_steam_profile", { steamid }),
  steamAvatars: (ids: SteamId[]) => invoke<[SteamId, string | null][]>("steam_avatars", { ids }),
};

export function onHltvDone(cb: (r: { ok: boolean; matched?: number; error?: string }) => void): Promise<UnlistenFn> {
  return listen<{ ok: boolean; matched?: number; error?: string }>("hltv-done", (e) => cb(e.payload));
}

export function onToolProgress(cb: (p: { tool: string; received: number; total: number }) => void): Promise<UnlistenFn> {
  return listen<{ tool: string; received: number; total: number }>("tool-progress", (e) => cb(e.payload));
}

export function onToolsAutoInstall(cb: (running: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("tools-auto-install", (e) => cb(e.payload));
}

export function onJobUpdate(cb: (job: Job) => void): Promise<UnlistenFn> {
  return listen<Job>("job-update", (e) => cb(e.payload));
}

export function onClipCreated(cb: (clip: Clip) => void): Promise<UnlistenFn> {
  return listen<Clip>("clip-created", (e) => cb(e.payload));
}

/** Normalises any rejected invoke into a user-facing message. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return "Unexpected error";
}
