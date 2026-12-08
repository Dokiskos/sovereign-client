import { afterEach, expect, test, vi } from "vitest";
import { act, render } from "@testing-library/react";
import { Ambient } from "../components/Art";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (p: string) => p, invoke: vi.fn() }));
afterEach(() => vi.useRealTimers());

test("Ambient drops the previous layer once the fade is over", () => {
  vi.useFakeTimers();
  const { container, rerender } = render(<Ambient src="a.jpg" />);
  rerender(<Ambient src="b.jpg" />);
  expect(container.querySelectorAll(".ambient > *")).toHaveLength(2);
  act(() => vi.advanceTimersByTime(400));
  const left = container.querySelectorAll(".ambient > *");
  expect(left).toHaveLength(1);
  expect(left[0]).toHaveAttribute("src", "b.jpg");
});
