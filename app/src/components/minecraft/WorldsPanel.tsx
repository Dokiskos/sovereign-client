import { useCallback, useEffect, useState } from "react";
import { confirmDialog, mcWorldBackup, mcWorldRestore, mcWorlds, type McProfileView, type World } from "../../api";
import { lastPlayedText } from "../../filter";
import type { Notify } from "../Toast";
import { t } from "../../i18n";

interface Props {
  profile: McProfileView;
  running: boolean;
  notify: Notify;
}

export function size(bytes: number) {
  const mb = bytes / 1024 / 1024;
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.max(0.1, mb).toFixed(1)} MB`;
}

const when = (unix: number) => new Date(unix * 1000).toLocaleString();

/** The profile's worlds with one-click backups and restores (the replaced world is never deleted). */
export function WorldsPanel({ profile: p, running, notify }: Props) {
  const [worlds, setWorlds] = useState<World[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(() => mcWorlds(p.id).then(setWorlds).catch((e) => notify(String(e))), [p.id, notify]);
  useEffect(() => {
    load();
  }, [load]);

  async function run(key: string, f: () => Promise<void>, done: string) {
    setBusy(key);
    try {
      await f();
      notify(t(done), "info");
      await load();
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function restore(w: World, file: string, time: number) {
    if (!(await confirmDialog(t("Restore {world} to {when}? The current world is backed up first.", { world: w.folder, when: when(time) })))) return;
    run(file, () => mcWorldRestore(p.id, w.folder, file), "World restored");
  }

  if (!worlds) return <div className="mc-panel-body" />;
  if (!worlds.length) {
    return (
      <div className="mc-panel-body">
        <p className="mc-modal-sub">{t("No worlds yet")}</p>
      </div>
    );
  }

  return (
    <div className="mc-panel-body mc-worlds">
      {worlds.map((w) => (
        <section key={w.folder} className="mc-world">
          <header>
            <b title={w.folder}>{w.folder}</b>
            <small>
              {w.last_played ? lastPlayedText(w.last_played) : ""} · {size(w.size)}
            </small>
            <button className="btn" disabled={!!busy || running} onClick={() => run(w.folder, () => mcWorldBackup(p.id, w.folder), "Backup made")}>
              {busy === w.folder ? t("Backing up…") : t("Back up")}
            </button>
          </header>
          {w.backups.length > 0 && (
            <ul>
              {w.backups.map((b) => (
                <li key={b.file}>
                  <span>{when(b.time)}</span>
                  <small>{size(b.size)}</small>
                  <button className="btn" disabled={!!busy || running} onClick={() => restore(w, b.file, b.time)}>
                    {busy === b.file ? t("Restoring…") : t("Restore")}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      ))}
    </div>
  );
}
