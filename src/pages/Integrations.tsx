import { CheckCircle2, CircleDashed, ExternalLink } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, Tag } from "../components/ui";
import { api } from "../lib/ipc";
import type { EnvironmentStatus } from "../lib/types";
import { t } from "../lib/i18n";

export function Integrations() {
  const settings = useApp((s) => s.settings);
  const go = useApp((s) => s.go);
  const [env, setEnv] = useState<EnvironmentStatus | null>(null);
  useEffect(() => {
    api.environment().then(setEnv).catch(() => setEnv(null));
  }, []);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle title={t("Integrations")} subtitle={t("Accounts and local game detection.")} />
      <div className="grid grid-cols-2 gap-4">
        <Card className="p-5">
          <div className="flex items-center justify-between">
            <h2 className="text-[17px] font-semibold">{t("Steam")}</h2>
            {settings?.steam_id ? <Tag tone="success">{t("Linked")}</Tag> : <Tag tone="neutral">{t("Not linked")}</Tag>}
          </div>
          <ul className="mt-4 space-y-2 text-[13px]">
            <li className="flex items-center gap-2">
              {env?.steam_path ? <CheckCircle2 className="size-4 text-success" /> : <CircleDashed className="size-4 text-faint" />}
              Steam install: <span className="truncate text-muted">{env?.steam_path ?? "not found"}</span>
            </li>
            <li className="flex items-center gap-2">
              {env?.cs2_path ? <CheckCircle2 className="size-4 text-success" /> : <CircleDashed className="size-4 text-faint" />}
              CS2 install: <span className="truncate text-muted">{env?.cs2_path ?? "not found"}</span>
            </li>
            <li className="flex items-center gap-2">
              {settings?.steam_id ? <CheckCircle2 className="size-4 text-success" /> : <CircleDashed className="size-4 text-faint" />}
              SteamID64: <span className="tabular text-muted">{settings?.steam_id ?? "not set"}</span>
            </li>
          </ul>
          <p className="mt-4 text-[12px] text-muted">
            {t("Your SteamID is used to preselect you in every imported match. Sign-in with Steam (OpenID) is on the roadmap; no password is ever requested.")}
          </p>
          <Button className="mt-4" onClick={() => go("settings")}>{t("Set SteamID")}</Button>
        </Card>
        <Card className="p-5">
          <div className="flex items-center justify-between">
            <h2 className="text-[17px] font-semibold">{t("FACEIT")}</h2>
            <Tag tone="neutral">{t("Roadmap")}</Tag>
          </div>
          <p className="mt-4 text-[13px] text-muted">
            Match history and demo downloads require FACEIT's official Data / Downloads API access, which is granted per application. Until that access is approved, download
            the demo from your FACEIT match room and import the .dem file — the clipping pipeline is identical.
          </p>
          <a className="mt-4 inline-flex items-center gap-1.5 text-[13px] text-accent-text hover:underline" href="https://docs.faceit.com/" target="_blank" rel="noreferrer">
            {t("FACEIT developer docs")} <ExternalLink className="size-3.5" />
          </a>
        </Card>
      </div>
    </div>
  );
}
