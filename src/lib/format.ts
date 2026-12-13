import { t } from "./i18n";
export function formatDuration(s: number): string {
  if (!Number.isFinite(s) || s < 0) return "–";
  const total = Math.round(s);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = total % 60;
  const mm = String(m).padStart(h ? 2 : 1, "0");
  const ss = String(sec).padStart(2, "0");
  return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function formatBytes(b: number): string {
  if (!Number.isFinite(b) || b < 0) return "–";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = b;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 100 || i === 0 ? 0 : 1)} ${u[i]}`;
}

export function mapName(raw: string): string {
  const n = raw.replace(/^(de|cs|ar)_/, "");
  return n.charAt(0).toUpperCase() + n.slice(1);
}

export function formatDate(iso: string | null): string {
  if (!iso) return "–";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "–";
  return d.toLocaleString(t("en-US"), { month: "short", day: "numeric", year: "numeric", hour: "2-digit", minute: "2-digit" });
}

const TAG_LABELS: Record<string, string> = {
  multi_kill: "Multi-kill",
  headshot: "Headshot",
  wallbang: "Wallbang",
  noscope: "No-scope",
  through_smoke: "Through smoke",
  opening_kill: "Opening kill",
  trade_kill: "Trade",
  round_winning: "Round winner",
  round_ace_part: "Part of ace",
  plant: "Plant",
  defuse: "Defuse",
  recap: "Recap",
};

export function tagLabel(tag: string): string {
  if (tag.startsWith("clutch_")) return `Clutch ${tag.slice(7)}`;
  return t(TAG_LABELS[tag] ?? tag);
}
