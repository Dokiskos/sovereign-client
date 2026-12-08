import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Profile as ProfileData } from "../api";
import { MicIndicator } from "./MicIndicator";
import { Profile } from "./Profile";
import type { Half } from "./Rail";
import { t } from "../i18n";

const win = () => getCurrentWindow();

interface Props {
  query: string;
  /** Absent on pages without a game list: the search box is hidden. */
  onQuery?: (q: string) => void;
  profile?: ProfileData;
  half: Half;
  onHalf: (h: Half) => void;
}

const HALVES: { half: Half; label: string }[] = [
  { half: "games", label: t("Games") },
  { half: "minecraft", label: "Minecraft" },
];

export function TopBar({ query, onQuery, profile, half, onHalf }: Props) {
  return (
    <header className="top" data-tauri-drag-region>
      <span className="wordmark">
        <b>SOVEREIGN</b> CLIENT
      </span>
      <div className="halves" role="radiogroup" aria-label={t("Mode")}>
        {HALVES.map((h) => (
          <button
            key={h.half}
            role="radio"
            aria-checked={half === h.half}
            className={`half${half === h.half ? " on" : ""}`}
            onClick={() => onHalf(h.half)}
          >
            {h.label}
          </button>
        ))}
      </div>
      {profile && <Profile profile={profile} />}
      {onQuery && (
        <input
          className="search"
          type="search"
          placeholder={t("Search games")}
          aria-label={t("Search games")}
          spellCheck={false}
          value={query}
          onChange={(e) => onQuery(e.target.value)}
        />
      )}
      <MicIndicator />
      <div className="win">
        <button className="win-btn" aria-label={t("Minimize")} title={t("Minimize")} onClick={() => win().minimize()}>
          <svg viewBox="0 0 10 10"><path d="M1 5h8" /></svg>
        </button>
        <button className="win-btn" aria-label={t("Maximize")} title={t("Maximize")} onClick={() => win().toggleMaximize()}>
          <svg viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7" rx="1" /></svg>
        </button>
        <button className="win-btn win-close" aria-label={t("Close")} title={t("Close")} onClick={() => win().close()}>
          <svg viewBox="0 0 10 10"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" /></svg>
        </button>
      </div>
    </header>
  );
}
