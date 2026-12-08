import { afterEach, expect, test, vi } from "vitest";

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

test("English by default; Turkish when chosen, with values filled in", async () => {
  let m = await import("../i18n");
  expect(m.t("Library")).toBe("Library");
  expect(m.t("{name} added to your library", { name: "Apex" })).toBe("Apex added to your library");
  localStorage.setItem("sovereign-lang", "tr");
  vi.resetModules();
  m = await import("../i18n");
  expect(m.t("Library")).toBe("Kütüphane");
  expect(m.t("{name} added to your library", { name: "Apex" })).toBe("Apex kütüphanene eklendi");
  expect(m.t("not in the table")).toBe("not in the table");
});
