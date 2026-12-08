import { expect, test } from "vitest";
import { playTime, sortGames } from "../filter";
import type { Game, LibraryMeta } from "../api";

const g = (id: string, name: string) => ({ id, name }) as Game;
const games = [g("a", "Apex"), g("b", "Brawl"), g("c", "Celeste")];
const meta: LibraryMeta = {
  play: { a: { seconds: 60, last: 300 }, b: { seconds: 900, last: 100 }, c: { seconds: 5, last: 200 } },
  favorites: ["c"],
  custom_hero: [],
  custom_logo: [],
};
const names = (l: Game[]) => l.map((x) => x.name);

test("favorites come first, then the chosen order", () => {
  expect(names(sortGames(games, "name", meta))).toEqual(["Celeste", "Apex", "Brawl"]);
  expect(names(sortGames(games, "recent", meta))).toEqual(["Celeste", "Apex", "Brawl"]);
  expect(names(sortGames(games, "most", meta))).toEqual(["Celeste", "Brawl", "Apex"]);
  expect(names(sortGames(games, "most", null))).toEqual(["Apex", "Brawl", "Celeste"]);
});

test("play time reads naturally", () => {
  expect(playTime(30)).toBe("under a minute");
  expect(playTime(720)).toBe("12 min");
  expect(playTime(7200)).toBe("2 h");
  expect(playTime(7500)).toBe("2 h 5 min");
});
