import { expect, test, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { Feature } from "../components/Feature";
import type { Game } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));

const game: Game = {
  id: "steam:1030300",
  name: "Hollow Knight: Silksong",
  source: "steam",
  install_dir: "C:/SteamLibrary/steamapps/common/Hollow Knight Silksong",
  launch: { kind: "uri", uri: "steam://rungameid/1030300" },
  art: { hero: "C:/art/hero.jpg", logo: null, card: null, accent: "#cf0807" },
};

test("Feature shows PLAY and Open folder", () => {
  const onPlay = vi.fn(async () => {});
  const onOpenFolder = vi.fn();
  render(<Feature game={game} onPlay={onPlay} onOpenFolder={onOpenFolder} onChangeArt={() => {}} onHide={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "PLAY" }));
  expect(onPlay).toHaveBeenCalledWith(game);
  fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
  expect(onOpenFolder).toHaveBeenCalledWith(game);
  expect(screen.getByText("Steam")).toBeInTheDocument();
});

test("Feature paints PLAY in the game's accent with readable text", () => {
  render(<Feature game={game} onPlay={async () => {}} onOpenFolder={() => {}} onChangeArt={() => {}} onHide={() => {}} />);
  const play = screen.getByRole("button", { name: "PLAY" });
  expect(play.closest(".feature")).toHaveStyle({ "--accent": "#cf0807", "--accent-ink": "#fff" });
});

test("Feature menu offers the art overrides", () => {
  const onChangeArt = vi.fn();
  render(<Feature game={game} onPlay={async () => {}} onOpenFolder={() => {}} onChangeArt={onChangeArt} onHide={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Change logo" }));
  expect(onChangeArt).toHaveBeenCalledWith(game, "logo");
});

test("Feature menu takes focus, cycles with arrows and gives focus back on Escape", () => {
  render(<Feature game={game} onPlay={async () => {}} onOpenFolder={() => {}} onChangeArt={() => {}} onHide={() => {}} />);
  const more = screen.getByRole("button", { name: "More options" });
  fireEvent.click(more);
  const items = screen.getAllByRole("menuitem");
  const [hero, logo] = items;
  const hide = items[items.length - 1];
  expect(hero).toHaveFocus();
  fireEvent.keyDown(hero, { key: "ArrowDown" });
  expect(logo).toHaveFocus();
  fireEvent.keyDown(logo, { key: "ArrowUp" });
  expect(hero).toHaveFocus();
  fireEvent.keyDown(hero, { key: "ArrowUp" });
  expect(hide).toHaveFocus();
  fireEvent.keyDown(hide, { key: "ArrowDown" });
  expect(hero).toHaveFocus();
  fireEvent.keyDown(hero, { key: "ArrowUp" });
  expect(hide).toHaveFocus();
  fireEvent.keyDown(hide, { key: "Escape" });
  expect(screen.queryByRole("menu")).toBeNull();
  expect(more).toHaveFocus();
});

test("play button shows Game running while running", () => {
  render(<Feature game={game} running onPlay={async () => {}} onOpenFolder={() => {}} onChangeArt={() => {}} onHide={() => {}} />);
  expect(screen.getByRole("button", { name: "Game running" })).toBeDisabled();
});

test("Feature menu hides the game", () => {
  const onHide = vi.fn();
  render(<Feature game={game} onPlay={async () => {}} onOpenFolder={() => {}} onChangeArt={() => {}} onHide={onHide} />);
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Hide from library" }));
  expect(onHide).toHaveBeenCalledWith(game);
  expect(screen.queryByRole("menu")).toBeNull();
});

test("Feature shows play time and offers favorites and art resets", () => {
  const onFavorite = vi.fn();
  const onResetArt = vi.fn();
  render(
    <Feature
      game={game}
      onPlay={async () => {}}
      onOpenFolder={() => {}}
      onChangeArt={() => {}}
      onHide={() => {}}
      stats={{ seconds: 7500, last: Math.floor(Date.now() / 1000) }}
      customHero
      onFavorite={onFavorite}
      onResetArt={onResetArt}
    />,
  );
  expect(screen.getByText("2 h 5 min played")).toBeInTheDocument();
  expect(screen.getByText("Last played today")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  expect(screen.queryByRole("menuitem", { name: "Reset logo" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Reset background" }));
  expect(onResetArt).toHaveBeenCalledWith(game, "hero");
  fireEvent.click(screen.getByRole("button", { name: "More options" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Add to favorites" }));
  expect(onFavorite).toHaveBeenCalledWith(game, true);
});
