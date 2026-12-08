export const THEMES = [
  { id: "imperial", name: "Imperial" },
  { id: "royal", name: "Royal" },
  { id: "crimson", name: "Crimson" },
  { id: "platinum", name: "Platinum" },
  { id: "cyberpunk", name: "Cyberpunk" },
  { id: "vermin", name: "Vermin" },
  { id: "pine", name: "Pine" },
  { id: "navy", name: "Navy" },
  { id: "azure", name: "Azure" },
  { id: "aurora", name: "Aurora" },
  { id: "sunset", name: "Sunset" },
  { id: "sakura", name: "Sakura" },
  { id: "ocean", name: "Ocean" },
  { id: "forest", name: "Forest" },
  { id: "ember", name: "Ember" },
  { id: "midnight", name: "Midnight" },
  { id: "candy", name: "Candy" },
  { id: "newyear", name: "New Year" },
] as const;

export type Theme = (typeof THEMES)[number]["id"];

const KEY = "doki-theme";

/** Unknown or missing values mean "imperial". */
export const toTheme = (t: string | null | undefined): Theme => THEMES.find((x) => x.id === t)?.id ?? "imperial";

/** Sets `data-theme` on <html>; the local copy lets the next start paint the right theme before settings load. */
export function applyTheme(t: string | null | undefined): Theme {
  const theme = toTheme(t);
  document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem(KEY, theme);
  } catch {
    // storage blocked: the theme still applies, the next start just paints imperial until settings load
  }
  return theme;
}

/** Applies the theme from the last run, synchronously, before the first paint. */
export function applyCachedTheme() {
  let cached: string | null = null;
  try {
    cached = localStorage.getItem(KEY);
  } catch {
    // see applyTheme
  }
  applyTheme(cached);
}
