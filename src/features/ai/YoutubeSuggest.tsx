import { Copy, Sparkles, Wand2 } from "lucide-react";
import { useState } from "react";
import { useApp } from "../../app/store";
import { Button } from "../../components/ui";
import { t } from "../../lib/i18n";
import { api, errorMessage } from "../../lib/ipc";
import type { Clip, MontageItem } from "../../lib/types";
import { buildPrompt, defaultFooter, gatherFacts, templateSuggestion } from "./suggest";

const field = "w-full rounded-lg border border-line bg-s2 p-2 text-[12px] outline-none focus:border-accent";

/** Suggests a YouTube title + description from the clips in the timeline (maps, teams, players). */
export function YoutubeSuggest({ items, byId, onFileName }: { items: MontageItem[]; byId: Map<string, Clip>; onFileName: (t: string) => void }) {
  const lang = useApp((s) => s.settings?.language ?? "en");
  const [title, setTitle] = useState("");
  const [desc, setDesc] = useState("");
  const [busy, setBusy] = useState<"ai" | "tpl" | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);

  const run = async (useAi: boolean) => {
    setBusy(useAi ? "ai" : "tpl");
    setNote(null);
    try {
      const facts = await gatherFacts(items, byId);
      const cfg = await api.aiGetConfig().catch(() => null);
      const footer = (cfg?.footer || defaultFooter(lang)).trim();
      let s: { title: string; description: string } = templateSuggestion(facts, lang);
      if (useAi) {
        try {
          const r = await api.aiSuggest(buildPrompt(facts, lang));
          s = r;
          setNote(t("Written by {provider} · {model}", { provider: r.provider, model: r.model }));
        } catch (e) {
          setNote(`${errorMessage(e)}\n${t("Showing the built-in template instead.")}`);
        }
      }
      setTitle(s.title);
      setDesc(footer ? `${s.description}\n\n${footer}` : s.description);
    } finally {
      setBusy(null);
    }
  };
  const copy = (what: string, text: string) =>
    navigator.clipboard.writeText(text).then(() => {
      setCopied(what);
      setTimeout(() => setCopied(null), 1500);
    });

  return (
    <div className="space-y-2">
      <div className="grid grid-cols-2 gap-2">
        <Button size="sm" variant="primary" icon={Sparkles} disabled={!items.length} loading={busy === "ai"} onClick={() => run(true)}>
          {t("Suggest with AI")}
        </Button>
        <Button size="sm" icon={Wand2} disabled={!items.length} loading={busy === "tpl"} onClick={() => run(false)}>
          {t("Quick template")}
        </Button>
      </div>
      {note && <p className="text-[11px] whitespace-pre-line text-muted">{note}</p>}
      {title && (
        <>
          <div className="flex items-center justify-between">
            <p className="text-[12px] text-muted">
              {t("Title")} · {title.length}/100
            </p>
            <div className="flex gap-1">
              <Button size="sm" variant="ghost" onClick={() => onFileName(title.replace(/[\/:*?"<>|]/g, "").slice(0, 80))}>
                {t("Use as file name")}
              </Button>
              <Button size="sm" variant="ghost" icon={Copy} onClick={() => copy("title", title)}>
                {copied === "title" ? t("Copied") : t("Copy")}
              </Button>
            </div>
          </div>
          <input value={title} maxLength={100} onChange={(e) => setTitle(e.target.value)} className={`${field} h-8 py-0`} />
          <div className="flex items-center justify-between">
            <p className="text-[12px] text-muted">{t("Description")}</p>
            <Button size="sm" variant="ghost" icon={Copy} onClick={() => copy("desc", desc)}>
              {copied === "desc" ? t("Copied") : t("Copy")}
            </Button>
          </div>
          <textarea value={desc} rows={9} onChange={(e) => setDesc(e.target.value)} className={field} />
        </>
      )}
    </div>
  );
}
