import { useEffect, useState, type CSSProperties } from "react";
import {
  mcCreate,
  mcCfInstances,
  mcLoaderVersions,
  mcOptionalMods,
  mcSearchPacks,
  mcVersions,
  pickFile,
  LOADER_LABEL,
  type CfInstance,
  type CreateReq,
  type Loader,
  type McProfileView,
  type McVersionView,
  type ModHit,
  type OptionalView,
} from "../../api";
import type { Notify } from "../Toast";
import { useDebounced } from "./ModsPanel";
import customArt from "../../assets/art/custom.svg";
import rustArt from "../../assets/art/rust.svg";
import sovereignArt from "../../assets/art/sovereign.svg";
import { t } from "../../i18n";

const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** Our own pictures for the three kinds of profile. */
const KIND_ART = { doki_client: sovereignArt, custom: customArt, rust: rustArt };

type Kind = "doki_client" | "custom";
type Origin = "curseforge" | "modrinth" | "file" | "scratch";

interface Props {
  onClose: () => void;
  onCreated: (profile: McProfileView) => void;
  notify: Notify;
}

const Soon = () => <em className="mc-soon">{t("coming soon")}</em>;

/** Two steps: the kind of profile, then where it comes from. */
export function NewProfileModal({ onClose, onCreated, notify }: Props) {
  const [step, setStep] = useState<1 | 2>(1);
  const [kind, setKind] = useState<Kind>("doki_client");
  const [origin, setOrigin] = useState<Origin | null>(null);
  const [versions, setVersions] = useState<McVersionView[]>([]);
  const [mc, setMc] = useState("");
  const [optional, setOptional] = useState<OptionalView[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [name, setName] = useState("");
  const [loader, setLoader] = useState<Loader>("fabric");
  const [loaderVersions, setLoaderVersions] = useState<string[]>([]);
  const [loaderVersion, setLoaderVersion] = useState("");
  const [query, setQuery] = useState("");
  const [packs, setPacks] = useState<ModHit[]>([]);
  const [pack, setPack] = useState<ModHit | null>(null);
  const [file, setFile] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [cfList, setCfList] = useState<CfInstance[] | null>(null);
  const [cf, setCf] = useState<CfInstance | null>(null);


  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  // Sovereign Client versions, or every release for a scratch profile.
  const needVersions = step === 2 && (kind === "doki_client" || origin === "scratch");
  useEffect(() => {
    if (!needVersions) return;
    let stale = false;
    mcVersions(kind)
      .then((v) => {
        if (stale) return;
        setVersions(v);
        setMc(kind === "custom" ? (v[0]?.mc ?? "") : "");
      })
      .catch((e) => notify(String(e)));
    return () => {
      stale = true;
    };
  }, [needVersions, kind, notify]);

  useEffect(() => {
    setChosen([]);
    setOptional([]);
    if (kind !== "doki_client" || !mc) return;
    let stale = false;
    mcOptionalMods(mc)
      .then((o) => !stale && setOptional(o))
      .catch((e) => notify(String(e)));
    return () => {
      stale = true;
    };
  }, [kind, mc, notify]);

  useEffect(() => {
    setLoaderVersions([]);
    setLoaderVersion("");
    if (origin !== "scratch" || !mc || loader === "vanilla") return;
    let stale = false;
    mcLoaderVersions(mc, loader)
      .then((v) => {
        if (stale) return;
        setLoaderVersions(v);
        setLoaderVersion(v[0] ?? ""); // the recommended one comes first
      })
      .catch((e) => notify(String(e)));
    return () => {
      stale = true;
    };
  }, [origin, mc, loader, notify]);

  const q = useDebounced(query.trim());
  useEffect(() => {
    if (origin !== "modrinth") return;
    let stale = false;
    mcSearchPacks(q, 0)
      .then((r) => !stale && setPacks(r))
      .catch((e) => !stale && notify(String(e)));
    return () => {
      stale = true;
    };
  }, [origin, q, notify]);

  useEffect(() => {
    if (origin !== "curseforge" || cfList) return;
    mcCfInstances()
      .then(setCfList)
      .catch((e) => notify(String(e)));
  }, [origin, cfList, notify]);

  async function chooseFile() {
    try {
      setFile(await pickFile("Modpack", ["mrpack"]));
    } catch (e) {
      notify(String(e));
    }
  }

  function request(): CreateReq | null {
    if (kind === "doki_client") return mc ? { name: "", kind, source: "doki", mc, optional_mods: chosen } : null;
    if (origin === "modrinth") return pack ? { name: "", kind, source: "modrinth_pack", pack_project_id: pack.project_id } : null;
    if (origin === "file") return file ? { name: "", kind, source: "mrpack", mrpack_path: file } : null;
    if (origin === "curseforge") return cf ? { name: "", kind, source: "curseforge", cf_instance: cf.dir } : null;
    if (origin === "scratch" && mc && (loader === "vanilla" || loaderVersion))
      return { name: name.trim(), kind, source: "scratch", mc, loader, ...(loader === "vanilla" ? {} : { loader_version: loaderVersion }) };
    return null;
  }
  const req = request();

  const verBtn = (v: McVersionView) => (
    <button key={v.mc} className={`mc-ver${v.mc === mc ? " on" : ""}`} aria-pressed={v.mc === mc} onClick={() => setMc(v.mc)}>
      {v.mc}
      {!v.available && v.mc === mc && <em className="mc-soon">{t("untested")}</em>}
    </button>
  );

  async function create() {
    if (!req) return;
    setCreating(true);
    try {
      onCreated(await mcCreate(req));
    } catch (e) {
      notify(String(e));
      setCreating(false);
    }
  }

  const types: [Kind | "rust", string][] = [
    ["doki_client", "Sovereign Client"],
    ["custom", t("Custom")],
    ["rust", "Rust"],
  ];
  const origins: [Origin, string][] = [
    ["curseforge", "CurseForge"],
    ["modrinth", "Modrinth"],
    ["file", t("From file")],
    ["scratch", t("From scratch")],
  ];

  return (
    <div className="mc-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="mc-modal" role="dialog" aria-modal="true" aria-labelledby="mc-new-title">
        <div className="mc-steps" aria-hidden>
          <span className="on" />
          <span className={step === 2 ? "on" : ""} />
        </div>
        <h1 id="mc-new-title">{t("New profile")}{step === 2 && ` · ${kind === "doki_client" ? "Sovereign Client" : t("Custom")}`}</h1>

        {step === 1 && (
          <div className="mc-types">
            {types.map(([k, title]) => (
              <button
                key={k}
                className={`mc-type${k === kind ? " on" : ""}`}
                disabled={k === "rust"}
                aria-pressed={k === kind}
                onClick={() => k !== "rust" && setKind(k)}
              >
                <span className={`mc-type-pic mc-art-${k === "doki_client" ? "doki" : k === "custom" ? "ozel" : "rust"}`}>
                  <img src={KIND_ART[k]} alt="" />
                </span>
                <b>{title}{k === "rust" && <Soon />}</b>
              </button>
            ))}
          </div>
        )}

        {step === 2 && kind === "doki_client" && (
          <>
            <div className="mc-versions">
              {versions.some((v) => v.available) ? (
                versions.filter((v) => v.available).map(verBtn)
              ) : (
                <p className="mc-modal-sub">{t("No verified versions")}</p>
              )}
            </div>
            {versions.some((v) => !v.available) && (
              <details className="mc-untested">
                <summary>{t("Untested versions")}</summary>
                <p className="mc-warn">{t("These versions haven't been tried with a real launch yet; the game may not start or may crash.")}</p>
                <div className="mc-versions">{versions.filter((v) => !v.available).map(verBtn)}</div>
              </details>
            )}
            {optional.length > 0 && (
              <fieldset className="mc-optional">
                <legend>{t("Optional mods")}</legend>
                {optional.map((o) => (
                  <label key={o.project_id}>
                    <input
                      type="checkbox"
                      checked={chosen.includes(o.project_id)}
                      onChange={(e) =>
                        setChosen((c) => (e.target.checked ? [...c, o.project_id] : c.filter((x) => x !== o.project_id)))
                      }
                    />
                    <span>
                      <b>{o.title}</b> {o.desc_tr}
                      <small>{o.license_note_tr}</small>
                    </span>
                  </label>
                ))}
              </fieldset>
            )}
          </>
        )}

        {step === 2 && kind === "custom" && (
          <>
            <div className="mc-sources">
              {origins.map(([o, title]) => (
                <button
                  key={o}
                  className={`mc-source${o === origin ? " on" : ""}`}
                  aria-pressed={o === origin}
                  onClick={() => setOrigin(o)}
                >
                  <i className={`mc-ic mc-src-${o}`} />
                  <b>{title}</b>
                </button>
              ))}
            </div>

            {origin === "modrinth" && (
              <>
                <input
                  type="search"
                  className="search mc-search"
                  aria-label={t("Search modpacks")}
                  placeholder={t("Search modpacks")}
                  spellCheck={false}
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
                <ul className="mc-cards mc-pack-cards">
                  {packs.map((h, i) => {
                    const on = h.project_id === pack?.project_id;
                    return (
                      <li key={h.project_id} className={`mc-card${on ? " on" : ""}`} style={{ "--i": Math.min(i, 20) } as CSSProperties}>
                        <button className="mc-pick" aria-pressed={on} onClick={() => setPack(h)}>
                          <div className="mc-card-banner">
                            {(h.featured_gallery ?? h.icon_url) && (
                              <img src={h.featured_gallery ?? h.icon_url ?? ""} alt="" loading="lazy" className={h.featured_gallery ? "" : "blur"} />
                            )}
                          </div>
                          <div className="mc-card-body">
                            {h.icon_url ? <img className="mc-card-icon" src={h.icon_url} alt="" loading="lazy" /> : <span className="mc-card-icon" />}
                            <b className="mc-card-title" title={h.title}>{h.title}</b>
                            <small className="mc-card-meta">{t("{n} downloads", { n: count.format(h.downloads) })}</small>
                            <p className="mc-card-desc">{h.description}</p>
                          </div>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </>
            )}

            {origin === "curseforge" && (
              <ul className="mc-cards mc-pack-cards">
                {cfList?.length === 0 && <p className="mc-modal-sub">{t("No CurseForge instances found")}</p>}
                {cfList?.map((i, n) => {
                  const on = i.dir === cf?.dir;
                  return (
                    <li key={i.dir} className={`mc-card${on ? " on" : ""}`} style={{ "--i": Math.min(n, 20) } as CSSProperties}>
                      <button className="mc-pick" aria-pressed={on} onClick={() => setCf(i)}>
                        <div className="mc-card-banner">{i.thumb && <img src={i.thumb} alt="" loading="lazy" className="blur" />}</div>
                        <div className="mc-card-body">
                          {i.thumb ? <img className="mc-card-icon" src={i.thumb} alt="" loading="lazy" /> : <span className="mc-card-icon" />}
                          <b className="mc-card-title" title={i.name}>{i.name}</b>
                          <small className="mc-card-meta">
                            {LOADER_LABEL[i.loader]} · {i.mc} · {i.mods} mods
                          </small>
                        </div>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}

            {origin === "file" && (
              <div className="field-row">
                <button className="btn" onClick={chooseFile}>{t("Choose file")}</button>
                <span className="mc-file" title={file ?? undefined}>{file ?? t("No file chosen")}</span>
              </div>
            )}

            {origin === "scratch" && (
              <div className="mc-fields">
                <label>
                  <span>{t("Name")}</span>
                  <input className="input" value={name} maxLength={64} placeholder={mc ? `Minecraft ${mc}` : ""} onChange={(e) => setName(e.target.value)} />
                </label>
                <label>
                  <span>Minecraft</span>
                  <select className="input" value={mc} onChange={(e) => setMc(e.target.value)}>
                    {versions.map((v) => (
                      <option key={v.mc} value={v.mc}>{v.mc}</option>
                    ))}
                  </select>
                </label>
                <label>
                  <span>{t("Loader")}</span>
                  <select className="input" value={loader} onChange={(e) => setLoader(e.target.value as Loader)}>
                    {(Object.keys(LOADER_LABEL) as Loader[]).map((l) => (
                      <option key={l} value={l}>{LOADER_LABEL[l]}</option>
                    ))}
                  </select>
                </label>
                {loader !== "vanilla" && (
                  <label>
                    <span>{t("Loader version")}</span>
                    <select className="input" value={loaderVersion} onChange={(e) => setLoaderVersion(e.target.value)}>
                      {loaderVersions.map((v) => (
                        <option key={v} value={v}>{v}</option>
                      ))}
                    </select>
                  </label>
                )}
              </div>
            )}
          </>
        )}

        <div className="mc-foot">
          {step === 1 ? (
            <>
              <button className="btn" onClick={onClose}>{t("Cancel")}</button>
              <button className="btn-primary" onClick={() => setStep(2)}>{t("Next →")}</button>
            </>
          ) : (
            <>
              <button className="btn" onClick={() => { setStep(1); setOrigin(null); setMc(""); setVersions([]); }}>{t("← Back")}</button>
              <button className="btn-primary" disabled={!req || creating} onClick={create}>
                {creating ? t("Creating…") : t("Create")}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
