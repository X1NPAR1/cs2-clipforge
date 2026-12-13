import { getCurrentWindow } from "@tauri-apps/api/window";
import clsx from "clsx";
import {

  Film,
  House,
  ListVideo,
  Minus,
  Moon,
  Plug,
  Scissors,
  Search,
  Settings,
  Square,
  Sun,
  Swords,
  X,
  type LucideIcon,
} from "lucide-react";
import type { ReactNode } from "react";
import { APP_NAME } from "../app/config";
import { useApp, type Page } from "../app/store";
import { IconButton } from "./ui";
import { t } from "../lib/i18n";

const NAV: { page: Page; label: string; icon: LucideIcon; key: string }[] = [
  { page: "home", label: "Home", icon: House, key: "1" },
  { page: "matches", label: "Matches", icon: Swords, key: "2" },
  { page: "clips", label: "Clip Library", icon: Film, key: "3" },
  { page: "editor", label: "Editor", icon: Scissors, key: "4" },
  { page: "queue", label: "Queue", icon: ListVideo, key: "5" },
  { page: "integrations", label: "Integrations", icon: Plug, key: "6" },
  { page: "settings", label: "Settings", icon: Settings, key: "7" },
];

export { NAV };

function Sidebar() {
  const page = useApp((s) => s.page);
  const go = useApp((s) => s.go);
  const theme = useApp((s) => s.settings?.theme ?? "dark");
  const activeJobs = useApp((s) => s.jobs.filter((j) => !["completed", "failed", "cancelled"].includes(j.state)).length);
  const env = useApp((s) => s.settings?.steam_id);

  return (
    <aside className="flex w-[232px] shrink-0 flex-col border-r border-line bg-bg">
      <div data-tauri-drag-region className="px-5 pt-6 pb-7">
        <img src={theme === "dark" ? "/brand/logo-dark.png" : "/brand/logo-light.png"} alt={APP_NAME} className="pointer-events-none h-[54px] w-auto" draggable={false} />
      </div>
      <nav className="flex flex-1 flex-col gap-1 px-3" aria-label={t("Main")}>
        {NAV.map(({ page: p, label, icon: Icon, key }) => {
          const active = p === page;
          return (
            <button
              key={p}
              onClick={() => go(p)}
              title={`${t(label)} (Ctrl+${key})`}
              aria-current={active ? "page" : undefined}
              className={clsx(
                "flex h-11 items-center gap-3 rounded-xl border px-3.5 text-[14px] transition-colors",
                active ? "border-accent/60 bg-accent-soft font-medium text-fg" : "border-transparent text-muted hover:bg-s1 hover:text-fg",
              )}
            >
              <Icon className={clsx("size-[19px]", active && "text-accent-text")} strokeWidth={1.75} />
              <span className="flex-1 text-left">{t(label)}</span>
              {p === "queue" && activeJobs > 0 && (
                <span className="tabular grid h-5 min-w-5 place-items-center rounded-full bg-accent px-1.5 text-[11px] font-semibold text-accent-fg">{activeJobs}</span>
              )}
            </button>
          );
        })}
      </nav>
      <div className="m-3 rounded-xl border border-line bg-s1 p-3">
        <div className="flex items-center gap-2 text-[12px]">
          <span className={clsx("size-2 rounded-full", env ? "bg-success" : "bg-faint")} />
          <span className="font-medium">{env ? t("Steam linked") : t("Not connected")}</span>
        </div>
        <button onClick={() => go("integrations")} className="mt-1 text-[11px] text-muted hover:text-fg">
          {env ? t("Manage integrations") : t("Connect Steam / FACEIT")}
        </button>
      </div>
      <p className="px-5 pb-4 text-[11px] text-faint">v{__APP_VERSION__}</p>
    </aside>
  );
}

function TopBar() {
  const search = useApp((s) => s.search);
  const setSearch = useApp((s) => s.setSearch);
  const theme = useApp((s) => s.settings?.theme ?? "dark");
  const updateSettings = useApp((s) => s.updateSettings);
  const win = getCurrentWindow();

  return (
    <header data-tauri-drag-region className="flex h-16 shrink-0 items-center gap-3 px-5">
      <label className="flex h-10 w-full max-w-[440px] items-center gap-2.5 rounded-xl border border-line bg-s1 px-3.5 focus-within:border-accent">
        <Search className="size-4 text-muted" strokeWidth={1.75} />
        <input
          id="global-search"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t("Search matches, players, clips…  (Ctrl+K)")}
          className="w-full bg-transparent text-[13px] outline-none placeholder:text-faint"
        />
      </label>
      <div data-tauri-drag-region className="flex-1 self-stretch" />
      <div className="flex items-center rounded-xl border border-line bg-s1 p-0.5">
        {(["light", "dark"] as const).map((t) => (
          <button
            key={t}
            aria-label={`${t} theme`}
            aria-pressed={theme === t}
            onClick={() => updateSettings((s) => ({ ...s, theme: t }))}
            className={clsx("grid size-8 place-items-center rounded-lg", theme === t ? "bg-s3 text-fg" : "text-muted hover:text-fg")}
          >
            {t === "light" ? <Sun className="size-4" /> : <Moon className="size-4" />}
          </button>
        ))}
      </div>
      <div className="ml-2 flex items-center">
        <IconButton icon={Minus} label={t("Minimize")} onClick={() => win.minimize()} />
        <IconButton icon={Square} label={t("Maximize")} onClick={() => win.toggleMaximize()} />
        <IconButton icon={X} label={t("Close")} onClick={() => win.close()} className="hover:!bg-danger hover:!text-white" />
      </div>
    </header>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full bg-bg">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <main className="min-h-0 flex-1 overflow-hidden px-5 pb-5">{children}</main>
      </div>
    </div>
  );
}

export function PageTitle({ title, subtitle, actions }: { title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div className="mb-4 flex items-end justify-between gap-4">
      <div>
        <h1 className="text-[22px] font-semibold tracking-tight">{title}</h1>
        {subtitle && <p className="mt-0.5 text-[13px] text-muted">{subtitle}</p>}
      </div>
      <div className="flex items-center gap-2">{actions}</div>
    </div>
  );
}

