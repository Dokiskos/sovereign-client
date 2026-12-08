// Move sounds, made with Web Audio (no sound files).
export type Sound = "move" | "capture" | "check" | "end";

let ctx: AudioContext | null = null;

export function playSound(kind: Sound) {
  try {
    ctx ??= new AudioContext();
    const c = ctx;
    const t0 = c.currentTime;
    const tone = (freq: number, start: number, dur: number, type: OscillatorType, gain: number) => {
      const o = c.createOscillator();
      const g = c.createGain();
      o.type = type;
      o.frequency.setValueAtTime(freq, t0 + start);
      g.gain.setValueAtTime(gain, t0 + start);
      g.gain.exponentialRampToValueAtTime(0.0001, t0 + start + dur);
      o.connect(g).connect(c.destination);
      o.start(t0 + start);
      o.stop(t0 + start + dur);
    };
    if (kind === "move") {
      tone(420, 0, 0.06, "triangle", 0.22);
      tone(210, 0, 0.08, "sine", 0.18);
    } else if (kind === "capture") {
      tone(300, 0, 0.05, "square", 0.06);
      tone(180, 0.025, 0.11, "triangle", 0.24);
    } else if (kind === "check") {
      tone(660, 0, 0.08, "triangle", 0.14);
      tone(880, 0.08, 0.14, "triangle", 0.14);
    } else {
      tone(523, 0, 0.16, "sine", 0.14);
      tone(659, 0.13, 0.16, "sine", 0.14);
      tone(784, 0.26, 0.32, "sine", 0.14);
    }
  } catch {
    // no audio device: silent
  }
}

/** Which sound a move makes: the end of the game, a check, a capture, or a plain move. */
export function soundFor(captured: boolean, check: boolean, over: boolean): Sound {
  return over ? "end" : check ? "check" : captured ? "capture" : "move";
}
