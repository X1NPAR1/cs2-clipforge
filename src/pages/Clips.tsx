import { convertFileSrc } from "@tauri-apps/api/core";
import clsx from "clsx";
import { Check, Film, FolderOpen, Pencil, Play, Scissors, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { VideoPlayer } from "../components/VideoPlayer";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, EmptyState, ErrorBanner, IconButton, Select, Spinner, Tag } from "../components/ui";
import { formatBytes, formatDate, formatDuration, mapName, tagLabel } from "../lib/format";
import { api, errorMessage } from "../lib/ipc";
import type { Clip } from "../lib/types";
import { t } from "../lib/i18n";

type Filter = "all" | "user" | "enemy" | "failed";

export function Clips() {
  const clips = useApp((s) => s.clips);
  const error = useApp((s) => s.clipsError);
  const reload = useApp((s) => s.loadClips);
  const search = useApp((s) => s.search);
  const openInEditor = useApp((s) => s.openInEditor);
  const [filter, setFilter] = useState<Filter>("all");
  const [active, setActive] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [opError, setOpError] = useState<string | null>(null);

  const visible = useMemo(() => {
    const q = search.toLowerCase();
    return (clips ?? []).filter(
      (c) =>
        (filter === "all" || (filter === "failed" ? c.status === "failed" : c.pov === filter && c.status === "completed")) &&
        (!q || [c.pov_name, c.map, c.weapon, c.category, c.path].some((v) => v.toLowerCase().includes(q))),
    );
  }, [clips, filter, search]);
  const [deleting, setDeleting] = useState<Set<string>>(new Set());
  const current = visible.find((c) => c.id === active && !deleting.has(c.id)) ?? visible.find((c) => !deleting.has(c.id)) ?? null;

  async function run(op: () => Promise<unknown>) {
    try {
      setOpError(null);
      await op();
      await reload();
    } catch (e) {
      setOpError(errorMessage(e));
    }
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle
        title={t("Clip Library")}
        subtitle={clips ? t("{n} clips", { n: clips.length }) : undefined}
        actions={
          <>
            <Select<Filter>
              label={t("Filter clips")}
              value={filter}
              onChange={setFilter}
              className="w-44"
              options={[
                { value: "all", label: t("All clips") },
                { value: "user", label: "Player POV" },
                { value: "enemy", label: "Enemy POV" },
                { value: "failed", label: t("Failed") },
              ]}
            />
            {selected.size > 0 &&
              (confirmDelete ? (
                <Button variant="danger" icon={Trash2} onClick={() => run(async () => {
                    const ids = [...selected];
                    // Close the preview first so the video file is not locked by the player.
                    setDeleting(new Set(ids));
                    setConfirmDelete(false);
                    await new Promise((r) => setTimeout(r, 300));
                    try {
                      await api.deleteClips(ids);
                      setSelected(new Set());
                    } finally {
                      setDeleting(new Set());
                    }
                  })}>
                  {t("Move {n} to Recycle Bin", { n: selected.size })}
                </Button>
              ) : (
                <Button icon={Trash2} onClick={() => setConfirmDelete(true)}>
                  {t("Delete {n}", { n: selected.size })}
                </Button>
              ))}
          </>
        }
      />
      {(error || opError) && <div className="mb-3"><ErrorBanner message={opError ?? error ?? ""} onRetry={reload} /></div>}
      <div className="grid min-h-0 flex-1 grid-cols-[1.4fr_1fr] gap-4">
        <Card className="min-h-0 overflow-y-auto p-3">
          {!clips && !error && <Spinner label={t("Loading clips…")} />}
          {clips && visible.length === 0 && <EmptyState icon={Film} title={clips.length ? t("No clips match") : t("No clips yet")} body={t("Generated clips land here after they pass validation.")} />}
          <div className="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
            {visible.filter((c) => !deleting.has(c.id)).map((c) => (
              <ClipCard
                key={c.id}
                clip={c}
                active={current?.id === c.id}
                checked={selected.has(c.id)}
                onOpen={() => setActive(c.id)}
                onCheck={() => {
                  setConfirmDelete(false);
                  setSelected((s) => {
                    const n = new Set(s);
                    if (n.has(c.id)) n.delete(c.id);
                    else n.add(c.id);
                    return n;
                  });
                }}
              />
            ))}
          </div>
        </Card>
        <Card className="flex min-h-0 flex-col overflow-y-auto p-4">
          {!current ? (
            <p className="py-10 text-center text-[13px] text-muted">{t("Select a clip to preview it.")}</p>
          ) : (
            <div className="space-y-4">
              {current.status === "completed" ? (
                <VideoPlayer key={current.id} src={convertFileSrc(current.path)} className="aspect-video w-full border border-line" />
              ) : (
                <ErrorBanner message={current.error ?? t("Render failed")} />
              )}
              {renaming === current.id ? (
                <RenameForm clip={current} onDone={(name) => run(async () => (name && (await api.renameClip(current.id, name)), setRenaming(null)))} />
              ) : (
                <div className="flex items-center gap-2">
                  <h2 className="min-w-0 flex-1 truncate text-[16px] font-semibold">{current.path.split(/[\\/]/).pop()}</h2>
                  <IconButton icon={Pencil} label={t("Rename")} onClick={() => setRenaming(current.id)} />
                  <IconButton icon={FolderOpen} label={t("Show in folder")} onClick={() => run(() => api.revealClip(current.id))} />
                  <IconButton icon={Scissors} label={t("Trim in editor")} onClick={() => openInEditor(current.id)} disabled={current.status !== "completed"} />
                </div>
              )}
              <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-[13px]">
                {[
                  ["POV", `${current.pov === "user" ? t("Player") : t("Enemy")} · ${current.pov_name}`],
                  ["Map", `${mapName(current.map)} · R${current.round}`],
                  ["Moment", `${current.category} · ${current.weapon}`],
                  ["Duration", formatDuration(current.duration_s)],
                  ["Video", `${current.width}×${current.height} @ ${current.fps}`],
                  ["Size", formatBytes(current.size_bytes)],
                  ["Created", formatDate(current.created_at)],
                ].map(([k, v]) => (
                  <div key={k}>
                    <dt className="text-[11px] text-faint">{k}</dt>
                    <dd className="truncate">{v}</dd>
                  </div>
                ))}
              </dl>
              {current.tags.length > 0 && <div className="flex flex-wrap gap-1">{current.tags.map((t) => <Tag key={t}>{tagLabel(t)}</Tag>)}</div>}
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}

function ClipCard({ clip, active, checked, onOpen, onCheck }: { clip: Clip; active: boolean; checked: boolean; onOpen: () => void; onCheck: () => void }) {
  return (
    <div className={clsx("group overflow-hidden rounded-xl border bg-s2", active ? "border-accent" : "border-line hover:border-line-strong")}>
      <button onClick={onOpen} className="relative block aspect-video w-full bg-s3">
        <Thumb src={clip.thumbnail} />
        <span className="tabular absolute right-1.5 bottom-1.5 rounded bg-black/75 px-1.5 text-[11px] text-white">{formatDuration(clip.duration_s)}</span>
        <Play className="absolute inset-0 m-auto size-8 text-white opacity-0 drop-shadow transition-opacity group-hover:opacity-90" />
      </button>
      <div className="flex items-start gap-2 p-2.5">
        <div className="min-w-0 flex-1">
          <p className="truncate text-[13px] font-medium">{mapName(clip.map)} – {clip.category}</p>
          <div className="mt-1 flex flex-wrap gap-1">
            {clip.status === "failed" ? <Tag tone="danger">{t("FAILED")}</Tag> : <Tag>{clip.pov === "user" ? "PLAYER POV" : "ENEMY POV"}</Tag>}
            <Tag tone="neutral">{clip.pov_name}</Tag>
          </div>
        </div>
        <button
          role="checkbox"
          aria-checked={checked}
          aria-label={t("Select clip")}
          onClick={onCheck}
          className={clsx("grid size-5 shrink-0 place-items-center rounded border", checked ? "border-accent bg-accent text-accent-fg" : "border-line-strong")}
        >
          {checked && <Check className="size-3.5" />}
        </button>
      </div>
    </div>
  );
}

function RenameForm({ clip, onDone }: { clip: Clip; onDone: (name: string | null) => void }) {
  const base = clip.path.split(/[\\/]/).pop()?.replace(/\.mp4$/i, "") ?? "";
  const [name, setName] = useState(base);
  return (
    <form
      className="flex gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        onDone(name.trim() && name.trim() !== base ? name.trim() : null);
      }}
    >
      <input autoFocus value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Escape" && onDone(null)} className="h-9 flex-1 rounded-lg border border-accent bg-s2 px-3 text-[13px] outline-none" />
      <Button type="submit" variant="primary">{t("Save")}</Button>
    </form>
  );
}

/** Clip cover with a placeholder when the image is missing or cannot be loaded. */
function Thumb({ src }: { src: string | null }) {
  const [broken, setBroken] = useState(false);
  if (!src || broken) return <Film className="m-auto size-6 text-faint" />;
  return <img src={convertFileSrc(src)} alt="" onError={() => setBroken(true)} className="size-full object-cover" />;
}
