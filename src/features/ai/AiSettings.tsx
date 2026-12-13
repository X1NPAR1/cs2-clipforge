import { Check, KeyRound, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../../app/store";
import { Button, Card, Select } from "../../components/ui";
import { t } from "../../lib/i18n";
import { api, errorMessage } from "../../lib/ipc";
import type { AiConfig, AiProvider } from "../../lib/types";
import { defaultFooter } from "./suggest";

const input = "h-8 w-full rounded-lg border border-line bg-s2 px-2.5 text-[12px] outline-none focus:border-accent";

/** Settings → AI: one key per provider (Credential Manager), provider/model choice and the description footer. */
export function AiSettings() {
  const lang = useApp((s) => s.settings?.language ?? "en");
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [cfg, setCfg] = useState<AiConfig | null>(null);
  const [keys, setKeys] = useState<Record<string, string>>({});
  const [models, setModels] = useState<Record<string, string[]>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    api.aiProviders().then(setProviders).catch(() => {});
    api.aiGetConfig().then((c) => setCfg({ ...c, footer: c.footer || defaultFooter(lang) })).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const save = (c: AiConfig) => {
    setCfg(c);
    api.aiSetConfig(c).catch((e) => setMsg({ ok: false, text: errorMessage(e) }));
  };
  const refresh = () => api.aiProviders().then(setProviders);
  const loadModels = async (id: string) => {
    setBusy(`models-${id}`);
    setMsg(null);
    try {
      const list = await api.aiListModels(id);
      setModels((m) => ({ ...m, [id]: list }));
      setMsg({ ok: true, text: t("{n} models found.", { n: list.length }) });
    } catch (e) {
      setMsg({ ok: false, text: errorMessage(e) });
    } finally {
      setBusy(null);
    }
  };
  if (!cfg) return null;
  const current = providers.find((p) => p.id === cfg.provider);
  const modelOptions = current ? [...new Set([...current.models, ...(models[current.id] ?? []), ...(cfg.model ? [cfg.model] : [])])] : [];

  return (
    <Card className="col-span-2 p-4">
      <h2 className="mb-1 text-[15px] font-semibold">{t("AI (YouTube title & description)")}</h2>
      <p className="mb-3 text-[12px] text-muted">
        {t("Keys are stored in Windows Credential Manager, never in files. Auto tries the strongest model of every provider with a key first and moves to weaker ones when a limit is hit.")}
      </p>
      <div className="mb-4 grid grid-cols-2 gap-3">
        <Select
          label={t("Provider")}
          value={cfg.provider}
          onChange={(provider) => save({ ...cfg, provider, model: "" })}
          options={[{ value: "auto", label: t("Auto (strongest → weakest)") }, ...providers.map((p) => ({ value: p.id, label: `${p.name}${p.has_key ? "" : ` — ${t("no key")}`}` }))]}
        />
        {current ? (
          <div className="flex gap-1.5">
            <Select
              label={t("Model")}
              className="min-w-0 flex-1"
              value={cfg.model || current.models[0]}
              onChange={(model) => save({ ...cfg, model })}
              options={modelOptions.map((m) => ({ value: m, label: m }))}
            />
            <Button size="sm" icon={RefreshCw} loading={busy === `models-${current.id}`} disabled={!current.has_key} onClick={() => loadModels(current.id)}>
              {t("Fetch models")}
            </Button>
          </div>
        ) : (
          <p className="self-center text-[12px] text-muted">
            {t("{n} provider(s) ready", { n: providers.filter((p) => p.has_key).length })}
          </p>
        )}
      </div>
      <div className="grid grid-cols-3 gap-2">
        {providers.map((p) => (
          <div key={p.id} className="rounded-lg border border-line bg-s2/50 p-2.5">
            <div className="mb-1.5 flex items-center justify-between">
              <span className="text-[12px] font-medium">{p.name}</span>
              {p.has_key && (
                <span className="flex items-center gap-1 text-[11px] text-success">
                  <Check className="size-3" /> {t("Key saved")}
                </span>
              )}
            </div>
            <div className="flex gap-1">
              <input
                type="password"
                autoComplete="off"
                value={keys[p.id] ?? ""}
                placeholder={p.has_key ? "••••••••" : t("API key")}
                onChange={(e) => setKeys((k) => ({ ...k, [p.id]: e.target.value }))}
                className={input}
              />
              <Button
                size="sm"
                icon={KeyRound}
                disabled={!keys[p.id]?.trim()}
                loading={busy === `key-${p.id}`}
                onClick={async () => {
                  setBusy(`key-${p.id}`);
                  try {
                    await api.aiSetKey(p.id, keys[p.id]);
                    setKeys((k) => ({ ...k, [p.id]: "" }));
                    await refresh();
                    setMsg({ ok: true, text: t("{name} key saved.", { name: p.name }) });
                  } catch (e) {
                    setMsg({ ok: false, text: errorMessage(e) });
                  } finally {
                    setBusy(null);
                  }
                }}
              >
                {t("Save")}
              </Button>
              {p.has_key && (
                <Button size="sm" variant="ghost" icon={Trash2} aria-label={t("Remove key")} onClick={() => api.aiSetKey(p.id, "").then(refresh)} />
              )}
            </div>
            <p className="mt-1 truncate text-[10.5px] text-muted select-text" title={p.key_url}>
              {p.key_url}
            </p>
          </div>
        ))}
      </div>
      {msg && <p className={`mt-2 text-[12px] ${msg.ok ? "text-success" : "text-danger"} whitespace-pre-line`}>{msg.text}</p>}
      <div className="mt-4">
        <p className="mb-1 text-[12px] font-medium">{t("Description footer")}</p>
        <p className="mb-1.5 text-[11px] text-muted">{t("Added under every suggested description (links, your Steam profile, socials).")}</p>
        <textarea
          value={cfg.footer}
          rows={3}
          maxLength={4000}
          onChange={(e) => setCfg({ ...cfg, footer: e.target.value })}
          onBlur={() => save(cfg)}
          className="w-full rounded-lg border border-line bg-s2 p-2.5 text-[12px] outline-none focus:border-accent"
        />
      </div>
    </Card>
  );
}
