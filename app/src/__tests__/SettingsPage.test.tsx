import { beforeEach, expect, test, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { accelerator, bufferGb, SettingsPage } from "../components/SettingsPage";
import { clipsInstall, clipsReady, clipsTestSound, getSettings, voiceInstall, voiceReady, hiddenGames, onUpdateStatus, openDoc, openLogs, setSettings, unhideGame, updateCheck, updateStatus, type UpdateStatus } from "../api";

vi.mock("../api", () => ({
  getSettings: vi.fn(),
  setSettings: vi.fn(),
  updateStatus: vi.fn(),
  updateCheck: vi.fn(),
  onUpdateStatus: vi.fn(),
  hiddenGames: vi.fn(async () => []),
  unhideGame: vi.fn(),
  openDoc: vi.fn(async () => {}),
  openLogs: vi.fn(async () => {}),
  clipsFolder: vi.fn(async () => "C:\Users\me\Videos\Sovereign Client"),
  clipsReady: vi.fn(),
  clipsInstall: vi.fn(async () => {}),
  onClipsProgress: vi.fn(async () => () => {}),
  pickFolder: vi.fn(),
  pickExe: vi.fn(),
  clipsTestSound: vi.fn(async () => {}),
  voiceReady: vi.fn(),
  voiceInstall: vi.fn(async () => {}),
  onVoiceProgress: vi.fn(async () => () => {}),
}));

const stored = { sgdb_api_key: null, hide_on_launch: true, restore_on_exit: true, theme: "aurora", auto_update: true, discord_rpc: true, start_with_windows: false, close_to_tray: false, clips: { enabled: false, keys: [{ hotkey: "F8", seconds: 30 }], quality: "medium" as const, source: "games" as const, app: null, dir: null, sound: true, volume: 70, voice: false, phrases: [{ phrase: "clip that", seconds: 30 }], mic: false } };
const idle: UpdateStatus = { current: "1.3.0", state: "idle", version: null, message: null, dismissed: false };
const noop = () => {};
let emit: (s: UpdateStatus) => void = noop;

beforeEach(() => {
  vi.mocked(updateStatus).mockResolvedValue(idle);
  vi.mocked(updateCheck).mockResolvedValue();
  vi.mocked(onUpdateStatus).mockImplementation(async (cb) => {
    emit = cb;
    return noop;
  });
});

test("Appearance offers eighteen themes; picking one saves it and applies it to <html>", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);

  const group = screen.getByRole("radiogroup", { name: "Appearance" });
  const options = screen.getAllByRole("radio");
  expect(options.map((o) => o.closest("label")?.textContent)).toEqual([
    expect.stringContaining("Imperial"),
    expect.stringContaining("Royal"),
    expect.stringContaining("Crimson"),
    expect.stringContaining("Platinum"),
    expect.stringContaining("Cyberpunk"),
    expect.stringContaining("Vermin"),
    expect.stringContaining("Pine"),
    expect.stringContaining("Navy"),
    expect.stringContaining("Azure"),
    expect.stringContaining("Aurora"),
    expect.stringContaining("Sunset"),
    expect.stringContaining("Sakura"),
    expect.stringContaining("Ocean"),
    expect.stringContaining("Forest"),
    expect.stringContaining("Ember"),
    expect.stringContaining("Midnight"),
    expect.stringContaining("Candy"),
    expect.stringContaining("New Year"),
  ]);
  expect(options).toHaveLength(18);
  expect(group).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("radio", { name: /Aurora/ })).toBeChecked());

  fireEvent.click(screen.getByRole("radio", { name: /Sunset/ }));
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, theme: "sunset" }));
  expect(document.documentElement.dataset.theme).toBe("sunset");
  expect(screen.getByRole("radio", { name: /Sunset/ })).toBeChecked();
});

test("an unknown stored theme shows as Imperial", async () => {
  vi.mocked(getSettings).mockResolvedValue({ ...stored, theme: "neon" });
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  await waitFor(() => expect(screen.getByRole("radio", { name: /Imperial/ })).toBeChecked());
});

test("Updates shows the version, saves the toggle and reports a manual check", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);

  await waitFor(() => expect(screen.getByText("Version 1.3.0")).toBeInTheDocument());
  const auto = screen.getByRole("switch", { name: "Check automatically" });
  await waitFor(() => expect(auto).toBeChecked());
  fireEvent.click(auto);
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, auto_update: false }));

  fireEvent.click(screen.getByRole("button", { name: "Check now" }));
  expect(updateCheck).toHaveBeenCalled();
  act(() => emit({ ...idle, state: "downloading", version: "1.3.1" }));
  expect(screen.getByText("Downloading 1.3.1…")).toBeInTheDocument();
  act(() => emit({ ...idle, state: "uptodate" }));
  expect(screen.getByText("You're up to date")).toBeInTheDocument();
  act(() => emit({ ...idle, state: "error", message: "Couldn't check for updates" }));
  expect(screen.getByText("Couldn't check for updates")).toBeInTheDocument();
});

test("Library lists hidden games and shows one again", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(hiddenGames).mockResolvedValue([{ id: "steam:9", name: "Oops" }]);
  vi.mocked(unhideGame).mockResolvedValue([]);
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  expect(await screen.findByText("Oops")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show" }));
  await waitFor(() => expect(screen.queryByText("Oops")).toBeNull());
  expect(unhideGame).toHaveBeenCalledWith("steam:9");
});

test("Startup toggles save start with Windows and keep in tray", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const start = await screen.findByRole("switch", { name: "Start with Windows" });
  await waitFor(() => expect(start).not.toBeChecked());
  fireEvent.click(start);
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, start_with_windows: true }));
  fireEvent.click(screen.getByRole("switch", { name: "Keep running in the tray when closed" }));
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, start_with_windows: true, close_to_tray: true }));
});

test("About opens the terms, the privacy policy and the log folder", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  fireEvent.click(await screen.findByRole("button", { name: "Terms" }));
  fireEvent.click(screen.getByRole("button", { name: "Privacy" }));
  fireEvent.click(screen.getByRole("button", { name: "Open log folder" }));
  expect(openDoc).toHaveBeenCalledWith("terms");
  expect(openDoc).toHaveBeenCalledWith("privacy");
  expect(openLogs).toHaveBeenCalled();
});

test("turning clips on fetches ffmpeg first, then saves", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  vi.mocked(clipsReady).mockResolvedValue(false);
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const sw = await screen.findByRole("switch", { name: "Record clips while playing" });
  await waitFor(() => expect(sw).toBeEnabled());
  fireEvent.click(sw);
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, clips: { ...stored.clips, enabled: true } }));
  expect(clipsInstall).toHaveBeenCalled();
});

test("a clip key's button records the next key with its modifiers", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const b = await screen.findByRole("button", { name: "Clip key: F8" });
  fireEvent.click(b);
  fireEvent.keyDown(b, { key: "Alt", code: "AltLeft", altKey: true });
  fireEvent.keyDown(b, { key: "F10", code: "F10", altKey: true });
  await waitFor(() => expect(setSettings).toHaveBeenCalledWith({ ...stored, clips: { ...stored.clips, keys: [{ hotkey: "Alt+F10", seconds: 30 }] } }));
});

test("keys can be added, given their own length and removed; a repeated hotkey is refused", async () => {
  const two = { ...stored, clips: { ...stored.clips, keys: [{ hotkey: "F8", seconds: 30 }, { hotkey: "F9", seconds: 300 }] } };
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  const notify = vi.fn();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={notify} />);
  expect(await screen.findByRole("button", { name: "Remove F8" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Add key" }));
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith(two));
  const f9 = await screen.findByRole("button", { name: "Clip key: F9" });
  fireEvent.click(f9);
  fireEvent.keyDown(f9, { key: "F8", code: "F8" });
  expect(notify).toHaveBeenCalledWith("F8 is already a clip key");
  expect(setSettings).toHaveBeenCalledTimes(1);
  fireEvent.change(screen.getByRole("combobox", { name: "Length for F9" }), { target: { value: "60" } });
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...two, clips: { ...two.clips, keys: [two.clips.keys[0], { hotkey: "F9", seconds: 60 }] } }));
  fireEvent.click(screen.getByRole("button", { name: "Remove F8" }));
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...two, clips: { ...two.clips, keys: [{ hotkey: "F9", seconds: 60 }] } }));
});

test("accelerator names keys the way the backend reads them", () => {
  const k = (key: string, code: string, m: Partial<{ ctrlKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) =>
    accelerator({ key, code, ctrlKey: false, altKey: false, shiftKey: false, ...m });
  expect(k("c", "KeyC", { ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+C");
  expect(k("1", "Digit1", { altKey: true })).toBe("Alt+1");
  expect(k("F8", "F8")).toBe("F8");
  expect(k("Shift", "ShiftLeft", { shiftKey: true })).toBeNull();
});

test("long lengths show the disk the buffer can take", async () => {
  expect(bufferGb(1200, "medium")).toBeCloseTo(2.23, 1);
  expect(bufferGb(1200, "high")).toBeCloseTo(4.43, 1);
  vi.mocked(getSettings).mockResolvedValue(stored);
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const sel = await screen.findByRole("combobox", { name: "Length for F8" });
  expect(Array.from((sel as HTMLSelectElement).options).map((o) => o.text)).toContain("20 min · up to 2.2 GB");
  expect(Array.from((sel as HTMLSelectElement).options).map((o) => o.text)).toContain("1 min");
});

test("the clip sound can be turned off, and its volume is saved and played when let go", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const slider = await screen.findByRole("slider", { name: "Sound volume" });
  fireEvent.change(slider, { target: { value: "30" } });
  expect(setSettings).not.toHaveBeenCalled();
  fireEvent.pointerUp(slider);
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...stored, clips: { ...stored.clips, volume: 30 } }));
  expect(clipsTestSound).toHaveBeenCalledWith(30);
  fireEvent.click(screen.getByRole("switch", { name: "Sound when a clip is saved" }));
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...stored, clips: { ...stored.clips, volume: 30, sound: false } }));
  expect(screen.queryByRole("slider", { name: "Sound volume" })).toBeNull();
});

test("voice clips download recognition first, then phrases can be edited, added and removed", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  vi.mocked(voiceReady).mockResolvedValue(false);
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const sw = await screen.findByRole("switch", { name: "Save clips by voice" });
  await waitFor(() => expect(sw).toBeEnabled());
  expect(screen.queryByRole("textbox", { name: "Phrase 1" })).toBeNull();
  fireEvent.click(sw);
  const on = { ...stored, clips: { ...stored.clips, voice: true } };
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith(on));
  expect(voiceInstall).toHaveBeenCalled();
  const phrase = await screen.findByRole("textbox", { name: "Phrase 1" });
  fireEvent.change(phrase, { target: { value: "Client clip that" } });
  fireEvent.blur(phrase);
  const renamed = { ...on, clips: { ...on.clips, phrases: [{ phrase: "Client clip that", seconds: 30 }] } };
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith(renamed));
  fireEvent.click(screen.getByRole("button", { name: "Add phrase" }));
  const two = { ...renamed, clips: { ...renamed.clips, phrases: [...renamed.clips.phrases, { phrase: "save the last five", seconds: 300 }] } };
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith(two));
  fireEvent.click(screen.getByRole("button", { name: "Remove phrase 1" }));
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...two, clips: { ...two.clips, phrases: [{ phrase: "save the last five", seconds: 300 }] } }));
});

test("the microphone can be mixed into clips", async () => {
  vi.mocked(getSettings).mockResolvedValue(stored);
  vi.mocked(setSettings).mockResolvedValue();
  render(<SettingsPage onAddGame={noop} onRescan={noop} scanning={false} notify={noop} />);
  const sw = await screen.findByRole("switch", { name: "Record my microphone" });
  await waitFor(() => expect(sw).toBeEnabled());
  expect(sw).not.toBeChecked();
  fireEvent.click(sw);
  await waitFor(() => expect(setSettings).toHaveBeenLastCalledWith({ ...stored, clips: { ...stored.clips, mic: true } }));
});
