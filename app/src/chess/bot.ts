// Chess bots: alpha-beta search over our own rules, three strengths.
import { inCheck, legalMoves, makeMove, type Color, type Move, type State } from "./rules";

export type Level = "easy" | "medium" | "hard" | "master";

export const VALUE: Record<string, number> = { p: 100, n: 320, b: 330, r: 500, q: 900, k: 0 };
const MATE = 100000;

/** Positional bonus for a piece on square `s`, seen from its own side. */
function bonus(k: string, s: number, c: Color, endgame: boolean): number {
  const f = s & 7;
  const r = c === "w" ? s >> 3 : 7 - (s >> 3);
  const center = 7 - (Math.abs(3.5 - f) + Math.abs(3.5 - r)); // 0 at corners, 6 in the middle
  switch (k) {
    case "p":
      return r * (endgame ? 12 : 6) + (f >= 2 && f <= 5 ? r * 2 : 0);
    case "n":
      return center * 6 - 15;
    case "b":
      return center * 3;
    case "r":
      return r === 6 ? 15 : 0;
    case "q":
      return center * 1;
    default: // king: hide early, walk to the middle late
      return endgame ? center * 6 : r === 0 && (f <= 2 || f >= 6) ? 20 : -r * 10;
  }
}

/** Score for the side to move, in centipawns. */
export function evaluate(st: State): number {
  let minor = 0;
  for (const p of st.board) if (p && p.k !== "k" && p.k !== "p") minor += VALUE[p.k];
  const endgame = minor <= 1600;
  let score = 0;
  st.board.forEach((p, s) => {
    if (!p) return;
    const v = VALUE[p.k] + bonus(p.k, s, p.c, endgame);
    score += p.c === st.turn ? v : -v;
  });
  return score;
}

/** Captures first, most valuable victim by least valuable attacker; promotions too. */
function ordered(moves: Move[]): Move[] {
  const key = (m: Move) => (m.captured ? 10 * VALUE[m.captured] - VALUE[m.piece] + 1000 : 0) + (m.promo ? VALUE[m.promo] : 0);
  return moves.sort((a, b) => key(b) - key(a));
}

class Timeout extends Error {}

interface Search {
  deadline: number;
  nodes: number;
  /** follow captures past the last ply; without it the bot misjudges trades */
  quiet: boolean;
}

function quiesce(st: State, alpha: number, beta: number, s: Search, depth = 0): number {
  const stand = evaluate(st);
  if (stand >= beta) return beta;
  if (stand > alpha) alpha = stand;
  if (depth > 6) return alpha;
  for (const m of ordered(legalMoves(st).filter((m) => m.captured || m.promo))) {
    const v = -quiesce(makeMove(st, m), -beta, -alpha, s, depth + 1);
    if (v >= beta) return beta;
    if (v > alpha) alpha = v;
  }
  return alpha;
}

function negamax(st: State, depth: number, alpha: number, beta: number, ply: number, s: Search): number {
  if (++s.nodes % 512 === 0 && Date.now() > s.deadline) throw new Timeout();
  const moves = legalMoves(st);
  if (moves.length === 0) return inCheck(st) ? -MATE + ply : 0;
  if (st.half >= 100) return 0;
  if (depth === 0) return s.quiet ? quiesce(st, alpha, beta, s) : evaluate(st);
  for (const m of ordered(moves)) {
    const v = -negamax(makeMove(st, m), depth - 1, -beta, -alpha, ply + 1, s);
    if (v >= beta) return beta;
    if (v > alpha) alpha = v;
  }
  return alpha;
}

/** noise: random error added to each move's score; blunder: chance of a random legal move. */
const SETTINGS: Record<Level, { depth: number; ms: number; noise: number; quiet: boolean; blunder: number }> = {
  easy: { depth: 1, ms: 300, noise: 200, quiet: false, blunder: 0.2 },
  medium: { depth: 2, ms: 600, noise: 70, quiet: false, blunder: 0.05 },
  hard: { depth: 5, ms: 1800, noise: 0, quiet: true, blunder: 0 },
  // Played by Stockfish when it is there; this is only the fallback.
  master: { depth: 6, ms: 2500, noise: 0, quiet: true, blunder: 0 },
};

/** How long the bot seems to think, in ms: longer for stronger bots, shorter on a low clock. */
export function botDelay(level: Level, clockLeft: number, rng: () => number = Math.random): number {
  const [min, max] = { easy: [700, 1800], medium: [1000, 2800], hard: [1200, 3500], master: [1200, 3500] }[level];
  return Math.min(min + rng() * (max - min), clockLeft / 40);
}

export interface Scored {
  m: Move;
  /** centipawns for the side to move */
  v: number;
}

/**
 * Every legal move with its score, best first. `exact` scores each move fully (needed to compare
 * moves); otherwise only the best is exact. Iterative deepening: a timeout keeps the last finished depth.
 */
export function rootScores(st: State, o: { depth: number; ms: number; quiet: boolean; exact: boolean }): Scored[] {
  const s: Search = { deadline: Date.now() + o.ms, nodes: 0, quiet: o.quiet };
  let scored = ordered(legalMoves(st)).map((m) => ({ m, v: 0 }));
  for (let depth = 1; depth <= o.depth && scored.length; depth++) {
    try {
      let alpha = -MATE - 1;
      const next = scored.map(({ m }) => {
        const v = -negamax(makeMove(st, m), depth - 1, -MATE - 1, -(o.exact ? -MATE - 1 : alpha), 1, s);
        alpha = Math.max(alpha, v);
        return { m, v };
      });
      scored = next.sort((a, b) => b.v - a.v);
    } catch (e) {
      if (!(e instanceof Timeout)) throw e;
      break;
    }
  }
  return scored;
}

/** The bot's move. `rng` returns 0..1 (Math.random in play, fixed in tests). */
export function bestMove(st: State, level: Level, rng: () => number = Math.random, msCap = Infinity): Move | null {
  const cfg = SETTINGS[level];
  const moves = legalMoves(st);
  if (moves.length === 0) return null;
  if (rng() < cfg.blunder) return moves[Math.floor(rng() * moves.length)];
  // Noisy bots need every move's real score; the strong one only needs the best.
  const scored = rootScores(st, { depth: cfg.depth, ms: Math.min(cfg.ms, msCap), quiet: cfg.quiet, exact: cfg.noise > 0 });
  // Weaker bots misjudge: each move's score gets random noise before the pick.
  const pick = scored.map(({ m, v }) => ({ m, v: v + (rng() * 2 - 1) * cfg.noise }));
  return pick.reduce((a, b) => (b.v > a.v ? b : a)).m;
}
