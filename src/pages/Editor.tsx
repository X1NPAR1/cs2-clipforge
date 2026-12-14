import { convertFileSrc } from "@tauri-apps/api/core";
import { Film, FolderOpen, Plus, Save, Scissors, X } from "lucide-react";
import { VideoPlayer, type VideoPlayerHandle } from "../components/VideoPlayer";
import type { Clip } from "../lib/types";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, EmptyState, ErrorBanner, Select } from "../components/ui";
import { formatDuration } from "../lib/format";
import { api, errorMessage } from "../lib/ipc";
import { t } from "../lib/i18n";
import { DEFAULT_DRAFT, MontageEditor } from "../features/montage/MontageEditor";

const PROJECTS_KEY = "clipforge.montage.projects";

/** A full-match recording gets its own montage project: the match, a 7 s fade, then the e-sports ending. */
export function addFullMatchProject(clip: Clip) {
  const key = `clipforge.montage.full.${clip.id}`;
  try {
    const draft = {
      title: "",
      items: [{ clip_id: clip.id, in_s: 0, out_s: clip.duration_s, speed: 1, transition: "fade", transition_s: 0 }],
      scoreboard_on: true,
      fade_out_s: 7,
    };
    localStorage.setItem(key, JSON.stringify(draft));
    const p = loadProjects();
    if (!p.list.some((x) => x.key === key)) p.list.push({ key, name: `${clip.map.replace("de_", "")} – full match` });
    p.active = key;
    saveProjects(p);
  } catch {
    /* storage unavailable */
  }
}
interface Project {
  key: string;
  name: string;
}
interface Projects {
  active: string;
  list: Project[];
}
function loadProjects(): Projects {
  try {
    const p = JSON.parse(localStorage.getItem(PROJECTS_KEY) ?? "null") as Projects | null;
    if (p?.list?.length) return p;
  } catch {
    /* fall through */
  }
  // The draft from before projects existed becomes the first one.
  return { active: DEFAULT_DRAFT, list: [{ key: DEFAULT_DRAFT, name: "1" }] };
}
function saveProjects(p: Projects) {
  try {
    localStorage.setItem(PROJECTS_KEY, JSON.stringify(p));
  } catch {
    /* storage unavailable */
  }
}

export function Editor() {
  const [tab, setTab] = useState<"montage" | "trim">(() => (useApp.getState().editorClipId ? "trim" : "montage"));
  const [projects, setProjectsState] = useState<Projects>(loadProjects);
  const [showMine, setShowMine] = useState(false);
  const setProjects = (p: Projects) => {
    saveProjects(p);
    setProjectsState(p);
  };
  const addProject = () => {
    const n = Math.max(0, ...projects.list.map((p) => Number(p.name) || 0)) + 1;
    const key = `clipforge.montage.p-${Date.now().toString(36)}`;
    setProjects({ active: key, list: [...projects.list, { key, name: String(n) }] });
    setTab("montage");
  };
  const closeProject = (key: string) => {
    if (projects.list.length < 2 || !window.confirm(t("Close this montage? Its timeline is removed; exported videos stay."))) return;
    const list = projects.list.filter((p) => p.key !== key);
    try {
      localStorage.removeItem(key);
    } catch {
      /* ignore */
    }
    setProjects({ active: projects.active === key ? list[list.length - 1].key : projects.active, list });
  };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle
        title={t("Editor")}
        subtitle={tab === "montage" ? t("Build a frag movie: order clips, add transitions, slow-mo, music and a color look.") : t("Trimming saves a new file; the original is kept.")}
        actions={
          <div className="flex items-center gap-2">
          {tab === "montage" && (
            <div className="flex max-w-[520px] items-center gap-1 overflow-x-auto rounded-lg border border-line bg-s2 p-1">
              {projects.list.map((p) => (
                <span
                  key={p.key}
                  className={projects.active === p.key ? "flex h-8 shrink-0 items-center rounded-md bg-s1 pl-3 text-[13px] font-medium shadow" : "flex h-8 shrink-0 items-center rounded-md pl-3 text-[13px] text-muted hover:text-fg"}
                >
                  <button onClick={() => setProjects({ ...projects, active: p.key })}>{t("Montage {n}", { n: p.name })}</button>
                  {projects.list.length > 1 ? (
                    <button aria-label={t("Close montage")} title={t("Close montage")} onClick={() => closeProject(p.key)} className="ml-1 grid size-6 place-items-center rounded text-muted hover:text-danger">
                      <X className="size-3.5" />
                    </button>
                  ) : (
                    <span className="w-3" />
                  )}
                </span>
              ))}
              <button aria-label={t("New montage")} title={t("New montage")} onClick={addProject} className="grid size-8 shrink-0 place-items-center rounded-md text-muted hover:bg-s1 hover:text-accent">
                <Plus className="size-4" />
              </button>
            </div>
          )}
          <Button size="sm" icon={Film} onClick={() => setShowMine(true)}>
            {t("My montages")}
          </Button>
          <div role="tablist" className="flex gap-1 rounded-lg border border-line bg-s2 p-1">
            {(["montage", "trim"] as const).map((k) => (
              <button
                key={k}
                role="tab"
                aria-selected={tab === k}
                onClick={() => setTab(k)}
                className={tab === k ? "h-8 rounded-md bg-s1 px-4 text-[13px] font-medium shadow" : "h-8 rounded-md px-4 text-[13px] text-muted hover:text-fg"}
              >
                {k === "montage" ? t("Montage") : t("Trim")}
              </button>
            ))}
          </div>
          </div>
        }
      />
      {tab === "montage" ? <MontageEditor key={projects.active} draftKey={projects.active} /> : <TrimEditor />}
      {showMine && <MyMontages onClose={() => setShowMine(false)} />}
    </div>
  );
}

function TrimEditor() {
  const clips = useApp((s) => s.clips);
  const clipId = useApp((s) => s.editorClipId);
  const openInEditor = useApp((s) => s.openInEditor);
  const addClip = useApp((s) => s.addClip);
  const go = useApp((s) => s.go);
  const ready = (clips ?? []).filter((c) => c.status === "completed");
  const clip = ready.find((c) => c.id === clipId) ?? null;

  const player = useRef<VideoPlayerHandle>(null);
  const [range, setRange] = useState<[number, number]>([0, 0]);
  const [time, setTime] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<Clip | null>(null);

  useEffect(() => {
    if (clip) setRange([0, clip.duration_s]);
    setSaved(null);
    setError(null);
  }, [clip?.id]);

  if (ready.length === 0) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <Card className="flex-1">
          <EmptyState icon={Scissors} title={t("Nothing to edit yet")} body={t("Generate clips first; then trim them here.")} action={<Button onClick={() => go("home")}>{t("Generate clips")}</Button>} />
        </Card>
      </div>
    );
  }

  const dur = clip?.duration_s ?? 0;
  const pct = (v: number) => (dur ? (v / dur) * 100 : 0);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex justify-end">
        <Select
          label={t("Clip")}
          className="w-80"
          value={clip?.id ?? ""}
          onChange={(id) => openInEditor(id)}
          options={[...(clip ? [] : [{ value: "", label: t("Choose a clip…") }]), ...ready.map((c) => ({ value: c.id, label: c.path.split(/[\\/]/).pop() ?? c.id }))]}
        />
      </div>
      <Card className="flex min-h-0 flex-1 flex-col gap-4 p-4">
        {!clip ? (
          <p className="py-10 text-center text-[13px] text-muted">{t("Choose a clip to edit.")}</p>
        ) : (
          <>
            <VideoPlayer ref={player} key={clip.id} src={convertFileSrc(clip.path)} range={range} onTime={setTime} className="min-h-0 flex-1 border border-line" />
            <div>
              <div className="relative h-10 rounded-lg border border-line bg-s2">
                <div className="absolute inset-y-0 rounded-lg border-2 border-accent bg-accent-soft" style={{ left: `${pct(range[0])}%`, right: `${100 - pct(range[1])}%` }} />
                <div className="absolute inset-y-0 w-0.5 bg-fg" style={{ left: `${pct(time)}%` }} />
              </div>
              <div className="mt-3 grid grid-cols-2 gap-4">
                {(["In", "Out"] as const).map((label, i) => (
                  <label key={label} className="block text-[12px] text-muted">
                    {label}: <span className="tabular text-fg">{range[i].toFixed(2)}s</span>
                    <input
                      type="range"
                      min={0}
                      max={dur}
                      step={0.01}
                      value={range[i]}
                      aria-label={`Trim ${label.toLowerCase()} point`}
                      onChange={(e) => {
                        const v = Number(e.target.value);
                        setRange(([a, b]) => (i === 0 ? [Math.min(v, b - 0.1), b] : [a, Math.max(v, a + 0.1)]));
                        player.current?.seek(v);
                      }}
                      className="mt-1 w-full accent-[var(--accent)]"
                    />
                  </label>
                ))}
              </div>
            </div>
            {error && <ErrorBanner message={error} />}
            {saved && (
              <div className="flex items-center justify-between gap-2 rounded-lg border border-success/40 bg-success/10 px-3 py-2 text-[13px]">
                <span className="truncate">
                  {t("Saved as")} {saved.path.split(/[\/]/).pop()}
                </span>
                <Button size="sm" icon={FolderOpen} onClick={() => api.revealClip(saved.id).catch((e) => setError(errorMessage(e)))}>
                  {t("Go to video")}
                </Button>
              </div>
            )}
            <div className="flex items-center justify-between">
              <span className="tabular text-[13px] text-muted">{t("Selection")}: {formatDuration(range[1] - range[0])} / {formatDuration(dur)}</span>
              <Button
                variant="primary"
                icon={Save}
                loading={saving}
                disabled={range[0] <= 0.01 && range[1] >= dur - 0.01}
                onClick={async () => {
                  setSaving(true);
                  setError(null);
                  try {
                    const c = await api.trimClip(clip.id, range[0], range[1]);
                    addClip(c);
                    setSaved(c);
                  } catch (e) {
                    setError(errorMessage(e));
                  } finally {
                    setSaving(false);
                  }
                }}
              >
                {t("Save as new clip")}
              </Button>
            </div>
          </>
        )}
      </Card>
    </div>
  );
}

/** Every exported montage, newest first, with a player. */
function MyMontages({ onClose }: { onClose: () => void }) {
  const clips = useApp((s) => s.clips);
  const list = (clips ?? []).filter((c) => c.category === "montage" && c.status === "completed").sort((a, b) => b.created_at.localeCompare(a.created_at));
  const [cur, setCur] = useState<Clip | null>(list[0] ?? null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/70 p-6" onClick={onClose}>
      <div className="flex h-full max-h-[820px] w-full max-w-[1300px] flex-col rounded-xl border border-line bg-s1 p-4" onClick={(e) => e.stopPropagation()}>
        <div className="mb-3 flex items-center justify-between">
          <h2 className="text-[17px] font-semibold">{t("My montages")}</h2>
          <Button size="sm" variant="ghost" icon={X} onClick={onClose}>
            {t("Close")}
          </Button>
        </div>
        {list.length === 0 ? (
          <p className="py-16 text-center text-[13px] text-muted">{t("No exported montages yet.")}</p>
        ) : (
          <div className="grid min-h-0 flex-1 grid-cols-[280px_minmax(0,1fr)] gap-4">
            <div className="min-h-0 space-y-1.5 overflow-y-auto pr-1">
              {list.map((c) => (
                <button
                  key={c.id}
                  onClick={() => setCur(c)}
                  className={`flex w-full items-center gap-2 rounded-lg border p-1.5 text-left ${cur?.id === c.id ? "border-accent" : "border-line hover:border-accent/60"}`}
                >
                  <span className="h-11 w-20 shrink-0 overflow-hidden rounded-md bg-black">{c.thumbnail && <img src={convertFileSrc(c.thumbnail)} alt="" className="size-full object-cover" />}</span>
                  <span className="min-w-0">
                    <span className="block truncate text-[12px] font-medium">{c.pov_name}</span>
                    <span className="block text-[11px] text-muted">
                      {new Date(c.created_at).toLocaleString()} · {formatDuration(c.duration_s)}
                    </span>
                  </span>
                </button>
              ))}
            </div>
            {cur && (
              <div className="flex min-h-0 flex-col gap-2">
                <VideoPlayer key={cur.id} src={convertFileSrc(cur.path)} className="min-h-0 flex-1 border border-line" />
                {error && <ErrorBanner message={error} />}
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-[12px] text-muted">{cur.path}</span>
                  <Button size="sm" icon={FolderOpen} onClick={() => api.revealClip(cur.id).catch((e) => setError(errorMessage(e)))}>
                    {t("Go to video")}
                  </Button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
