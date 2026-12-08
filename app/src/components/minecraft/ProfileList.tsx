import type { CSSProperties } from "react";
import { LOADER_LABEL, type McProfileView } from "../../api";
import { ProfileArt } from "./ProfileStage";
import { t } from "../../i18n";

interface Props {
  profiles: McProfileView[];
  selectedId?: string;
  /** install percent by profile id (from "mc-progress") */
  progress: Record<string, number>;
  onSelect: (id: string) => void;
  onNew: () => void;
  onRetry: (id: string) => void;
}

/** All profiles as cards: Sovereign Client ones, then the user's own. A card opens its profile. */
export function ProfileList({ profiles, progress, onSelect, onNew, onRetry }: Props) {
  const groups: [string, McProfileView[]][] = [
    ["Sovereign Client", profiles.filter((p) => p.kind === "doki_client")],
    ["My profiles", profiles.filter((p) => p.kind !== "doki_client")],
  ];
  return (
    <div className="mc-grid-page">
      <div className="mc-grid-head">
        <button className="btn-primary" onClick={onNew}>{t("+ New profile")}</button>
      </div>
      {groups.map(
        ([title, list]) =>
          list.length > 0 && (
            <section key={title} role="group" aria-label={title}>
              <h2 className="mc-lh">{title}</h2>
              <div className="mc-grid">
                {list.map((p, i) => (
                  <div key={p.id} className="mc-gcard" style={{ "--i": Math.min(i, 20) } as CSSProperties}>
                    <button className="mc-gcard-main" onClick={() => onSelect(p.id)}>
                      <ProfileArt profile={p} className="mc-gcard-art" />
                      <span className="mc-gcard-text">
                        <span className="mc-li-name">{p.name}</span>
                        {p.kind === "rust" ? (
                          <small className="mc-sub mc-sub-rust">Rust engine · {p.mc_version}</small>
                        ) : (
                          <small className="mc-sub">{`${LOADER_LABEL[p.loader]} · ${p.mod_count === 1 ? t("1 mod") : t("{n} mods", { n: p.mod_count })}`}</small>
                        )}
                      </span>
                    </button>
                    {p.installing && (
                      <div className="mc-bar" role="progressbar" aria-label={t("Installing {name}", { name: p.name })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={progress[p.id] ?? 0}>
                        <i style={{ width: `${progress[p.id] ?? 0}%` }} />
                      </div>
                    )}
                    {!p.installing && p.error && (
                      <button className="mc-retry" title={p.error} onClick={() => onRetry(p.id)}>{t("Retry")}</button>
                    )}
                  </div>
                ))}
              </div>
            </section>
          ),
      )}
    </div>
  );
}
