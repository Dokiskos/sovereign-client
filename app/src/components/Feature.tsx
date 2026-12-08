import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { SOURCE_LABEL, type Game, type PlayStats } from "../api";
import { lastPlayedText, playTime } from "../filter";
import { ACCENT_FALLBACK, textOn } from "../color";
import { Hero, Logo } from "./Art";
import { t } from "../i18n";

export type ArtKind = "hero" | "logo";

interface Props {
  game: Game;
  /** A watch for this game is running (it was launched and has not exited yet). */
  running?: boolean;
  onPlay: (game: Game) => Promise<void>;
  onOpenFolder: (game: Game) => void;
  onChangeArt: (game: Game, kind: ArtKind) => void;
  onHide: (game: Game) => void;
  stats?: PlayStats;
  favorite?: boolean;
  /** the user picked this game's background / logo, so the menu offers a reset */
  customHero?: boolean;
  customLogo?: boolean;
  onFavorite?: (game: Game, on: boolean) => void;
  onResetArt?: (game: Game, kind: ArtKind) => void;
}

/** The selected game as a full-width banner with its actions. */
export function Feature({
  game,
  running = false,
  onPlay,
  onOpenFolder,
  onChangeArt,
  onHide,
  stats,
  favorite = false,
  customHero = false,
  customLogo = false,
  onFavorite,
  onResetArt,
}: Props) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [launching, setLaunching] = useState(false);
  const moreRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const accent = game.art.accent ?? ACCENT_FALLBACK;

  useEffect(() => {
    if (!menu) return;
    menuRef.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const close = () => setMenu(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      close();
      moreRef.current?.focus();
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  // Launchers take a moment to show anything; keep the feedback visible briefly.
  useEffect(() => {
    if (!launching) return;
    const t = setTimeout(() => setLaunching(false), 1500);
    return () => clearTimeout(t);
  }, [launching]);

  function play() {
    setLaunching(true);
    void onPlay(game); // errors are reported by the owner
  }

  function openMenu(x: number, y: number) {
    setMenu({ x: Math.min(x, window.innerWidth - 216), y: Math.min(y, window.innerHeight - 100) });
  }

  function moveFocus(e: ReactKeyboardEvent) {
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!step || !menuRef.current) return;
    e.preventDefault();
    const items = [...menuRef.current.querySelectorAll<HTMLElement>("[role=menuitem]")];
    const at = items.indexOf(document.activeElement as HTMLElement);
    items[(at + step + items.length) % items.length].focus();
  }

  function pick(kind: ArtKind) {
    setMenu(null);
    onChangeArt(game, kind);
  }

  return (
    <section
      className="feature"
      style={{ "--accent": accent, "--accent-ink": textOn(accent) } as CSSProperties}
      onContextMenu={(e) => {
        e.preventDefault();
        openMenu(e.clientX, e.clientY);
      }}
    >
      <Hero game={game} />
      <div className="feature-shade" />
      <div className="feature-content">
        <Logo game={game} className="feature-logo" />
        <p className="feature-meta">
          <span className="meta-src">
            <i className={`dot dot-${game.source}`} />
            {SOURCE_LABEL[game.source]}
          </span>
          {stats && stats.seconds > 0 && <span>{t("{time} played", { time: playTime(stats.seconds) })}</span>}
          {stats && stats.last > 0 && <span>{t("Last played {when}", { when: lastPlayedText(stats.last) })}</span>}
          {game.install_dir && (
            <span className="meta-dir" title={game.install_dir}>
              {game.install_dir}
            </span>
          )}
        </p>
        <div className="feature-actions">
          <button className="play" onClick={play} disabled={launching || running}>
            {launching ? t("LAUNCHING…") : running ? t("Game running") : t("PLAY")}
          </button>
          <button className="btn" onClick={() => onOpenFolder(game)}>
            {t("Open folder")}
          </button>
          <button
            ref={moreRef}
            className="btn btn-icon"
            aria-label={t("More options")}
            title={t("More options")}
            aria-haspopup="menu"
            aria-expanded={menu !== null}
            onPointerDown={(e) => e.stopPropagation()} // the window listener would close, then the click reopen
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              if (menu) setMenu(null);
              else openMenu(r.left, r.bottom + 6);
            }}
          >
            <svg viewBox="0 0 16 16" aria-hidden>
              <circle cx="3" cy="8" r="1.4" />
              <circle cx="8" cy="8" r="1.4" />
              <circle cx="13" cy="8" r="1.4" />
            </svg>
          </button>
        </div>
      </div>

      {menu && (
        <div
          ref={menuRef}
          className="ctx"
          role="menu"
          style={{ left: menu.x, top: menu.y }}
          onPointerDown={(e) => e.stopPropagation()}
          onKeyDown={moveFocus}
        >
          <button role="menuitem" onClick={() => pick("hero")}>{t("Change background")}</button>
          <button role="menuitem" onClick={() => pick("logo")}>{t("Change logo")}</button>
          {customHero && (
            <button role="menuitem" onClick={() => (setMenu(null), onResetArt?.(game, "hero"))}>
              {t("Reset background")}
            </button>
          )}
          {customLogo && (
            <button role="menuitem" onClick={() => (setMenu(null), onResetArt?.(game, "logo"))}>
              {t("Reset logo")}
            </button>
          )}
          <button role="menuitem" onClick={() => (setMenu(null), onFavorite?.(game, !favorite))}>
            {favorite ? t("Remove from favorites") : t("Add to favorites")}
          </button>
          <button
            role="menuitem"
            onClick={() => {
              setMenu(null);
              onHide(game);
            }}
          >
            {t("Hide from library")}
          </button>
        </div>
      )}
    </section>
  );
}
