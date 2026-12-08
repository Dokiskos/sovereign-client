import { expect, test, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { stepsToShow, Tour, TOUR, VERSION, WHATS_NEW } from "../components/Tour";

test("first run gets the tour, an update what's new, then nothing", () => {
  expect(stepsToShow(null)).toEqual({ steps: TOUR, fresh: false });
  const since = stepsToShow("1.8.0");
  expect(since?.fresh).toBe(true);
  expect(since?.steps).toEqual(WHATS_NEW.flatMap((w) => w.steps)); // every version since
  expect(stepsToShow("1.9.4")?.steps).toEqual(WHATS_NEW.filter((w) => w.version === "1.9.5").flatMap((w) => w.steps));
  expect(stepsToShow(VERSION)).toBeNull();
});

test("steps go one by one, skip what's not on screen, and end", async () => {
  render(
    <>
      <button data-tour="servers">Servers</button>
      <button data-tour="settings">Settings</button>
    </>,
  );
  const onOpen = vi.fn();
  const onDone = vi.fn();
  const steps = [
    { target: '[data-tour="servers"]', page: "servers" as const, title: "Servers", body: "Own server." },
    { target: '[data-tour="nowhere"]', title: "Gone", body: "Skipped." },
    { target: '[data-tour="settings"]', title: "Settings", body: "Last." },
  ];
  render(<Tour steps={steps} fresh onOpen={onOpen} onDone={onDone} />);
  expect(await screen.findByText("Own server.")).toBeInTheDocument();
  expect(screen.getByText("New")).toBeInTheDocument();
  expect(onOpen).toHaveBeenCalledWith("servers");
  fireEvent.click(screen.getByRole("button", { name: "Next" }));
  expect(await screen.findByText("Last.", {}, { timeout: 3000 })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Got it" }));
  expect(onDone).toHaveBeenCalled();
});
