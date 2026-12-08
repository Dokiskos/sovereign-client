// Stockfish's view of a move, for the marks (the app runs the engine; see chess.rs).
import { chessEval, type EngineLine } from "../api";
import { MATE, type Eval } from "./analysis";
import { inCheck, legalMoves, makeMove, sqName, toFen, type Move, type State } from "./rules";

const DEPTH = 14;

/** Centipawns for the side to move; a mate in n is just short of MATE so faster mates score higher. */
export function lineValue(l: EngineLine): number {
  if (l.cp !== null) return l.cp;
  const n = l.mate ?? 0;
  return n > 0 ? MATE - n : -MATE - n;
}

export const uci = (m: Move) => sqName(m.from) + sqName(m.to) + (m.promo ?? "");

export async function stockfishEval(before: State, m: Move, ev = chessEval): Promise<Eval> {
  const lines = await ev(toFen(before), 2, DEPTH);
  if (!lines.length) throw new Error("no engine lines");
  const bestV = lineValue(lines[0]);
  const secondV = lines[1] ? lineValue(lines[1]) : undefined;
  const played = uci(m);
  if (lines[0].mv === played) return { bestV, secondV, playedV: bestV, playedIsBest: true };
  if (lines[1]?.mv === played) return { bestV, secondV, playedV: secondV!, playedIsBest: false };
  const after = makeMove(before, m);
  let playedV: number;
  if (!legalMoves(after).length) playedV = inCheck(after) ? MATE : 0;
  else {
    const reply = await ev(toFen(after), 1, DEPTH);
    if (!reply.length) throw new Error("no engine lines");
    playedV = -lineValue(reply[0]);
  }
  return { bestV, secondV, playedV, playedIsBest: false };
}
