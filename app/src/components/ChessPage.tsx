import { useEffect, useMemo, useRef, useState } from "react";
import { chessBestMove, chessEngineInstall, chessEngineReady, discordStatus, onChessEngineProgress } from "../api";
import { analyse, classify, MARKS, type Mark } from "../chess/analysis";
import { stockfishEval, uci } from "../chess/stockfish";
import { PieceSvg } from "../chess/pieces";
import { playSound, soundFor } from "../chess/sound";
import { bestMove, botDelay, type Level } from "../chess/bot";
import type { Req } from "../chess/bot.worker";
import {
  inCheck,
  legalMoves,
  makeMove,
  parseFen,
  positionKey,
  result,
  san,
  sqName,
  START,
  toFen,
  type Color,
  type Kind,
  type Move,
  type Result,
  type State,
} from "../chess/rules";
import { t } from "../i18n";

export type Clock = "1+1" | "5" | "none";
const CLOCKS: Record<Clock, { base: number; inc: number } | null> = {
  "1+1": { base: 60_000, inc: 1_000 },
  "5": { base: 300_000, inc: 0 },
  none: null,
};
const NAME: Record<Kind, string> = { k: "king", q: "queen", r: "rook", b: "bishop", n: "knight", p: "pawn" };
const LEVELS: Level[] = ["easy", "medium", "hard", "master"];
const LEVEL_LABEL: Record<Level, string> = { easy: "Easy", medium: "Medium", hard: "Hard", master: "Master" };
/** Stockfish strength per level; null = full strength. Easy and Medium are our own engine. */
const STOCKFISH_ELO: Partial<Record<Level, number | null>> = { hard: 1900, master: null };
const SETUP_KEY = "sovereign-chess";
const MARK_LABEL: Record<Mark, string> = {
  brilliant: "Brilliant",
  great: "Great",
  best: "Best",
  excellent: "Excellent",
  good: "Good",
  inaccuracy: "Inaccuracy",
  mistake: "Mistake",
  miss: "Miss",
  blunder: "Blunder",
};
const MARK_SYMBOL: Record<Mark, string> = {
  brilliant: "!!",
  great: "!",
  best: "★",
  excellent: "✓",
  good: "✓",
  inaccuracy: "?!",
  mistake: "?",
  miss: "✕",
  blunder: "??",
};

function LastMark({ mark }: { mark: Mark }) {
  return (
    <small className={`chess-last mkt-${mark}`}>
      <Badge mark={mark} /> {t(MARK_LABEL[mark])}
    </small>
  );
}

function Badge({ mark }: { mark: Mark }) {
  return (
    <i className={`mk mk-${mark}`} title={t(MARK_LABEL[mark])} aria-label={t(MARK_LABEL[mark])}>
      {MARK_SYMBOL[mark]}
    </i>
  );
}

interface Setup {
  level: Level;
  color: Color | "random";
  clock: Clock;
}

export interface Game {
  id: number;
  st: State;
  /** the position before the last move */
  before: State | null;
  /** one per move, filled in as each analysis finishes */
  marks: (Mark | null)[];
  /** each move's accuracy (0–100), filled in with its mark */
  acc: (number | null)[];
  /** each side's winning chance after its latest analysed move */
  wp: { w?: number; b?: number };
  seen: string[];
  moves: string[];
  /** every move played, in order */
  played: Move[];
  /** the position after each move; [0] is the start */
  positions: State[];
  last: Move | null;
  over: Result;
  you: Color;
  level: Level;
  clock: Clock;
  time: { w: number; b: number };
}

export function newGame(s: Setup, rng = Math.random): Game {
  const st = parseFen(START);
  const base = CLOCKS[s.clock]?.base ?? 0;
  return {
    id: Math.random(),
    st,
    before: null,
    marks: [],
    acc: [],
    wp: {},
    seen: [positionKey(st)],
    moves: [],
    played: [],
    positions: [st],
    last: null,
    over: { over: false },
    you: s.color === "random" ? (rng() < 0.5 ? "w" : "b") : s.color,
    level: s.level,
    clock: s.clock,
    time: { w: base, b: base },
  };
}

/** Plays `m` for the side to move: notation, repetition record, increment, end of game. */
export function play(g: Game, m: Move): Game {
  const label = san(g.st, m);
  const st = makeMove(g.st, m);
  const seen = [...g.seen, positionKey(st)];
  const inc = CLOCKS[g.clock]?.inc ?? 0;
  const time = { ...g.time, [g.st.turn]: g.time[g.st.turn] + inc };
  return { ...g, st, before: g.st, seen, moves: [...g.moves, label], played: [...g.played, m], positions: [...g.positions, st], marks: [...g.marks, null], acc: [...g.acc, null], last: m, over: result(st, seen), time };
}

/** Work for the worker (bot move, move analysis); where workers don't exist (tests) it runs here. */
function ask<T>(req: Req, here: () => T): Promise<T> {
  if (typeof Worker === "undefined") return new Promise((r) => setTimeout(() => r(here()), 0));
  return new Promise((resolve) => {
    const w = new Worker(new URL("../chess/bot.worker.ts", import.meta.url), { type: "module" });
    w.onmessage = (e: MessageEvent<T>) => {
      resolve(e.data);
      w.terminate();
    };
    w.onerror = () => {
      resolve(here());
      w.terminate();
    };
    w.postMessage(req);
  });
}

const ownThink = (st: State, level: Level, ms: number) =>
  ask<Move | null>({ kind: "move", fen: toFen(st), level, ms }, () => bestMove(st, level, Math.random, ms));

/** Hard and Master play with Stockfish when it is installed; anything else (or a failure) uses ours. */
async function think(st: State, level: Level, ms: number, stockfish: boolean): Promise<Move | null> {
  const elo = STOCKFISH_ELO[level];
  if (stockfish && elo !== undefined) {
    try {
      const mv = await chessBestMove(toFen(st), elo, Math.min(ms, 2000));
      const m = legalMoves(st).find((x) => uci(x) === mv);
      if (m) return m;
    } catch {
      // engine unavailable: our own engine below
    }
  }
  return ownThink(st, level, ms);
}

/** Counts of each mark per side: [you, bot]. */
/** Average accuracy per side, [you, bot], or null before any move of that side is analysed. */
export function accuracy(g: Game): [number | null, number | null] {
  const avg = (mine: boolean) => {
    const v = g.acc.filter((a, ply): a is number => a !== null && (ply % 2 === 0) === (g.you === "w") === mine);
    return v.length ? v.reduce((x, y) => x + y, 0) / v.length : null;
  };
  return [avg(true), avg(false)];
}

export function tally(g: Game): Record<Mark, [number, number]> {
  const out = Object.fromEntries(MARKS.map((m) => [m, [0, 0]])) as Record<Mark, [number, number]>;
  // Ply 0 is White's first move.
  g.marks.forEach((m, ply) => m && out[m][(ply % 2 === 0) === (g.you === "w") ? 0 : 1]++);
  return out;
}

function loadSetup(): Setup {
  try {
    return { level: "medium", color: "w", clock: "5", ...JSON.parse(localStorage.getItem(SETUP_KEY) ?? "{}") };
  } catch {
    return { level: "medium", color: "w", clock: "5" };
  }
}

export function fmtClock(ms: number) {
  const s = Math.max(0, ms) / 1000;
  if (s < 10) return s.toFixed(1);
  return `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
}

function outcome(r: Result, you: Color): string {
  if (!r.over) return "";
  if (r.winner === null) {
    const why = { stalemate: "stalemate", fifty: "fifty-move rule", repetition: "threefold repetition", material: "insufficient material" } as Record<string, string>;
    return t("Draw: {why}", { why: t(why[r.reason] ?? r.reason) });
  }
  const won = r.winner === you;
  if (r.reason === "checkmate") return won ? t("Checkmate. You win") : t("Checkmate. You lose");
  if (r.reason === "time") return won ? t("Time's up. You win") : t("Time's up. You lose");
  return t("You resigned");
}

export function ChessPage() {
  const [setup, setSetup] = useState<Setup>(loadSetup);
  const [g, setG] = useState<Game | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [promo, setPromo] = useState<Move[] | null>(null);
  const tick = useRef(0);
  // Stockfish (for the marks) is fetched the first time Chess opens; until then our own engine marks.
  const [engine, setEngine] = useState<"checking" | "downloading" | "ready" | "none">("checking");
  const [got, setGot] = useState(0);
  const engineRef = useRef(engine);
  engineRef.current = engine;

  useEffect(() => {
    let live = true;
    let off: (() => void) | undefined;
    (async () => {
      try {
        if (await chessEngineReady()) return void (live && setEngine("ready"));
        if (live) setEngine("downloading");
        off = await onChessEngineProgress((p) => live && setGot(p.total ? p.done / p.total : 0));
        await chessEngineInstall();
        if (live) setEngine("ready");
      } catch {
        if (live) setEngine("none");
      }
    })();
    return () => {
      live = false;
      off?.();
    };
  }, []);

  const legal = useMemo(() => (g ? legalMoves(g.st) : []), [g?.st]); // eslint-disable-line react-hooks/exhaustive-deps
  const yourTurn = !!g && !g.over.over && g.st.turn === g.you;
  // Looking back at an earlier position (null = the live one).
  const [view, setView] = useState<number | null>(null);
  const viewing = !!g && view !== null && view < g.positions.length - 1;
  const step = (to: number) => g && setView(to >= g.positions.length - 1 ? null : Math.max(0, to));

  useEffect(() => {
    if (!g) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement)?.closest("input, textarea, select")) return;
      const now = view ?? g.positions.length - 1;
      if (e.key === "ArrowLeft") step(now - 1);
      else if (e.key === "ArrowRight") step(now + 1);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  /** `s` defaults to the setup screen's choices, which are remembered; a rematch passes its own. */
  function start(s: Setup = setup) {
    if (s === setup) {
      try {
        localStorage.setItem(SETUP_KEY, JSON.stringify(setup));
      } catch {
        // storage blocked: the choices just reset next time
      }
    }
    setSel(null);
    setPromo(null);
    setView(null);
    setG(newGame(s));
  }

  // The bot's turn.
  useEffect(() => {
    if (!g || g.over.over || g.st.turn === g.you) return;
    const at = g.st;
    const left = CLOCKS[g.clock] ? g.time[at.turn] : Infinity;
    const began = Date.now();
    let live = true;
    think(at, g.level, Math.max(150, left / 30), engineRef.current === "ready").then((m) => {
      // Thinks like a person would: a pause that includes the search time already spent.
      setTimeout(() => {
        if (live && m) setG((cur) => (cur && cur.st === at && !cur.over.over ? play(cur, m) : cur));
      }, Math.max(0, botDelay(g.level, left) - (Date.now() - began)));
    });
    return () => {
      live = false;
    };
  }, [g?.st]); // eslint-disable-line react-hooks/exhaustive-deps

  // Discord shows the game while it lasts (no-op outside the app).
  const playing = g && !g.over.over ? `${t("Chess")} · ${t("Bot")} ${t(LEVEL_LABEL[g.level])}` : null;
  useEffect(() => {
    discordStatus(playing).catch(() => {});
    return () => void discordStatus(null).catch(() => {});
  }, [playing]);

  // A sound for each move, and one when the game ends.
  useEffect(() => {
    if (!g?.last) return;
    playSound(soundFor(!!g.last.captured, inCheck(g.st), g.over.over));
  }, [g?.moves.length, g?.over.over]); // eslint-disable-line react-hooks/exhaustive-deps

  // Every move gets its mark once the analysis (in a worker) finishes.
  useEffect(() => {
    if (!g?.before || !g.last) return;
    const { id, before, last } = g;
    const ply = g.moves.length - 1;
    const mover = before.turn;
    const prevWp = g.wp[mover];
    const own = () => ask({ kind: "analyse", fen: toFen(before), move: last, prevWp }, () => analyse(before, last, prevWp, 300));
    const run =
      engineRef.current === "ready"
        ? stockfishEval(before, last)
            .then((e) => classify(before, last, e, prevWp))
            .catch(own)
        : own();
    run.then((r) =>
      setG((cur) =>
        cur && cur.id === id && cur.marks.length > ply
          ? {
              ...cur,
              marks: cur.marks.map((m, i) => (i === ply ? r.mark : m)),
              acc: cur.acc.map((a, i) => (i === ply ? r.acc : a)),
              wp: { ...cur.wp, [mover]: r.wp },
            }
          : cur,
      ),
    );
  }, [g?.moves.length, g?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Clocks run from White's first move.
  const running = !!g && !!CLOCKS[g.clock] && !g.over.over && g.moves.length > 0;
  useEffect(() => {
    if (!running) return;
    tick.current = performance.now();
    const id = setInterval(() => {
      const now = performance.now();
      const dt = now - tick.current;
      tick.current = now;
      setG((cur) => {
        if (!cur || cur.over.over) return cur;
        const side = cur.st.turn;
        const left = cur.time[side] - dt;
        const time = { ...cur.time, [side]: Math.max(0, left) };
        const over: Result = left <= 0 ? { over: true, winner: side === "w" ? "b" : "w", reason: "time" } : cur.over;
        return { ...cur, time, over };
      });
    }, 100);
    return () => clearInterval(id);
  }, [running]);

  /** Plays from → to if legal (asks which piece on a promotion); false when it isn't a move. */
  function tryMove(from: number, to: number): boolean {
    if (!g) return false;
    const ms = legal.filter((m) => m.from === from && m.to === to);
    if (ms.length > 1) setPromo(ms);
    else if (ms.length === 1) setG(play(g, ms[0]));
    else return false;
    setSel(null);
    return true;
  }

  /** Keyboard and gamepad: pick a piece, then its target. */
  function click(sq: number) {
    if (!g || !yourTurn) return;
    if (sel !== null && tryMove(sel, sq)) return;
    setSel(g.st.board[sq]?.c === g.you && sq !== sel ? sq : null);
  }

  // Mouse and touch: press on a piece and drag it, or click it and then click the target.
  const boardRef = useRef<HTMLDivElement>(null);
  const [drag, setDragState] = useState<{ from: number; x: number; y: number; size: number } | null>(null);
  // Also kept in a ref: a fast release can arrive before React has rendered the press.
  const dragRef = useRef(drag);
  const setDrag = (d: typeof drag) => {
    dragRef.current = d;
    setDragState(d);
  };
  const at = (e: { clientX: number; clientY: number }) => {
    const r = boardRef.current!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top, size: r.width / 8 };
  };
  function down(sq: number, e: React.PointerEvent) {
    if (viewing) return setView(null); // back to the game first
    if (!g || !yourTurn || e.button !== 0) return;
    if (sel !== null && sel !== sq && tryMove(sel, sq)) return;
    if (g.st.board[sq]?.c !== g.you) return setSel(null);
    setSel(sq);
    setDrag({ from: sq, ...at(e) });
    boardRef.current?.setPointerCapture(e.pointerId);
  }
  function up(e: React.PointerEvent) {
    const drag = dragRef.current;
    if (!drag) return;
    const { x, y, size } = at(e);
    const col = Math.floor(x / size);
    const row = Math.floor(y / size);
    setDrag(null);
    if (col < 0 || col > 7 || row < 0 || row > 7) return;
    const to = squareOrder(g!.you)[row * 8 + col];
    if (to !== drag.from) tryMove(drag.from, to);
  }

  const downloading = engine === "downloading" && (
    <p className="chess-engine" role="status">
      {t("Downloading chess engine… {pct}%", { pct: Math.round(got * 100) })}
    </p>
  );

  if (!g) {
    const pick = <K extends keyof Setup>(k: K, v: Setup[K]) => setSetup((s) => ({ ...s, [k]: v }));
    return (
      <section className="settings chess">
        <h1>{t("Chess")}</h1>
        <section className="set-card chess-setup">
          {downloading}
          <label className="toggle">
            <span>{t("Bot")}</span>
            <select className="input" value={setup.level} onChange={(e) => pick("level", e.target.value as Level)}>
              {LEVELS.map((l) => (
                <option key={l} value={l}>{t(LEVEL_LABEL[l])}</option>
              ))}
            </select>
          </label>
          <label className="toggle">
            <span>{t("Color")}</span>
            <select className="input" value={setup.color} onChange={(e) => pick("color", e.target.value as Setup["color"])}>
              <option value="w">{t("White")}</option>
              <option value="b">{t("Black")}</option>
              <option value="random">{t("Random")}</option>
            </select>
          </label>
          <label className="toggle">
            <span>{t("Time")}</span>
            <select className="input" value={setup.clock} onChange={(e) => pick("clock", e.target.value as Clock)}>
              <option value="1+1">1 + 1</option>
              <option value="5">{t("5 min")}</option>
              <option value="none">{t("Unlimited")}</option>
            </select>
          </label>
          <div className="field-row">
            <button className="btn-primary" onClick={() => start()}>{t("Play")}</button>
          </div>
        </section>
      </section>
    );
  }

  const order = squareOrder(g.you);
  const shown = viewing ? g.positions[view!] : g.st;
  const shownLast = viewing ? (view! > 0 ? g.played[view! - 1] : null) : g.last;
  const cursor = view ?? g.positions.length - 1;
  const targets = new Set(sel === null ? [] : legal.filter((m) => m.from === sel).map((m) => m.to));
  const checked = viewing
    ? inCheck(shown) ? shown.board.findIndex((p) => p?.c === shown.turn && p.k === "k") : -1
    : !g.over.over || g.over.reason === "checkmate" ? kingInCheck(g) : -1;
  const bot = g.you === "w" ? "b" : "w";
  const timed = !!CLOCKS[g.clock];
  const status = g.over.over ? outcome(g.over, g.you) : "";
  // Each side's latest mark, on the square its piece moved to (while that piece is still there).
  const latest = (side: Color) => {
    const n = g.played.length;
    const i = [n - 1, n - 2].find((i) => i >= 0 && (i % 2 === 0 ? "w" : "b") === side);
    return i === undefined ? null : { sq: g.played[i].to, mark: g.marks[i], side };
  };
  const badges = viewing
    ? view! > 0 && g.marks[view! - 1]
      ? [{ sq: g.played[view! - 1].to, mark: g.marks[view! - 1], side: (view! - 1) % 2 === 0 ? "w" : "b" }]
      : []
    : [latest("w"), latest("b")].filter((b) => b?.mark && g.st.board[b.sq]?.c === b.side);
  const lastOf = (side: Color) => latest(side)?.mark ?? null;

  return (
    <section className="settings chess">
      <h1>{t("Chess")}</h1>
      <div className="chess-play">
        <div
          className={`chess-board${drag ? " dragging" : ""}`}
          role="grid"
          aria-label={t("Board")}
          ref={boardRef}
          onPointerMove={(e) => dragRef.current && setDrag({ ...dragRef.current, ...at(e) })}
          onPointerUp={up}
          onPointerCancel={() => setDrag(null)}
        >
          {order.map((sq) => {
            const p = shown.board[sq];
            const light = ((sq & 7) + (sq >> 3)) % 2 === 1;
            const cls = [
              "sq",
              light ? "light" : "dark",
              sq === sel && "sel",
              shownLast && (sq === shownLast.from || sq === shownLast.to) && "last",
              targets.has(sq) && (p ? "capture" : "target"),
              sq === checked && "check",
            ]
              .filter(Boolean)
              .join(" ");
            return (
              <button
                key={sq}
                className={cls}
                aria-label={p ? `${sqName(sq)} ${t(p.c === "w" ? "white" : "black")} ${t(NAME[p.k])}` : sqName(sq)}
                onPointerDown={(e) => down(sq, e)}
                onClick={(e) => e.detail === 0 && click(sq)}
              >
                {p && <PieceSvg c={p.c} k={p.k} className={drag?.from === sq ? "lifted" : ""} />}
                {badges.map((b) => b!.sq === sq && <Badge key={b!.side} mark={b!.mark!} />)}
              </button>
            );
          })}
          {viewing && <div className="chess-past" aria-hidden />}
          {drag && g.st.board[drag.from] && (
            <div className="chess-drag" style={{ left: drag.x - drag.size / 2, top: drag.y - drag.size / 2, width: drag.size, height: drag.size }}>
              <PieceSvg c={g.st.board[drag.from]!.c} k={g.st.board[drag.from]!.k} />
            </div>
          )}
          {promo && (
            <div className="chess-promo" role="dialog" aria-label={t("Promote to")}>
              {(["q", "r", "b", "n"] as Kind[]).map((k) => (
                <button
                  key={k}
                  aria-label={t(NAME[k])}
                  onClick={() => {
                    setG(play(g, promo.find((m) => m.promo === k)!));
                    setPromo(null);
                    setSel(null);
                  }}
                >
                  <PieceSvg c={g.you} k={k} />
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="chess-steps" role="group" aria-label={t("Moves")}>
          <button className="btn btn-icon" aria-label={t("First move")} disabled={cursor === 0} onClick={() => step(0)}>⏮</button>
          <button className="btn btn-icon" aria-label={t("Previous move")} disabled={cursor === 0} onClick={() => step(cursor - 1)}>◀</button>
          <button className="btn btn-icon" aria-label={t("Next move")} disabled={!viewing} onClick={() => step(cursor + 1)}>▶</button>
          <button className="btn btn-icon" aria-label={t("Last move")} disabled={!viewing} onClick={() => step(Infinity)}>⏭</button>
        </div>

        <aside className="chess-side">
          {downloading}
          <div className={`chess-player${g.st.turn === bot && !g.over.over ? " on" : ""}`}>
            <span>
              {t("Bot")} · {t(LEVEL_LABEL[g.level])}
              {lastOf(bot) && <LastMark mark={lastOf(bot)!} />}
            </span>
            {timed && <b className="chess-clock">{fmtClock(g.time[bot])}</b>}
          </div>
          <ol className="chess-moves" aria-label={t("Moves")}>
            {g.moves
              .filter((_, i) => i % 2 === 0)
              .map((_, i) => (
                <li key={i}>
                  <span className="chess-no">{i + 1}.</span>
                  {[i * 2, i * 2 + 1].map((ply) =>
                    g.moves[ply] === undefined ? (
                      <span key={ply} />
                    ) : (
                      <button key={ply} className={`chess-ply${cursor === ply + 1 ? " on" : ""}`} onClick={() => step(ply + 1)}>
                        {g.moves[ply]} {g.marks[ply] && <Badge mark={g.marks[ply]!} />}
                      </button>
                    ),
                  )}
                </li>
              ))}
          </ol>
          <div className={`chess-player${yourTurn ? " on" : ""}`}>
            <span>
              {t("You")}
              {lastOf(g.you) && <LastMark mark={lastOf(g.you)!} />}
            </span>
            {timed && <b className="chess-clock">{fmtClock(g.time[g.you])}</b>}
          </div>
          {status && <p className="chess-result" role="status">{status}</p>}
          {g.over.over && (
            <table className="chess-tally">
              <thead>
                <tr>
                  <th />
                  <th>{t("You")}</th>
                  <th />
                  <th>{t("Bot")}</th>
                </tr>
              </thead>
              <tbody>
                <tr className="chess-acc">
                  <th>{t("Accuracy")}</th>
                  {(() => {
                    const [you, them] = accuracy(g).map((a) => (a === null ? "–" : a.toFixed(1)));
                    return (
                      <>
                        <td>{you}</td>
                        <td />
                        <td>{them}</td>
                      </>
                    );
                  })()}
                </tr>
                {Object.entries(tally(g)).map(([m, [you, them]]) => (
                  <tr key={m} className={`row-${m}`}>
                    <th>{t(MARK_LABEL[m as Mark])}</th>
                    <td>{you}</td>
                    <td>
                      <Badge mark={m as Mark} />
                    </td>
                    <td>{them}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          <div className="field-row">
            {g.over.over ? (
              <>
                <button className="btn-primary" onClick={() => start({ level: g.level, clock: g.clock, color: g.you === "w" ? "b" : "w" })}>
                  {t("Rematch")}
                </button>
                <button className="btn" onClick={() => setG(null)}>{t("New game")}</button>
              </>
            ) : (
              <button className="btn" onClick={() => setG({ ...g, over: { over: true, winner: bot, reason: "resign" } })}>
                {t("Resign")}
              </button>
            )}
          </div>
        </aside>
      </div>
    </section>
  );
}

/** Board squares in screen order (top-left first), from `you`'s side. */
export function squareOrder(you: Color): number[] {
  const flip = you === "b";
  return Array.from({ length: 64 }, (_, i) => {
    const r = flip ? Math.floor(i / 8) : 7 - Math.floor(i / 8);
    const f = flip ? 7 - (i % 8) : i % 8;
    return r * 8 + f;
  });
}

function kingInCheck(g: Game): number {
  return inCheck(g.st) ? g.st.board.findIndex((p) => p?.c === g.st.turn && p.k === "k") : -1;
}
