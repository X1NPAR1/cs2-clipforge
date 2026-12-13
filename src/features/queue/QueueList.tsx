import { Ban, RotateCcw, Trash2 } from "lucide-react";
import { useApp } from "../../app/store";
import { IconButton, Progress, Tag } from "../../components/ui";
import { api } from "../../lib/ipc";
import { mapName } from "../../lib/format";
import type { Job, JobState } from "../../lib/types";
import { t } from "../../lib/i18n";

export const STATE_LABEL: Record<JobState, string> = {
  waiting: "Waiting",
  parsing: "Parsing",
  planning: "Planning",
  preparing_pov: "Preparing POV",
  rendering_user_pov: "Rendering player POV",
  rendering_enemy_pov: "Rendering enemy POV",
  encoding: "Encoding",
  validating: "Validating",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
};

export const isActive = (j: Job) => !["completed", "failed", "cancelled"].includes(j.state);

export function JobRow({ job, compact }: { job: Job; compact?: boolean }) {
  const upsert = useApp((s) => s.upsertJob);
  const loadJobs = useApp((s) => s.loadJobs);
  const tone = job.state === "failed" ? "danger" : job.state === "completed" ? "success" : job.state === "cancelled" ? "neutral" : "accent";
  return (
    <div className="rounded-xl border border-line bg-s2 p-3">
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="truncate text-[14px] font-medium">
            {mapName(job.map)} – {job.player_name}
          </p>
          <p className="tabular mt-0.5 text-[12px] text-muted">
            {job.clips_done}/{job.clips_total} clips
          </p>
        </div>
        <Tag tone={tone}>{t(STATE_LABEL[job.state])}</Tag>
        {!compact && isActive(job) && <IconButton icon={Ban} label={t("Cancel job")} onClick={() => api.cancelJob(job.id)} />}
        {!compact && job.state === "failed" && <IconButton icon={RotateCcw} label={t("Retry job")} onClick={async () => upsert(await api.retryJob(job.id))} />}
        {!compact && !isActive(job) && (
          <IconButton
            icon={Trash2}
            label={t("Remove from queue")}
            onClick={async () => {
              await api.removeJob(job.id);
              await loadJobs();
            }}
          />
        )}
      </div>
      {isActive(job) && (
        <div className="mt-2.5">
          <Progress value={job.progress} />
        </div>
      )}
      {job.message && isActive(job) && <p className="mt-1.5 truncate text-[11px] text-muted">{job.message}</p>}
      {job.error && <p className="mt-1.5 text-[12px] text-danger">{job.error}</p>}
    </div>
  );
}
