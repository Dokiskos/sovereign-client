import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ask, open } from "@tauri-apps/plugin-dialog";

export type Source =
  | "steam" | "epic" | "gog" | "riot" | "minecraft" | "roblox" | "ubisoft" | "ea" | "battlenet" | "xbox" | "manual";

export interface Game {
  id: string;
  name: string;
  source: Source;
  install_dir: string;
  launch: { kind: "uri"; uri: string } | { kind: "exe"; path: string; args: string[] };
  /** `accent` is the "#rrggbb" dominant color of the art, computed in the background. */
  art: { hero: string | null; logo: string | null; card: string | null; accent: string | null };
}

/** Payload of the "library-updated" event; `scanning` stays true until the scan's art fill ends. */
export interface LibraryUpdate {
  games: Game[];
  scanning: boolean;
}

export interface Settings {
  sgdb_api_key: string | null;
  hide_on_launch: boolean;
  restore_on_exit: boolean;
  /** "aurora" | "sunset" | "sakura"; anything else shows as imperial. */
  theme: string;
  auto_update: boolean;
  discord_rpc: boolean;
  start_with_windows: boolean;
  close_to_tray: boolean;
  clips: ClipSettings;
}

export interface ClipKey {
  /** e.g. "F8" or "Alt+F10" */
  hotkey: string;
  seconds: number;
}

export interface ClipSettings {
  enabled: boolean;
  /** each saves its own length; the buffer keeps the longest */
  keys: ClipKey[];
  quality: "low" | "medium" | "high";
  /** "games": launched from Sovereign; "screen": always; "app": while `app` runs */
  source: "games" | "screen" | "app";
  app: string | null;
  /** null: Videos\Sovereign Client */
  dir: string | null;
  /** chime when a clip is saved, at volume 0–100 */
  sound: boolean;
  volume: number;
  /** listen to the microphone (on this PC only) for `phrases` while recording */
  voice: boolean;
  phrases: { phrase: string; seconds: number }[];
  /** mix the default microphone into the clips' sound */
  mic: boolean;
}

export const SOURCE_LABEL: Record<Source, string> = {
  steam: "Steam",
  epic: "Epic",
  gog: "GOG",
  riot: "Riot",
  minecraft: "Minecraft",
  roblox: "Roblox",
  ubisoft: "Ubisoft",
  ea: "EA",
  battlenet: "Battle.net",
  xbox: "Xbox",
  manual: "Added manually",
};

/** The watched game (if any) and the last launched one; survives the window being recreated. */
export interface GameStatus {
  running: string | null;
  last_played: string | null;
}

/** Payload of "game-ended": `end` is "Exited" or "NeverStarted". */
export interface GameEnded {
  id: string;
  end: string;
}

export interface Profile {
  name: string;
  avatar: string | null;
  source: "steam" | "windows";
}

export const getProfile = () => invoke<Profile>("get_profile");
export const listGames = () => invoke<Game[]>("list_games");
export const rescan = () => invoke<Game[]>("rescan");
export const launchGame = (id: string) => invoke<void>("launch_game", { id });
export const gameStatus = () => invoke<GameStatus>("game_status");
export const openFolder = (id: string) => invoke<void>("open_folder", { id });
export const openLogs = () => invoke<void>("open_logs");
export type Priority = "normal" | "above_normal" | "high";
export interface TuneProfile {
  power_plan: boolean;
  priority: Priority;
  fso_off: boolean;
  ram_saver: boolean;
  gpu_high: boolean;
  windowed_opt: boolean;
  max_refresh: boolean;
  game_dvr_off: boolean;
  mouse_accel_off: boolean;
  wifi_power_off: boolean;
  last_exe: string | null;
}
export interface PingResult { samples: number[]; lost: number }
export const pingTest = (host: string) => invoke<PingResult>("ping_test", { host });

export interface WorldBackup { file: string; time: number; size: number }
export interface World { folder: string; last_played: number | null; size: number; backups: WorldBackup[] }
export const mcWorlds = (id: string) => invoke<World[]>("mc_worlds", { id });
export const mcWorldBackup = (id: string, folder: string) => invoke<void>("mc_world_backup", { id, folder });
export const mcWorldRestore = (id: string, folder: string, file: string) => invoke<void>("mc_world_restore", { id, folder, file });

export interface ServerSettings {
  level: string;
  difficulty: string;
  gamemode: string;
  pvp: boolean;
  motd: string;
  max_players: number;
  view_distance: number;
  simulation_distance: number;
  hardcore: boolean;
  allow_flight: boolean;
  whitelist: boolean;
  spawn_protection: number;
  allow_nether: boolean;
  command_blocks: boolean;
  seed: string;
  cracked: boolean;
}
export interface ServerView { running: boolean; starting: boolean; address: string | null; address_error?: string | null; log: string[]; eula: boolean; busy: boolean; settings: ServerSettings; total_mb: number; playit: boolean; voice: boolean; dpi_tool?: string | null }
/** Opens playit.gg to approve this PC and waits for it (up to 10 minutes). */
export const playitLink = () => invoke<void>("playit_link");
export const mcServerStatus = (id: string) => invoke<ServerView>("mc_server_status", { id });
export const mcServerStart = (id: string, accept: boolean, settings: ServerSettings, world: string | null, ramMb: number | null, voice: boolean) =>
  invoke<void>("mc_server_start", { id, accept, settings, world, ramMb, voice });
export const mcServerCommand = (id: string, line: string) => invoke<void>("mc_server_command", { id, line });
export type ServerKind = "vanilla" | "fabric" | "forge" | "neo_forge" | "paper";
export type ServerContent = "mod" | "plugin" | "datapack";
export interface ServerMeta { id: string; name: string; mc: string; kind: ServerKind; created: number }
export const mcServers = () => invoke<ServerMeta[]>("mc_servers");
export const mcServerVersions = () => invoke<string[]>("mc_server_versions");
export const mcServerCreate = (name: string, mc: string, kind: ServerKind) => invoke<ServerMeta>("mc_server_create", { name, mc, kind });
export const mcServerDelete = (id: string) => invoke<void>("mc_server_delete", { id });
export const mcServerContent = (id: string, content: ServerContent) => invoke<string[]>("mc_server_content", { id, content });
export const mcServerSearch = (id: string, content: ServerContent, query: string, offset: number) =>
  invoke<ModHit[]>("mc_server_search", { id, content, query, offset });
export const mcServerAdd = (id: string, content: ServerContent, projectId: string) => invoke<string[]>("mc_server_add", { id, content, projectId });
export const mcServerAddFile = (id: string, content: ServerContent, path: string) => invoke<string[]>("mc_server_add_file", { id, content, path });
export const mcServerRemoveContent = (id: string, content: ServerContent, name: string) =>
  invoke<string[]>("mc_server_remove_content", { id, content, name });
export const mcServerOpenFolder = (id: string) => invoke<void>("mc_server_open_folder", { id });
export const mcServerNewAddress = (id: string) => invoke<string>("mc_server_new_address", { id });
export const mcServerStop = (id: string) => invoke<void>("mc_server_stop", { id });

/** One Stockfish line: first move (UCI) and score for the side to move. */
export interface EngineLine { mv: string; cp: number | null; mate: number | null }
export const chessEngineReady = () => invoke<boolean>("chess_engine_ready");
export const chessEngineInstall = () => invoke<void>("chess_engine_install");
/** The bot's move from Stockfish (UCI), held to `elo` when given. */
export const chessBestMove = (fen: string, elo: number | null, ms: number) => invoke<string | null>("chess_bestmove", { fen, elo, ms });
export const chessEval = (fen: string, multipv: number, depth: number) => invoke<EngineLine[]>("chess_eval", { fen, multipv, depth });
export const onChessEngineProgress = (f: (p: { done: number; total: number }) => void) =>
  listen<{ done: number; total: number }>("chess-engine-progress", (e) => f(e.payload));
export interface TuneView { profiles: Record<string, TuneProfile>; freeze_list: string[] }
export const tuneGet = () => invoke<TuneView>("tune_get");
export const tuneSetProfile = (id: string, profile: TuneProfile) => invoke<TuneView>("tune_set_profile", { id, profile });
export const tuneSetFreezeList = (list: string[]) => invoke<TuneView>("tune_set_freeze_list", { list });
export const discordStatus = (text: string | null) => invoke<void>("discord_status", { text });
export const openDoc = (doc: "terms" | "privacy" | "minecraft-eula") => invoke<void>("open_doc", { doc });
export interface HiddenGame { id: string; name: string }
export interface PlayStats { seconds: number; last: number }
export interface LibraryMeta {
  play: Record<string, PlayStats>;
  favorites: string[];
  custom_hero: string[];
  custom_logo: string[];
}
export const libraryMeta = () => invoke<LibraryMeta>("library_meta");
export const setFavorite = (id: string, on: boolean) => invoke<LibraryMeta>("set_favorite", { id, on });
export const resetArt = (id: string, kind: "hero" | "logo") => invoke<LibraryMeta>("reset_art", { id, kind });
export const hideGame = (id: string) => invoke<void>("hide_game", { id });
export const hiddenGames = () => invoke<HiddenGame[]>("hidden_games");
export const unhideGame = (id: string) => invoke<HiddenGame[]>("unhide_game", { id });
export const addManualGame = (exePath: string) => invoke<Game>("add_manual_game", { exePath });
export const setArtOverride = (id: string, hero: string | null, logo: string | null) =>
  invoke<void>("set_art_override", { id, hero, logo });
export const getSettings = () => invoke<Settings>("get_settings");
export const setSettings = (settings: Settings) => invoke<void>("set_settings", { settings });

/** The updater's state; also the payload of "update-status". */
export interface UpdateStatus {
  current: string;
  state: "idle" | "checking" | "uptodate" | "downloading" | "ready" | "error";
  version: string | null;
  message: string | null;
  /** The user chose "Later" for this version (remembered for the session). */
  dismissed: boolean;
}
export const updateStatus = () => invoke<UpdateStatus>("update_status");
/** Starts a check; the outcome arrives through onUpdateStatus. */
export const updateCheck = () => invoke<void>("update_check");
/** Runs the downloaded setup and quits Doki. */
export const updateApply = () => invoke<void>("update_apply");
/** Hides the banner for `version` for this session; it installs when Doki quits. */
export const updateLater = (version: string) => invoke<void>("update_later", { version });
export const onUpdateStatus = (cb: (s: UpdateStatus) => void) => listen<UpdateStatus>("update-status", (e) => cb(e.payload));

// ---------- Clips ----------

export interface ClipFile { path: string; name: string; size: number; modified: number }
export const clipsReady = () => invoke<boolean>("clips_ready");
export const clipsInstall = () => invoke<void>("clips_install");
export const onClipsProgress = (f: (p: { done: number; total: number }) => void) =>
  listen<{ done: number; total: number }>("clips-progress", (e) => f(e.payload));
export const clipsTestSound = (volume: number) => invoke<void>("clips_test_sound", { volume });
export const voiceReady = () => invoke<boolean>("voice_ready");
export const voiceInstall = () => invoke<void>("voice_install");
export const voiceListening = () => invoke<boolean>("voice_listening");
export const onVoiceProgress = (f: (p: { done: number; total: number }) => void) =>
  listen<{ done: number; total: number }>("voice-progress", (e) => f(e.payload));
export const onVoiceMic = (f: (on: boolean) => void) => listen<boolean>("clip-mic", (e) => f(e.payload));
export const clipsList = () => invoke<ClipFile[]>("clips_list");
export const clipsFolder = () => invoke<string>("clips_folder");
export const clipsOpenFolder = (path: string | null) => invoke<void>("clips_open_folder", { path });
export const clipRename = (path: string, name: string) => invoke<string>("clip_rename", { path, name });
export const clipDelete = (path: string) => invoke<void>("clip_delete", { path });
/** The saved clip's path. */
export const onClipSaved = (f: (path: string) => void) => listen<string>("clip-saved", (e) => f(e.payload));
export const onClipError = (f: (msg: string) => void) => listen<string>("clip-error", (e) => f(e.payload));
export const clipSrc = (path: string) => convertFileSrc(path);

export const artSrc = (path: string | null) => (path ? convertFileSrc(path) : null);

/** Opens a single-file picker; resolves to null when the user cancels. */
export const pickFile = (name: string, extensions: string[]) =>
  open({ multiple: false, directory: false, filters: [{ name, extensions }] });
export const pickExe = () => pickFile("Application", ["exe"]);
export const pickImage = () => pickFile("Image", ["png", "jpg", "jpeg", "webp"]);

export const pickFolder = () => open({ multiple: false, directory: true });

/** Native yes/no dialog. */
export const confirmDialog = (text: string) => ask(text, { title: "Sovereign Client", kind: "warning" });

// ---------- Minecraft ----------

export type ProfileKind = "doki_client" | "custom" | "rust";
export type PackOrigin = "modrinth" | "curseforge";
export type Loader = "vanilla" | "fabric" | "forge" | "neo_forge";

export const LOADER_LABEL: Record<Loader, string> = { vanilla: "Vanilla", fabric: "Fabric", forge: "Forge", neo_forge: "NeoForge" };

export interface McProfileView {
  id: string;
  name: string;
  kind: ProfileKind;
  from_modpack: string | null;
  pack_origin: PackOrigin | null;
  mc_version: string;
  loader: Loader;
  loader_version: string | null;
  created: number;
  /** unix seconds */
  last_played: number | null;
  art: string | null;
  ram_mb: number | null;
  jvm_args: string | null;
  resolution: [number, number] | null;
  launcher_version_id: string | null;
  /** local path: pass through artSrc */
  art_src: string | null;
  mod_count: number;
  installing: boolean;
  error: string | null;
}
export interface McVersionView { mc: string; available: boolean }
export interface OptionalView { project_id: string; title: string; desc_tr: string; license_note_tr: string }
export interface ModHit {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  icon_url: string | null;
  downloads: number;
  author: string;
  featured_gallery: string | null;
}
/** Modrinth project types the profile browser offers. */
export type ContentKind = "mod" | "resourcepack" | "shader";
export interface PackEntry { project_id: string; kind: "resourcepack" | "shader"; title: string; file_name: string }
export interface ModEntry { project_id: string; version_id: string; file_name: string; sha512: string; enabled: boolean; bundled: boolean }
export interface CreateReq {
  name: string;
  kind: ProfileKind;
  source: "doki" | "scratch" | "mrpack" | "modrinth_pack" | "curseforge";
  mc?: string;
  loader?: Loader;
  loader_version?: string;
  mrpack_path?: string;
  pack_project_id?: string;
  /** folder of a CurseForge app instance, from mcCfInstances */
  cf_instance?: string;
  optional_mods?: string[];
}
/** Absent field = unchanged, null = cleared. */
export interface McSettingsPatch { name?: string; ram_mb?: number | null; jvm_args?: string | null; resolution?: [number, number] | null; art?: string | null }
export interface McCrashed { id: string; description: string; suspects: string[] }
export interface McProgress { id: string; step: "loader" | "mods" | "done" | "error"; percent: number; message?: string }

/** Modrinth search page size (backend `limit`). */
export const MC_PAGE = 20;

export const mcProfiles = () => invoke<McProfileView[]>("mc_profiles");
export const mcVersions = (kind: ProfileKind) => invoke<McVersionView[]>("mc_versions", { kind });
export const mcLoaderVersions = (mc: string, loader: Loader) => invoke<string[]>("mc_loader_versions", { mc, loader });
export const mcOptionalMods = (mc: string) => invoke<OptionalView[]>("mc_optional_mods", { mc });
export const mcSearchPacks = (query: string, offset: number) => invoke<ModHit[]>("mc_search_packs", { query, offset });
export interface CfInstance { name: string; dir: string; mc: string; loader: Loader; loader_version: string | null; mods: number; thumb: string | null }
export const mcCfInstances = () => invoke<CfInstance[]>("mc_cf_instances");
export const mcCreate = (req: CreateReq) => invoke<McProfileView>("mc_create", { req });
export const mcRetry = (id: string) => invoke<void>("mc_retry", { id });
export const mcDelete = (id: string) => invoke<void>("mc_delete", { id });
export const mcUpdate = (id: string, patch: McSettingsPatch) => invoke<McProfileView>("mc_update", { id, patch });
export const mcSearchMods = (id: string, kind: ContentKind, query: string, offset: number) =>
  invoke<ModHit[]>("mc_search_mods", { id, kind, query, offset });
export const mcListPacks = (id: string) => invoke<PackEntry[]>("mc_list_packs", { id });
export const mcAddPack = (id: string, kind: ContentKind, projectId: string, title: string) =>
  invoke<PackEntry[]>("mc_add_pack", { id, kind, projectId, title });
export const mcRemovePack = (id: string, projectId: string) => invoke<PackEntry[]>("mc_remove_pack", { id, projectId });
export const mcAddMod = (id: string, projectId: string) => invoke<ModEntry[]>("mc_add_mod", { id, projectId });
export const mcToggleMod = (id: string, projectId: string, on: boolean) => invoke<ModEntry[]>("mc_toggle_mod", { id, projectId, on });
export const mcRemoveMod = (id: string, projectId: string) => invoke<ModEntry[]>("mc_remove_mod", { id, projectId });
export const mcUndo = (id: string) => invoke<ModEntry[]>("mc_undo", { id });
export const mcListMods = (id: string) => invoke<ModEntry[]>("mc_list_mods", { id });
export const mcOpenFolder = (id: string) => invoke<void>("mc_open_folder", { id });
export const mcLaunch = (id: string) => invoke<void>("mc_launch", { id });
/** mc_launch's error when the official launcher is not installed. */
export const LAUNCHER_MISSING = "launcher_missing";
export const mcInstallLauncher = () => invoke<void>("mc_install_launcher");
export const mcTakeCrash = () => invoke<McCrashed | null>("mc_take_crash");
