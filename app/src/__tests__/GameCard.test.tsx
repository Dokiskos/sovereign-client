import { expect, test, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { GameCard } from "../components/GameCard";
import type { Game } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));

const base: Game = {
  id: "steam:1091500",
  name: "Cyberpunk 2077",
  source: "steam",
  install_dir: "C:/Games/Cyberpunk 2077",
  launch: { kind: "uri", uri: "steam://rungameid/1091500" },
  art: { hero: "C:/art/hero.jpg", logo: null, card: null, accent: null },
};

test("GameCard renders logo image when art.logo set", () => {
  render(<GameCard game={{ ...base, art: { ...base.art, logo: "C:/art/logo.png" } }} selected={false} onSelect={() => {}} />);
  expect(screen.getByAltText("Cyberpunk 2077")).toHaveAttribute("src", "asset://C:/art/logo.png");
});

test("GameCard renders name when no logo", () => {
  render(<GameCard game={base} selected={false} onSelect={() => {}} />);
  expect(screen.getByText(base.name)).toBeInTheDocument();
});

test("GameCard shows no badge text", () => {
  const { container } = render(<GameCard game={base} selected onSelect={() => {}} />);
  expect(container.textContent).not.toMatch(/%|FPS/i);
});

test("GameCard prefers card thumbnail over hero", () => {
  const { container } = render(
    <GameCard game={{ ...base, art: { ...base.art, card: "C:/art/card.jpg" } }} selected={false} onSelect={() => {}} />,
  );
  expect(container.querySelector("img.art-hero")).toHaveAttribute("src", "asset://C:/art/card.jpg");
});

test("GameCard falls back from a broken card to the hero, then to the gradient", () => {
  const { container } = render(
    <GameCard game={{ ...base, art: { ...base.art, card: "C:/art/card.jpg" } }} selected={false} onSelect={() => {}} />,
  );
  fireEvent.error(container.querySelector("img.art-hero")!);
  expect(container.querySelector("img.art-hero")).toHaveAttribute("src", "asset://C:/art/hero.jpg");
  fireEvent.error(container.querySelector("img.art-hero")!);
  expect(container.querySelector("img.art-hero")).toBeNull();
  expect(container.querySelector(".art-fallback")).not.toBeNull();
});
