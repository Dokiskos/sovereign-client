import { expect, test, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ServerPanel } from "../../components/minecraft/ServerPanel";
import { profile } from "./fixtures";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn(), open: vi.fn() }));

const settings = { level: "world", difficulty: "normal", gamemode: "survival", pvp: true, motd: "Hi", max_players: 20, view_distance: 10, simulation_distance: 10, hardcore: false, allow_flight: false, whitelist: false, spawn_protection: 16, allow_nether: true, command_blocks: false, seed: "", cracked: false };
const off = { running: false, starting: false, address: null, log: [], eula: false, busy: false, total_mb: 16384, settings, playit: true, voice: false };

beforeEach(() => vi.mocked(invoke).mockReset());

test("start_needs_the_eula_ticked_and_sends_it", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) =>
    cmd === "mc_server_status" ? off : cmd === "mc_worlds" ? [{ folder: "Home", last_played: 1, size: 1, backups: [] }] : undefined,
  );
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  fireEvent.change(await screen.findByRole("combobox", { name: "World" }), { target: { value: "Home" } });
  const start = await screen.findByRole("button", { name: "Start server" });
  expect(start).toBeDisabled();
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.click(start);
  expect(invoke).toHaveBeenCalledWith("mc_server_start", { id: profile().id, accept: true, settings: { ...settings, level: "Home" }, world: "Home", ramMb: null, voice: false });
});

test("running_server_shows_the_address", async () => {
  const on = { ...off, running: true, eula: true, address: "bright-fox.gl.joinmc.link", log: ["Done (3.1s)!"] };
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? on : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  expect(await screen.findByText("bright-fox.gl.joinmc.link")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Stop server" })).toBeInTheDocument();
  expect(screen.getByText("localhost")).toBeInTheDocument(); // the host joins locally
});

test("link_playit_before_the_first_start", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? { ...off, playit: false } : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "Link playit.gg" }));
  expect(invoke).toHaveBeenCalledWith("playit_link");
  expect(screen.queryByRole("button", { name: "Start server" })).toBeNull();
});

test("a_chosen_ram_limit_is_sent_and_remembered", async () => {
  localStorage.clear();
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? { ...off, eula: true } : cmd === "mc_worlds" ? [] : undefined));
  const { unmount } = render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("switch", { name: "RAM: automatic" }));
  fireEvent.change(screen.getByRole("slider", { name: "Server RAM" }), { target: { value: "6144" } });
  fireEvent.click(screen.getByRole("button", { name: "Start server" }));
  expect(invoke).toHaveBeenCalledWith("mc_server_start", expect.objectContaining({ ramMb: 6144 }));
  unmount();
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  expect(await screen.findByRole("slider", { name: "Server RAM" })).toHaveValue("6144");
});

test("more_settings_reach_the_server", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? { ...off, eula: true } : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("switch", { name: "Players without an account (adds a login plugin)" }));
  fireEvent.change(screen.getByRole("spinbutton", { name: "Max players" }), { target: { value: "8" } });
  fireEvent.click(screen.getByRole("button", { name: "Start server" }));
  expect(invoke).toHaveBeenCalledWith(
    "mc_server_start",
    expect.objectContaining({ settings: expect.objectContaining({ cracked: true, max_players: 8 }) }),
  );
});

test("new_address_asks_first_then_asks_playit", async () => {
  const { ask } = await import("@tauri-apps/plugin-dialog");
  vi.mocked(ask).mockResolvedValue(true);
  const on = { ...off, running: true, eula: true, address: "old.tun.ply.gg", log: [] };
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? on : cmd === "mc_server_new_address" ? "new.tun.ply.gg" : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "New address" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("mc_server_new_address", { id: profile().id }));
  expect(ask).toHaveBeenCalled();
});

test("voice_chat_switch_is_sent_with_start", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? { ...off, eula: true, voice: true } : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  const sw = await screen.findByRole("switch", { name: "Voice chat" });
  await waitFor(() => expect(sw).toBeChecked()); // the server's own choice
  fireEvent.click(sw);
  fireEvent.click(screen.getByRole("button", { name: "Start server" }));
  expect(invoke).toHaveBeenCalledWith("mc_server_start", expect.objectContaining({ voice: false }));
});

test("warns_when_zapret_blocks_friends", async () => {
  const on = { ...off, running: true, eula: true, address: "a.tun.ply.gg", dpi_tool: "zapret" };
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "mc_server_status" ? on : cmd === "mc_worlds" ? [] : undefined));
  render(<ServerPanel id={profile().id} worldsOf={profile().id} notify={() => {}} />);
  expect(await screen.findByText(/zapret is on/)).toBeInTheDocument();
});
