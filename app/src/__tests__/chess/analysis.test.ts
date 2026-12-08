import { expect, test } from "vitest";
import { analyse, classify, isSacrifice, moveAccuracy, winPct } from "../../chess/analysis";
import { legalMoves, parseFen, san } from "../../chess/rules";

const move = (fen: string, name: string) => {
  const s = parseFen(fen);
  return { s, m: legalMoves(s).find((m) => san(s, m) === name)! };
};

test("win_chance_curve", () => {
  expect(winPct(0)).toBe(50);
  expect(winPct(100000)).toBeCloseTo(100);
  expect(winPct(300)).toBeGreaterThan(70);
});

test("mate_in_one_is_best_or_great", () => {
  const { s, m } = move("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", "Ra8#");
  expect(["best", "great"]).toContain(analyse(s, m).mark);
});

test("hanging_the_queen_is_a_blunder", () => {
  const { s, m } = move("4k3/p7/1n6/8/8/8/8/1Q2K3 w - - 0 1", "Qxb6");
  expect(analyse(s, m).mark).toBe("blunder");
});

test("a_rook_left_to_a_pawn_is_a_sacrifice", () => {
  const { s, m } = move("4k3/8/2p5/8/8/8/8/3RK3 w - - 0 1", "Rd5");
  expect(isSacrifice(s, m)).toBe(true);
  const quiet = move("4k3/8/2p5/8/8/8/8/3RK3 w - - 0 1", "Rd2");
  expect(isSacrifice(quiet.s, quiet.m)).toBe(false);
});

test("chess_com_bands", () => {
  const { s, m } = move("4k3/8/8/8/8/8/8/3RK3 w - - 0 1", "Rd2");
  const e = (playedV: number) => ({ bestV: 0, playedV, playedIsBest: false });
  expect(classify(s, m, { bestV: 0, playedV: 0, playedIsBest: true }).mark).toBe("best");
  expect(classify(s, m, e(-10)).mark).toBe("excellent");
  expect(classify(s, m, e(-40)).mark).toBe("good");
  expect(classify(s, m, e(-80)).mark).toBe("inaccuracy");
  expect(classify(s, m, e(-180)).mark).toBe("mistake");
  expect(classify(s, m, e(-600)).mark).toBe("blunder");
});

test("great_is_the_only_good_move_or_the_punishing_one", () => {
  const { s, m } = move("4k3/8/8/8/8/8/8/3RK3 w - - 0 1", "Rd2");
  expect(classify(s, m, { bestV: 0, secondV: -300, playedV: 0, playedIsBest: true }).mark).toBe("great");
  // We were at 50%, the opponent erred, and we found the move that takes it.
  expect(classify(s, m, { bestV: 500, secondV: 480, playedV: 500, playedIsBest: true }, 50).mark).toBe("great");
  expect(classify(s, m, { bestV: 0, secondV: -20, playedV: 0, playedIsBest: true }).mark).toBe("best");
});

test("miss_lets_the_opponents_mistake_go", () => {
  const { s, m } = move("4k3/8/8/8/8/8/8/3RK3 w - - 0 1", "Rd2");
  expect(classify(s, m, { bestV: 500, playedV: 0, playedIsBest: false }, 50).mark).toBe("miss");
});

test("brilliant_needs_a_sound_sacrifice", () => {
  const { s, m } = move("4k3/8/2p5/8/8/8/8/3RK3 w - - 0 1", "Rd5");
  expect(classify(s, m, { bestV: 200, playedV: 200, playedIsBest: true }).mark).toBe("brilliant");
  // Same sacrifice when it leaves us worse: just best.
  expect(classify(s, m, { bestV: -200, playedV: -200, playedIsBest: true }).mark).toBe("best");
  // Already completely winning before: not brilliant.
  expect(classify(s, m, { bestV: 2000, playedV: 2000, playedIsBest: true }, 99).mark).not.toBe("brilliant");
});

test("move_accuracy_curve", () => {
  expect(moveAccuracy(0)).toBeCloseTo(100, 0);
  expect(moveAccuracy(10)).toBeGreaterThan(60);
  expect(moveAccuracy(10)).toBeLessThan(70);
  expect(moveAccuracy(80)).toBeLessThan(1);
});
