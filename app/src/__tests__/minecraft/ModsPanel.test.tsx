import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ModsPanel } from "../../components/minecraft/ModsPanel";
import { profile } from "./fixtures";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));

const mods = [
  { project_id: "AANobbMI", version_id: "v1", file_name: "sodium-fabric-0.6.jar", sha512: "", enabled: true, bundled: true },
  { project_id: "XyZ12345", version_id: "v2", file_name: "jei-1.21.jar", sha512: "", enabled: false, bundled: false },
];

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_list_mods" ? mods : []));
});
afterEach(() => vi.useRealTimers());

test("bundled_mod_has_no_remove", async () => {
  render(<ModsPanel profile={profile()} running={false} notify={() => {}} onChange={() => {}} />);
  expect(await screen.findByText("sodium-fabric-0.6")).toBeInTheDocument();
  expect(screen.getByText("Sovereign Client")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Remove sodium-fabric-0.6" })).toBeNull();
  expect(screen.getByRole("button", { name: "Remove jei-1.21" })).toBeInTheDocument();
  expect(screen.getByRole("switch", { name: "jei-1.21" })).not.toBeChecked();
});

test("mod changes are locked while the game runs", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) =>
    cmd === "mc_list_mods" ? mods : cmd === "mc_search_mods" ? [{ project_id: "N", slug: "n", title: "Nuevo", description: "", icon_url: null, downloads: 1, author: "a", featured_gallery: null }] : [],
  );
  render(<ModsPanel profile={profile()} running notify={() => {}} onChange={() => {}} />);
  expect(await screen.findByText("Close the game to change mods.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Remove jei-1.21" })).toBeDisabled();
  expect(screen.getByRole("switch", { name: "jei-1.21" })).toBeDisabled();
  fireEvent.change(screen.getByRole("searchbox", { name: "Search mods" }), { target: { value: "nu" } });
  expect(await screen.findByRole("button", { name: "Add" })).toBeDisabled();
});

test("search_is_debounced", async () => {
  vi.useFakeTimers();
  render(<ModsPanel profile={profile()} running={false} notify={() => {}} onChange={() => {}} />);
  await act(async () => {});
  const box = screen.getByRole("searchbox", { name: "Search mods" });
  fireEvent.change(box, { target: { value: "s" } });
  await act(async () => vi.advanceTimersByTime(200));
  fireEvent.change(box, { target: { value: "sod" } });
  await act(async () => vi.advanceTimersByTime(299));
  const searches = () =>
    vi.mocked(invoke).mock.calls.filter(([c, a]) => c === "mc_search_mods" && (a as { query: string }).query !== "");
  expect(searches()).toHaveLength(0);
  await act(async () => vi.advanceTimersByTime(1));
  expect(searches()).toEqual([["mc_search_mods", { id: "p1", kind: "mod", query: "sod", offset: 0 }]]);
});

test("shaders tab browses shaders, adds one and lists it as installed", async () => {
  const hit = { project_id: "S", slug: "c", title: "Complementary", description: "d", icon_url: null, downloads: 1200000, author: "EminGT", featured_gallery: null };
  const pack = { project_id: "S", kind: "shader", title: "Complementary", file_name: "c.zip" };
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "mc_list_mods") return mods;
    if (cmd === "mc_search_mods") return (args as { kind: string }).kind === "shader" ? [hit] : [];
    if (cmd === "mc_add_pack") return [pack];
    return [];
  });
  render(<ModsPanel profile={profile()} running notify={() => {}} onChange={() => {}} />);
  fireEvent.click(await screen.findByRole("radio", { name: "Shaders" }));
  expect(await screen.findByText("EminGT · 1.2M downloads")).toBeInTheDocument();
  // Packs can change while the game runs; only mod jars are locked.
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(await screen.findByRole("button", { name: "Installed" })).toBeDisabled();
  expect(vi.mocked(invoke)).toHaveBeenCalledWith("mc_add_pack", { id: "p1", kind: "shader", projectId: "S", title: "Complementary" });
  expect(screen.getByRole("button", { name: "Remove Complementary" })).toBeInTheDocument();
});
