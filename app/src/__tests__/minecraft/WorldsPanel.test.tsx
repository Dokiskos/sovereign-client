import { beforeEach, expect, test, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { size, WorldsPanel } from "../../components/minecraft/WorldsPanel";
import { profile } from "./fixtures";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn(), open: vi.fn() }));

const worlds = [{ folder: "Home", last_played: 1796500000, size: 5 * 1024 * 1024, backups: [{ file: "Home-1796400000.zip", time: 1796400000, size: 1024 }] }];

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_worlds" ? worlds : undefined));
});

test("back_up_a_world", async () => {
  render(<WorldsPanel profile={profile()} running={false} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "Back up" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("mc_world_backup", { id: profile().id, folder: "Home" }));
});

test("restore_asks_first", async () => {
  vi.mocked(ask).mockResolvedValue(false);
  render(<WorldsPanel profile={profile()} running={false} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "Restore" }));
  await waitFor(() => expect(ask).toHaveBeenCalled());
  expect(invoke).not.toHaveBeenCalledWith("mc_world_restore", expect.anything());
});

test("no_restore_while_the_game_runs", async () => {
  render(<WorldsPanel profile={profile()} running={true} notify={() => {}} />);
  expect(await screen.findByRole("button", { name: "Restore" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Back up" })).toBeDisabled();
});

test("sizes", () => {
  expect(size(5 * 1024 * 1024)).toBe("5.0 MB");
  expect(size(3 * 1024 ** 3)).toBe("3.0 GB");
});
