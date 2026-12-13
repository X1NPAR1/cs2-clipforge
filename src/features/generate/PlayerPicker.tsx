import clsx from "clsx";
import { Check, Crown, UserRound } from "lucide-react";
import type { MatchDetail, SteamId } from "../../lib/types";
import { Tag } from "../../components/ui";
import { t } from "../../lib/i18n";

/**
 * Lets the user pick whose kills are clipped. Defaults to the linked Steam account;
 * if that account did not play, the top fragger is preselected and labelled as such.
 */
export function PlayerPicker({ match, value, onChange }: { match: MatchDetail; value: SteamId | null; onChange: (id: SteamId) => void }) {
  const teams = (["ct", "t"] as const).map((side) => ({
    side,
    players: match.players.filter((p) => p.start_side === side).sort((a, b) => b.kills - a.kills),
  }));
  const top = Math.max(...match.players.map((p) => p.kills));

  return (
    <div className="space-y-3" role="radiogroup" aria-label={t("Player to clip")}>
      {teams.map(({ side, players }) => (
        <div key={side}>
          <p className="mb-1.5 text-[11px] font-medium tracking-wide text-faint uppercase">
            {t(side === "ct" ? "Started CT" : "Started T")} · {side === "ct" ? match.team_a || "Team A" : match.team_b || "Team B"}
          </p>
          <div className="grid grid-cols-1 gap-1.5 xl:grid-cols-2">
            {players.map((p) => {
              const selected = p.steamid === value;
              const isDefault = p.steamid === match.default_player;
              return (
                <button
                  key={p.steamid}
                  role="radio"
                  aria-checked={selected}
                  onClick={() => onChange(p.steamid)}
                  className={clsx(
                    "flex h-11 items-center gap-2.5 rounded-lg border px-2.5 text-left transition-colors",
                    selected ? "border-accent bg-accent-soft" : "border-line bg-s2 hover:border-line-strong",
                  )}
                >
                  <span className={clsx("grid size-6 shrink-0 place-items-center rounded-md", selected ? "bg-accent text-accent-fg" : "bg-s3 text-muted")}>
                    {selected ? <Check className="size-3.5" /> : <UserRound className="size-3.5" />}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-1.5">
                      <span className="truncate text-[13px] font-medium">{p.name}</span>
                      {p.kills === top && <Crown className="size-3 shrink-0 text-warning" aria-label={t("Top fragger")} />}
                    </span>
                    <span className="tabular block text-[11px] text-muted">
                      {p.kills} K · {p.deaths} D · {p.kills ? Math.round((p.headshot_kills / p.kills) * 100) : 0}% HS
                    </span>
                  </span>
                  {isDefault && <Tag tone={match.default_player_is_you ? "accent" : "neutral"}>{match.default_player_is_you ? t("You") : t("Default")}</Tag>}
                </button>
              );
            })}
          </div>
        </div>
      ))}
      {!match.default_player_is_you && (
        <p className="text-[11px] text-muted">
          {t("Your Steam account isn’t in this match (or isn’t linked), so the top fragger is preselected. Pick anyone above.")}
        </p>
      )}
    </div>
  );
}
