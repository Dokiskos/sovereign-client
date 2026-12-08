import "@fontsource/krona-one/latin-400.css";
import "@fontsource/krona-one/latin-ext-400.css";
import "./style.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import logo from "./assets/doki-logo.svg?raw";

type Info = { version: string; size_mb: number; default_dir: string; mode: "install" | "uninstall" | "update"; installed_dir: string | null; relaunch: boolean };
type Progress = { step: "copying" | "shortcuts" | "registering" | "done"; percent: number };

const STEPS: Record<Progress["step"], string> = {
  copying: "Copying files",
  shortcuts: "Creating shortcuts",
  registering: "Registering",
  done: "Done",
};

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

export async function start(root: HTMLElement) {
  root.innerHTML = `
    <div class="win">
      <div class="glow"></div>
      <div class="drag" data-tauri-drag-region></div>
      <button class="x" aria-label="Close">✕</button>
      <div class="logo">${logo}</div>
      <h1 class="title"><b>SOVEREIGN</b> CLIENT</h1>
      <p class="sub"></p>
      <p class="ok" hidden>✓ Ready</p>
      <div class="bottom"></div>
    </div>`;
  const q = <T extends HTMLElement>(s: string) => root.querySelector<T>(s)!;
  const sub = q(".sub"), ok = q(".ok"), bottom = q(".bottom"), x = q<HTMLButtonElement>(".x");
  x.onclick = () => invoke("close");

  let info: Info;
  try {
    info = await invoke<Info>("setup_info");
  } catch (e) {
    sub.textContent = String(e);
    sub.classList.add("err");
    return;
  }
  let dir = info.installed_dir ?? info.default_dir;
  let desktop = true;
  let busy = false;
  let started = 0;

  const screen = (text: string, html: string, okShown = false) => {
    sub.textContent = text;
    sub.classList.remove("err");
    ok.hidden = !okShown;
    bottom.innerHTML = html;
    bottom.classList.remove("in");
    void bottom.offsetWidth; // restart the fade on each screen
    bottom.classList.add("in");
    x.disabled = busy;
  };
  const on = (sel: string, fn: () => void) => (q(sel).onclick = fn);

  const failed = (message: string, retry: () => void) => {
    busy = false;
    screen(message, `<button class="btn" id="retry">Try again</button>`);
    sub.classList.add("err");
    on("#retry", retry);
  };

  const opening = () => {
    screen(
      `Version ${info.version} · ${Math.round(info.size_mb)} MB`,
      `<label class="check"><input type="checkbox" id="desktop" ${desktop ? "checked" : ""}>Add a desktop shortcut</label>
       <button class="btn" id="go">INSTALL</button>
       <div class="link">Location: <button class="path" id="pick" title="${esc(dir)}">${esc(dir)}</button></div>`,
    );
    q<HTMLInputElement>("#desktop").onchange = (e) => (desktop = (e.target as HTMLInputElement).checked);
    on("#go", install);
    on("#pick", async () => {
      const picked = await invoke<string | null>("pick_dir");
      if (picked) {
        dir = picked;
        opening();
      }
    });
  };

  const progress = ({ step, percent }: Progress) => {
    const bar = root.querySelector<HTMLElement>(".bar i");
    if (!bar) return;
    if (step === "done") {
      // A fast install would flash past: give the bar ~1.2 s in total to fill, unless motion is reduced.
      const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
      const glide = reduce ? 0 : Math.max(400, 1200 - (performance.now() - started));
      bar.style.transitionDuration = `${glide}ms`;
      setTimeout(done, glide + 150);
    }
    bar.style.width = `${percent}%`;
    bar.parentElement!.setAttribute("aria-valuenow", String(percent));
    q("#step").textContent = STEPS[step];
    q("#pct").textContent = `${percent}%`;
  };

  const working = (text: string) => {
    busy = true;
    started = performance.now();
    screen(
      text,
      `<div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0"><i style="width:0%"></i></div>
       <div class="prog"><span id="step">${STEPS.copying}</span><span id="pct">0%</span></div>`,
    );
  };

  const install = () => {
    working("Installing…");
    invoke("run_install", { args: { dir, desktop } }).catch((e) => failed(String(e), install));
  };

  // Started by Doki: no questions; the backend waits for the old Doki to quit.
  const update = () => {
    working(`Updating to ${info.version}…`);
    // false: not newer than what is installed, so nothing was done.
    invoke<boolean>("run_update")
      .then((ran) => ran || done())
      .catch((e) => failed(String(e), update));
  };

  const done = () => {
    busy = false;
    if (info.mode === "update") {
      screen("Update complete", "", true);
      // After "Later" the user had quit Doki: just close.
      invoke(info.relaunch ? "launch_installed" : "close").catch((e) => failed(String(e), done));
      return;
    }
    screen("Installation complete", `<button class="btn" id="launch">LAUNCH</button>`, true);
    on("#launch", () => invoke("launch_installed").catch((e) => failed(String(e), done)));
  };

  const uninstall = () => {
    screen(
      "Uninstall Sovereign Client?",
      `<label class="check"><input type="checkbox" id="wipe">Also delete my settings and cache</label>
       <button class="btn" id="go">UNINSTALL</button>`,
    );
    on("#go", async () => {
      const wipe = q<HTMLInputElement>("#wipe").checked;
      busy = true;
      x.disabled = true;
      q<HTMLButtonElement>("#go").disabled = true;
      try {
        const warning = await invoke<string | null>("run_uninstall", { args: { delete_user_data: wipe } });
        busy = false;
        screen(warning ? `Uninstalled. ${warning}` : "Uninstalled", `<button class="btn" id="close">CLOSE</button>`);
        on("#close", () => invoke("close"));
      } catch (e) {
        failed(String(e), uninstall);
      }
    });
  };

  await listen<Progress>("setup-progress", (e) => progress(e.payload));
  await listen<string>("setup-error", (e) => failed(e.payload, info.mode === "update" ? update : install));

  if (info.mode === "uninstall") uninstall();
  else if (info.mode === "update") update();
  else opening();
}

if (import.meta.env.MODE !== "test") start(document.getElementById("app")!);
