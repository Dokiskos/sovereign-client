import { expect, test, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { Profile } from "../components/Profile";
vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}` }));

test("steam profile shows name, source and avatar", () => {
  const { container } = render(<Profile profile={{ name: "Doki", avatar: "C:/a.png", source: "steam" }} />);
  expect(screen.getByText("Doki")).toBeInTheDocument();
  expect(screen.getByText(/· Steam/)).toBeInTheDocument();
  expect(container.querySelector("img")).not.toBeNull();
});

test("windows profile without avatar shows the first letter and no source", () => {
  render(<Profile profile={{ name: "ali", avatar: null, source: "windows" }} />);
  expect(screen.getByText("A")).toBeInTheDocument();
  expect(screen.queryByText(/Steam/)).toBeNull();
});
