import { useEffect, useState, type KeyboardEvent } from "react";
import {
  clipsFolder,
  clipsInstall,
  clipsReady,
  clipsTestSound,
  getSettings,
  hiddenGames,
  onClipsProgress,
  openDoc,
  pickExe,
  openLogs,
  pickFolder,
  setSettings,
  unhideGame,
  updateCheck,
  voiceInstall,
  voiceReady,
  onVoiceProgress,
  type ClipSettings,
  type HiddenGame,
  type Settings,
} from "../api";
import { statusText, useUpdateStatus } from "../update";
import { applyTheme, THEMES, toTheme, type Theme } from "../themes";
import type { Notify } from "./Toast";
import { LANG, setLang, t, type Lang } from "../i18n";

interface Props {
  onAddGame: () => void;
  onRescan: () => void;
  /** A scan (including its art fill) is running. */
  scanning: boolean;
  notify: Notify;
}

/** A hotkey in the form the backend reads ("Ctrl+Shift+C", "F8"); null for a lone modifier. */
export function accelerator(e: { key: string; code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }): string | null {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(e.key)) return null;
  const key = e.code.replace(/^(Key|Digit)/, "");
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}

const LENGTHS = [15, 30, 60, 120, 300, 600, 1200];
/** Video bit rate per quality, as clips.rs sets it (Mbit/s). */
const MBPS = { low: 8, medium: 15, high: 30 };

/** Most disk the buffer takes for `seconds` (2 s pieces, 4 spare, plus 160 kbit/s sound), in GB. */
export function bufferGb(seconds: number, quality: keyof typeof MBPS): number {
  return ((seconds + 8) * (MBPS[quality] + 0.16)) / 8 / 1024;
}

function lengthLabel(s: number, quality: keyof typeof MBPS) {
  if (s < 60) return t("{n} seconds", { n: s });
  const min = t("{n} min", { n: +(s / 60).toFixed(1) });
  // Long buffers cost gigabytes of disk: say so where the length is picked.
  return s >= 300 ? `${min} · ${t("up to {gb} GB", { gb: bufferGb(s, quality).toFixed(1) })}` : min;
}
/** Offered in turn for a new clip key. */
const SPARE_KEYS = ["F8", "F9", "F7", "F6", "F5", "F10", "F11", "F12"];

type Toggle = "hide_on_launch" | "restore_on_exit" | "auto_update" | "discord_rpc" | "start_with_windows" | "close_to_tray";

export function SettingsPage({ onAddGame, onRescan, scanning, notify }: Props) {
  const [saved, setSaved] = useState<Settings>();
  const [hidden, setHidden] = useState<HiddenGame[]>([]);
  const [clipsDir, setClipsDir] = useState("");
  /** ffmpeg download progress 0..1 while it runs */
  const [fetching, setFetching] = useState<number | null>(null);
  /** index of the clip key waiting for a new hotkey */
  const [binding, setBinding] = useState<number | null>(null);
  /** the volume slider while it is dragged; saved and played when let go */
  const [volume, setVolume] = useState<number | null>(null);
  /** voice recognition download progress 0..1 while it runs */
  const [voiceFetch, setVoiceFetch] = useState<number | null>(null);
  const update = useUpdateStatus();
  const checking = update?.state === "checking" || update?.state === "downloading";

  useEffect(() => {
    hiddenGames().then(setHidden).catch(() => {}); // the list just stays empty
    clipsFolder().then(setClipsDir).catch(() => {});
    getSettings()
      .then((s) => {
        setSaved(s);
      })
      .catch((e) => notify(String(e)));
  }, [notify]);

  async function store(next: Settings) {
    try {
      await setSettings(next);
      setSaved(next);
      return true;
    } catch (e) {
      notify(String(e));
      return false;
    }
  }

  async function pickTheme(theme: Theme) {
    if (!saved) return;
    applyTheme(theme); // live, before the save round-trip
    if (!(await store({ ...saved, theme }))) applyTheme(saved.theme);
  }

  async function setClips(patch: Partial<ClipSettings>) {
    if (!saved) return;
    if (await store({ ...saved, clips: { ...saved.clips, ...patch } })) clipsFolder().then(setClipsDir).catch(() => {});
  }

  /** Turning clips on fetches ffmpeg first, once. */
  async function enableClips(on: boolean) {
    if (on && !(await clipsReady().catch(() => false))) {
      setFetching(0);
      const off = await onClipsProgress((p) => setFetching(p.total ? p.done / p.total : 0));
      try {
        await clipsInstall();
      } catch (e) {
        notify(String(e));
        return;
      } finally {
        off();
        setFetching(null);
      }
    }
    await setClips({ enabled: on });
  }

  const clipKeys = saved?.clips.keys ?? [];
  const setKeys = (keys: ClipSettings["keys"]) => setClips({ keys });

  function bindKey(i: number, e: KeyboardEvent) {
    e.preventDefault();
    if (e.key === "Escape") return setBinding(null);
    const k = accelerator(e);
    if (!k) return;
    setBinding(null);
    if (clipKeys.some((o, j) => j !== i && o.hotkey.toLowerCase() === k.toLowerCase())) return notify(t("{key} is already a clip key", { key: k }));
    setKeys(clipKeys.map((o, j) => (j === i ? { ...o, hotkey: k } : o)));
  }

  /** Turning voice on fetches Vosk and its model first, once. */
  async function enableVoice(on: boolean) {
    if (on && !(await voiceReady().catch(() => false))) {
      setVoiceFetch(0);
      const off = await onVoiceProgress((p) => setVoiceFetch(p.total ? p.done / p.total : 0));
      try {
        await voiceInstall();
      } catch (e) {
        notify(String(e));
        return;
      } finally {
        off();
        setVoiceFetch(null);
      }
    }
    await setClips({ voice: on });
  }

  const phrases = saved?.clips.phrases ?? [];
  const setPhrases = (p: ClipSettings["phrases"]) => setClips({ phrases: p });

  /** Saves the dragged volume and plays the chime at it. */
  function commitVolume() {
    if (volume === null) return;
    clipsTestSound(volume).catch(() => {});
    setClips({ volume });
    setVolume(null);
  }

  function addKey() {
    const free = SPARE_KEYS.find((k) => !clipKeys.some((o) => o.hotkey.toLowerCase() === k.toLowerCase()));
    if (free) setKeys([...clipKeys, { hotkey: free, seconds: 300 }]);
  }

  async function pickClipApp() {
    const app = await pickExe();
    if (typeof app === "string") setClips({ source: "app", app });
  }

  async function pickClipsDir() {
    const dir = await pickFolder();
    if (typeof dir === "string") setClips({ dir });
  }

  function toggle(field: Toggle, label: string) {
    return (
      <label className="toggle">
        <span>{label}</span>
        <input
          type="checkbox"
          role="switch"
          className="switch"
          disabled={!saved}
          checked={saved?.[field] ?? true}
          onChange={(e) => saved && store({ ...saved, [field]: e.target.checked })}
        />
      </label>
    );
  }

  return (
    <section className="settings">
      <h1>{t("Settings")}</h1>

      <section className="set-card">
        <h2 className="field-label" id="appearance">{t("Appearance")}</h2>
        <div className="themes" role="radiogroup" aria-labelledby="appearance">
          {THEMES.map((t) => (
            <label key={t.id} className="theme-opt">
              <input
                type="radio"
                name="theme"
                value={t.id}
                disabled={!saved}
                checked={toTheme(saved?.theme) === t.id}
                onChange={() => pickTheme(t.id)}
              />
              <span className="theme-swatch" data-theme={t.id} aria-hidden>
                <i />
                <b />
              </span>
              <span className="theme-name">{t.name}</span>
            </label>
          ))}
        </div>
      </section>

      <section className="set-card">
        <label className="toggle">
          <span>{t("Language")}</span>
          <select className="input" aria-label="Language" value={LANG} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="en">English</option>
            <option value="tr">Türkçe</option>
          </select>
        </label>
      </section>

      <section className="set-card">
        <h2 className="field-label">{t("While playing")}</h2>
        {toggle("hide_on_launch", t("Hide Sovereign Client when a game starts"))}
        {toggle("restore_on_exit", t("Reopen Sovereign Client when the game closes"))}
        {toggle("discord_rpc", t("Show the game on Discord"))}
      </section>

      <section className="set-card">
        <h2 className="field-label">{t("Clips")}</h2>
        <label className="toggle">
          <span>{fetching !== null ? t("Downloading ffmpeg… {pct}%", { pct: Math.round(fetching * 100) }) : t("Record clips while playing")}</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            disabled={!saved || fetching !== null}
            checked={saved?.clips.enabled ?? false}
            onChange={(e) => enableClips(e.target.checked)}
          />
        </label>
        <label className="toggle">
          <span>{t("Record")}</span>
          <select
            className="input"
            disabled={!saved}
            value={saved?.clips.source ?? "games"}
            onChange={(e) => (e.target.value === "app" && !saved?.clips.app ? pickClipApp() : setClips({ source: e.target.value as ClipSettings["source"] }))}
          >
            <option value="games">{t("Games launched here")}</option>
            <option value="screen">{t("Whole screen, always")}</option>
            <option value="app">{saved?.clips.app ? t("Only {app}", { app: saved.clips.app.split(/[\\/]/).pop() ?? "" }) : t("One app…")}</option>
          </select>
          {saved?.clips.source === "app" && <button className="btn" onClick={pickClipApp}>{t("Change")}</button>}
        </label>
        <div className="toggle clip-keys">
          <span>{t("Clip keys")}</span>
          <ul>
            {clipKeys.map((k, i) => (
              <li key={i}>
                <button
                  className="btn hotkey"
                  aria-label={`${t("Clip key")}: ${k.hotkey}`}
                  onClick={() => setBinding(i)}
                  onKeyDown={binding === i ? (e) => bindKey(i, e) : undefined}
                  onBlur={() => setBinding(null)}
                >
                  {binding === i ? t("Press a key…") : k.hotkey}
                </button>
                <select
                  className="input"
                  aria-label={t("Length for {key}", { key: k.hotkey })}
                  value={k.seconds}
                  onChange={(e) => setKeys(clipKeys.map((o, j) => (j === i ? { ...o, seconds: Number(e.target.value) } : o)))}
                >
                  {[...new Set([...LENGTHS, k.seconds])].sort((a, b) => a - b).map((s) => (
                    <option key={s} value={s}>{lengthLabel(s, saved?.clips.quality ?? "medium")}</option>
                  ))}
                </select>
                <button
                  className="btn"
                  aria-label={t("Remove {key}", { key: k.hotkey })}
                  disabled={clipKeys.length < 2}
                  onClick={() => setKeys(clipKeys.filter((_, j) => j !== i))}
                >
                  ✕
                </button>
              </li>
            ))}
            {clipKeys.length < SPARE_KEYS.length && (
              <li>
                <button className="btn" disabled={!saved} onClick={addKey}>{t("Add key")}</button>
              </li>
            )}
          </ul>
        </div>
        <label className="toggle">
          <span>{voiceFetch !== null ? t("Downloading voice recognition… {pct}%", { pct: Math.round(voiceFetch * 100) }) : t("Save clips by voice")}</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            disabled={!saved || voiceFetch !== null}
            checked={saved?.clips.voice ?? false}
            onChange={(e) => enableVoice(e.target.checked)}
          />
        </label>
        {saved?.clips.voice && (
          <div className="toggle clip-keys">
            <span>{t("Phrases (English)")}</span>
            <ul>
              {phrases.map((p, i) => (
                <li key={`${i}-${p.phrase}`}>
                  <input
                    className="input clip-phrase"
                    defaultValue={p.phrase}
                    aria-label={t("Phrase {n}", { n: i + 1 })}
                    placeholder="clip that"
                    onBlur={(e) => {
                      const v = e.target.value.trim();
                      if (!v) return void (e.target.value = p.phrase);
                      if (v !== p.phrase) setPhrases(phrases.map((o, j) => (j === i ? { ...o, phrase: v } : o)));
                    }}
                    onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                  />
                  <select
                    className="input"
                    aria-label={t("Length for phrase {n}", { n: i + 1 })}
                    value={p.seconds}
                    onChange={(e) => setPhrases(phrases.map((o, j) => (j === i ? { ...o, seconds: Number(e.target.value) } : o)))}
                  >
                    {[...new Set([...LENGTHS, p.seconds])].sort((a, b) => a - b).map((s) => (
                      <option key={s} value={s}>{lengthLabel(s, saved?.clips.quality ?? "medium")}</option>
                    ))}
                  </select>
                  <button
                    className="btn"
                    aria-label={t("Remove phrase {n}", { n: i + 1 })}
                    disabled={phrases.length < 2}
                    onClick={() => setPhrases(phrases.filter((_, j) => j !== i))}
                  >
                    ✕
                  </button>
                </li>
              ))}
              <li>
                <button className="btn" onClick={() => setPhrases([...phrases, { phrase: "save the last five", seconds: 300 }])}>{t("Add phrase")}</button>
              </li>
            </ul>
          </div>
        )}
        <label className="toggle">
          <span>{t("Record my microphone")}</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            disabled={!saved}
            checked={saved?.clips.mic ?? false}
            onChange={(e) => setClips({ mic: e.target.checked })}
          />
        </label>
        <label className="toggle">
          <span>{t("Sound when a clip is saved")}</span>
          <input
            type="checkbox"
            role="switch"
            className="switch"
            disabled={!saved}
            checked={saved?.clips.sound ?? true}
            onChange={(e) => setClips({ sound: e.target.checked })}
          />
        </label>
        {saved?.clips.sound && (
          <label className="toggle">
            <span>{t("Sound volume")}</span>
            <input
              type="range"
              className="clip-volume"
              min={0}
              max={100}
              value={volume ?? saved.clips.volume}
              onChange={(e) => setVolume(Number(e.target.value))}
              onPointerUp={commitVolume}
              onKeyUp={commitVolume}
            />
          </label>
        )}
        <label className="toggle">
          <span>{t("Quality")}</span>
          <select className="input" disabled={!saved} value={saved?.clips.quality ?? "medium"} onChange={(e) => setClips({ quality: e.target.value as ClipSettings["quality"] })}>
            <option value="low">{t("Low")}</option>
            <option value="medium">{t("Medium")}</option>
            <option value="high">{t("High")}</option>
          </select>
        </label>
        <div className="toggle">
          <span>{t("Clips folder")}</span>
          <span className="clips-dir" title={clipsDir}>{clipsDir}</span>
          <button className="btn" disabled={!saved} onClick={pickClipsDir}>{t("Change")}</button>
        </div>
      </section>

      <section className="set-card">
        <h2 className="field-label">{t("Startup")}</h2>
        {toggle("start_with_windows", t("Start with Windows"))}
        {toggle("close_to_tray", t("Keep running in the tray when closed"))}
      </section>

      <section className="set-card">
        <h2 className="field-label">{t("Updates")}</h2>
        {update && <p className="field-help">{t("Version {v}", { v: update.current })}</p>}
        {toggle("auto_update", t("Check automatically"))}
        <div className="field-row">
          <button className="btn" onClick={() => updateCheck().catch((e) => notify(String(e)))} disabled={checking}>
            {t("Check now")}
          </button>
          <span className="update-result" role="status">{statusText(update)}</span>
        </div>
      </section>

      <section className="set-card">
        <h2 className="field-label">{t("Library")}</h2>
        <div className="field-row">
          <button className="btn" onClick={onAddGame}>{t("Add game (.exe)")}</button>
          <button className="btn" onClick={onRescan} disabled={scanning}>
            {scanning ? t("Scanning…") : t("Rescan")}
          </button>
        </div>
        {hidden.length > 0 && (
          <>
            <h3 className="field-label">{t("Hidden games")}</h3>
            <ul className="hidden-games">
              {hidden.map((g) => (
                <li key={g.id}>
                  <span>{g.name}</span>
                  <button className="btn" onClick={() => unhideGame(g.id).then(setHidden).catch((e) => notify(String(e)))}>
                    {t("Show")}
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </section>
      <section className="set-card">
        <h2 className="field-label">{t("About")}</h2>
        <div className="field-row">
          <button className="btn" onClick={() => openDoc("terms").catch((e) => notify(String(e)))}>{t("Terms")}</button>
          <button className="btn" onClick={() => openDoc("privacy").catch((e) => notify(String(e)))}>{t("Privacy")}</button>
          <button className="btn" onClick={() => openLogs().catch((e) => notify(String(e)))}>{t("Open log folder")}</button>
        </div>
      </section>
    </section>
  );
}
