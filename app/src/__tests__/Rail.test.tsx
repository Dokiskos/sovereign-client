import { expect, test, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { Rail } from "../components/Rail";

test("Rail shows coming-soon items disabled", () => {
  render(<Rail active="library" half="games" onNavigate={() => {}} />);
  const soon = ["Smoothness (Frame Generation)", "Friends"].map((n) =>
    screen.getByRole("button", { name: `${n} (coming soon)` }),
  );
  for (const b of soon) {
    expect(b).toBeDisabled();
    expect(b).toHaveAttribute("aria-disabled", "true");
    expect(b).toHaveAttribute("title", b.getAttribute("aria-label"));
  }
  expect(screen.getAllByRole("button", { name: /\(coming soon\)$/ })).toHaveLength(2);
  expect(screen.getByRole("button", { name: "Library" })).toBeEnabled();
  expect(screen.getByRole("button", { name: "Settings" })).toBeEnabled();
  expect(screen.getByRole("button", { name: "Library" })).toHaveAttribute("aria-current", "page");
});

test("each half shows its own items; Settings is in both", () => {
  const onNavigate = vi.fn();
  const { rerender } = render(<Rail active="library" half="games" onNavigate={onNavigate} />);
  expect(screen.queryByRole("button", { name: "Profiles" })).toBeNull();
  rerender(<Rail active="minecraft" half="minecraft" onNavigate={onNavigate} />);
  expect(screen.queryByRole("button", { name: "Library" })).toBeNull();
  expect(screen.queryByRole("button", { name: "FPS Profiles (coming soon)" })).toBeNull();
  expect(screen.getByRole("button", { name: "Settings" })).toBeEnabled();
  const profiles = screen.getByRole("button", { name: "Profiles" });
  expect(profiles).toHaveAttribute("aria-current", "page");
  fireEvent.click(profiles);
  expect(onNavigate).toHaveBeenCalledWith("minecraft");
});
