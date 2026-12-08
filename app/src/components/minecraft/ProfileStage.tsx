import { useEffect, useState, type ReactNode } from "react";
import { artSrc, LOADER_LABEL, type McProfileView, type PackOrigin } from "../../api";
import sovereignArt from "../../assets/art/sovereign.svg";
import { t } from "../../i18n";
import { lastPlayedText } from "../../filter";

/** Kind tag text and color class; a custom profile imported from a modpack is tagged MODPACK. */
export function kindTag(p: McProfileView): [string, string] {
  if (p.kind === "doki_client") return ["SOVEREIGN CLIENT", "doki"];
  if (p.kind === "rust") return ["RUST", "rust"];
  return p.from_modpack ? ["MODPACK", "pack"] : ["CUSTOM", "ozel"];
}

// Site logos from Simple Icons (CC0); they only say where a modpack came from.
const ORIGIN_LOGO: Record<PackOrigin, string> = {
  curseforge: "M18.326 9.2145S23.2261 8.4418 24 6.1882h-7.5066V4.4H0l2.0318 2.3576V9.173s5.1267-.2665 7.1098 1.2372c2.7146 2.516-3.053 5.917-3.053 5.917L5.0995 19.6c1.5465-1.4726 4.494-3.3775 9.8983-3.2857-2.0565.65-4.1245 1.6651-5.7344 3.2857h10.9248l-1.0288-3.2726s-7.918-4.6688-.8336-7.1127z",
  modrinth: "M12.252.004a11.78 11.768 0 0 0-8.92 3.73 11 10.999 0 0 0-2.17 3.11 11.37 11.359 0 0 0-1.16 5.169c0 1.42.17 2.5.6 3.77.24.759.77 1.899 1.17 2.529a12.3 12.298 0 0 0 8.85 5.639c.44.05 2.54.07 2.76.02.2-.04.22.1-.26-1.7l-.36-1.37-1.01-.06a8.5 8.489 0 0 1-5.18-1.8 5.34 5.34 0 0 1-1.3-1.26c0-.05.34-.28.74-.5a37.572 37.545 0 0 1 2.88-1.629c.03 0 .5.45 1.06.98l1 .97 2.07-.43 2.06-.43 1.47-1.47c.8-.8 1.48-1.5 1.48-1.52 0-.09-.42-1.63-.46-1.7-.04-.06-.2-.03-1.02.18-.53.13-1.2.3-1.45.4l-.48.15-.53.53-.53.53-.93.1-.93.07-.52-.5a2.7 2.7 0 0 1-.96-1.7l-.13-.6.43-.57c.68-.9.68-.9 1.46-1.1.4-.1.65-.2.83-.33.13-.099.65-.579 1.14-1.069l.9-.9-.7-.7-.7-.7-1.95.54c-1.07.3-1.96.53-1.97.53-.03 0-2.23 2.48-2.63 2.97l-.29.35.28 1.03c.16.56.3 1.16.31 1.34l.03.3-.34.23c-.37.23-2.22 1.3-2.84 1.63-.36.2-.37.2-.44.1-.08-.1-.23-.6-.32-1.03-.18-.86-.17-2.75.02-3.73a8.84 8.839 0 0 1 7.9-6.93c.43-.03.77-.08.78-.1.06-.17.5-2.999.47-3.039-.01-.02-.1-.02-.2-.03Zm3.68.67c-.2 0-.3.1-.37.38-.06.23-.46 2.42-.46 2.52 0 .04.1.11.22.16a8.51 8.499 0 0 1 2.99 2 8.38 8.379 0 0 1 2.16 3.449 6.9 6.9 0 0 1 .4 2.8c0 1.07 0 1.27-.1 1.73a9.37 9.369 0 0 1-1.76 3.769c-.32.4-.98 1.06-1.37 1.38-.38.32-1.54 1.1-1.7 1.14-.1.03-.1.06-.07.26.03.18.64 2.56.7 2.78l.06.06a12.07 12.058 0 0 0 7.27-9.4c.13-.77.13-2.58 0-3.4a11.96 11.948 0 0 0-5.73-8.578c-.7-.42-2.05-1.06-2.25-1.06Z",
};

/** Where a modpack came from. Older profiles only kept the pack's name, and only Modrinth packs had one then. */
export function packOrigin(p: McProfileView): PackOrigin | null {
  if (p.kind !== "custom") return null;
  return p.pack_origin ?? (p.from_modpack ? "modrinth" : null);
}

/** A picture to show: the user's, or Sovereign Client's own art. Other profiles have none of their own. */
export function profileArt(p: McProfileView): string | null {
  if (p.art) return artSrc(p.art_src);
  return p.kind === "doki_client" ? sovereignArt : null;
}

/** The profile's picture; a modpack's site logo; else the kind's plain colour. */
export function ProfileArt({ profile, className }: { profile: McProfileView; className: string }) {
  const src = profileArt(profile);
  const origin = src ? null : packOrigin(profile);
  const [broken, setBroken] = useState<string | null>(null);
  return (
    <span className={`${className} mc-art-${kindTag(profile)[1]}`} aria-hidden>
      {src && src !== broken && (
        <img className={profile.art ? undefined : "own"} src={src} alt="" decoding="async" onError={() => setBroken(src)} />
      )}
      {origin && (
        <span className={`mc-origin mc-origin-${origin}`}>
          <svg viewBox="0 0 24 24">
            <path d={ORIGIN_LOGO[origin]} />
          </svg>
        </span>
      )}
    </span>
  );
}

function lastPlayed(ts: number | null) {
  return ts ? lastPlayedText(ts) : t("never");
}

interface Props {
  profile: McProfileView;
  /** This profile's game is open. */
  running: boolean;
  /** install percent from "mc-progress" */
  percent?: number;
  onPlay: () => void;
  onMods: () => void;
  onSettings: () => void;
  onServer: () => void;
  onWorlds: () => void;
  onOpenFolder: () => void;
  onUndo: () => void;
  onDelete: () => void;
  /** back to all profiles */
  onBack: () => void;
  /** crash box or an open panel */
  children?: ReactNode;
}

/** The selected profile, big: tag, title, info chips and actions. */
export function ProfileStage({ profile: p, running, percent, onPlay, onMods, onSettings, onServer, onWorlds, onOpenFolder, onUndo, onDelete, onBack, children }: Props) {
  const [menu, setMenu] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [tag, tone] = kindTag(p);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(false);
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  // The official launcher takes a moment to show up; keep the feedback visible briefly.
  useEffect(() => {
    if (!launching) return;
    const t = setTimeout(() => setLaunching(false), 1500);
    return () => clearTimeout(t);
  }, [launching]);

  const label = p.installing
    ? t("Installing… {p}%", { p: percent ?? 0 })
    : running
      ? t("Game running")
      : launching
        ? t("LAUNCHING…")
        : t("PLAY");
  const item = (text: string, run: () => void, disabled = false) => (
    <button role="menuitem" disabled={disabled} onClick={() => { setMenu(false); run(); }}>{text}</button>
  );

  return (
    <section className="mc-stage">
      <ProfileArt profile={p} className="mc-stage-art" />
      <div className="mc-stage-shade" />
      <button className="btn mc-back" onClick={onBack}>{t("← Profiles")}</button>
      <div className="mc-stage-content">
        {children}
        <span className={`mc-tag mc-tag-${tone}`}>{tag}</span>
        <h1 className="mc-title">{p.name}</h1>
        <div className="mc-chips">
          <span>{LOADER_LABEL[p.loader]} · {p.mc_version}</span>
          <span>{p.mod_count === 1 ? t("1 mod") : t("{n} mods", { n: p.mod_count })}</span>
          <span>{t("Last played: {when}", { when: lastPlayed(p.last_played) })}</span>
        </div>
        {p.error && !p.installing && <p className="mc-error">{p.error}</p>}
        <div className="mc-actions">
          <button
            className="play"
            disabled={p.installing || running || launching || !p.launcher_version_id}
            onClick={() => { setLaunching(true); onPlay(); }}
          >
            {label}
          </button>
          <button className="btn" onClick={onMods}>{t("Mods")}</button>
          <button className="btn" onClick={onSettings}>{t("Settings")}</button>
          <button className="btn" onClick={onWorlds}>{t("Worlds")}</button>
          {(p.loader === "fabric" || p.loader === "vanilla") && <button className="btn" onClick={onServer}>{t("Server")}</button>}
          <div className="mc-more">
            <button
              className="btn btn-icon"
              aria-label={t("More options")}
              title={t("More options")}
              aria-haspopup="menu"
              aria-expanded={menu}
              onPointerDown={(e) => e.stopPropagation()} // the window listener would close, then the click reopen
              onClick={() => setMenu((m) => !m)}
            >
              <svg viewBox="0 0 16 16" aria-hidden>
                <circle cx="3" cy="8" r="1.4" />
                <circle cx="8" cy="8" r="1.4" />
                <circle cx="13" cy="8" r="1.4" />
              </svg>
            </button>
            {menu && (
              <div className="ctx mc-menu" role="menu" onPointerDown={(e) => e.stopPropagation()}>
                {item("Open folder", onOpenFolder)}
                {item("Undo last change", onUndo, running)}
                {item("Delete", onDelete)}
              </div>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
