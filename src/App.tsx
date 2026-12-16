import * as RTooltip from "@radix-ui/react-tooltip";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Download, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "./app/store";
import { NAV, Shell } from "./components/Shell";
import { Button, ErrorBanner, Progress, Spinner } from "./components/ui";
import { useImport } from "./features/matches/MatchList";
import { checkForUpdates, type UpdateStatus } from "./features/updater/updater";
import { onClipCreated, onJobUpdate, onToolProgress, onToolsAutoInstall } from "./lib/ipc";
import { addFullMatchProject } from "./pages/Editor";
import { Clips } from "./pages/Clips";
import { Editor } from "./pages/Editor";
import { Home } from "./pages/Home";
import { Integrations } from "./pages/Integrations";
import { Matches } from "./pages/Matches";
import { Queue } from "./pages/Queue";
import { Settings } from "./pages/Settings";
import { t } from "./lib/i18n";

function UpdateBanner({ status, onClose }: { status: UpdateStatus; onClose: () => void }) {
  if (status.state !== "available" && status.state !== "downloading") return null;
  return (
    <div className="fixed right-5 bottom-5 z-40 w-80 rounded-xl border border-line bg-s1 p-4 shadow-2xl">
      <div className="flex items-start justify-between gap-2">
        <p className="text-[14px] font-semibold">{t("Update available")}</p>
        {status.state === "available" && <button aria-label={t("Dismiss")} onClick={onClose} className="text-muted hover:text-fg"><X className="size-4" /></button>}
      </div>
      <p className="mt-1 text-[13px] text-muted">{status.message}</p>
      {status.state === "available" && status.notes && (
        <div className="mt-2 max-h-40 overflow-y-auto rounded-lg border border-line bg-s2 p-2 text-[12px] whitespace-pre-line">
          <p className="mb-1 font-medium">{t("What's new")}</p>
          {status.notes}
        </div>
      )}
      {status.state === "available" && <Button variant="primary" icon={Download} className="mt-3 w-full" onClick={status.install}>{t("Install and restart")}</Button>}
      {status.state === "downloading" && <div className="mt-3"><Progress value={status.progress} /></div>}
    </div>
  );
}

/** Tools download started by the installer's "install the required tools" box. */
function ToolsBanner() {
  const [p, setP] = useState<{ tool: string; received: number; total: number } | null>(null);
  useEffect(() => {
    const a = onToolProgress(setP);
    const b = onToolsAutoInstall((running) => { if (!running) setP(null); });
    return () => { a.then((f) => f()); b.then((f) => f()); };
  }, []);
  if (!p) return null;
  return (
    <div className="fixed left-5 bottom-5 z-40 w-80 rounded-xl border border-line bg-s1 p-4 shadow-2xl">
      <p className="text-[14px] font-semibold">{t("Installing required tools")}</p>
      <p className="mt-1 text-[13px] text-muted">{p.tool}</p>
      <div className="mt-3"><Progress value={p.total ? p.received / p.total : 0} /></div>
    </div>
  );
}

export default function App() {
  const page = useApp((s) => s.page);
  const settings = useApp((s) => s.settings);
  const settingsError = useApp((s) => s.settingsError);
  const { loadSettings, loadMatches, loadJobs, loadClips, upsertJob, addClip, go } = useApp.getState();
  const imp = useImport();
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    loadSettings().then(() => {
      const st = useApp.getState().settings;
      // Auto update installs at launch; otherwise a found update is announced with its notes.
      if (st?.auto_update)
        checkForUpdates((u) => {
          setUpdate(u);
          if (u.state === "available") u.install().catch(() => {});
        });
      else if (st?.check_updates) checkForUpdates(setUpdate);
    });
    loadMatches();
    loadJobs();
    loadClips();
    const subs = [onJobUpdate(upsertJob), onClipCreated((c) => {
        addClip(c);
        if (c.category === "full_match") addFullMatchProject(c);
      })];
    const drop = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "over" || e.payload.type === "enter") setDragging(true);
      else setDragging(false);
      if (e.payload.type === "drop") {
        const dems = e.payload.paths.filter((p) => p.toLowerCase().endsWith(".dem"));
        if (dems.length) {
          go("home");
          imp.importPaths(dems);
        }
      }
    });
    const keys = (e: KeyboardEvent) => {
      if (!e.ctrlKey) return;
      const nav = NAV.find((n) => n.key === e.key);
      if (nav) {
        e.preventDefault();
        go(nav.page);
      } else if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        document.getElementById("global-search")?.focus();
      }
    };
    window.addEventListener("keydown", keys);
    return () => {
      subs.forEach((p) => p.then((u) => u()));
      drop.then((u) => u());
      window.removeEventListener("keydown", keys);
    };
  }, []);

  return (
    <RTooltip.Provider>
      <Shell key={settings?.language ?? "en"}>
        {settingsError && <div className="mb-3"><ErrorBanner message={settingsError} onRetry={loadSettings} /></div>}
        {!settings && !settingsError ? (
          <Spinner label={t("Starting…")} />
        ) : (
          <>
            {page === "home" && <Home />}
            {page === "matches" && <Matches />}
            {page === "clips" && <Clips />}
            {page === "editor" && <Editor />}
            {page === "queue" && <Queue />}
            {page === "integrations" && <Integrations />}
            {page === "settings" && <Settings />}
          </>
        )}
      </Shell>
      {dragging && (
        <div className="pointer-events-none fixed inset-3 z-50 grid place-items-center rounded-2xl border-2 border-dashed border-accent bg-accent-soft text-[15px] font-semibold">
          {t("Drop .dem files to import")}
        </div>
      )}
      {imp.error && <div className="fixed bottom-5 left-1/2 z-50 w-[480px] -translate-x-1/2"><ErrorBanner message={imp.error} /></div>}
      <ToolsBanner />
      {update && <UpdateBanner status={update} onClose={() => setUpdate(null)} />}
    </RTooltip.Provider>
  );
}
