import { expect, test } from "vitest";
import { bestMove, botDelay } from "../../chess/bot";
import { parseFen, san, START } from "../../chess/rules";

const fixed = () => 0.5; // no noise

test("hard_finds_mate_in_one", () => {
  const s = parseFen("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1");
  expect(san(s, bestMove(s, "hard", fixed)!)).toBe("Ra8#");
});

test("medium_takes_a_free_queen", () => {
  const s = parseFen("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1");
  expect(san(s, bestMove(s, "medium", fixed)!)).toBe("Rxd5");
});

test("hard_avoids_losing_the_queen_to_a_pawn", () => {
  // Qxb6?? is met by axb6; the queen should not take the defended knight.
  const s = parseFen("4k3/p7/1n6/8/8/8/8/1Q2K3 w - - 0 1");
  expect(san(s, bestMove(s, "hard", fixed)!)).not.toBe("Qxb6");
});

test("every_level_answers_the_opening_quickly", () => {
  const s = parseFen(START);
  for (const level of ["easy", "medium", "hard"] as const) {
    const t0 = Date.now();
    expect(bestMove(s, level)).not.toBeNull();
    expect(Date.now() - t0).toBeLessThan(4000);
  }
});

test("no_move_when_mated", () => {
  expect(bestMove(parseFen("R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1"), "hard")).toBeNull();
});

test("bot_pauses_like_a_person_but_never_on_a_low_clock", () => {
  expect(botDelay("medium", Infinity, () => 0)).toBe(1000);
  expect(botDelay("hard", Infinity, () => 1)).toBe(3500);
  expect(botDelay("hard", 4000, () => 1)).toBe(100);
});

test("easy_sometimes_plays_a_random_move", () => {
  const s = parseFen("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1");
  let n = 0;
  const rng = () => [0.1, 0.99][n++ % 2]; // under the blunder chance, then the last move in the list
  expect(san(s, bestMove(s, "easy", rng)!)).not.toBe("Rxd5");
});
