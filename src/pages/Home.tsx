import { HardDrive, ListVideo } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../app/store";
import { Card, CardHeader, EmptyState, ErrorBanner, Progress } from "../components/ui";
import { GeneratePanel } from "../features/generate/GeneratePanel";
import { MatchList } from "../features/matches/MatchList";
import { JobRow } from "../features/queue/QueueList";
import { formatBytes } from "../lib/format";
import { api, errorMessage } from "../lib/ipc";
import type { EnvironmentStatus, MatchDetail } from "../lib/types";
import { t } from "../lib/i18n";

export function useMatchDetail(id: string | null) {
  const [detail, setDetail] = useState<MatchDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    setDetail(null);
    setError(null);
    if (id) api.getMatch(id).then((d) => !cancelled && setDetail(d)).catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [id]);
  return { detail, error };
}

export function Home() {
  const selected = useApp((s) => s.selectedMatchId);
  const jobs = useApp((s) => s.jobs);
  const clips = useApp((s) => s.clips);
  const go = useApp((s) => s.go);
  const { detail, error } = useMatchDetail(selected);
  const [env, setEnv] = useState<EnvironmentStatus | null>(null);
  useEffect(() => {
    api.environment().then(setEnv).catch(() => setEnv(null));
  }, [jobs.length]);

  const used = clips?.reduce((a, c) => a + c.size_bytes, 0) ?? 0;

  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(300px,0.9fr)_minmax(460px,1.9fr)_minmax(280px,0.85fr)] gap-4">
      <MatchList />
      <div className="flex min-h-0 flex-col gap-3">
        {error && <ErrorBanner message={error} />}
        <div className="min-h-0 flex-1">
          <GeneratePanel match={detail} />
        </div>
      </div>
      <div className="flex min-h-0 flex-col gap-4">
        <Card className="flex min-h-0 flex-1 flex-col">
          <CardHeader title={t("Clip Queue")} action={jobs.length > 0 ? <button className="text-[12px] text-muted hover:text-fg" onClick={() => go("queue")}>{t("View all")}</button> : undefined} />
          <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 pb-3">
            {jobs.length === 0 ? (
              <EmptyState icon={ListVideo} title={t("Queue is empty")} body={t("Pick a match, choose a player and press Start Clipping.")} />
            ) : (
              jobs.slice(0, 6).map((j) => <JobRow key={j.id} job={j} compact />)
            )}
          </div>
        </Card>
        <Card className="p-4">
          <div className="flex items-center justify-between">
            <h2 className="flex items-center gap-2 text-[15px] font-semibold">
              <HardDrive className="size-4 text-muted" /> {t("Storage")}
            </h2>
            <span className="tabular text-[12px] text-muted">
              {formatBytes(used)} clips{env?.disk_free_bytes != null && ` · ${formatBytes(env.disk_free_bytes)} free`}
            </span>
          </div>
          {env?.disk_free_bytes != null && (
            <div className="mt-3">
              <Progress value={used / (used + env.disk_free_bytes)} />
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
