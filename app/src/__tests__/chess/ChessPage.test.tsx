import { expect, test } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { accuracy, ChessPage, fmtClock, newGame, play, tally } from "../../components/ChessPage";
import { legalMoves, san } from "../../chess/rules";

test("player_moves_and_the_bot_answers", { timeout: 10000 }, async () => {
  localStorage.setItem("sovereign-chess", JSON.stringify({ level: "easy", color: "w", clock: "none" }));
  render(<ChessPage />);
  fireEvent.click(screen.getByRole("button", { name: "Play" }));
  fireEvent.click(screen.getByRole("button", { name: "e2 white pawn" }));
  fireEvent.click(screen.getByRole("button", { name: "e4" }));
  expect(screen.getByRole("button", { name: "e4 white pawn" })).toBeInTheDocument();
  const moves = screen.getByRole("list", { name: "Moves" });
  expect(moves.textContent).toContain("e4");
  // The bot (black) replies; its move fills the second column.
  await screen.findByText((_, el) => el?.tagName === "LI" && !!el.children[1]?.textContent?.trim(), {}, { timeout: 4000 });
});

test("increment_is_added_after_a_move", () => {
  const g = newGame({ level: "easy", color: "w", clock: "1+1" });
  const m = legalMoves(g.st).find((m) => san(g.st, m) === "e4")!;
  expect(play(g, m).time.w).toBe(61_000);
});

test("clock_format", () => {
  expect(fmtClock(300_000)).toBe("5:00");
  expect(fmtClock(65_400)).toBe("1:05");
  expect(fmtClock(9_450)).toBe("9.4");
});

test("tally_counts_marks_per_side", () => {
  const g = { ...newGame({ level: "easy", color: "b", clock: "none" }), marks: ["best", "blunder", null, "best"] as const };
  const t = tally({ ...g, marks: [...g.marks] });
  // You are Black: plies 1 and 3 are yours.
  expect(t.best).toEqual([1, 1]);
  expect(t.blunder).toEqual([1, 0]);
});

test("stepping_back_shows_the_earlier_position", async () => {
  localStorage.setItem("sovereign-chess", JSON.stringify({ level: "easy", color: "w", clock: "none" }));
  render(<ChessPage />);
  fireEvent.click(screen.getByRole("button", { name: "Play" }));
  fireEvent.click(screen.getByRole("button", { name: "e2 white pawn" }));
  fireEvent.click(screen.getByRole("button", { name: "e4" }));
  fireEvent.click(screen.getByRole("button", { name: "First move" }));
  expect(screen.getByRole("button", { name: "e2 white pawn" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Last move" }));
  expect(screen.getByRole("button", { name: "e4 white pawn" })).toBeInTheDocument();
});

test("accuracy_averages_each_side", () => {
  const g = { ...newGame({ level: "easy", color: "w", clock: "none" }), acc: [100, 50, 80, null] };
  expect(accuracy(g)).toEqual([90, 50]);
});

test("rematch_swaps_colours_and_keeps_the_rest", () => {
  localStorage.setItem("sovereign-chess", JSON.stringify({ level: "easy", color: "w", clock: "none" }));
  render(<ChessPage />);
  fireEvent.click(screen.getByRole("button", { name: "Play" }));
  fireEvent.click(screen.getByRole("button", { name: "Resign" }));
  fireEvent.click(screen.getByRole("button", { name: "Rematch" }));
  // Now Black: the board is turned, so a8 is at the bottom right and White's pawns are at the top.
  expect(screen.getByRole("button", { name: "Resign" })).toBeInTheDocument();
  expect(screen.getAllByRole("button").find((b) => /white pawn|black pawn|^[a-h][1-8]/.test(b.getAttribute("aria-label") ?? ""))?.getAttribute("aria-label")).toMatch(/^h1/);
  expect(JSON.parse(localStorage.getItem("sovereign-chess")!).color).toBe("w"); // the saved choice stays
});
