import { beforeEach, expect, test, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ServersPage, ServerContentPanel } from "../../components/minecraft/ServersPage";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => `asset://${p}`, invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn(), open: vi.fn() }));

const paper = { id: "srvabc", name: "Friends", mc: "1.21.4", kind: "paper" as const, created: 1 };

beforeEach(() => vi.mocked(invoke).mockReset());

test("a_new_server_is_made_with_the_chosen_kind_and_version", async () => {
  let made = false;
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "mc_servers") return made ? [paper] : [];
    if (cmd === "mc_server_versions") return ["1.21.4", "1.21.1"];
    if (cmd === "mc_server_create") {
      made = true;
      expect(args).toEqual({ name: "Friends", mc: "1.21.1", kind: "fabric" });
      return paper;
    }
    return undefined;
  });
  render(<ServersPage notify={() => {}} />);
  fireEvent.click((await screen.findAllByRole("button", { name: "+ New server" }))[0]);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "Friends" } });
  fireEvent.click(screen.getByRole("radio", { name: /Fabric/ }));
  fireEvent.change(await screen.findByRole("combobox", { name: "Minecraft version" }), { target: { value: "1.21.1" } });
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("mc_server_create", expect.anything()));
  expect(await screen.findByRole("heading", { name: "Friends" })).toBeInTheDocument();
});

test("a_paper_server_offers_plugins_and_datapacks_not_mods", async () => {
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === "mc_server_content") return ["LuckPerms.jar"];
    if (cmd === "mc_server_search") return [{ project_id: "p1", slug: "essx", title: "EssentialsX", description: "", icon_url: null, downloads: 5, author: "", featured_gallery: null }];
    if (cmd === "mc_server_add") return ["EssentialsX.jar", "LuckPerms.jar"];
    return undefined;
  });
  render(<ServerContentPanel server={paper} notify={() => {}} />);
  expect(screen.getByRole("tab", { name: "Plugins" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Datapacks" })).toBeInTheDocument();
  expect(screen.queryByRole("tab", { name: "Mods" })).toBeNull();
  expect(await screen.findByText("LuckPerms.jar")).toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Add" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("mc_server_add", { id: "srvabc", content: "plugin", projectId: "p1" }));
  expect(await screen.findByText("EssentialsX.jar")).toBeInTheDocument();
});
