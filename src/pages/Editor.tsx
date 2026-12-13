import { convertFileSrc } from "@tauri-apps/api/core";
import { FolderOpen, Save, Scissors } from "lucide-react";
import { VideoPlayer, type VideoPlayerHandle } from "../components/VideoPlayer";
import type { Clip } from "../lib/types";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, EmptyState, ErrorBanner, Select } from "../components/ui";
import { formatDuration } from "../lib/format";
import { api, errorMessage } from "../lib/ipc";
import { t } from "../lib/i18n";
import { MontageEditor } from "../features/montage/MontageEditor";

export function Editor() {
  const [tab, setTab] = useState<"montage" | "trim">(() => (useApp.getState().editorClipId ? "trim" : "montage"));
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle
        title={t("Editor")}
        subtitle={tab === "montage" ? t("Build a frag movie: order clips, add transitions, slow-mo, music and a color look.") : t("Trimming saves a new file; the original is kept.")}
        actions={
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
        }
      />
      {tab === "montage" ? <MontageEditor /> : <TrimEditor />}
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
