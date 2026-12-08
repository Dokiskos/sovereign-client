import { expect, test } from "vitest";
import { nearest } from "../gamepad";

const box = (left: number, top: number) => ({ left, top, width: 100, height: 60 });

test("focus moves to the nearest control in the pressed direction", () => {
  const from = box(200, 200);
  const grid = [box(320, 200), box(80, 200), box(200, 300), box(200, 100), box(330, 290)];
  expect(nearest(from, grid, "right")).toBe(0);
  expect(nearest(from, grid, "left")).toBe(1);
  expect(nearest(from, grid, "down")).toBe(2); // straight below beats the closer diagonal
  expect(nearest(from, grid, "up")).toBe(3);
  expect(nearest(from, [box(80, 200)], "right")).toBe(-1);
});
