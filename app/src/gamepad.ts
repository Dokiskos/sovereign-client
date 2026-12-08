import { useEffect } from "react";

export type Dir = "up" | "down" | "left" | "right";

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Index of the candidate nearest to `from` in direction `dir`, or -1. Distance along the
 * direction counts once, sideways drift twice, so a straight neighbour wins over a closer
 * diagonal one. */
export function nearest(from: Box, boxes: Box[], dir: Dir): number {
  const cx = (b: Box) => b.left + b.width / 2;
  const cy = (b: Box) => b.top + b.height / 2;
  let best = -1;
  let bestScore = Infinity;
  boxes.forEach((b, i) => {
    const dx = cx(b) - cx(from);
    const dy = cy(b) - cy(from);
    const [along, side] = dir === "left" ? [-dx, dy] : dir === "right" ? [dx, dy] : dir === "up" ? [-dy, dx] : [dy, dx];
    if (along <= 1) return;
    const score = along + 2 * Math.abs(side);
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
  });
  return best;
}

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), select:not(:disabled), [role="radio"]:not(:disabled), [tabindex="0"]';

function visible(el: HTMLElement) {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
}

/** Moves focus to the nearest visible control in `dir`; inside an open dialog or menu only. */
export function moveFocus(dir: Dir) {
  const scope: ParentNode = document.querySelector('[role="dialog"], [role="menu"]') ?? document;
  const all = [...scope.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(visible);
  if (!all.length) return;
  const cur = document.activeElement as HTMLElement | null;
  if (!cur || !all.includes(cur)) {
    all[0].focus();
    return;
  }
  const others = all.filter((e) => e !== cur);
  const i = nearest(cur.getBoundingClientRect(), others.map((e) => e.getBoundingClientRect()), dir);
  if (i >= 0) {
    others[i].focus();
    others[i].scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}

// Standard mapping (XInput pads in Chromium/WebView2).
const A = 0, B = 1, LB = 4, RB = 5, UP = 12, DOWN = 13, LEFT = 14, RIGHT = 15;
const DEAD = 0.5;
const REPEAT_MS = 180;

/** Polls connected gamepads and turns them into focus moves and clicks. `onHalf` switches
 * Games / Minecraft (LB = Games, RB = Minecraft). */
export function useGamepad(onHalf: (h: "games" | "minecraft") => void) {
  useEffect(() => {
    let frame = 0;
    let prev: boolean[] = [];
    let lastMove = 0;
    const connected = () => [...(navigator.getGamepads?.() ?? [])].find((p) => p?.connected);
    // Polls only while a pad is connected, so an idle app without one costs nothing.
    const tick = (t: number) => {
      const pad = connected();
      if (!pad) {
        frame = 0;
        return;
      }
      {
        const pressed = pad.buttons.map((b) => b.pressed);
        const down = (i: number) => pressed[i] && !prev[i];
        const [x = 0, y = 0] = pad.axes;
        const dir: Dir | null =
          pressed[UP] || y < -DEAD ? "up" : pressed[DOWN] || y > DEAD ? "down" : pressed[LEFT] || x < -DEAD ? "left" : pressed[RIGHT] || x > DEAD ? "right" : null;
        if (dir && t - lastMove > REPEAT_MS) {
          document.documentElement.classList.add("pad");
          moveFocus(dir);
          lastMove = t;
        }
        if (!dir) lastMove = 0;
        if (down(A)) (document.activeElement as HTMLElement | null)?.click();
        if (down(B)) document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        if (down(LB)) onHalf("games");
        if (down(RB)) onHalf("minecraft");
        prev = pressed;
      }
      frame = requestAnimationFrame(tick);
    };
    const start = () => {
      if (!frame) frame = requestAnimationFrame(tick);
    };
    // The mouse takes over again: hide the pad focus ring.
    const mouse = () => document.documentElement.classList.remove("pad");
    window.addEventListener("pointermove", mouse);
    window.addEventListener("gamepadconnected", start);
    if (connected()) start();
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("pointermove", mouse);
      window.removeEventListener("gamepadconnected", start);
    };
  }, [onHalf]);
}
