import { beforeEach, expect, test, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { UpdateBanner } from "../components/UpdateBanner";
import { onUpdateStatus, updateApply, updateLater, updateStatus, type UpdateStatus } from "../api";

vi.mock("../api", () => ({ updateStatus: vi.fn(), updateApply: vi.fn(), updateLater: vi.fn(), onUpdateStatus: vi.fn() }));

const ready: UpdateStatus = { current: "1.3.0", state: "ready", version: "1.3.1", message: null, dismissed: false };
let emit: (s: UpdateStatus) => void = () => {};

beforeEach(() => {
  vi.mocked(updateLater).mockResolvedValue();
  vi.mocked(onUpdateStatus).mockImplementation(async (cb) => {
    emit = cb;
    return () => {};
  });
});

test("a ready update offers restart or later", async () => {
  vi.mocked(updateStatus).mockResolvedValue({ ...ready, state: "idle", version: null });
  vi.mocked(updateApply).mockRejectedValue("A game is running.");
  const notify = vi.fn();
  render(<UpdateBanner notify={notify} />);
  await waitFor(() => expect(updateStatus).toHaveBeenCalled());
  expect(screen.queryByRole("button", { name: "Restart to update" })).toBeNull();

  act(() => emit(ready));
  expect(screen.getByText("Sovereign Client 1.3.1 is ready")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Restart to update" }));
  expect(updateApply).toHaveBeenCalled();
  // Refused but still good (the backend keeps it ready): the offer stays.
  await waitFor(() => expect(notify).toHaveBeenCalledWith("A game is running."));
  expect(screen.getByText("Sovereign Client 1.3.1 is ready")).toBeInTheDocument();

  // "Later" is remembered by the backend for the session.
  fireEvent.click(screen.getByRole("button", { name: "Later" }));
  expect(updateLater).toHaveBeenCalledWith("1.3.1");
  act(() => emit({ ...ready, dismissed: true }));
  expect(screen.queryByText("Sovereign Client 1.3.1 is ready")).toBeNull();
});

test("a rejected update (failed verification) takes the banner away", async () => {
  vi.mocked(updateStatus).mockResolvedValue(ready);
  render(<UpdateBanner notify={() => {}} />);
  await waitFor(() => expect(screen.getByText("Sovereign Client 1.3.1 is ready")).toBeInTheDocument());
  act(() => emit({ ...ready, state: "error", version: null, message: "The update signature does not match." }));
  expect(screen.queryByText("Sovereign Client 1.3.1 is ready")).toBeNull();
});

test("a rebuilt window shows a ready update, unless Later was chosen for it", async () => {
  vi.mocked(updateStatus).mockResolvedValue(ready);
  const { unmount } = render(<UpdateBanner notify={() => {}} />);
  await waitFor(() => expect(screen.getByText("Sovereign Client 1.3.1 is ready")).toBeInTheDocument());
  unmount();

  vi.mocked(updateStatus).mockClear().mockResolvedValue({ ...ready, dismissed: true });
  render(<UpdateBanner notify={() => {}} />);
  await waitFor(() => expect(updateStatus).toHaveBeenCalled());
  await act(async () => {});
  expect(screen.queryByText("Sovereign Client 1.3.1 is ready")).toBeNull();
});
