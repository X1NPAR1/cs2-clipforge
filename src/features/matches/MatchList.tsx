import { open } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { CheckCircle2, Circle, FileUp, RefreshCw, Swords } from "lucide-react";
import { useState } from "react";
import { useApp } from "../../app/store";
import { Button, Card, CardHeader, EmptyState, ErrorBanner, IconButton, Spinner } from "../../components/ui";
import { formatDate, mapName } from "../../lib/format";
import { api, errorMessage } from "../../lib/ipc";
import type { MatchSummary } from "../../lib/types";
import { MapTile } from "./MapTile";
import { t } from "../../lib/i18n";

export function useImport() {
  const loadMatches = useApp((s) => s.loadMatches);
  const selectMatch = useApp((s) => s.selectMatch);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function importPaths(paths: string[]) {
    if (paths.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      const imported = await api.importDemos(paths);
      await loadMatches();
      if (imported[0]) selectMatch(imported[0].id);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function pick() {
    const picked = await open({ multiple: true, filters: [{ name: "CS2 demo", extensions: ["dem"] }] });
    if (picked) await importPaths(Array.isArray(picked) ? picked : [picked]);
  }

  return { busy, error, pick, importPaths };
}

export function matchesFilter(m: MatchSummary, q: string) {
  if (!q) return true;
  const s = q.toLowerCase();
  return [m.map, m.team_a, m.team_b, m.file_name, m.server_name].some((v) => v.toLowerCase().includes(s));
}

export function MatchList() {
  const matches = useApp((s) => s.matches);
  const error = useApp((s) => s.matchesError);
  const selected = useApp((s) => s.selectedMatchId);
  const select = useApp((s) => s.selectMatch);
  const reload = useApp((s) => s.loadMatches);
  const search = useApp((s) => s.search);
  const imp = useImport();
  const visible = matches?.filter((m) => matchesFilter(m, search)) ?? [];

  return (
    <Card className="flex h-full min-h-0 flex-col">
      <CardHeader
        title={t("Select Match")}
        subtitle={matches ? t("{n} demos imported", { n: matches.length }) : undefined}
        action={
          <div className="flex items-center gap-1">
            <IconButton icon={RefreshCw} label={t("Refresh")} onClick={reload} />
            <Button size="sm" icon={FileUp} loading={imp.busy} onClick={imp.pick}>
              {t("Import")}
            </Button>
          </div>
        }
      />
      {(imp.error || error) && <div className="px-4 pb-2"><ErrorBanner message={imp.error ?? error ?? ""} onRetry={error ? reload : undefined} /></div>}
      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 pb-3">
        {imp.busy && <Spinner label={t("Parsing demo… this takes a few seconds per map")} />}
        {!matches && !error && <Spinner label={t("Loading matches…")} />}
        {matches && matches.length === 0 && !imp.busy && (
          <EmptyState icon={Swords} title={t("No matches yet")} body={t("Import a CS2 .dem file (drag & drop works too) or connect Steam / FACEIT.")} action={<Button variant="primary" icon={FileUp} onClick={imp.pick}>{t("Import demo")}</Button>} />
        )}
        {matches && matches.length > 0 && visible.length === 0 && <p className="py-6 text-center text-[13px] text-muted">No matches for “{search}”.</p>}
        {visible.map((m) => {
          const active = m.id === selected;
          return (
            <button
              key={m.id}
              onClick={() => select(m.id)}
              aria-pressed={active}
              className={clsx(
                "flex w-full items-center gap-3 rounded-xl border p-2 text-left transition-colors",
                active ? "border-accent bg-accent-soft" : "border-line bg-s2 hover:border-line-strong",
              )}
            >
              <MapTile map={m.map} className="h-14 w-[84px]" />
              <div className="min-w-0 flex-1">
                <p className="truncate text-[14px] font-medium">{mapName(m.map)}</p>
                <p className="tabular mt-0.5 text-[13px]">
                  <span className="font-semibold">{m.score_ct}</span>
                  <span className="text-muted"> – </span>
                  <span className="font-semibold">{m.score_t}</span>
                  <span className="ml-2 text-[10px] font-bold tracking-wider text-accent-text uppercase">{m.source}</span>
                </p>
                <p className="truncate text-[11px] text-muted">
                  {m.team_a} vs {m.team_b} · {formatDate(m.demo_date ?? m.imported_at)}
                </p>
              </div>
              {active ? <CheckCircle2 className="size-5 shrink-0 text-accent" /> : <Circle className="size-5 shrink-0 text-faint" />}
            </button>
          );
        })}
      </div>
    </Card>
  );
}
