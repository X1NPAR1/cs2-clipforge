import { create } from "zustand";
import { api, errorMessage } from "../lib/ipc";
import type { AppSettings, Clip, Job, MatchSummary } from "../lib/types";

export type Page = "home" | "matches" | "clips" | "editor" | "queue" | "integrations" | "settings";

interface AppState {
  page: Page;
  settings: AppSettings | null;
  settingsError: string | null;
  matches: MatchSummary[] | null;
  matchesError: string | null;
  jobs: Job[];
  clips: Clip[] | null;
  clipsError: string | null;
  selectedMatchId: string | null;
  editorClipId: string | null;
  search: string;

  go: (page: Page) => void;
  setSearch: (s: string) => void;
  selectMatch: (id: string | null) => void;
  openInEditor: (clipId: string) => void;
  loadSettings: () => Promise<void>;
  updateSettings: (patch: (s: AppSettings) => AppSettings) => Promise<void>;
  loadMatches: () => Promise<void>;
  loadJobs: () => Promise<void>;
  loadClips: () => Promise<void>;
  upsertJob: (job: Job) => void;
  addClip: (clip: Clip) => void;
}

export const useApp = create<AppState>((set, get) => ({
  page: "home",
  settings: null,
  settingsError: null,
  matches: null,
  matchesError: null,
  jobs: [],
  clips: null,
  clipsError: null,
  selectedMatchId: null,
  editorClipId: null,
  search: "",

  go: (page) => set({ page }),
  setSearch: (search) => set({ search }),
  selectMatch: (selectedMatchId) => set({ selectedMatchId }),
  openInEditor: (editorClipId) => set({ editorClipId, page: "editor" }),

  loadSettings: async () => {
    try {
      const settings = await api.getSettings();
      applyTheme(settings.theme);
      set({ settings, settingsError: null });
    } catch (e) {
      set({ settingsError: errorMessage(e) });
    }
  },
  updateSettings: async (patch) => {
    const current = get().settings;
    if (!current) return;
    const next = patch(current);
    applyTheme(next.theme);
    set({ settings: next });
    try {
      await api.saveSettings(next);
    } catch (e) {
      set({ settings: current, settingsError: errorMessage(e) });
      applyTheme(current.theme);
    }
  },
  loadMatches: async () => {
    try {
      const matches = await api.listMatches();
      set((s) => ({
        matches,
        matchesError: null,
        selectedMatchId: s.selectedMatchId && matches.some((m) => m.id === s.selectedMatchId) ? s.selectedMatchId : (matches[0]?.id ?? null),
      }));
    } catch (e) {
      set({ matchesError: errorMessage(e) });
    }
  },
  loadJobs: async () => {
    try {
      set({ jobs: await api.listJobs() });
    } catch {
      /* jobs view shows its own error when it refetches */
    }
  },
  loadClips: async () => {
    try {
      set({ clips: await api.listClips(), clipsError: null });
    } catch (e) {
      set({ clipsError: errorMessage(e) });
    }
  },
  upsertJob: (job) =>
    set((s) => {
      const i = s.jobs.findIndex((j) => j.id === job.id);
      const jobs = i === -1 ? [job, ...s.jobs] : s.jobs.map((j) => (j.id === job.id ? job : j));
      return { jobs };
    }),
  addClip: (clip) => set((s) => ({ clips: s.clips ? [clip, ...s.clips.filter((c) => c.id !== clip.id)] : [clip] })),
}));

export function applyTheme(theme: "dark" | "light") {
  document.documentElement.dataset.theme = theme;
}
