import { beforeEach, expect, test, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { NewProfileModal } from "../../components/minecraft/NewProfileModal";
import { profile } from "./fixtures";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), ask: vi.fn() }));

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    const a = args as Record<string, string>;
    if (cmd === "mc_versions")
      return a.kind === "doki_client"
        ? [{ mc: "26.3", available: false }, { mc: "1.21.1", available: true }]
        : [{ mc: "1.21.4", available: true }, { mc: "1.21.1", available: true }];
    if (cmd === "mc_loader_versions") return ["0.16.10", "0.16.9"];
    if (cmd === "mc_optional_mods") return [];
    if (cmd === "mc_create") return profile({ installing: true });
    return [];
  });
});

const renderModal = (over = {}) =>
  render(<NewProfileModal onClose={() => {}} onCreated={() => {}} notify={() => {}} {...over} />);

test("rust_is_disabled_coming_soon", async () => {
  renderModal();
  const rust = screen.getByRole("button", { name: /Rust/ });
  expect(rust).toBeDisabled();
  expect(rust).toHaveTextContent("coming soon");
});

test("curseforge lists local instances and creates from the chosen one", async () => {
  const inst = { name: "Vulkan Optimization", dir: "C:\cf\Vulkan Optimization", mc: "26.3", loader: "fabric", loader_version: "0.20.1", mods: 27, thumb: null };
  const base = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => (cmd === "mc_cf_instances" ? [inst] : base(cmd, args)));
  renderModal();
  fireEvent.click(screen.getByRole("button", { name: /Custom/ }));
  fireEvent.click(screen.getByRole("button", { name: "Next →" }));
  fireEvent.click(screen.getByRole("button", { name: /CurseForge/ }));
  fireEvent.click(await screen.findByRole("button", { name: /Vulkan Optimization/ }));
  expect(screen.getByText("Fabric · 26.3 · 27 mods")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("mc_create", { req: { name: "", kind: "custom", source: "curseforge", cf_instance: inst.dir } }),
  );
});

const openDoki = () => {
  renderModal();
  fireEvent.click(screen.getByRole("button", { name: /Sovereign Client/ }));
  fireEvent.click(screen.getByRole("button", { name: "Next →" }));
};

test("untested_doki_versions_in_collapsed_section", async () => {
  openDoki();
  expect(await screen.findByRole("button", { name: "1.21.1" })).toBeEnabled();
  const details = screen.getByText("Untested versions").closest("details")!;
  expect(details.open).toBe(false);
  expect(screen.getByRole("button", { name: /26\.3/, hidden: true })).toBeEnabled();
  fireEvent.click(screen.getByText("Untested versions"));
  expect(details.open).toBe(true);
  expect(screen.getByRole("button", { name: /26\.3/ })).toBeVisible();
  expect(screen.getByText(/the game may not start or may crash/)).toBeVisible();
  expect(screen.queryByText("coming soon")).toBeNull();
});

test("untested_doki_version_creates_with_doki_source", async () => {
  openDoki();
  await screen.findByRole("button", { name: "1.21.1" });
  fireEvent.click(screen.getByText("Untested versions"));
  fireEvent.click(screen.getByRole("button", { name: /26\.3/ }));
  expect(screen.getByRole("button", { name: /26\.3/ })).toHaveTextContent("untested");
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("mc_create", { req: expect.objectContaining({ source: "doki", mc: "26.3" }) }),
  );
});

test("untested_section_hidden_when_all_verified", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) =>
    cmd === "mc_versions" ? [{ mc: "1.21.1", available: true }] : [],
  );
  openDoki();
  await screen.findByRole("button", { name: "1.21.1" });
  expect(screen.queryByText("Untested versions")).toBeNull();
});

test("no_verified_versions_shows_hint", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) =>
    cmd === "mc_versions" ? [{ mc: "26.3", available: false }] : [],
  );
  openDoki();
  expect(await screen.findByText("No verified versions")).toBeInTheDocument();
});

test("scratch_sends_create_req", async () => {
  const onCreated = vi.fn();
  renderModal({ onCreated });
  fireEvent.click(screen.getByRole("button", { name: /Custom/ }));
  fireEvent.click(screen.getByRole("button", { name: "Next →" }));
  fireEvent.click(screen.getByRole("button", { name: /From scratch/ }));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Survival" } });
  const mc = screen.getByLabelText("Minecraft");
  await screen.findByRole("option", { name: "1.21.1" });
  fireEvent.change(mc, { target: { value: "1.21.1" } });
  fireEvent.change(screen.getByLabelText("Loader"), { target: { value: "fabric" } });
  await screen.findByRole("option", { name: "0.16.10" });
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  await waitFor(() => expect(onCreated).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("mc_create", {
    req: expect.objectContaining({ name: "Survival", kind: "custom", source: "scratch", mc: "1.21.1", loader: "fabric", loader_version: "0.16.10" }),
  });
});
