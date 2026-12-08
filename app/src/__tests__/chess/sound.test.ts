import { expect, test } from "vitest";
import { playSound, soundFor } from "../../chess/sound";

test("sound_choice", () => {
  expect(soundFor(false, false, false)).toBe("move");
  expect(soundFor(true, false, false)).toBe("capture");
  expect(soundFor(true, true, false)).toBe("check");
  expect(soundFor(false, true, true)).toBe("end");
});

test("no_audio_device_is_silent", () => {
  expect(() => playSound("move")).not.toThrow();
});
