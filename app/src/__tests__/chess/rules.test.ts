import { expect, test } from "vitest";
import { legalMoves, makeMove, parseFen, perft, result, san, START, positionKey, toFen, sqIndex } from "../../chess/rules";

const KIWIPETE = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

test("perft_start_position", () => {
  const s = parseFen(START);
  expect([1, 2, 3].map((d) => perft(s, d))).toEqual([20, 400, 8902]);
});

test("perft_kiwipete_castling_ep_promotion", () => {
  const s = parseFen(KIWIPETE);
  expect([1, 2, 3].map((d) => perft(s, d))).toEqual([48, 2039, 97862]);
});

test("perft_position_3_ep_and_pins", () => {
  expect(perft(parseFen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"), 4)).toBe(43238);
});

test("perft_position_4_promotions", () => {
  expect(perft(parseFen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"), 3)).toBe(9467);
});

test("fen_round_trip", () => {
  expect(toFen(parseFen(KIWIPETE))).toBe(KIWIPETE);
});

function play(...sans: string[]) {
  let s = parseFen(START);
  const seen = [positionKey(s)];
  for (const x of sans) {
    const m = legalMoves(s).find((m) => san(s, m) === x);
    if (!m) throw new Error(`no move ${x}`);
    s = makeMove(s, m);
    seen.push(positionKey(s));
  }
  return { s, seen };
}

test("fools_mate_is_checkmate", () => {
  const { s, seen } = play("f3", "e5", "g4", "Qh4#");
  expect(result(s, seen)).toEqual({ over: true, winner: "b", reason: "checkmate" });
});

test("threefold_repetition_is_a_draw", () => {
  const { s, seen } = play("Nf3", "Nf6", "Ng1", "Ng8", "Nf3", "Nf6", "Ng1", "Ng8");
  expect(result(s, seen)).toEqual({ over: true, winner: null, reason: "repetition" });
});

test("stalemate_and_bare_kings", () => {
  expect(result(parseFen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1"), [])).toMatchObject({ reason: "stalemate" });
  expect(result(parseFen("7k/8/6K1/8/8/8/8/8 b - - 0 1"), [])).toMatchObject({ reason: "material" });
});

test("san_disambiguates_and_marks_castling", () => {
  const s = parseFen("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
  const names = legalMoves(s).map((m) => san(s, m));
  expect(names).toContain("O-O");
  expect(names).toContain("O-O-O");
  const t = parseFen("4k3/8/8/8/8/8/K7/R6R w - - 0 1");
  const rooks = legalMoves(t).map((m) => san(t, m));
  expect(rooks).toContain("Rad1");
  expect(rooks).toContain("Rhd1");
});

test("ep_capture_removes_the_pawn", () => {
  const { s } = play("e4", "a6", "e5", "d5");
  const m = legalMoves(s).find((m) => m.flag === "e")!;
  expect(san(s, m)).toBe("exd6");
  expect(makeMove(s, m).board[sqIndex("d5")]).toBeNull();
});
