// Chess rules: board, legal moves, check/mate/draw, SAN and FEN. No dependencies.
// Squares are 0..63, a1 = 0, h1 = 7, a8 = 56.

export type Color = "w" | "b";
export type Kind = "p" | "n" | "b" | "r" | "q" | "k";
export interface Piece {
  c: Color;
  k: Kind;
}

export interface State {
  board: (Piece | null)[];
  turn: Color;
  /** castling rights: K Q k q */
  castle: string;
  /** en passant target square or -1 */
  ep: number;
  half: number;
  full: number;
}

export interface Move {
  from: number;
  to: number;
  piece: Kind;
  captured?: Kind;
  promo?: Kind;
  /** e = en passant, k = king-side castle, q = queen-side castle, d = double pawn push */
  flag?: "e" | "k" | "q" | "d";
}

export const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

const file = (s: number) => s & 7;
const rank = (s: number) => s >> 3;
export const sqName = (s: number) => "abcdefgh"[file(s)] + (rank(s) + 1);
export const sqIndex = (n: string) => (n.charCodeAt(1) - 49) * 8 + (n.charCodeAt(0) - 97);
const other = (c: Color): Color => (c === "w" ? "b" : "w");

export function parseFen(fen: string): State {
  const [rows, turn, castle, ep, half, full] = fen.trim().split(/\s+/);
  const board: (Piece | null)[] = Array(64).fill(null);
  rows.split("/").forEach((row, i) => {
    let f = 0;
    for (const ch of row) {
      if (/\d/.test(ch)) f += Number(ch);
      else {
        board[(7 - i) * 8 + f] = { c: ch === ch.toUpperCase() ? "w" : "b", k: ch.toLowerCase() as Kind };
        f++;
      }
    }
  });
  return {
    board,
    turn: turn as Color,
    castle: castle === "-" ? "" : castle,
    ep: ep && ep !== "-" ? sqIndex(ep) : -1,
    half: Number(half ?? 0),
    full: Number(full ?? 1),
  };
}

/** Position part of the FEN (board, turn, castling, en passant): equal keys = same position. */
export function positionKey(s: State): string {
  return toFen(s).split(" ").slice(0, 4).join(" ");
}

export function toFen(s: State): string {
  const rows: string[] = [];
  for (let r = 7; r >= 0; r--) {
    let row = "";
    let empty = 0;
    for (let f = 0; f < 8; f++) {
      const p = s.board[r * 8 + f];
      if (!p) empty++;
      else {
        if (empty) row += empty;
        empty = 0;
        row += p.c === "w" ? p.k.toUpperCase() : p.k;
      }
    }
    rows.push(row + (empty || ""));
  }
  return [rows.join("/"), s.turn, s.castle || "-", s.ep >= 0 ? sqName(s.ep) : "-", s.half, s.full].join(" ");
}

const KNIGHT = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];
const KING = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
const ROOK = [[1, 0], [-1, 0], [0, 1], [0, -1]];
const BISHOP = [[1, 1], [1, -1], [-1, 1], [-1, -1]];

function step(s: number, df: number, dr: number): number {
  const f = file(s) + df;
  const r = rank(s) + dr;
  return f < 0 || f > 7 || r < 0 || r > 7 ? -1 : r * 8 + f;
}

/** Is `sq` attacked by any piece of color `by`? */
export function attacked(st: State, sq: number, by: Color): boolean {
  const b = st.board;
  const is = (t: number, ...kinds: Kind[]) => t >= 0 && b[t]?.c === by && kinds.includes(b[t]!.k);
  const pawnDir = by === "w" ? -1 : 1; // a white pawn attacks from one rank below
  if (is(step(sq, -1, pawnDir), "p") || is(step(sq, 1, pawnDir), "p")) return true;
  if (KNIGHT.some(([f, r]) => is(step(sq, f, r), "n"))) return true;
  if (KING.some(([f, r]) => is(step(sq, f, r), "k"))) return true;
  const ray = (dirs: number[][], kinds: Kind[]) =>
    dirs.some(([f, r]) => {
      for (let t = step(sq, f, r); t >= 0; t = step(t, f, r)) {
        if (b[t]) return is(t, ...kinds);
      }
      return false;
    });
  return ray(ROOK, ["r", "q"]) || ray(BISHOP, ["b", "q"]);
}

function kingSquare(st: State, c: Color): number {
  return st.board.findIndex((p) => p?.c === c && p.k === "k");
}

export function inCheck(st: State, c: Color = st.turn): boolean {
  const k = kingSquare(st, c);
  return k >= 0 && attacked(st, k, other(c));
}

function pseudoMoves(st: State): Move[] {
  const out: Move[] = [];
  const b = st.board;
  const me = st.turn;
  for (let from = 0; from < 64; from++) {
    const p = b[from];
    if (!p || p.c !== me) continue;
    const add = (to: number, extra: Partial<Move> = {}) => {
      const cap = b[to]?.k;
      out.push({ from, to, piece: p.k, ...(cap ? { captured: cap } : {}), ...extra });
    };
    if (p.k === "p") {
      const dir = me === "w" ? 1 : -1;
      const last = me === "w" ? 7 : 0;
      const pushes = (to: number, extra: Partial<Move> = {}) => {
        if (rank(to) === last) for (const k of ["q", "r", "b", "n"] as Kind[]) add(to, { ...extra, promo: k });
        else add(to, extra);
      };
      const one = step(from, 0, dir);
      if (one >= 0 && !b[one]) {
        pushes(one);
        const two = step(one, 0, dir);
        if (rank(from) === (me === "w" ? 1 : 6) && !b[two]) add(two, { flag: "d" });
      }
      for (const df of [-1, 1]) {
        const to = step(from, df, dir);
        if (to < 0) continue;
        if (b[to] && b[to]!.c !== me) pushes(to);
        else if (to === st.ep) out.push({ from, to, piece: "p", captured: "p", flag: "e" });
      }
    } else if (p.k === "n" || p.k === "k") {
      for (const [f, r] of p.k === "n" ? KNIGHT : KING) {
        const to = step(from, f, r);
        if (to >= 0 && b[to]?.c !== me) add(to);
      }
      if (p.k === "k") castles(st, from, add);
    } else {
      const dirs = p.k === "r" ? ROOK : p.k === "b" ? BISHOP : [...ROOK, ...BISHOP];
      for (const [f, r] of dirs) {
        for (let to = step(from, f, r); to >= 0; to = step(to, f, r)) {
          if (b[to]?.c === me) break;
          add(to);
          if (b[to]) break;
        }
      }
    }
  }
  return out;
}

function castles(st: State, from: number, add: (to: number, extra: Partial<Move>) => void) {
  const me = st.turn;
  const home = me === "w" ? 4 : 60;
  if (from !== home || attacked(st, home, other(me))) return;
  const [kRight, qRight] = me === "w" ? ["K", "Q"] : ["k", "q"];
  const free = (...sq: number[]) => sq.every((s) => !st.board[s]);
  const safe = (...sq: number[]) => sq.every((s) => !attacked(st, s, other(me)));
  const rook = (s: number) => st.board[s]?.c === me && st.board[s]?.k === "r";
  if (st.castle.includes(kRight) && rook(home + 3) && free(home + 1, home + 2) && safe(home + 1, home + 2)) {
    add(home + 2, { flag: "k" });
  }
  if (st.castle.includes(qRight) && rook(home - 4) && free(home - 1, home - 2, home - 3) && safe(home - 1, home - 2)) {
    add(home - 2, { flag: "q" });
  }
}

export function makeMove(st: State, m: Move): State {
  const b = st.board.slice();
  const me = st.turn;
  const p = b[m.from]!;
  b[m.from] = null;
  b[m.to] = m.promo ? { c: me, k: m.promo } : p;
  if (m.flag === "e") b[m.to + (me === "w" ? -8 : 8)] = null;
  if (m.flag === "k") [b[m.to - 1], b[m.to + 1]] = [b[m.to + 1], null];
  if (m.flag === "q") [b[m.to + 1], b[m.to - 2]] = [b[m.to - 2], null];
  let castle = st.castle;
  // Moving the king or a rook, or capturing a rook on its corner, loses that right.
  const lose: Record<number, string> = { 0: "Q", 7: "K", 56: "q", 63: "k", 4: "KQ", 60: "kq" };
  for (const s of [m.from, m.to]) if (lose[s]) castle = castle.replace(new RegExp(`[${lose[s]}]`, "g"), "");
  return {
    board: b,
    turn: other(me),
    castle,
    ep: m.flag === "d" ? (m.from + m.to) / 2 : -1,
    half: m.piece === "p" || m.captured ? 0 : st.half + 1,
    full: st.full + (me === "b" ? 1 : 0),
  };
}

export function legalMoves(st: State): Move[] {
  return pseudoMoves(st).filter((m) => !inCheck(makeMove(st, m), st.turn));
}

/** Neither side can mate: bare kings, or a lone minor piece. */
export function insufficient(st: State): boolean {
  const rest = st.board.filter((p) => p && p.k !== "k") as Piece[];
  return rest.length === 0 || (rest.length === 1 && (rest[0].k === "n" || rest[0].k === "b"));
}

export function san(st: State, m: Move, moves = legalMoves(st)): string {
  let s: string;
  if (m.flag === "k") s = "O-O";
  else if (m.flag === "q") s = "O-O-O";
  else {
    const to = sqName(m.to);
    if (m.piece === "p") {
      s = (m.captured ? sqName(m.from)[0] + "x" : "") + to + (m.promo ? "=" + m.promo.toUpperCase() : "");
    } else {
      const twins = moves.filter((o) => o.piece === m.piece && o.to === m.to && o.from !== m.from);
      let dis = "";
      if (twins.length) {
        const sameFile = twins.some((o) => file(o.from) === file(m.from));
        const sameRank = twins.some((o) => rank(o.from) === rank(m.from));
        dis = !sameFile ? sqName(m.from)[0] : !sameRank ? sqName(m.from)[1] : sqName(m.from);
      }
      s = m.piece.toUpperCase() + dis + (m.captured ? "x" : "") + to;
    }
  }
  const next = makeMove(st, m);
  if (inCheck(next)) s += legalMoves(next).length ? "+" : "#";
  return s;
}

export type Result =
  | { over: false }
  | { over: true; winner: Color | null; reason: "checkmate" | "stalemate" | "fifty" | "repetition" | "material" | "time" | "resign" };

/** `seen` = positionKey of every position so far, the current one included. */
export function result(st: State, seen: string[]): Result {
  if (legalMoves(st).length === 0) {
    return inCheck(st) ? { over: true, winner: other(st.turn), reason: "checkmate" } : { over: true, winner: null, reason: "stalemate" };
  }
  if (insufficient(st)) return { over: true, winner: null, reason: "material" };
  if (st.half >= 100) return { over: true, winner: null, reason: "fifty" };
  const key = positionKey(st);
  if (seen.filter((k) => k === key).length >= 3) return { over: true, winner: null, reason: "repetition" };
  return { over: false };
}

/** Counts leaf positions at `depth` (move generator check). */
export function perft(st: State, depth: number): number {
  if (depth === 0) return 1;
  const moves = legalMoves(st);
  if (depth === 1) return moves.length;
  return moves.reduce((n, m) => n + perft(makeMove(st, m), depth - 1), 0);
}
