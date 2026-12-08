import { expect, test } from "vitest";
import { textOn } from "../color";

test("textOn picks whichever of white and #111 contrasts more", () => {
  expect(textOn("#000000")).toBe("#fff");
  expect(textOn("#0267e7")).toBe("#fff"); // luminance ≈ 0.16
  expect(textOn("#cf0807")).toBe("#fff");
  expect(textOn("#e04848")).toBe("#111"); // luminance ≈ 0.21, just past the ≈ 0.18 crossover
  expect(textOn("#ffffff")).toBe("#111");
  expect(textOn("#f3c64b")).toBe("#111");
});
