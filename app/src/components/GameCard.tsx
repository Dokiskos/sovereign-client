import type { CSSProperties } from "react";
import type { Game } from "../api";
import { ACCENT_FALLBACK } from "../color";
import { Hero, Logo } from "./Art";
import { t } from "../i18n";

interface Props {
  game: Game;
  selected: boolean;
  onSelect: (game: Game) => void;
  favorite?: boolean;
  /** place in the grid, for the staggered entrance */
  index?: number;
}

export function GameCard({ game, selected, onSelect, favorite = false, index = 0 }: Props) {
  return (
    <button
      className={`card${selected ? " sel" : ""}`}
      style={{ "--accent": game.art.accent ?? ACCENT_FALLBACK, "--i": Math.min(index, 24) } as CSSProperties}
      onClick={() => onSelect(game)}
      aria-pressed={selected}
      title={game.name}
    >
      <Hero game={game} thumb />
      <Logo game={game} className="card-logo" />
      {favorite && <span className="card-fav" aria-label={t("Favorite")}>★</span>}
    </button>
  );
}
