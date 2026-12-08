import { useEffect, useRef, useState } from "react";
import { confirmDialog, mcServerCommand, mcServerNewAddress, mcServerStart, mcServerStatus, mcServerStop, mcWorlds, openDoc, playitLink, type ServerSettings, type ServerView } from "../../api";
import type { Notify } from "../Toast";
import { t } from "../../i18n";

const DIFFICULTY: Record<string, string> = { peaceful: "Peaceful", easy: "Easy", normal: "Normal", hard: "Hard" };
const GAMEMODE: Record<string, string> = { survival: "Survival", creative: "Creative", adventure: "Adventure" };

type NumKey = "max_players" | "view_distance" | "simulation_distance" | "spawn_protection";
type FlagKey = "hardcore" | "allow_flight" | "whitelist" | "allow_nether" | "command_blocks" | "cracked";
const NUMBERS: [NumKey, string, number, number][] = [
  ["max_players", "Max players", 1, 200],
  ["view_distance", "View distance", 2, 32],
  ["simulation_distance", "Simulation distance", 2, 32],
  ["spawn_protection", "Spawn protection", 0, 64],
];
const SWITCHES: [FlagKey, string][] = [
  ["whitelist", "Whitelist only"],
  ["hardcore", "Hardcore"],
  ["allow_flight", "Allow flight"],
  ["allow_nether", "Nether"],
  ["command_blocks", "Command blocks"],
  ["cracked", "Players without an account (adds a login plugin)"],
];

interface Props {
  /** a profile's id, or a server of its own ("srv…") */
  id: string;
  /** this server can run (profiles: Fabric and vanilla only) */
  /** a profile whose single-player worlds can be played on the server */
  worldsOf?: string;
  notify: Notify;
}

/** Runs a server on this PC (a profile's, or one of its own); friends join with the address. */
export function ServerPanel({ id, worldsOf, notify }: Props) {
  const [v, setV] = useState<ServerView | null>(null);
  const [accept, setAccept] = useState(false);
  const [cmd, setCmd] = useState("");
  const [busy, setBusy] = useState(false);
  const [form, setForm] = useState<ServerSettings | null>(null);
  const [worlds, setWorlds] = useState<string[]>([]);
  // Simple Voice Chat: the server's own choice until the player flips it.
  const [voicePick, setVoice] = useState<boolean | null>(null);
  const voice = voicePick ?? !!v?.voice;
  // The server's RAM limit, remembered per profile on this PC; null = automatic.
  const ramKey = `sovereign-server-ram:${id}`;
  const [ram, setRamState] = useState<number | null>(() => Number(localStorage.getItem(ramKey)) || null);
  const setRam = (mb: number | null) => {
    setRamState(mb);
    try {
      if (mb) localStorage.setItem(ramKey, String(mb));
      else localStorage.removeItem(ramKey);
    } catch {
      // storage blocked: the choice lasts until the panel closes
    }
  };
  const logRef = useRef<HTMLPreElement>(null);

  // The server keeps no event stream to the page: it is read once a second while the panel is open.
  useEffect(() => {
    let live = true;
    const read = () => mcServerStatus(id).then((s) => live && setV(s)).catch(() => {});
    read();
    const timer = setInterval(read, 1000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [id]);

  // The form starts from the server's saved settings; the player's worlds can be played on it.
  useEffect(() => {
    if (v && !form) setForm(v.settings);
  }, [v, form]);
  useEffect(() => {
    if (worldsOf) mcWorlds(worldsOf).then((w) => setWorlds(w.map((x) => x.folder))).catch(() => {});
  }, [worldsOf]);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [v?.log.length]);

  async function act(f: () => Promise<void>) {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      notify(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function newAddress() {
    if (!(await confirmDialog(t("Get a new address? The current one stops working, so friends will need the new one.")))) return;
    await act(async () => {
      const a = await mcServerNewAddress(id);
      notify(t("New address: {a}", { a }), "info");
    });
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      notify(t("Address copied"), "info");
    } catch {
      notify(t("Could not copy"));
    }
  }

  const on = !!v?.running;
  const starting = !!v?.starting || busy;

  return (
    <div className="mc-panel-body mc-server">
      <div className="mc-server-head">
        <span className={`mc-server-dot${on ? " on" : starting ? " wait" : ""}`} aria-hidden />
        <b>{on ? t("Server running") : starting ? t("Starting…") : t("Server stopped")}</b>
      </div>

      {on && (
        <div className="mc-server-address">
          {v?.address ? (
            <>
              <code>{v.address}</code>
              <button className="btn" onClick={() => copy(v.address!)}>{t("Copy")}</button>
              <button className="btn" disabled={busy} onClick={newAddress}>{t("New address")}</button>
            </>
          ) : (
            <span className={v?.address_error ? "mc-error" : "mc-modal-sub"}>{v?.address_error ? t(v.address_error) : t("Getting the address…")}</span>
          )}
        </div>
      )}
      {on && v?.dpi_tool && <p className="mc-error">{t("{tool} is on: nobody else can join while it runs. Close it while you host.", { tool: v.dpi_tool })}</p>}
      {on && (
        // The host joins locally: through the public address the game would go out to playit and back.
        <div className="mc-server-address mc-server-local">
          <span>{t("From this PC")}</span>
          <code>localhost</code>
          <button className="btn" onClick={() => copy("localhost")}>{t("Copy")}</button>
        </div>
      )}

      {!on && form && (
        <div className="mc-server-form">
          <label className="toggle">
            <span>{t("World")}</span>
            <select className="input" value={form.level} onChange={(e) => setForm({ ...form, level: e.target.value })}>
              <option value="world">{t("Server world")}</option>
              {[...new Set([...worlds, form.level])]
                .filter((w) => w !== "world")
                .map((w) => (
                  <option key={w} value={w}>{w}</option>
                ))}
            </select>
          </label>
          <label className="toggle">
            <span>{t("Difficulty")}</span>
            <select className="input" value={form.difficulty} onChange={(e) => setForm({ ...form, difficulty: e.target.value })}>
              {["peaceful", "easy", "normal", "hard"].map((d) => (
                <option key={d} value={d}>{t(DIFFICULTY[d])}</option>
              ))}
            </select>
          </label>
          <label className="toggle">
            <span>{t("Game mode")}</span>
            <select className="input" value={form.gamemode} onChange={(e) => setForm({ ...form, gamemode: e.target.value })}>
              {["survival", "creative", "adventure"].map((m) => (
                <option key={m} value={m}>{t(GAMEMODE[m])}</option>
              ))}
            </select>
          </label>
          <label className="toggle">
            <span>PvP</span>
            <input type="checkbox" role="switch" className="switch" checked={form.pvp} onChange={(e) => setForm({ ...form, pvp: e.target.checked })} />
          </label>
          <details className="mc-field mc-server-more">
            <summary className="field-label">{t("More settings")}</summary>
            <label className="mc-field">
              <span className="field-help">{t("Server description")}</span>
              <input className="input" maxLength={120} value={form.motd} onChange={(e) => setForm({ ...form, motd: e.target.value })} />
            </label>
            {NUMBERS.map(([key, label, min, max]) => (
              <label key={key} className="toggle">
                <span>{t(label)}</span>
                <input
                  className="input mc-num"
                  type="number"
                  min={min}
                  max={max}
                  value={form[key]}
                  onChange={(e) => setForm({ ...form, [key]: Math.min(max, Math.max(min, Number(e.target.value) || min)) })}
                />
              </label>
            ))}
            {SWITCHES.map(([key, label]) => (
              <label key={key} className="toggle">
                <span>{t(label)}</span>
                <input type="checkbox" role="switch" className="switch" checked={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.checked })} />
              </label>
            ))}
            <label className="mc-field">
              <span className="field-help">{t("Seed (new worlds)")}</span>
              <input className="input" maxLength={64} value={form.seed} onChange={(e) => setForm({ ...form, seed: e.target.value })} />
            </label>
          </details>
          <label className="toggle">
            <span>{t("Voice chat")}</span>
            <input type="checkbox" role="switch" className="switch" checked={voice} onChange={(e) => setVoice(e.target.checked)} />
          </label>
          <label className="toggle">
            <span>{t("RAM: automatic")}</span>
            <input type="checkbox" role="switch" className="switch" checked={ram === null} onChange={(e) => setRam(e.target.checked ? null : 4096)} />
          </label>
          {ram !== null && v && (
            <label className="mc-ram">
              <input
                type="range"
                min={1024}
                max={Math.max(1024, Math.floor((v.total_mb - 2048) / 512) * 512)}
                step={512}
                value={ram}
                aria-label={t("Server RAM")}
                onChange={(e) => setRam(Number(e.target.value))}
              />
              <span>{(ram / 1024).toFixed(1)} GB</span>
            </label>
          )}
        </div>
      )}

      {!on && v && !v.eula && (
        <label className="mc-eula">
          <input type="checkbox" checked={accept} onChange={(e) => setAccept(e.target.checked)} />
          <span>
            {t("I accept the")}{" "}
            <button className="link" type="button" onClick={() => openDoc("minecraft-eula")}>
              {t("Minecraft EULA")}
            </button>
          </span>
        </label>
      )}

      <div className="field-row">
        {v && !v.playit && !on ? (
          <button className="btn-primary" disabled={busy} onClick={() => act(() => playitLink())}>
            {busy ? t("Waiting for approval…") : t("Link playit.gg")}
          </button>
        ) : on ? (
          <button className="btn" disabled={busy} onClick={() => act(() => mcServerStop(id))}>{t("Stop server")}</button>
        ) : (
          <button
            className="btn-primary"
            disabled={starting || !v || v.busy || (!v.eula && !accept)}
            onClick={() => form && act(() => mcServerStart(id, accept, form, worlds.includes(form.level) ? form.level : null, ram, voice))}
          >
            {t("Start server")}
          </button>
        )}
      </div>
      {v?.busy && <p className="mc-modal-sub">{t("Another profile's server is running")}</p>}

      {!!v?.log.length && (
        <pre className="mc-console" ref={logRef} aria-label={t("Server console")}>
          {v.log.join("\n")}
        </pre>
      )}
      {on && (
        <form
          className="field-row"
          onSubmit={(e) => {
            e.preventDefault();
            const line = cmd.trim();
            if (line) act(() => mcServerCommand(id, line)).then(() => setCmd(""));
          }}
        >
          <input className="input" aria-label={t("Server command")} placeholder="say hi" value={cmd} onChange={(e) => setCmd(e.target.value)} spellCheck={false} />
          <button className="btn" type="submit" disabled={!cmd.trim()}>{t("Send")}</button>
        </form>
      )}
    </div>
  );
}
