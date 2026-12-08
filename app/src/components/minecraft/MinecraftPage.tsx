import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  confirmDialog,
  LAUNCHER_MISSING,
  mcDelete,
  mcInstallLauncher,
  mcLaunch,
  mcListMods,
  mcOpenFolder,
  mcProfiles,
  mcRetry,
  mcTakeCrash,
  mcToggleMod,
  mcUndo,
  type McCrashed,
  type McProfileView,
  type McProgress,
  type ModEntry,
} from "../../api";
import { Ambient } from "../Art";
import type { Notify } from "../Toast";
import { ModsPanel } from "./ModsPanel";
import { ServerPanel } from "./ServerPanel";
import { WorldsPanel } from "./WorldsPanel";
import { NewProfileModal } from "./NewProfileModal";
import { ProfileList } from "./ProfileList";
import { ProfileSettings } from "./ProfileSettings";
import { profileArt, ProfileStage } from "./ProfileStage";
import "./minecraft.css";
import { t } from "../../i18n";

const HINT_KEY = "mc-launcher-hint";

interface Props {
  /** id of the watched game (a profile id while Minecraft runs) */
  running: string | null;
  onLaunched: (id: string) => void;
  notify: Notify;
  /** a crash App already took from the backend (mc_take_crash hands it out once) */
  initialCrash?: McCrashed | null;
}

const PANEL_TITLE = { mods: "Mods", settings: "Settings", server: "Server", worlds: "Worlds" } as const;

export function MinecraftPage({ running, onLaunched, notify, initialCrash = null }: Props) {
  const [profiles, setProfiles] = useState<McProfileView[]>([]);
  const [selectedId, setSelectedId] = useState<string | undefined>(initialCrash?.id);
  const [progress, setProgress] = useState<Record<string, number>>({});
  const [panel, setPanel] = useState<"mods" | "settings" | "server" | "worlds" | null>(null);
  const [adding, setAdding] = useState(false);
  const [crash, setCrash] = useState<McCrashed | null>(initialCrash);
  const [tookCrash] = useState(initialCrash !== null); // read once at mount
  /** profile whose launch found no official launcher (install dialog open) */
  const [missing, setMissing] = useState<McProfileView | null>(null);

  const reload = useCallback(() => {
    mcProfiles().then(setProfiles).catch((e) => notify(String(e)));
  }, [notify]);

  useEffect(() => {
    const showCrash = (c: McCrashed | null) => {
      if (!c) return;
      setCrash(c);
      setSelectedId(c.id);
      setPanel(null);
    };
    const offs = Promise.all([
      listen<McProgress>("mc-progress", ({ payload: p }) => {
        setProgress((m) => ({ ...m, [p.id]: p.percent }));
        if (p.step === "done" || p.step === "error") reload();
        if (p.step === "error" && p.message) notify(p.message);
      }),
      listen<McCrashed>("mc-crashed", (e) => showCrash(e.payload)),
    ]);
    offs
      .then(() => {
        reload();
        // A crash may have been reported while this page was closed (unless App already took it).
        return tookCrash ? null : mcTakeCrash();
      })
      .then(showCrash)
      .catch((e) => notify(String(e)));
    return () => {
      offs.then((l) => l.forEach((off) => off())).catch(() => {});
    };
  }, [reload, notify, tookCrash]);

  const selected = profiles.find((p) => p.id === selectedId);

  async function run(task: Promise<unknown>, done?: string) {
    try {
      await task;
      if (done) notify(done, "info");
    } catch (e) {
      notify(String(e));
    }
    reload();
  }

  async function play(p: McProfileView) {
    if (!localStorage.getItem(HINT_KEY)) {
      localStorage.setItem(HINT_KEY, "1");
      notify(t("The official Minecraft Launcher will open; press Play there"), "info");
    }
    await launch(p, false);
  }

  /** `retried`: the launcher was just installed, so a missing one is not offered again. */
  async function launch(p: McProfileView, retried: boolean) {
    try {
      await mcLaunch(p.id);
      onLaunched(p.id);
      reload(); // last played
    } catch (e) {
      if (e !== LAUNCHER_MISSING) notify(String(e));
      else if (!retried) setMissing(p);
      else notify(t("Minecraft Launcher was installed but could not be found; try restarting Sovereign Client"));
    }
  }

  async function remove(p: McProfileView) {
    if (!(await confirmDialog(t('Delete the "{name}" profile and all its files (including worlds)? This cannot be undone.', { name: p.name })))) return;
    setPanel(null);
    await run(mcDelete(p.id), "Profile deleted");
  }

  return (
    <div className={`mc${panel ? " with-panel" : ""}`}>
      <Ambient src={(selected && profileArt(selected)) ?? ""} />
      {selected ? (
        <ProfileStage
          key={selected.id}
          profile={selected}
          running={running === selected.id}
          percent={progress[selected.id]}
          onPlay={() => play(selected)}
          onMods={() => setPanel(panel === "mods" ? null : "mods")}
          onSettings={() => setPanel(panel === "settings" ? null : "settings")}
          onServer={() => setPanel(panel === "server" ? null : "server")}
          onWorlds={() => setPanel(panel === "worlds" ? null : "worlds")}
          onOpenFolder={() => run(mcOpenFolder(selected.id))}
          onUndo={() => run(mcUndo(selected.id), "Last change undone")}
          onDelete={() => remove(selected)}
          onBack={() => {
            setSelectedId(undefined);
            setPanel(null);
          }}
        >
          {crash?.id === selected.id && (
            <CrashBox
              crash={crash}
              notify={notify}
              onUndo={() => run(mcUndo(crash.id), "Last change undone")}
              onDisable={(m) => run(mcToggleMod(crash.id, m.project_id, false), "Mod disabled")}
              onOpenFolder={() => run(mcOpenFolder(crash.id))}
              onClose={() => setCrash(null)}
            />
          )}
        </ProfileStage>
      ) : (
        <ProfileList
          profiles={profiles}
          progress={progress}
          onSelect={(id) => {
            setSelectedId(id);
            setPanel(null);
          }}
          onNew={() => setAdding(true)}
          onRetry={(id) => run(mcRetry(id))}
        />
      )}

      {selected && panel && (
        <aside className="mc-panel" aria-label={t(PANEL_TITLE[panel])}>
          <header>
            <h2>{t(PANEL_TITLE[panel])}</h2>
            <button className="mc-x" aria-label={t("Close")} onClick={() => setPanel(null)}>×</button>
          </header>
          {panel === "mods" ? (
            <ModsPanel key={selected.id} profile={selected} running={running === selected.id} notify={notify} onChange={reload} />
          ) : panel === "worlds" ? (
            <WorldsPanel key={selected.id} profile={selected} running={running === selected.id} notify={notify} />
          ) : panel === "server" ? (
            <ServerPanel key={selected.id} id={selected.id} worldsOf={selected.id} notify={notify} />
          ) : (
            <ProfileSettings key={selected.id} profile={selected} notify={notify} onSaved={reload} onDelete={() => remove(selected)} />
          )}
        </aside>
      )}

      {missing && (
        <InstallLauncherModal
          onClose={() => setMissing(null)}
          onInstalled={() => {
            setMissing(null);
            notify(t("Launcher installed. Sign in with your Microsoft account the first time it opens."), "info");
            launch(missing, true);
          }}
        />
      )}

      {adding && (
        <NewProfileModal
          notify={notify}
          onClose={() => setAdding(false)}
          onCreated={(p) => {
            setAdding(false);
            setProfiles((list) => [...list.filter((x) => x.id !== p.id), p]);
            setSelectedId(p.id);
            setPanel(null);
          }}
        />
      )}
    </div>
  );
}

/** Offers to install the official launcher with winget (mc_install_launcher). */
function InstallLauncherModal({ onClose, onInstalled }: { onClose: () => void; onInstalled: () => void }) {
  const [installing, setInstalling] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function install() {
    setInstalling(true);
    setError(null);
    try {
      await mcInstallLauncher();
      onInstalled();
    } catch (e) {
      setError(String(e));
      setInstalling(false);
    }
  }

  return (
    <div className="mc-backdrop" onPointerDown={(e) => e.target === e.currentTarget && !installing && onClose()}>
      <div className="mc-modal mc-modal-narrow" role="dialog" aria-modal="true" aria-labelledby="mc-launcher-title">
        <h1 id="mc-launcher-title">{t("Minecraft Launcher is not installed")}</h1>
        <p className="mc-modal-sub">
          {t("Sovereign Client can install Microsoft's official, free Minecraft Launcher for you. By installing it you accept the Microsoft license terms for the Minecraft Launcher.")}
        </p>
        {installing && <p role="status">{t("Installing Minecraft Launcher…")}</p>}
        {error && <p className="mc-modal-error" role="alert">{error}</p>}
        <div className="mc-foot">
          <button className="btn" disabled={installing} onClick={onClose}>{t("Cancel")}</button>
          <button className="btn-primary" disabled={installing} onClick={install}>{t("Install")}</button>
        </div>
      </div>
    </div>
  );
}

// shortcut: crash reports name mods by display name and the index keeps only file names, so the
// suspect is matched by its normalized name; upgrade when the mod index stores titles.
const norm = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, "");

/** The one enabled mod whose file starts with the suspect, else the only one containing it; none if ambiguous. */
function suspectMod(mods: ModEntry[], suspect: string): ModEntry | undefined {
  const s = norm(suspect);
  if (!s) return undefined;
  const on = mods.filter((m) => m.enabled);
  const starts = on.filter((m) => norm(m.file_name).startsWith(s));
  const contains = on.filter((m) => norm(m.file_name).includes(s));
  const pick = starts.length > 0 ? starts : contains;
  return pick.length === 1 ? pick[0] : undefined;
}

interface CrashProps {
  crash: McCrashed;
  notify: Notify;
  onUndo: () => void;
  onDisable: (mod: ModEntry) => void;
  onOpenFolder: () => void;
  onClose: () => void;
}

function CrashBox({ crash, notify, onUndo, onDisable, onOpenFolder, onClose }: CrashProps) {
  const [mods, setMods] = useState<ModEntry[]>([]);
  useEffect(() => {
    if (crash.suspects.length === 1) mcListMods(crash.id).then(setMods).catch((e) => notify(String(e)));
  }, [crash, notify]);
  const suspect = crash.suspects.length === 1 ? suspectMod(mods, crash.suspects[0]) : undefined;

  return (
    <div className="mc-crash" role="alert">
      <div className="mc-crash-head">
        <b>{t("The game crashed")}</b>
        <button className="mc-x" aria-label={t("Close")} onClick={onClose}>×</button>
      </div>
      <p>{crash.description}</p>
      {crash.suspects.length > 0 && <p className="mc-crash-sus">Suspected mods: {crash.suspects.join(", ")}</p>}
      <div className="field-row">
        <button className="btn" onClick={() => { onClose(); onUndo(); }}>{t("Undo last change")}</button>
        {suspect && <button className="btn" onClick={() => { onClose(); onDisable(suspect); }}>Disable: {suspect.file_name}</button>}
        <button className="btn" onClick={onOpenFolder}>{t("Open folder")}</button>
      </div>
    </div>
  );
}
