import { expect, test } from "vitest";
import { lineValue, stockfishEval } from "../../chess/stockfish";
import { MATE } from "../../chess/analysis";
import { legalMoves, parseFen, san, START } from "../../chess/rules";

test("mate_scores", () => {
  expect(lineValue({ mv: "a1a8", cp: null, mate: 1 })).toBe(MATE - 1);
  expect(lineValue({ mv: "a1a8", cp: null, mate: -2 })).toBe(-MATE + 2);
  expect(lineValue({ mv: "e2e4", cp: 31, mate: null })).toBe(31);
});

test("played_move_is_scored_from_the_reply_position", async () => {
  const s = parseFen(START);
  const m = legalMoves(s).find((x) => san(s, x) === "a3")!;
  const calls: string[] = [];
  const ev = async (fen: string, multipv: number) => {
    calls.push(fen);
    return multipv === 2
      ? [{ mv: "e2e4", cp: 30, mate: null }, { mv: "d2d4", cp: 28, mate: null }]
      : [{ mv: "e7e5", cp: 15, mate: null }];
  };
  expect(await stockfishEval(s, m, ev)).toEqual({ bestV: 30, secondV: 28, playedV: -15, playedIsBest: false });
  expect(calls[1]).toContain(" b "); // the second look is from Black's side, after a3
});

test("best_move_needs_one_engine_call", async () => {
  const s = parseFen(START);
  const m = legalMoves(s).find((x) => san(s, x) === "e4")!;
  let n = 0;
  const ev = async () => (n++, [{ mv: "e2e4", cp: 30, mate: null }, { mv: "d2d4", cp: 28, mate: null }]);
  expect((await stockfishEval(s, m, ev)).playedIsBest).toBe(true);
  expect(n).toBe(1);
});
