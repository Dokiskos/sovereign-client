import { beforeEach, expect, test, vi } from "vitest";

const listeners: Record<string, (e: { payload: unknown }) => void> = {};
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => {
    listeners[name] = cb;
    return () => {};
  },
}));

import { start } from "../main";

const info = (mode: "install" | "uninstall" | "update") => ({
  version: "0.2.1",
  size_mb: 12.4,
  default_dir: "C:\\Users\\Çağrı\\AppData\\Local\\Doki Launcher",
  mode,
  installed_dir: null,
  relaunch: true,
});

let root: HTMLElement;
beforeEach(() => {
  invoke.mockReset();
  document.body.innerHTML = '<div id="app"></div>';
  root = document.getElementById("app")!;
});

const button = (label: string) => [...root.querySelectorAll("button")].find((b) => b.textContent === label);

test("shows install screen by default", async () => {
  invoke.mockResolvedValueOnce(info("install"));
  await start(root);
  expect(root.textContent).toContain("Version 0.2.1 · 12 MB");
  expect(root.textContent).toContain("Add a desktop shortcut");
  expect(root.querySelector<HTMLInputElement>("#desktop")!.checked).toBe(true);
  expect(button("INSTALL")).toBeTruthy();
  expect(root.textContent).toContain("Location: C:\\Users\\Çağrı\\AppData\\Local\\Doki Launcher");
});

test("uninstall mode shows remove screen", async () => {
  invoke.mockResolvedValueOnce(info("uninstall"));
  await start(root);
  expect(root.textContent).toContain("Uninstall Sovereign Client?");
  expect(root.querySelector<HTMLInputElement>("#wipe")!.checked).toBe(false);
  expect(button("INSTALL")).toBeUndefined();

  invoke.mockResolvedValueOnce(undefined);
  button("UNINSTALL")!.click();
  await vi.waitFor(() => expect(root.textContent).toContain("Uninstalled"));
  expect(invoke).toHaveBeenLastCalledWith("run_uninstall", { args: { delete_user_data: false } });
  expect(button("CLOSE")).toBeTruthy();
});

test("progress event updates bar", async () => {
  invoke.mockResolvedValueOnce(info("install")).mockResolvedValueOnce(undefined);
  await start(root);
  button("INSTALL")!.click();
  expect(invoke).toHaveBeenLastCalledWith("run_install", {
    args: { dir: "C:\\Users\\Çağrı\\AppData\\Local\\Doki Launcher", desktop: true },
  });
  expect(root.textContent).toContain("Installing…");
  expect(root.querySelector<HTMLButtonElement>(".x")!.disabled).toBe(true);

  listeners["setup-progress"]({ payload: { step: "copying", percent: 64 } });
  expect(root.querySelector<HTMLElement>(".bar i")!.style.width).toBe("64%");
  expect(root.textContent).toContain("Copying files");
  expect(root.textContent).toContain("64%");

  listeners["setup-progress"]({ payload: { step: "done", percent: 100 } });
  await vi.waitFor(() => expect(root.textContent).toContain("Installation complete"), { timeout: 2500 });
  expect(root.textContent).toContain("✓ Ready");
  expect(button("LAUNCH")).toBeTruthy();
});

test("error shows retry", async () => {
  invoke.mockResolvedValue(undefined);
  invoke.mockResolvedValueOnce(info("install"));
  await start(root);
  button("INSTALL")!.click();
  listeners["setup-error"]({ payload: "Doki Launcher is running. Close it and try again." });
  expect(root.textContent).toContain("Doki Launcher is running. Close it and try again.");
  expect(root.querySelector<HTMLButtonElement>(".x")!.disabled).toBe(false);

  button("Try again")!.click();
  expect(invoke).toHaveBeenLastCalledWith("run_install", expect.anything());
  expect(root.textContent).toContain("Installing…");
});

test("update mode installs at once, then starts Doki", async () => {
  invoke.mockResolvedValue(true);
  invoke.mockResolvedValueOnce(info("update"));
  await start(root);
  expect(invoke).toHaveBeenLastCalledWith("run_update");
  expect(root.textContent).toContain("Updating to 0.2.1");
  expect(button("INSTALL")).toBeUndefined();
  expect(root.querySelector<HTMLButtonElement>(".x")!.disabled).toBe(true);

  listeners["setup-error"]({ payload: "Doki Launcher is running. Close it and try again." });
  button("Try again")!.click();
  expect(invoke).toHaveBeenLastCalledWith("run_update");

  listeners["setup-progress"]({ payload: { step: "done", percent: 100 } });
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith("launch_installed"), { timeout: 2500 });
});
test("update after quitting (no relaunch) closes when done", async () => {
  invoke.mockResolvedValue(true);
  invoke.mockResolvedValueOnce({ ...info("update"), relaunch: false });
  await start(root);
  listeners["setup-progress"]({ payload: { step: "done", percent: 100 } });
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith("close"), { timeout: 2500 });
  expect(invoke).not.toHaveBeenCalledWith("launch_installed");
});

test("an update that is not newer installs nothing and goes straight to the end", async () => {
  invoke.mockResolvedValue(undefined);
  invoke.mockResolvedValueOnce(info("update")).mockResolvedValueOnce(false);
  await start(root);
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith("launch_installed"));
});