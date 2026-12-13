import { useApp } from "../app/store";
import { tr } from "./i18n.tr";

export type Language = "en" | "tr";

/**
 * English source strings are the keys; missing Turkish entries fall back to English.
 * `{name}` placeholders are filled from `vars`. The app root is keyed by language, so a
 * plain function (not a hook) is enough — every component re-renders on switch.
 */
export function t(en: string, vars?: Record<string, string | number>): string {
  const lang = useApp.getState().settings?.language ?? "en";
  const s = lang === "tr" ? (tr[en] ?? en) : en;
  return vars ? s.replace(/\{(\w+)\}/g, (_: string, k: string) => String(vars[k] ?? `{${k}}`)) : s;
}
