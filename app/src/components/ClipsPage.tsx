import { useCallback, useEffect, useState } from "react";

import { clipDelete, clipRename, clipSrc, clipsList, clipsOpenFolder, getSettings, onClipSaved, type ClipFile, type ClipSettings } from "../api";
import { LANG, t } from "../i18n";
import type { Notify } from "./Toast";

const mb = (b: number) => `${(b / 1048576).toFixed(b < 10485760 ? 1 : 0)} MB`;
const when = (s: number) => new Date(s * 1000).toLocaleString(LANG === "tr" ? "tr-TR" : "en-US", { dateStyle: "medium", timeStyle: "short" });

export function ClipsPage({ notify }: { notify: Notify }) {
  const [clips, setClips] = useState<ClipFile[] | null>(null);
  const [cfg, setCfg] = useState<ClipSettings>();
  const [playing, setPlaying] = useState<ClipFile | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);

  const load = useCallback(() => clipsList().then(setClips).catch((e) => notify(String(e))), [notify]);
  useEffect(() => {
    load();
    getSettings().then((s) => setCfg(s.clips)).catch(() => {});
    const off = onClipSaved(() => load());
    return () => void off.then((f) => f());
  }, [load]);

  useEffect(() => {
    if (!playing) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setPlaying(null);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [playing]);

  async function rename(c: ClipFile, name: string) {
    setRenaming(null);
    if (!name.trim() || name.trim() === c.name) return;
    try {
      await clipRename(c.path, name.trim());
      load();
    } catch (e) {
      notify(String(e));
    }
  }

  async function remove(c: ClipFile) {
    try {
      await clipDelete(c.path);
      if (playing?.path === c.path) setPlaying(null);
      load();
    } catch (e) {
      notify(String(e));
    }
  }

  const open = (path: string | null) => clipsOpenFolder(path).catch((e) => notify(String(e)));

  return (
    <section className="settings clips">
      <div className="clips-head">
        <h1>{t("Clips")}</h1>
        <button className="btn" onClick={() => open(null)}>{t("Open folder")}</button>
      </div>
      {clips && clips.length === 0 && (
        <div className="empty">
          <p className="empty-title">{t("No clips yet")}</p>
          {cfg && (
            <p className="empty-sub">
              {cfg.enabled && cfg.keys[0] ? t("Press {key} to save the last {n} seconds.", { key: cfg.keys[0].hotkey, n: cfg.keys[0].seconds }) : t("Turn on clips in Settings.")}
            </p>
          )}
        </div>
      )}
      <ul className="clip-grid">
        {clips?.map((c) => (
          <li key={c.path} className="clip">
            <button className="clip-thumb" onClick={() => setPlaying(c)} aria-label={t("Play {name}", { name: c.name })}>
              <video src={`${clipSrc(c.path)}#t=1`} preload="metadata" muted />
              <span className="clip-play" aria-hidden>▶</span>
            </button>
            {renaming === c.path ? (
              <input
                className="input clip-name-input"
                defaultValue={c.name}
                autoFocus
                aria-label={t("Name")}
                onBlur={(e) => rename(c, e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") e.currentTarget.blur();
                  if (e.key === "Escape") setRenaming(null);
                }}
              />
            ) : (
              <p className="clip-name" title={c.name}>{c.name}</p>
            )}
            <p className="clip-meta">{when(c.modified)} · {mb(c.size)}</p>
            <div className="clip-actions">
              <button className="btn" onClick={() => setRenaming(c.path)}>{t("Rename")}</button>
              <button className="btn" onClick={() => open(c.path)}>{t("Show in folder")}</button>
              <button className="btn" onClick={() => remove(c)}>{t("Delete")}</button>
            </div>
          </li>
        ))}
      </ul>
      {playing && (
        <div className="clip-player" role="dialog" aria-modal="true" aria-label={playing.name} onClick={() => setPlaying(null)}>
          <video src={clipSrc(playing.path)} controls autoPlay onClick={(e) => e.stopPropagation()} />
        </div>
      )}
    </section>
  );
}
