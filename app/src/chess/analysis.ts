// Move marks the way chess.com describes them: an "expected points" (winning chance) loss decides
// Best … Blunder; Brilliant, Great and Miss are the special cases on top.
import { rootScores, VALUE } from "./bot";
import { attacked, legalMoves, makeMove, type Move, type State } from "./rules";

export type Mark = "brilliant" | "great" | "best" | "excellent" | "good" | "inaccuracy" | "mistake" | "miss" | "blunder";
export const MARKS: Mark[] = ["brilliant", "great", "best", "excellent", "good", "inaccuracy", "mistake", "miss", "blunder"];
export const MATE = 100000;

/** Engine view of one move, all scores in centipawns for the mover. */
export interface Eval {
  bestV: number;
  /** the second-best move, when known (finds "only moves") */
  secondV?: number;
  playedV: number;
  playedIsBest: boolean;
}

/** Winning chance in percent for a score in centipawns (the usual logistic curve). */
export function winPct(cp: number): number {
  return 50 + 50 * (2 / (1 + Math.exp(-0.00368208 * cp)) - 1);
}

const same = (a: Move, b: Move) => a.from === b.from && a.to === b.to && a.promo === b.promo;

/** The moved piece (not a pawn) is left where the opponent wins material by taking it. */
export function isSacrifice(before: State, m: Move): boolean {
  if (m.piece === "p" || m.piece === "k") return false;
  const after = makeMove(before, m);
  const takers = legalMoves(after).filter((x) => x.to === m.to);
  if (!takers.length) return false;
  const cheapest = Math.min(...takers.map((x) => VALUE[x.piece]));
  const given = VALUE[m.piece] - (m.captured ? VALUE[m.captured] : 0);
  const defended = attacked(after, m.to, before.turn);
  return given > 100 && (!defended || cheapest < VALUE[m.piece]);
}

/**
 * chess.com's bands of expected-points loss: Best 0, Excellent ≤ 2, Good ≤ 5, Inaccuracy ≤ 10,
 * Mistake ≤ 20, Blunder above (in percent here). `prevWp`: the mover's winning chance after their own
 * previous move, if known.
 */
export function classify(before: State, m: Move, e: Eval, prevWp?: number): { mark: Mark; wp: number; acc: number } {
  return { ...pick(before, m, e, prevWp), acc: moveAccuracy(winPct(e.bestV) - winPct(e.playedV)) };
}

/** Accuracy of one move from the winning chance it lost (lichess's published curve), 0–100. */
export function moveAccuracy(loss: number): number {
  return Math.min(100, Math.max(0, 103.1668 * Math.exp(-0.04354 * Math.max(0, loss)) - 3.1669));
}

function pick(before: State, m: Move, e: Eval, prevWp?: number): { mark: Mark; wp: number } {
  const wpBest = winPct(e.bestV);
  const wp = winPct(e.playedV);
  const loss = Math.max(0, wpBest - wp);
  // The opponent's last move handed over this much.
  const gift = prevWp === undefined ? 0 : wpBest - prevWp;
  if (loss <= 2) {
    // Brilliant: a good piece sacrifice, not left worse off, and not already completely winning.
    if (isSacrifice(before, m) && wp >= 50 && (prevWp ?? 0) < 97) return { mark: "brilliant", wp };
    // Great: the critical move: the only good one, or the one that punishes the opponent's mistake.
    const only = e.secondV !== undefined && wpBest - winPct(e.secondV) >= 10;
    if (e.playedIsBest && (only || gift >= 15)) return { mark: "great", wp };
    return { mark: e.playedIsBest ? "best" : "excellent", wp };
  }
  if (loss <= 5) return { mark: "good", wp };
  // Miss: the opponent had just erred and this move let it go, without losing ground either.
  if (gift >= 15 && wp >= (prevWp ?? 0) - 5) return { mark: "miss", wp };
  if (loss <= 10) return { mark: "inaccuracy", wp };
  if (loss <= 20) return { mark: "mistake", wp };
  return { mark: "blunder", wp };
}

/** Our own engine's view of a move (used when Stockfish isn't available). */
export function ownEval(before: State, m: Move, ms = 1500): Eval {
  const scored = rootScores(before, { depth: 4, ms, quiet: true, exact: true });
  const played = scored.find((s) => same(s.m, m)) ?? scored[0];
  return { bestV: scored[0].v, secondV: scored[1]?.v, playedV: played.v, playedIsBest: same(scored[0].m, m) };
}

export function analyse(before: State, m: Move, prevWp?: number, ms = 1500) {
  return classify(before, m, ownEval(before, m, ms), prevWp);
}
