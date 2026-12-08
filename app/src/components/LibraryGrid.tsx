import type { Game } from "../api";
import { filterGames, type SortOrder, type SourceFilter } from "../filter";
import { GameCard } from "./GameCard";
import { t } from "../i18n";

interface Props {
  games: Game[];
  /** games after the tab filter and search, computed by the owner so selection can follow it */
  shown: Game[];
  filter: SourceFilter;
  onFilter: (f: SourceFilter) => void;
  scanning: boolean;
  selectedId: string | undefined;
  onSelect: (game: Game) => void;
  onAddGame: () => void;
  sort: SortOrder;
  onSort: (s: SortOrder) => void;
  favorites: string[];
}

const TABS: { value: SourceFilter; label: string }[] = [
  { value: "all", label: t("All") },
  { value: "steam", label: "Steam" },
  { value: "epic", label: "Epic" },
  { value: "other", label: t("Other") },
];

export function LibraryGrid({ games, shown, filter, onFilter, scanning, selectedId, onSelect, onAddGame, sort, onSort, favorites }: Props) {
  return (
    <section className="shelf">
      <div className="shelf-head">
        <h2>{t("Library")}</h2>
        <div className="tabs" role="radiogroup" aria-label={t("Source")}>
          {TABS.map((t) => (
            <button
              key={t.value}
              role="radio"
              aria-checked={filter === t.value}
              className={`tab${filter === t.value ? " on" : ""}`}
              onClick={() => onFilter(t.value)}
            >
              {t.label}
              <i>{filterGames(games, t.value, "").length}</i>
            </button>
          ))}
        </div>
        <select className="input sort" aria-label={t("Sort")} value={sort} onChange={(e) => onSort(e.target.value as SortOrder)}>
          <option value="name">A–Z</option>
          <option value="recent">{t("Recently played")}</option>
          <option value="most">{t("Most played")}</option>
        </select>
      </div>

      {filterGames(games, "all", "").length === 0 ? (
        <div className="empty">
          {scanning ? (
            <>
              <div className="spinner" />
              <p className="empty-sub">{t("Scanning for games…")}</p>
            </>
          ) : (
            <>
              <p className="empty-title">{t("No games found")}</p>
              <button className="btn-primary" onClick={onAddGame}>{t("Add game")}</button>
            </>
          )}
        </div>
      ) : shown.length === 0 ? (
        <div className="empty">
          <p className="empty-sub">{t("No matching games.")}</p>
        </div>
      ) : (
        <div className="grid">
          {shown.map((g, i) => (
            <GameCard key={g.id} game={g} selected={g.id === selectedId} onSelect={onSelect} favorite={favorites.includes(g.id)} index={i} />
          ))}
        </div>
      )}
    </section>
  );
}
