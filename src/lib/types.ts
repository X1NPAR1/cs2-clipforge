// Mirrors the Rust domain model (serde snake_case). Keep in sync with src-tauri/crates/domain.

export type SteamId = string; // u64 serialised as string to avoid JS precision loss
export type Side = "t" | "ct";
export type Provenance = "confirmed" | "inferred";

export interface PlayerSummary {
  steamid: SteamId;
  name: string;
  start_side: Side | null;
  kills: number;
  deaths: number;
  headshot_kills: number;
}

export interface MatchSummary {
  id: string;
  file_name: string;
  path: string;
  source: "hltv" | "faceit" | "premier" | "competitive" | "wingman" | "imported";
  map: string;
  server_name: string;
  imported_at: string;
  demo_date: string | null;
  duration_s: number;
  tick_rate: number;
  rounds: number;
  score_ct: number;
  score_t: number;
  team_a: string;
  team_b: string;
  clip_count: number;
}

export interface MatchDetail extends MatchSummary {
  players: PlayerSummary[];
  default_player: SteamId | null;
  default_player_is_you: boolean;
  halves: [number, number][];
}

export interface Classification {
  tag: string;
  provenance: Provenance;
  rule: string | null;
}

export interface KillEvent {
  tick: number;
  round: number;
  victim: SteamId;
  victim_name: string;
  weapon: string;
  headshot: boolean;
  penetrated: number;
}

export interface Sequence {
  id: string;
  round: number;
  kind: "single" | "double" | "triple" | "quad" | "ace";
  kills: KillEvent[];
  tags: Classification[];
}

export interface PlannedClip {
  id: string;
  sequence_id: string;
  pov: "user" | "enemy";
  pov_steamid: SteamId;
  pov_name: string;
  round: number;
  start_tick: number;
  end_tick: number;
  duration_s: number;
  category: string;
  weapon: string;
  tags: string[];
  /** Full match: camera cuts in this round (first = opening shot). */
  switches?: { tick: number; target: SteamId; name: string }[];
}

export interface ClipPlan {
  player: SteamId;
  player_name: string;
  sequences: Sequence[];
  clips: PlannedClip[];
  total_duration_s: number;
}

export type ClipMode = "all_kills" | "multi_kills" | "best_moments" | "custom" | "every_eligible" | "match_recap" | "full_match";
export type Grouping = "individual" | "grouped" | "both";
export type PovSelection =
  | { type: "all_enemies" }
  | { type: "first_eliminated" }
  | { type: "picked"; victims: SteamId[] }
  | { type: "none" };

export interface PlanSettings {
  mode: ClipMode;
  grouping: Grouping;
  grouping_interval_s: number;
  user_pov: boolean;
  enemy_pov: PovSelection;
  user_pre_s: number;
  user_post_s: number;
  user_post_death_s: number;
  enemy_pre_s: number;
  enemy_post_s: number;
  round_end_tail_s: number;
  max_clips: number | null;
  custom: { min_kills: number; headshot_only: boolean; weapons: string[]; rounds: number[] };
  excluded?: string[];
  /** Full-match camera timing. */
  director?: { lead_kill_s: number; lead_death_s: number; min_shot_s: number };
}

// (PlanSettings.excluded is per-match UI state, sent with each plan request)
export interface RenderSettings {
  width: number;
  height: number;
  fps: number;
  codec: "h264" | "h265";
  encoder: "auto" | "nvenc" | "amf" | "qsv" | "software";
  crf: number;
  audio: boolean;
  show_hud: boolean;
  broadcast_hud?: boolean;
  xray?: boolean;
  crosshair_mode?: "default" | "own" | "pov";
  background: boolean;
  killfeed: "hidden" | "normal" | "persistent";
  killfeed_player_only: boolean;
  crosshair_code: string | null;
  output_dir: string;
  edits_dir: string;
  kill_slowmo: boolean;
  slowmo_speed: number;
  filename_template: string;
}

export interface AppSettings {
  theme: "dark" | "light";
  language: "en" | "tr";
  steam_id: SteamId | null;
  plan: PlanSettings;
  render: RenderSettings;
  check_updates: boolean;
  auto_update?: boolean;
}

export type JobState =
  | "waiting"
  | "parsing"
  | "planning"
  | "preparing_pov"
  | "rendering_user_pov"
  | "rendering_enemy_pov"
  | "encoding"
  | "validating"
  | "completed"
  | "failed"
  | "cancelled";

export interface Job {
  id: string;
  match_id: string;
  map: string;
  player_name: string;
  state: JobState;
  clips_total: number;
  clips_done: number;
  progress: number;
  message: string | null;
  error: string | null;
  created_at: string;
}

export interface Clip {
  id: string;
  match_id: string;
  job_id: string;
  path: string;
  thumbnail: string | null;
  pov: "user" | "enemy";
  pov_name: string;
  map: string;
  round: number;
  category: string;
  weapon: string;
  tags: string[];
  kill_times?: number[];
  death_times?: number[];
  duration_s: number;
  width: number;
  height: number;
  fps: number;
  size_bytes: number;
  created_at: string;
  status: "completed" | "failed";
  error: string | null;
}

export interface EnvironmentStatus {
  cs2_path: string | null;
  steam_path: string | null;
  hlae_path: string | null;
  ffmpeg_path: string | null;
  cs2_running: boolean;
  disk_free_bytes: number | null;
}

export interface PlayerStats {
  steamid: SteamId;
  name: string;
  start_side: "ct" | "t" | null;
  rounds: number;
  kills: number;
  deaths: number;
  assists: number;
  flash_assists: number;
  headshot_kills: number;
  hs_pct: number;
  kd: number;
  adr: number;
  kast: number;
  kpr: number;
  entry_kills: number;
  entry_deaths: number;
  trade_kills: number;
  multi: [number, number, number, number, number];
  clutches_won: number;
  clutches_played: number;
  utility_damage: number;
  enemies_flashed: number;
  flash_duration_s: number;
  wallbang_kills: number;
  awp_kills: number;
  plants: number;
  defuses: number;
  rating: number;
}

export interface MontageItem {
  clip_id: string;
  in_s: number;
  out_s: number;
  speed: number;
  transition: string;
  transition_s: number;
  kill_slowmo?: boolean;
  kill_times?: number[];
  tail_slow_s?: number;
}

export interface Montage {
  title: string;
  items: MontageItem[];
  music: string | null;
  music_start_s: number;
  music_end_s: number | null;
  music_fade_in_s: number;
  music_fade_out_s: number;
  temperature: number;
  saturation: number;
  contrast: number;
  brightness: number;
  music_volume: number;
  game_volume: number;
  look: string;
  letterbox: boolean;
  /** "wide" (default) or "bars". */
  letterbox_mode?: string;
  fade_in_s: number;
  fade_out_s: number;
  intro_text: string;
  width: number;
  height: number;
  fps: number;
  slowmo_speed: number;
  scoreboards: string[];
  /** UI only: show the boards (paths are filled at export). */
  scoreboard_on?: boolean;
  scoreboard_s: number;
  /** Montage time where the music starts. */
  music_offset_s: number;
  texts: TextLayer[];
  /** Footage from outside the clip library (items reference it by id). */
  media: ExtMedia[];
}

export interface TextLayer {
  id: string;
  text: string;
  start_s: number;
  dur_s: number;
  /** Centre, 0…1 of the frame. */
  x: number;
  y: number;
  /** Font height as a fraction of the frame height. */
  size: number;
  color: string;
  /** Image layer: picture path (size = height fraction). */
  image?: string | null;
  /** Custom fades (s); unset = automatic short fade. */
  fade_in_s?: number | null;
  fade_out_s?: number | null;
}

export interface ExtMedia {
  id: string;
  path: string;
  kind: "video" | "image";
  name: string;
  duration_s: number;
}

export interface FaceitMatch {
  match_id: string;
  map: string;
  started_at: number;
  team: string;
  opponent: string;
  score: string;
  won: boolean | null;
  demo_available: boolean;
}

export interface FaceitProfile {
  player_id: string;
  nickname: string;
  avatar: string;
  elo: number | null;
  level: number | null;
  steam_id: string | null;
  matches: FaceitMatch[];
}

export interface LocalDemo {
  path: string;
  name: string;
  size: number;
  modified: string;
}

export type SteamTab = "matchhistorypremier" | "matchhistorycompetitive" | "matchhistorywingman";

export interface SteamMatch {
  mode: string;
  map: string;
  date: string;
  duration: string;
  score: string;
  won: boolean | null;
  demo_url: string | null;
}

export interface SteamHistory {
  steam_id: string | null;
  matches: SteamMatch[];
  continue_token: string | null;
}

export interface AiProvider {
  id: string;
  name: string;
  key_url: string;
  has_key: boolean;
  models: string[];
}

export interface AiConfig {
  /** "auto" or a provider id. */
  provider: string;
  model: string;
  footer: string;
}

export interface AiSuggestion {
  title: string;
  description: string;
  provider: string;
  model: string;
}
