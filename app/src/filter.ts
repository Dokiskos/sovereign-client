import type { Game, LibraryMeta } from "./api";
import { t } from "./i18n";

export type SourceFilter = "all" | "steam" | "epic" | "other";

const matches = (g: Game, f: SourceFilter) =>
  f === "all" || (f === "other" ? g.source !== "steam" && g.source !== "epic" : g.source === f);

/** Library grid, tab counts and search. Minecraft is scanned but gets its own page, not a library card. */
export function filterGames(games: Game[], filter: SourceFilter, query: string): Game[] {
  const q = query.trim().toLocaleLowerCase("tr");
  return games.filter(
    (g) => g.source !== "minecraft" && matches(g, filter) && g.name.toLocaleLowerCase("tr").includes(q),
  );
}

export type SortOrder = "name" | "recent" | "most";

/** Favorites first (in the order they were starred), then the chosen order; ties by name. */
export function sortGames(games: Game[], order: SortOrder, meta: LibraryMeta | null): Game[] {
  const fav = (g: Game) => {
    const i = meta?.favorites.indexOf(g.id) ?? -1;
    return i < 0 ? Infinity : i;
  };
  const stat = (g: Game) => meta?.play[g.id] ?? { seconds: 0, last: 0 };
  const key = (g: Game) => (order === "recent" ? -stat(g).last : order === "most" ? -stat(g).seconds : 0);
  return [...games].sort((a, b) => fav(a) - fav(b) || key(a) - key(b) || a.name.localeCompare(b.name, "tr"));
}

/** "2 h 5 min", "12 min", "under a minute" */
export function playTime(seconds: number): string {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (h) return m ? t("{h} h {m} min", { h, m }) : t("{h} h", { h });
  return m ? t("{m} min", { m }) : t("under a minute");
}

/** "today", "yesterday", "5 days ago"; unix seconds */
export function lastPlayedText(ts: number): string {
  const day = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);
  const days = Math.round((day(Date.now()) - day(ts * 1000)) / 864e5);
  return days < 1 ? t("today") : days === 1 ? t("yesterday") : t("{n} days ago", { n: days });
}
