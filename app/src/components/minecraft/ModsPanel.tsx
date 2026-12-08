import { useEffect, useState, type CSSProperties } from "react";
import {
  MC_PAGE,
  mcAddMod,
  mcAddPack,
  mcListMods,
  mcListPacks,
  mcRemoveMod,
  mcRemovePack,
  mcSearchMods,
  mcToggleMod,
  type ContentKind,
  type McProfileView,
  type ModEntry,
  type ModHit,
  type PackEntry,
} from "../../api";
import type { Notify } from "../Toast";
import { t } from "../../i18n";

/** `value` once it has stopped changing for `ms` (search boxes). */
export function useDebounced<T>(value: T, ms = 300) {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return settled;
}

/** "sodium-fabric-0.6.jar" -> "sodium-fabric-0.6" (the index keeps no titles). */
export const modName = (m: ModEntry) => m.file_name.replace(/\.jar(\.disabled)?$/i, "");

const KINDS: { kind: ContentKind; label: string }[] = [
  { kind: "mod", label: t("Mods") },
  { kind: "resourcepack", label: t("Resource packs") },
  { kind: "shader", label: t("Shaders") },
];

const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

interface Props {
  profile: McProfileView;
  /** This profile's game is open: its mod files are in use, so changes are locked. */
  running: boolean;
  notify: Notify;
  /** the mod list changed (mod count on the profile) */
  onChange: () => void;
}

export function ModsPanel({ profile, running, notify, onChange }: Props) {
  const id = profile.id;
  const vanilla = profile.loader === "vanilla";
  const [pick, setKind] = useState<ContentKind>("mod");
  const kind: ContentKind = vanilla && pick === "mod" ? "resourcepack" : pick; // a vanilla profile has no mods
  const [mods, setMods] = useState<ModEntry[]>([]);
  const [packs, setPacks] = useState<PackEntry[]>([]);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<ModHit[]>([]);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState<string | null>(null); // project id being changed

  useEffect(() => {
    mcListMods(id).then(setMods).catch((e) => notify(String(e)));
    mcListPacks(id).then(setPacks).catch((e) => notify(String(e)));
  }, [id, notify]);

  // An empty box browses the most popular content.
  const q = useDebounced(query.trim());
  useEffect(() => {
    let stale = false;
    setHits([]);
    mcSearchMods(id, kind, q, 0)
      .then((r) => {
        if (stale) return;
        setHits(r);
        setMore(r.length === MC_PAGE);
      })
      .catch((e) => !stale && notify(String(e)));
    return () => {
      stale = true;
    };
  }, [id, kind, q, notify]);

  async function loadMore() {
    try {
      const r = await mcSearchMods(id, kind, q, hits.length);
      setHits((h) => [...h, ...r]);
      setMore(r.length === MC_PAGE);
    } catch (e) {
      notify(String(e));
    }
  }

  async function change<T>(projectId: string, run: () => Promise<T>, done: (r: T) => void) {
    setBusy(projectId);
    try {
      done(await run());
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(null);
    }
  }
  const changeMods = (projectId: string, run: () => Promise<ModEntry[]>) =>
    change(projectId, run, (r) => {
      setMods(r);
      onChange();
    });

  const isMods = kind === "mod";
  const label = KINDS.find((k) => k.kind === kind)!.label.toLowerCase();
  const shownPacks = packs.filter((p) => p.kind === kind);
  const installed = new Set(isMods ? mods.map((m) => m.project_id) : shownPacks.map((p) => p.project_id));
  // Mod jars are in use while the game runs; packs are only read, but a busy change still locks.
  const locked = (isMods && running) || busy !== null;

  return (
    <div className="mc-panel-body">
      <div className="tabs mc-kinds" role="radiogroup" aria-label={t("Content")}>
        {KINDS.filter((k) => !(vanilla && k.kind === "mod")).map((k) => (
          <button
            key={k.kind}
            role="radio"
            aria-checked={kind === k.kind}
            className={`tab${kind === k.kind ? " on" : ""}`}
            onClick={() => setKind(k.kind)}
          >
            {k.label}
          </button>
        ))}
      </div>

      {isMods ? (
        <>
          {running && <p className="field-help">{t("Close the game to change mods.")}</p>}
          <h3 className="mc-panel-sub">{t("Installed mods · {n}", { n: mods.length })}</h3>
          <ul className="mc-mods">
            {mods.map((m) => {
              const name = modName(m);
              return (
                <li key={m.project_id} className={m.enabled ? "" : "off"}>
                  <span className="mc-mod-name" title={m.file_name}>{name}</span>
                  {m.bundled ? (
                    <span className="mc-badge">Sovereign Client</span>
                  ) : (
                    <button
                      className="mc-x"
                      aria-label={t("Remove {name}", { name })}
                      title={t("Remove")}
                      disabled={locked}
                      onClick={() => changeMods(m.project_id, () => mcRemoveMod(id, m.project_id))}
                    >
                      ×
                    </button>
                  )}
                  <input
                    type="checkbox"
                    role="switch"
                    className="switch"
                    aria-label={name}
                    checked={m.enabled}
                    disabled={locked}
                    onChange={(e) => changeMods(m.project_id, () => mcToggleMod(id, m.project_id, e.target.checked))}
                  />
                </li>
              );
            })}
          </ul>
        </>
      ) : (
        shownPacks.length > 0 && (
          <>
            <h3 className="mc-panel-sub">{t("Installed {label} · {n}", { label, n: shownPacks.length })}</h3>
            <ul className="mc-mods">
              {shownPacks.map((p) => (
                <li key={p.project_id}>
                  <span className="mc-mod-name" title={p.file_name}>{p.title}</span>
                  <button
                    className="mc-x"
                    aria-label={t("Remove {name}", { name: p.title })}
                    title={t("Remove")}
                    disabled={locked}
                    onClick={() => change(p.project_id, () => mcRemovePack(id, p.project_id), setPacks)}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          </>
        )
      )}

      <input
        type="search"
        className="search mc-search"
        aria-label={t("Search {label}", { label })}
        placeholder={t("Search {label} on Modrinth", { label })}
        spellCheck={false}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <ul className="mc-cards">
        {hits.map((h, i) => {
          const have = installed.has(h.project_id);
          const add = () =>
            isMods
              ? changeMods(h.project_id, () => mcAddMod(id, h.project_id))
              : change(h.project_id, () => mcAddPack(id, kind, h.project_id, h.title), setPacks);
          return (
            <li key={h.project_id} className="mc-card" style={{ "--i": Math.min(i, 20) } as CSSProperties}>
              <div className="mc-card-banner">
                {(h.featured_gallery ?? h.icon_url) && (
                  <img src={h.featured_gallery ?? h.icon_url ?? ""} alt="" loading="lazy" className={h.featured_gallery ? "" : "blur"} />
                )}
              </div>
              <div className="mc-card-body">
                {h.icon_url ? <img className="mc-card-icon" src={h.icon_url} alt="" loading="lazy" /> : <span className="mc-card-icon" />}
                <b className="mc-card-title" title={h.title}>{h.title}</b>
                <small className="mc-card-meta">
                  {h.author && `${h.author} · `}
                  {t("{n} downloads", { n: count.format(h.downloads) })}
                </small>
                <p className="mc-card-desc">{h.description}</p>
                <button className="btn" disabled={have || locked} onClick={add}>
                  {have ? t("Installed") : busy === h.project_id ? t("Adding…") : t("Add")}
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      {more && <button className="btn mc-more-btn" onClick={loadMore}>{t("Load more")}</button>}
    </div>
  );
}
