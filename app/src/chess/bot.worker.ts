// Runs the bot and the move analysis off the UI thread so the board and clocks stay responsive.
import { analyse } from "./analysis";
import { bestMove, type Level } from "./bot";
import { parseFen, type Move } from "./rules";

export type Req =
  | { kind: "move"; fen: string; level: Level; ms: number }
  | { kind: "analyse"; fen: string; move: Move; prevWp?: number };

self.onmessage = (e: MessageEvent<Req>) => {
  const r = e.data;
  const st = parseFen(r.fen);
  postMessage(r.kind === "move" ? bestMove(st, r.level, Math.random, r.ms) : analyse(st, r.move, r.prevWp));
};
