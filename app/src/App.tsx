import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  addManualGame,
  artSrc,
  gameStatus,
  getProfile,
  getSettings,
  hideGame,
  libraryMeta,
  resetArt,
  setFavorite,
  launchGame,
  listGames,
  mcTakeCrash,
  onClipError,
  onClipSaved,
  openFolder,
  pickExe,
  pickImage,
  rescan,
  setArtOverride,
  type Game,
  type LibraryMeta,
  type GameEnded,
  type LibraryUpdate,
  type McCrashed,
  type Profile,
} from "./api";
import { filterGames, sortGames, type SortOrder, type SourceFilter } from "./filter";
import { applyTheme } from "./themes";
import { useGamepad } from "./gamepad";
import { Ambient } from "./components/Art";
import { Feature, type ArtKind } from "./components/Feature";
import { LibraryGrid } from "./components/LibraryGrid";
import { MinecraftPage } from "./components/minecraft/MinecraftPage";
import { SettingsPage } from "./components/SettingsPage";
import { TunePage } from "./components/TunePage";
import { ChessPage } from "./components/ChessPage";
import { ClipsPage } from "./components/ClipsPage";
import { ServersPage } from "./components/minecraft/ServersPage";
import { Rail, type Half, type Page } from "./components/Rail";
import { TopBar } from "./components/TopBar";
import { Toast, type Notify, type ToastMsg } from "./components/Toast";
import { BEFORE_TOUR, SEEN_KEY, stepsToShow, Tour, VERSION } from "./components/Tour";
import { UpdateBanner } from "./components/UpdateBanner";
import { t } from "./i18n";

const HALF_KEY = "sovereign-half";

function storedHalf(): Half {
  try {
    return localStorage.getItem(HALF_KEY) === "minecraft" ? "minecraft" : "games";
  } catch {
    return "games";
  }
}

/** Start of the clip error naming hotkeys another program holds (clips.rs). */
const TAKEN = "Another program uses ";

export default function App() {
  const [games, setGames] = useState<Game[]>([]);
  const [scanning, setScanning] = useState(true);
  const [busy, setBusy] = useState(false); // a backend scan (list + art) is still running
  const [selectedId, setSelectedId] = useState<string>();
  const [runningId, setRunningId] = useState<string | null>(null);
  // Opens on the half used last; Settings belongs to both.
  const [half, setHalf] = useState<Half>(storedHalf);
  const [page, setPage] = useState<Page>(() => (storedHalf() === "minecraft" ? "minecraft" : "library"));
  const [filter, setFilter] = useState<SourceFilter>("all");
  const [query, setQuery] = useState("");
  const [profile, setProfile] = useState<Profile>();
  const [toast, setToast] = useState<ToastMsg | null>(null);
  const [meta, setMeta] = useState<LibraryMeta | null>(null);
  const [sort, setSortState] = useState<SortOrder>(() => {
    try {
      const s = localStorage.getItem("sovereign-sort");
      return s === "recent" || s === "most" ? s : "name";
    } catch {
      return "name";
    }
  });
  const setSort = (s: SortOrder) => {
    setSortState(s);
    try {
      localStorage.setItem("sovereign-sort", s);
    } catch {
      // storage blocked: the order just resets next time
    }
  };
  const [crash, setCrash] = useState<McCrashed | null>(null);
  // The tour the first time; what's new after an update.
  const [tour, setTour] = useState(() => {
    try {
      const usedBefore = Object.keys(localStorage).some((k) => k.startsWith("sovereign-"));
      return stepsToShow(localStorage.getItem(SEEN_KEY) ?? (usedBefore ? BEFORE_TOUR : null));
    } catch {
      return null;
    }
  });
  const endTour = useCallback(() => {
    setTour(null);
    try {
      localStorage.setItem(SEEN_KEY, VERSION);
    } catch {
      // storage blocked: shown again next time
    }
  }, []);

  /** Opens `p`, and the half it belongs to (remembered for the library and Minecraft pages). */
  function go(p: Page) {
    setPage(p);
    const h: Half | null = ["library", "tune", "chess"].includes(p) ? "games" : ["minecraft", "servers"].includes(p) ? "minecraft" : null;
    if (!h) return;
    setHalf(h);
    try {
      localStorage.setItem(HALF_KEY, h);
    } catch {
      // storage blocked: the app just opens on Games next time
    }
  }

  // LB / RB on a gamepad: Games / Minecraft. `go` only uses state setters, so this stays stable.
  const padHalf = useCallback((h: Half) => {
    setCrash(null);
    go(h === "minecraft" ? "minecraft" : "library");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useGamepad(padHalf);

  // Backend messages arrive in English: shown through the table too (unknown ones stay as they are).
  const notify = useCallback<Notify>((text, kind = "error") => setToast({ id: Date.now(), text: t(text), kind }), []);
  const publish = useCallback((list: Game[]) => {
    setGames(list);
    setScanning(false);
  }, []);

  useEffect(() => {
    getProfile().then(setProfile).catch(() => {}); // cosmetic: the card just stays hidden
    // The cached theme is already painted (main.tsx); the stored setting is the truth.
    getSettings().then((s) => applyTheme(s.theme)).catch(() => {});
    // The window is rebuilt on the library page after a game: a crash reported meanwhile is shown here.
    mcTakeCrash()
      .then((c) => {
        if (!c) return;
        setCrash(c);
        go("minecraft");
      })
      .catch(() => {}); // the Minecraft page asks again when opened
  }, []);

  // The window is recreated after a game: pick up the played game and whether it still runs.
  useEffect(() => {
    libraryMeta().then(setMeta).catch(() => {}); // play time and stars just stay hidden
    const unlisten = listen<GameEnded>("game-ended", (e) => {
      setRunningId((cur) => (cur === e.payload.id ? null : cur));
      libraryMeta().then(setMeta).catch(() => {}); // the session just ended adds play time
    });
    unlisten
      .then(gameStatus)
      .then((s) => {
        setRunningId(s.running);
        if (s.last_played) setSelectedId(s.last_played);
      })
      .catch(() => {}); // cosmetic: OYNA just stays enabled
    return () => {
      unlisten.then((off) => off()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    const offs = [onClipSaved(() => notify("Clip saved", "info")), onClipError((e) => notify(e.startsWith(TAKEN) ? t("Another program uses {keys}", { keys: e.slice(TAKEN.length) }) : e))];
    return () => offs.forEach((o) => o.then((f) => f()).catch(() => {}));
  }, [notify]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 4000);
    return () => clearTimeout(t);
  }, [toast]);

  useEffect(() => {
    let cancelled = false;
    let fallback: ReturnType<typeof setTimeout> | undefined;
    const unlisten = listen<LibraryUpdate>("library-updated", (e) => {
      publish(e.payload.games);
      setBusy(e.payload.scanning);
    });
    unlisten
      .then(listGames)
      .then((list) => {
        if (cancelled) return;
        if (list.length) publish(list);
        // shortcut: an empty list can't tell "first scan still running" from "nothing installed";
        // the local scan takes well under 8 s. Upgrade to a backend "scanned" flag if that ever misleads.
        else fallback = setTimeout(() => setScanning(false), 8000);
      })
      .catch((e) => notify(String(e)));
    return () => {
      cancelled = true;
      clearTimeout(fallback);
      unlisten.then((off) => off()).catch(() => {}); // listen itself failed: nothing to remove
    };
  }, [publish, notify]);

  const shown = useMemo(() => sortGames(filterGames(games, filter, query), sort, meta), [games, filter, query, sort, meta]);
  // The banner follows what is visible: a game hidden by the tab or search is never shown.
  const selected = shown.find((g) => g.id === selectedId) ?? shown[0];

  async function play(game: Game) {
    try {
      await launchGame(game.id);
      setRunningId(game.id);
    } catch (e) {
      notify(String(e));
    }
  }

  async function addGame() {
    try {
      const exe = await pickExe();
      if (!exe) return;
      const game = await addManualGame(exe); // the sorted list arrives via "library-updated"
      setSelectedId(game.id);
      setFilter("all");
      setQuery("");
      go("library");
      notify(t("{name} added to your library", { name: game.name }), "info");
    } catch (e) {
      notify(String(e));
    }
  }

  const doRescan = useCallback(async () => {
    setBusy(true); // cleared by the scan's final "library-updated"
    try {
      // Lists arrive only via "library-updated": this reply is unfilled and may be older than an emitted list.
      const list = await rescan();
      const n = filterGames(list, "all", "").length;
      notify(n === 1 ? t("Scan complete · 1 game") : t("Scan complete · {n} games", { n }), "info");
    } catch (e) {
      setBusy(false);
      notify(String(e));
    }
  }, [notify]);

  async function changeArt(game: Game, kind: ArtKind) {
    try {
      const file = await pickImage();
      if (!file) return;
      await setArtOverride(game.id, kind === "hero" ? file : null, kind === "logo" ? file : null);
      setGames(await listGames());
      setMeta(await libraryMeta()); // now offers "Reset"
    } catch (e) {
      notify(String(e));
    }
  }

  async function favorite(game: Game, on: boolean) {
    try {
      setMeta(await setFavorite(game.id, on));
    } catch (e) {
      notify(String(e));
    }
  }

  async function resetPicture(game: Game, kind: ArtKind) {
    try {
      setMeta(await resetArt(game.id, kind)); // the game's own art arrives with the rescan
    } catch (e) {
      notify(String(e));
    }
  }

  async function hide(game: Game) {
    try {
      await hideGame(game.id); // the shorter list arrives via "library-updated"
      setSelectedId(undefined);
      notify(t("{name} hidden. Settings › Library shows it again.", { name: game.name }), "info");
    } catch (e) {
      notify(String(e));
    }
  }

  async function showFolder(game: Game) {
    try {
      await openFolder(game.id);
    } catch (e) {
      notify(String(e));
    }
  }

  const library = page === "library";
  // The small thumbnail is enough: the blur hides its resolution and it costs far less memory.
  const ambient = (selected && artSrc(selected.art.card ?? selected.art.hero)) ?? "";

  return (
    <div className="app">
      {page !== "minecraft" && <Ambient src={ambient} />}
      <Rail
        active={page}
        half={half}
        onNavigate={(p) => {
          setCrash(null); // shown once: reopening the page must not bring a closed crash box back
          go(p);
        }}
      />
      <div className="main">
        <TopBar
          query={query}
          onQuery={library ? setQuery : undefined}
          profile={profile}
          half={half}
          onHalf={(h) => {
            setCrash(null);
            go(h === "minecraft" ? "minecraft" : "library");
          }}
        />
        {library ? (
          <>
            {selected ? (
              <Feature
                key={selected.id}
                game={selected}
                running={selected.id === runningId}
                onPlay={play}
                onOpenFolder={showFolder}
                onChangeArt={changeArt}
                onHide={hide}
                stats={meta?.play[selected.id]}
                favorite={meta?.favorites.includes(selected.id)}
                customHero={meta?.custom_hero.includes(selected.id)}
                customLogo={meta?.custom_logo.includes(selected.id)}
                onFavorite={favorite}
                onResetArt={resetPicture}
              />
            ) : (
              games.length > 0 && <div className="feature feature-empty" />
            )}
            <LibraryGrid
              games={games}
              shown={shown}
              filter={filter}
              onFilter={setFilter}
              scanning={scanning}
              selectedId={selected?.id}
              onSelect={(g) => setSelectedId(g.id)}
              onAddGame={addGame}
              sort={sort}
              onSort={setSort}
              favorites={meta?.favorites ?? []}
            />
          </>
        ) : page === "tune" ? (
          <TunePage games={filterGames(games, "all", "")} notify={notify} />
        ) : page === "servers" ? (
          <ServersPage notify={notify} />
        ) : page === "chess" ? (
          <ChessPage />
        ) : page === "clips" ? (
          <ClipsPage notify={notify} />
        ) : page === "minecraft" ? (
          <MinecraftPage running={runningId} onLaunched={setRunningId} notify={notify} initialCrash={crash} />
        ) : (
          <SettingsPage onAddGame={addGame} onRescan={doRescan} scanning={busy} notify={notify} />
        )}
      </div>
      <UpdateBanner notify={notify} />
      <Toast toast={toast} />
      {tour && <Tour steps={tour.steps} fresh={tour.fresh} onOpen={go} onDone={endTour} />}
    </div>
  );
}
