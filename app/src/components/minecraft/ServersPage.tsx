import { useCallback, useEffect, useState, type CSSProperties } from "react";
import {
  confirmDialog,
  mcServerAdd,
  mcServerAddFile,
  mcServerContent,
  mcServerCreate,
  mcServerDelete,
  mcServerOpenFolder,
  mcServerRemoveContent,
  mcServers,
  mcServerSearch,
  mcServerVersions,
  pickFile,
  type ModHit,
  type ServerContent,
  type ServerKind,
  type ServerMeta,
} from "../../api";
import type { Notify } from "../Toast";
import { ServerPanel } from "./ServerPanel";
import { useDebounced } from "./ModsPanel";
import { t } from "../../i18n";
import "./minecraft.css";

const KIND_LABEL: Record<ServerKind, string> = { vanilla: "Vanilla", fabric: "Fabric", forge: "Forge", neo_forge: "NeoForge", paper: "Paper" };
const CONTENT_LABEL: Record<ServerContent, string> = { mod: "Mods", plugin: "Plugins", datapack: "Datapacks" };
/** What each kind of server takes: mods on Fabric, plugins on Paper, datapacks everywhere. */
export const CONTENTS: Record<ServerKind, ServerContent[]> = {
  vanilla: ["datapack"],
  fabric: ["mod", "datapack"],
  forge: ["mod", "datapack"],
  neo_forge: ["mod", "datapack"],
  paper: ["plugin", "datapack"],
};
const count = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** Minecraft servers of their own: any version, Vanilla, Fabric or Paper, with their content. */
export function ServersPage({ notify }: { notify: Notify }) {
  const [list, setList] = useState<ServerMeta[]>([]);
  const [sel, setSel] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [tab, setTab] = useState<"server" | "content">("server");

  const reload = useCallback(
    () =>
      mcServers()
        .then((l) => {
          setList(l);
          setSel((s) => (s && l.some((x) => x.id === s) ? s : (l[0]?.id ?? null)));
        })
        .catch((e) => notify(String(e))),
    [notify],
  );
  useEffect(() => {
    reload();
  }, [reload]);

  const server = list.find((s) => s.id === sel) ?? null;

  async function remove(s: ServerMeta) {
    if (!(await confirmDialog(t("Delete {name}? Its world is kept in the trash folder.", { name: s.name })))) return;
    try {
      await mcServerDelete(s.id);
      await reload();
    } catch (e) {
      notify(String(e));
    }
  }

  return (
    <div className="mc">
      <aside className="mc-list">
        <button className="btn-primary mc-new" onClick={() => setAdding(true)}>{t("+ New server")}</button>
        {list.map((s) => (
          <div key={s.id} className={`mc-li${s.id === sel ? " on" : ""}`}>
            <button className="mc-li-main" aria-current={s.id === sel || undefined} onClick={() => setSel(s.id)}>
              <span className={`mc-thumb mc-server-thumb mc-kind-${s.kind}`} aria-hidden>{KIND_LABEL[s.kind][0]}</span>
              <span className="mc-li-text">
                <span className="mc-li-name">{s.name}</span>
                <small className="mc-sub">{`${KIND_LABEL[s.kind]} · ${s.mc}`}</small>
              </span>
            </button>
          </div>
        ))}
      </aside>

      {server ? (
        <section className="mc-panel mc-server-page" aria-label={server.name}>
          <header>
            <h2>{server.name}</h2>
            <small className="mc-sub">{`${KIND_LABEL[server.kind]} · ${server.mc}`}</small>
            <div className="tabs" role="tablist">
              {(["server", "content"] as const).map((k) => (
                <button key={k} role="tab" aria-selected={tab === k} className={`tab${tab === k ? " on" : ""}`} onClick={() => setTab(k)}>
                  {t(k === "server" ? "Server" : "Content")}
                </button>
              ))}
            </div>
            <button className="btn" onClick={() => mcServerOpenFolder(server.id).catch((e) => notify(String(e)))}>{t("Open folder")}</button>
            <button className="btn mc-danger" onClick={() => remove(server)}>{t("Delete")}</button>
          </header>
          {tab === "server" ? (
            <ServerPanel key={server.id} id={server.id} notify={notify} />
          ) : (
            <ServerContentPanel key={server.id} server={server} notify={notify} />
          )}
        </section>
      ) : (
        <section className="mc-stage mc-empty">
          <p className="empty-title">{t("No servers yet")}</p>
          <button className="btn-primary" onClick={() => setAdding(true)}>{t("+ New server")}</button>
        </section>
      )}

      {adding && (
        <NewServerModal
          notify={notify}
          onClose={() => setAdding(false)}
          onCreated={(s) => {
            setAdding(false);
            reload().then(() => setSel(s.id));
          }}
        />
      )}
    </div>
  );
}

export function NewServerModal({ notify, onClose, onCreated }: { notify: Notify; onClose: () => void; onCreated: (s: ServerMeta) => void }) {
  const [name, setName] = useState("");
  const [versions, setVersions] = useState<string[]>([]);
  const [mc, setMc] = useState("");
  const [kind, setKind] = useState<ServerKind>("paper");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    mcServerVersions()
      .then((v) => {
        setVersions(v);
        setMc((m) => m || v[0] || "");
      })
      .catch((e) => notify(String(e)));
  }, [notify]);

  async function create() {
    setBusy(true);
    try {
      onCreated(await mcServerCreate(name.trim(), mc, kind));
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mc-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="mc-modal" role="dialog" aria-modal="true" aria-labelledby="mc-new-server">
        <h2 id="mc-new-server">{t("New server")}</h2>
        <label className="mc-field">
          <span className="field-label">{t("Name")}</span>
          <input className="input" maxLength={64} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="mc-types" role="radiogroup" aria-label={t("Type")}>
          {(Object.keys(KIND_LABEL) as ServerKind[]).map((k) => (
            <button key={k} role="radio" aria-checked={kind === k} className={`mc-type${kind === k ? " on" : ""}`} onClick={() => setKind(k)}>
              <b>{KIND_LABEL[k]}</b>
              <small>{t(k === "vanilla" ? "Plain Minecraft" : k === "paper" ? "Plugins" : "Mods")}</small>
            </button>
          ))}
        </div>
        <label className="toggle">
          <span>{t("Minecraft version")}</span>
          <select className="input" value={mc} onChange={(e) => setMc(e.target.value)}>
            {versions.map((v) => (
              <option key={v} value={v}>{v}</option>
            ))}
          </select>
        </label>
        <div className="field-row">
          <button className="btn" onClick={onClose}>{t("Cancel")}</button>
          <button className="btn-primary" disabled={busy || !name.trim() || !mc} onClick={create}>{t("Create")}</button>
        </div>
      </div>
    </div>
  );
}

/** Mods, plugins and datapacks: what is on the server, and Modrinth to add more. */
export function ServerContentPanel({ server, notify }: { server: ServerMeta; notify: Notify }) {
  const kinds = CONTENTS[server.kind];
  const [kind, setKind] = useState<ServerContent>(kinds[0]);
  const [files, setFiles] = useState<string[]>([]);
  const [query, setQuery] = useState("");
  const q = useDebounced(query, 300);
  const [hits, setHits] = useState<ModHit[]>([]);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => {
    mcServerContent(server.id, kind).then(setFiles).catch((e) => notify(String(e)));
  }, [server.id, kind, notify]);
  useEffect(() => {
    let live = true;
    mcServerSearch(server.id, kind, q, 0)
      .then((h) => live && setHits(h))
      .catch(() => live && setHits([]));
    return () => {
      live = false;
    };
  }, [server.id, kind, q]);

  async function run(key: string, f: () => Promise<string[]>) {
    setBusy(key);
    try {
      setFiles(await f());
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function addFile() {
    const path = await pickFile(t(CONTENT_LABEL[kind]), kind === "datapack" ? ["zip"] : ["jar"]);
    if (typeof path === "string") run("file", () => mcServerAddFile(server.id, kind, path));
  }

  return (
    <div className="mc-panel-body mc-server-content">
      <div className="tabs" role="tablist">
        {kinds.map((k) => (
          <button key={k} role="tab" aria-selected={kind === k} className={`tab${kind === k ? " on" : ""}`} onClick={() => setKind(k)}>
            {t(CONTENT_LABEL[k])}
          </button>
        ))}
      </div>

      <ul className="mc-server-files" aria-label={t(CONTENT_LABEL[kind])}>
        {files.map((f) => (
          <li key={f}>
            <span title={f}>{f}</span>
            <button className="btn" disabled={!!busy} onClick={() => run(f, () => mcServerRemoveContent(server.id, kind, f))}>{t("Remove")}</button>
          </li>
        ))}
      </ul>
      <div className="field-row">
        <button className="btn" disabled={!!busy} onClick={addFile}>{t("Add from file")}</button>
      </div>

      <input
        type="search"
        className="search mc-search"
        aria-label={t("Search Modrinth")}
        placeholder={t("Search Modrinth")}
        spellCheck={false}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <ul className="mc-cards">
        {hits.map((h, i) => (
          <li key={h.project_id} className="mc-card" style={{ "--i": Math.min(i, 20) } as CSSProperties}>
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
              <button className="btn" disabled={!!busy} onClick={() => run(h.project_id, () => mcServerAdd(server.id, kind, h.project_id))}>
                {busy === h.project_id ? t("Adding…") : t("Add")}
              </button>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
