import { listen } from "@tauri-apps/api/event";
import clsx from "clsx";
import { CheckCircle2, CircleDashed, Download, ExternalLink, FileVideo, KeyRound, LogIn, LogOut, RefreshCw, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../app/store";
import { PageTitle } from "../components/Shell";
import { Button, Card, ErrorBanner, Progress, Spinner, Tag } from "../components/ui";
import { MapTile } from "../features/matches/MapTile";
import { formatBytes, formatDate, mapName } from "../lib/format";
import { t } from "../lib/i18n";
import { api, errorMessage } from "../lib/ipc";
import type { EnvironmentStatus, FaceitProfile, LocalDemo, SteamMatch, SteamTab } from "../lib/types";

const NICK_KEY = "clipforge.faceit.nickname";
const readNick = () => {
  try {
    return localStorage.getItem(NICK_KEY) ?? "";
  } catch {
    return "";
  }
};

function FaceitCard() {
  const loadMatches = useApp((s) => s.loadMatches);
  const selectMatch = useApp((s) => s.selectMatch);
  const go = useApp((s) => s.go);
  const [hasKey, setHasKey] = useState<boolean | null>(null);
  const [keyInput, setKeyInput] = useState("");
  const [nick, setNick] = useState(readNick);
  const [profile, setProfile] = useState<FaceitProfile | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<{ id: string; got: number; total: number } | null>(null);

  useEffect(() => {
    api.faceitHasKey().then(setHasKey).catch(() => setHasKey(false));
    const un = listen<{ match_id: string; got: number; total: number }>("demo-download", (e) => setBusy({ id: e.payload.match_id, got: e.payload.got, total: e.payload.total }));
    return () => {
      un.then((u) => u());
    };
  }, []);

  async function search() {
    setError(null);
    setLoading(true);
    try {
      localStorage.setItem(NICK_KEY, nick.trim());
    } catch {
      /* remembering the nickname is optional */
    }
    try {
      setProfile(await api.faceitProfile(nick));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  }

  const [needsBrowser, setNeedsBrowser] = useState<string | null>(null);
  async function download(id: string) {
    setError(null);
    setNeedsBrowser(null);
    setBusy({ id, got: 0, total: 0 });
    try {
      const m = await api.faceitDownload(id);
      await loadMatches();
      selectMatch(m.id);
      go("home");
    } catch (e) {
      const msg = errorMessage(e);
      if (msg.startsWith("FACEIT_NEEDS_BROWSER|")) {
        setNeedsBrowser(id);
        setError(msg.split("|")[1]);
      } else setError(msg);
    } finally {
      setBusy(null);
    }
  }
  async function importDownloaded(id: string) {
    setError(null);
    try {
      const m = await api.faceitImportDownloaded(id);
      setNeedsBrowser(null);
      await loadMatches();
      selectMatch(m.id);
      go("home");
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <Card className="flex min-h-0 flex-col p-5">
      <div className="flex items-center justify-between">
        <h2 className="text-[17px] font-semibold">FACEIT</h2>
        {hasKey ? <Tag tone="success">{t("API key saved")}</Tag> : <Tag tone="neutral">{t("Not linked")}</Tag>}
      </div>
      {hasKey === false && (
        <div className="mt-4 space-y-2">
          <p className="text-[13px] text-muted">
            {t("Create a free server-side API key at developers.faceit.com (App Studio → API keys) and paste it here. It is stored in Windows Credential Manager, never in plain files.")}
          </p>
          <div className="flex gap-2">
            <input
              type="password"
              value={keyInput}
              onChange={(e) => setKeyInput(e.target.value)}
              placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
              aria-label={t("FACEIT API key")}
              className="h-9 min-w-0 flex-1 rounded-lg border border-line bg-s2 px-3 text-[13px] outline-none focus:border-accent"
            />
            <Button
              variant="primary"
              icon={KeyRound}
              disabled={!keyInput.trim()}
              onClick={async () => {
                setError(null);
                try {
                  await api.faceitSetKey(keyInput);
                  setKeyInput("");
                  setHasKey(true);
                } catch (e) {
                  setError(errorMessage(e));
                }
              }}
            >
              {t("Save key")}
            </Button>
          </div>
          <a className="inline-flex items-center gap-1.5 text-[12px] text-accent-text hover:underline" href="https://developers.faceit.com/" target="_blank" rel="noreferrer">
            developers.faceit.com <ExternalLink className="size-3" />
          </a>
        </div>
      )}
      {hasKey && (
        <>
          <form
            className="mt-4 flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              search();
            }}
          >
            <input
              value={nick}
              onChange={(e) => setNick(e.target.value)}
              placeholder={t("FACEIT nickname")}
              aria-label={t("FACEIT nickname")}
              className="h-9 min-w-0 flex-1 rounded-lg border border-line bg-s2 px-3 text-[13px] outline-none focus:border-accent"
            />
            <Button type="submit" variant="primary" icon={Search} loading={loading} disabled={!nick.trim()}>
              {t("Show matches")}
            </Button>
          </form>
          <button className="mt-1 self-start text-[11px] text-faint hover:text-fg" onClick={async () => (await api.faceitSetKey(""), setHasKey(false), setProfile(null))}>
            {t("Remove API key")}
          </button>
        </>
      )}
      {error && <div className="mt-3"><ErrorBanner message={error} /></div>}
      {needsBrowser && (
        <div className="mt-2 flex gap-2">
          <Button size="sm" variant="primary" onClick={() => api.faceitOpenRoom(needsBrowser).catch((e) => setError(errorMessage(e)))}>
            Maç odasını aç
          </Button>
          <Button size="sm" onClick={() => importDownloaded(needsBrowser)}>
            İndirilenlerden içe aktar
          </Button>
        </div>
      )}
      {profile && (
        <div className="mt-4 flex min-h-0 flex-1 flex-col">
          <div className="flex items-center gap-3 rounded-lg border border-line bg-s2 p-2.5">
            {profile.avatar ? <img src={profile.avatar} alt="" className="size-9 rounded-md" referrerPolicy="no-referrer" /> : <span className="size-9 rounded-md bg-s1" />}
            <div className="min-w-0 flex-1">
              <p className="truncate text-[14px] font-semibold">{profile.nickname}</p>
              <p className="text-[12px] text-muted">
                {profile.level ? `${t("Level")} ${profile.level}` : ""} {profile.elo ? `· ${profile.elo} ELO` : ""}
              </p>
            </div>
            <Button size="sm" variant="ghost" icon={RefreshCw} onClick={search}>{t("Refresh")}</Button>
          </div>
          <div className="mt-2 min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-1">
            {profile.matches.length === 0 && <p className="p-3 text-[12px] text-muted">{t("No recent CS2 matches.")}</p>}
            {profile.matches.map((m) => (
              <div key={m.match_id} className="flex items-center gap-3 rounded-lg border border-line bg-s2 p-2">
                <MapTile map={m.map || "unknown"} className="h-10 w-16" />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[13px] font-medium">
                    {m.map ? mapName(m.map) : "—"}{" "}
                    <span className={clsx("tabular font-semibold", m.won === true ? "text-success" : m.won === false ? "text-danger" : "")}>{m.score}</span>
                  </p>
                  <p className="truncate text-[11px] text-muted">
                    {m.team} vs {m.opponent} · {m.started_at ? formatDate(new Date(m.started_at * 1000).toISOString()) : ""}
                  </p>
                </div>
                {busy?.id === m.match_id ? (
                  <div className="w-32">
                    <Progress value={busy.total ? busy.got / busy.total : 0} />
                    <p className="tabular mt-1 text-[10px] text-muted">{busy.total ? `${formatBytes(busy.got)} / ${formatBytes(busy.total)}` : t("Preparing…")}</p>
                  </div>
                ) : (
                  <Button size="sm" icon={Download} disabled={!m.demo_available || busy !== null} onClick={() => download(m.match_id)}>
                    {m.demo_available ? t("Download & import") : t("No demo")}
                  </Button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </Card>
  );
}

const STEAM_TABS: [SteamTab, string][] = [
  ["matchhistorypremier", "Premier"],
  ["matchhistorycompetitive", "Competitive"],
  ["matchhistorywingman", "Wingman"],
];

function SteamHistoryList() {
  const loadMatches = useApp((s) => s.loadMatches);
  const selectMatch = useApp((s) => s.selectMatch);
  const go = useApp((s) => s.go);
  const [tab, setTab] = useState<SteamTab>("matchhistorypremier");
  const [matches, setMatches] = useState<SteamMatch[] | null>(null);
  const [token, setToken] = useState<string | null>(null);
  const [signedIn, setSignedIn] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<{ id: string; got: number; total: number } | null>(null);

  async function load(which: SteamTab, more = false) {
    setLoading(true);
    setError(null);
    try {
      const h = await api.steamMatches(which, more ? token : null);
      setSignedIn(true);
      setMatches((prev) => (more && prev ? [...prev, ...h.matches] : h.matches));
      setToken(h.continue_token);
    } catch (e) {
      if (!more) setMatches(null);
      if (signedIn || more) setError(errorMessage(e));
      else setSignedIn(false);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    load(tab);
    const a = listen("steam-login-done", () => load(tab));
    const b = listen<{ match_id: string; got: number; total: number }>("demo-download", (e) => setBusy((cur) => (cur && cur.id === e.payload.match_id ? { id: cur.id, got: e.payload.got, total: e.payload.total } : cur)));
    return () => {
      a.then((u) => u());
      b.then((u) => u());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function download(url: string) {
    setError(null);
    setBusy({ id: url, got: 0, total: 0 });
    try {
      const m = await api.steamDownload(url);
      await loadMatches();
      selectMatch(m.id);
      go("home");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="mt-5 flex min-h-0 flex-col">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-[14px] font-semibold">{t("Steam match history")}</h3>
        {signedIn ? (
          <Button size="sm" variant="ghost" icon={LogOut} onClick={async () => (await api.steamLogout(), setSignedIn(false), setMatches(null))}>
            {t("Sign out")}
          </Button>
        ) : (
          <Button size="sm" variant="primary" icon={LogIn} onClick={() => api.steamLogin().catch((e) => setError(errorMessage(e)))}>
            {t("Sign in with Steam")}
          </Button>
        )}
      </div>
      {!signedIn && !loading && (
        <p className="mt-1 text-[12px] text-muted">{t("Sign in on Steam's own page to list your Premier, Competitive and Wingman matches with their GOTV replays. ClipForge never sees your password.")}</p>
      )}
      {error && <div className="mt-2"><ErrorBanner message={error} /></div>}
      {signedIn && (
        <>
          <div className="mt-2 flex gap-1">
            {STEAM_TABS.map(([id, label]) => (
              <button
                key={id}
                onClick={() => (setTab(id), load(id))}
                className={clsx("h-7 rounded-md px-2.5 text-[12px] font-medium", tab === id ? "bg-accent text-white" : "bg-s2 text-muted hover:text-fg")}
              >
                {t(label)}
              </button>
            ))}
          </div>
          <p className="mt-1 text-[11px] text-faint">{t("Valve keeps replays for a few weeks only.")}</p>
        </>
      )}
      <div className="mt-2 max-h-72 min-h-0 space-y-1.5 overflow-y-auto pr-1">
        {loading && !matches && <Spinner label={t("Loading…")} />}
        {signedIn && matches?.length === 0 && <p className="rounded-lg border border-line bg-s2 p-3 text-[12px] text-muted">{t("No matches in this list.")}</p>}
        {matches?.map((m, i) => (
          <div key={`${m.date}-${i}`} className="flex items-center gap-3 rounded-lg border border-line bg-s2 p-2">
            <MapTile map={m.map || "unknown"} className="h-10 w-16" />
            <div className="min-w-0 flex-1">
              <p className="truncate text-[13px] font-medium">
                {mapName(m.map)} <span className={clsx("tabular font-semibold", m.won === true ? "text-success" : m.won === false ? "text-danger" : "")}>{m.score}</span>
              </p>
              <p className="truncate text-[11px] text-muted">
                {t(m.mode)} · {m.date}
                {m.duration ? ` · ${m.duration}` : ""}
              </p>
            </div>
            {busy?.id === m.demo_url ? (
              <div className="w-32">
                <Progress value={busy.total ? busy.got / busy.total : 0} />
                <p className="tabular mt-1 text-[10px] text-muted">{busy.total ? `${formatBytes(busy.got)} / ${formatBytes(busy.total)}` : t("Preparing…")}</p>
              </div>
            ) : (
              <Button size="sm" icon={Download} disabled={!m.demo_url || busy !== null} onClick={() => m.demo_url && download(m.demo_url)}>
                {m.demo_url ? t("Download & import") : t("Replay expired")}
              </Button>
            )}
          </div>
        ))}
        {token && matches && (
          <Button size="sm" variant="ghost" className="w-full" loading={loading} onClick={() => load(tab, true)}>
            {t("Load more")}
          </Button>
        )}
      </div>
    </div>
  );
}

function SteamCard() {
  const settings = useApp((s) => s.settings);
  const go = useApp((s) => s.go);
  const loadMatches = useApp((s) => s.loadMatches);
  const selectMatch = useApp((s) => s.selectMatch);
  const [env, setEnv] = useState<EnvironmentStatus | null>(null);
  const [demos, setDemos] = useState<LocalDemo[] | null>(null);
  const [importing, setImporting] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refresh = () => api.localDemos().then(setDemos).catch((e) => setError(errorMessage(e)));
  useEffect(() => {
    api.environment().then(setEnv).catch(() => setEnv(null));
    refresh();
  }, []);

  return (
    <Card className="flex min-h-0 flex-col overflow-y-auto p-5">
      <div className="flex items-center justify-between">
        <h2 className="text-[17px] font-semibold">Steam / CS2</h2>
        {settings?.steam_id ? <Tag tone="success">{t("Linked")}</Tag> : <Tag tone="neutral">{t("Not linked")}</Tag>}
      </div>
      <ul className="mt-4 space-y-2 text-[13px]">
        {(
          [
            [t("Steam install"), env?.steam_path],
            [t("CS2 install"), env?.cs2_path],
            ["SteamID64", settings?.steam_id],
          ] as const
        ).map(([label, v]) => (
          <li key={label} className="flex items-center gap-2">
            {v ? <CheckCircle2 className="size-4 shrink-0 text-success" /> : <CircleDashed className="size-4 shrink-0 text-faint" />}
            {label}: <span className="tabular truncate text-muted">{v ?? t("not set")}</span>
          </li>
        ))}
      </ul>
      {!settings?.steam_id && <Button className="mt-3 self-start" size="sm" onClick={() => go("settings")}>{t("Set SteamID")}</Button>}
      <SteamHistoryList />
      <div className="mt-5 flex items-center justify-between">
        <h3 className="text-[14px] font-semibold">{t("Your downloaded matchmaking demos")}</h3>
        <Button size="sm" variant="ghost" icon={RefreshCw} onClick={refresh}>{t("Refresh")}</Button>
      </div>
      <p className="mt-1 text-[12px] text-muted">
        {t("Valve does not offer matchmaking demos through a public API. In CS2 open Watch → Your Matches and press Download; the demo appears here for one-click import.")}
      </p>
      {error && <div className="mt-2"><ErrorBanner message={error} /></div>}
      <div className="mt-2 min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-1">
        {!demos && <Spinner label={t("Loading…")} />}
        {demos?.length === 0 && <p className="rounded-lg border border-line bg-s2 p-3 text-[12px] text-muted">{t("No downloaded demos found in the CS2 folder.")}</p>}
        {demos?.map((d) => (
          <div key={d.path} className="flex items-center gap-3 rounded-lg border border-line bg-s2 p-2">
            <FileVideo className="size-5 shrink-0 text-muted" />
            <div className="min-w-0 flex-1">
              <p className="truncate text-[13px] font-medium">{d.name}</p>
              <p className="text-[11px] text-muted">
                {formatBytes(d.size)} · {d.modified ? formatDate(d.modified) : ""}
              </p>
            </div>
            <Button
              size="sm"
              icon={Download}
              loading={importing === d.path}
              disabled={importing !== null}
              onClick={async () => {
                setImporting(d.path);
                setError(null);
                try {
                  const [m] = await api.importDemos([d.path]);
                  await loadMatches();
                  if (m) selectMatch(m.id);
                  go("home");
                } catch (e) {
                  setError(errorMessage(e));
                } finally {
                  setImporting(null);
                }
              }}
            >
              {t("Import")}
            </Button>
          </div>
        ))}
      </div>
    </Card>
  );
}

export function Integrations() {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageTitle title={t("Integrations")} subtitle={t("Pick a match and download its demo straight into ClipForge.")} />
      <div className="grid min-h-0 flex-1 grid-cols-2 gap-4">
        <FaceitCard />
        <SteamCard />
      </div>
    </div>
  );
}
