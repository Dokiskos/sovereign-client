import { expect, test, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import { ProfileList } from "../../components/minecraft/ProfileList";
import { profile } from "./fixtures";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));

const list = [
  profile({ id: "pa", name: "Sovereign Client 26.3", kind: "doki_client" }),
  profile({ id: "pb", name: "Pure FPS", kind: "rust", mc_version: "26.3", loader: "vanilla", mod_count: 0 }),
  profile({ id: "pc", name: "Survival" }),
];

function renderList(over: Partial<Parameters<typeof ProfileList>[0]> = {}) {
  return render(
    <ProfileList profiles={list} selectedId="pa" progress={{}} onSelect={() => {}} onNew={() => {}} onRetry={() => {}} {...over} />,
  );
}

test("groups_doki_and_mine", () => {
  renderList();
  expect(screen.getByRole("button", { name: "+ New profile" })).toBeInTheDocument();
  const doki = screen.getByRole("group", { name: "Sovereign Client" });
  const mine = screen.getByRole("group", { name: "My profiles" });
  expect(within(doki).getByText("Sovereign Client 26.3")).toBeInTheDocument();
  expect(within(doki).queryByText("Survival")).toBeNull();
  expect(within(mine).getByText("Survival")).toBeInTheDocument();
  expect(within(mine).getByText("Pure FPS")).toBeInTheDocument();
  expect(within(mine).getByText("Fabric · 12 mods")).toBeInTheDocument();
});

test("rust_subtitle_is_orange_and_named_rust", () => {
  renderList();
  const sub = screen.getByText("Rust engine · 26.3");
  expect(sub).toHaveClass("mc-sub-rust");
});

test("installing shows progress, error shows retry", () => {
  const onRetry = vi.fn();
  renderList({
    profiles: [profile({ id: "pi", name: "Kurulan", installing: true }), profile({ id: "pe", name: "Bozuk", error: "network error" })],
    progress: { pi: 40 },
    onRetry,
  });
  expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "40");
  screen.getByRole("button", { name: "Retry" }).click();
  expect(onRetry).toHaveBeenCalledWith("pe");
});
