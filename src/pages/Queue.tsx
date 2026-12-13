import { ListVideo } from "lucide-react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, EmptyState } from "../components/ui";
import { isActive, JobRow } from "../features/queue/QueueList";
import { t } from "../lib/i18n";

export function Queue() {
  const jobs = useApp((s) => s.jobs);
  const go = useApp((s) => s.go);
  const active = jobs.filter(isActive);
  const done = jobs.filter((j) => !isActive(j));

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle title={t("Processing Queue")} subtitle={t("CS2 capture runs one job at a time; parsing and encoding run in the background.")} />
      <Card className="min-h-0 flex-1 overflow-y-auto p-4">
        {jobs.length === 0 ? (
          <EmptyState icon={ListVideo} title={t("No jobs yet")} body={t("Jobs appear here when you start clipping a match.")} action={<Button variant="primary" onClick={() => go("home")}>{t("Generate clips")}</Button>} />
        ) : (
          <div className="space-y-6">
            {active.length > 0 && (
              <section>
                <h2 className="mb-2 text-[13px] font-semibold text-muted">{t("Active")}</h2>
                <div className="grid gap-2 lg:grid-cols-2">{active.map((j) => <JobRow key={j.id} job={j} />)}</div>
              </section>
            )}
            {done.length > 0 && (
              <section>
                <h2 className="mb-2 text-[13px] font-semibold text-muted">{t("Finished")}</h2>
                <div className="grid gap-2 lg:grid-cols-2">{done.map((j) => <JobRow key={j.id} job={j} />)}</div>
              </section>
            )}
          </div>
        )}
      </Card>
    </div>
  );
}
