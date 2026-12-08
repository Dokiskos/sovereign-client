import { expect, test } from "vitest";
import { filterGames } from "../filter";
import { SOURCE_LABEL, type Game, type Source } from "../api";

const game = (source: Source, name: string): Game => ({
  id: `${source}:${name}`,
  name,
  source,
  install_dir: "",
  launch: { kind: "uri", uri: "x" },
  art: { hero: null, logo: null, card: null, accent: null },
});

test("filter other excludes steam and epic", () => {
  const all = [game("steam", "a"), game("epic", "b"), game("gog", "c"), game("riot", "d"), game("minecraft", "e"), game("manual", "f")];
  expect(filterGames(all, "other", "").map((g) => g.source)).toEqual(["gog", "riot", "manual"]);
});

test("search is case-insensitive in Turkish", () => {
  const all = [game("steam", "istanbul racing"), game("epic", "Other")];
  expect(filterGames(all, "all", "İSTANBUL").map((g) => g.name)).toEqual(["istanbul racing"]);
});

test("other filter includes roblox", () => {
  const all = [game("steam", "a"), game("roblox", "b"), game("xbox", "c")];
  expect(filterGames(all, "other", "").map((g) => g.source)).toEqual(["roblox", "xbox"]);
});

test("labels new sources", () => {
  expect([SOURCE_LABEL.roblox, SOURCE_LABEL.ubisoft, SOURCE_LABEL.ea, SOURCE_LABEL.battlenet, SOURCE_LABEL.xbox]).toEqual([
    "Roblox",
    "Ubisoft",
    "EA",
    "Battle.net",
    "Xbox",
  ]);
});

test("minecraft hidden from library", () => {
  const all = [game("steam", "a"), game("minecraft", "Minecraft"), game("roblox", "Roblox")];
  expect(filterGames(all, "all", "").map((g) => g.source)).toEqual(["steam", "roblox"]);
  expect(filterGames(all, "other", "").map((g) => g.source)).toEqual(["roblox"]);
  expect(filterGames(all, "all", "mine")).toEqual([]);
});
