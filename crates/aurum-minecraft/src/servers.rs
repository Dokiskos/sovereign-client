//! Servers of their own (not tied to a profile), in `<root>/servers/<id>`: a Vanilla, Fabric,
//! Forge, NeoForge (mods) or Paper (plugins) server of any Minecraft version, with datapacks for its world.
//! The run itself (EULA, settings, playit, console) is shared with profile servers.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::modrinth::Modrinth;
use crate::mojang::Mojang;
use crate::server::{http, latest_installer, read_settings, server_jar_url};
use crate::{Loader, LoaderMeta, McError};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServerKind {
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
    Paper,
}

impl ServerKind {
    /// The mod loader its mods are for (Paper and Vanilla take none).
    pub fn loader(self) -> Loader {
        match self {
            ServerKind::Fabric => Loader::Fabric,
            ServerKind::Forge => Loader::Forge,
            ServerKind::NeoForge => Loader::NeoForge,
            ServerKind::Vanilla | ServerKind::Paper => Loader::Vanilla,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ServerMeta {
    pub id: String,
    pub name: String,
    pub mc: String,
    pub kind: ServerKind,
    /// unix seconds
    pub created: i64,
}

/// What can be added to a server, and where it goes.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    Mod,
    Plugin,
    Datapack,
}

impl Content {
    /// The Modrinth project type.
    pub fn project_type(self) -> &'static str {
        match self {
            Content::Mod => "mod",
            Content::Plugin => "plugin",
            Content::Datapack => "datapack",
        }
    }

    fn ext(self) -> &'static str {
        if self == Content::Datapack {
            ".zip"
        } else {
            ".jar"
        }
    }

    /// Whether this kind of server takes it: mods on a mod loader, plugins on Paper, datapacks everywhere.
    pub fn fits(self, kind: ServerKind) -> bool {
        match self {
            Content::Mod => kind.loader() != Loader::Vanilla,
            Content::Plugin => kind == ServerKind::Paper,
            Content::Datapack => true,
        }
    }
}

pub fn servers_root(root: &Path) -> PathBuf {
    root.join("servers")
}

/// A server id: `srv` and lowercase letters/digits only (it is a folder name and an event key).
pub fn valid_id(id: &str) -> bool {
    id.len() > 3 && id.len() <= 40 && id.starts_with("srv") && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

pub fn dir(root: &Path, id: &str) -> PathBuf {
    servers_root(root).join(id)
}

pub fn get(root: &Path, id: &str) -> Option<ServerMeta> {
    if !valid_id(id) {
        return None;
    }
    let bytes = std::fs::read(dir(root, id).join("server.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Every server, newest first.
pub fn list(root: &Path) -> Vec<ServerMeta> {
    let mut v: Vec<ServerMeta> = std::fs::read_dir(servers_root(root))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| get(root, &e.file_name().to_string_lossy()))
        .collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.created));
    v
}

pub fn create(root: &Path, name: &str, mc: &str, kind: ServerKind, now: i64, id_seed: u128) -> Result<ServerMeta, McError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(McError::Invalid("Server name must be 1–64 characters".into()));
    }
    if mc.is_empty() || !mc.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err(McError::Invalid("Invalid Minecraft version".into()));
    }
    let meta = ServerMeta { id: format!("srv{}", crate::new_profile_id(id_seed)), name: name.into(), mc: mc.into(), kind, created: now };
    let d = dir(root, &meta.id);
    std::fs::create_dir_all(&d)?;
    aurum_library::write_atomic(&d.join("server.json"), &serde_json::to_vec_pretty(&meta).unwrap_or_default())?;
    Ok(meta)
}

/// Not deleted: moved to `<root>/trash`, world and all.
pub fn remove(root: &Path, id: &str, now: i64) -> Result<(), McError> {
    if get(root, id).is_none() {
        return Err(McError::NotFound("Server not found".into()));
    }
    let trash = root.join("trash");
    std::fs::create_dir_all(&trash)?;
    std::fs::rename(dir(root, id), trash.join(format!("{id}-{now}")))?;
    Ok(())
}

/// The folder a kind of content lives in; datapacks go in the server's world.
pub fn content_dir(server_dir: &Path, c: Content) -> PathBuf {
    match c {
        Content::Mod => server_dir.join("mods"),
        Content::Plugin => server_dir.join("plugins"),
        Content::Datapack => server_dir.join(read_settings(server_dir).level).join("datapacks"),
    }
}

/// File names of that content, sorted.
pub fn list_content(server_dir: &Path, c: Content) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(content_dir(server_dir, c))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().ends_with(c.ext()))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn check_file_name(name: &str, c: Content) -> Result<(), McError> {
    let ok = !name.contains(['/', '\\', ':']) && !name.starts_with('.') && name.to_lowercase().ends_with(c.ext());
    if !ok {
        return Err(McError::Invalid("Invalid file".into()));
    }
    Ok(())
}

/// Adds a Modrinth project; a mod brings its required mods along.
pub fn add_from_modrinth(server_dir: &Path, meta: &ServerMeta, c: Content, project_id: &str, modrinth: &Modrinth) -> Result<(), McError> {
    if !c.fits(meta.kind) {
        return Err(McError::Invalid("This server can't use that".into()));
    }
    fetch(server_dir, c, meta.kind.loader(), &meta.mc, project_id, modrinth)
}

fn fetch(server_dir: &Path, c: Content, loader: Loader, mc: &str, project_id: &str, modrinth: &Modrinth) -> Result<(), McError> {
    let to = content_dir(server_dir, c);
    let files = if c == Content::Mod {
        modrinth.resolve(project_id, mc, loader, &[])?
    } else {
        vec![modrinth.pack_file(project_id, mc, c.project_type())?]
    };
    for f in files {
        if !to.join(&f.file_name).is_file() {
            modrinth.download(&f, &to)?;
        }
    }
    Ok(())
}

/// Copies a file the user picked (a .jar mod or plugin, a .zip datapack).
pub fn add_file(server_dir: &Path, meta: &ServerMeta, c: Content, src: &Path) -> Result<(), McError> {
    if !c.fits(meta.kind) {
        return Err(McError::Invalid("This server can't use that".into()));
    }
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    check_file_name(&name, c)?;
    let to = content_dir(server_dir, c);
    std::fs::create_dir_all(&to)?;
    std::fs::copy(src, to.join(name))?;
    Ok(())
}

pub fn remove_content(server_dir: &Path, c: Content, name: &str) -> Result<(), McError> {
    check_file_name(name, c)?;
    std::fs::remove_file(content_dir(server_dir, c).join(name))?;
    Ok(())
}

#[derive(Deserialize)]
struct PaperBuild {
    channel: String,
    downloads: std::collections::HashMap<String, PaperFile>,
}

#[derive(Deserialize)]
struct PaperFile {
    name: String,
    url: String,
    checksums: PaperSums,
}

#[derive(Deserialize)]
struct PaperSums {
    sha256: String,
}

fn download_to(url: &str, to: &Path) -> Result<Vec<u8>, McError> {
    let client = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(600)).build()?;
    let bytes = client.get(url).send()?.error_for_status()?.bytes()?.to_vec();
    aurum_library::write_atomic(to, &bytes)?;
    Ok(bytes)
}

/// What to run (the java arguments after the memory flags), fetched the first time: Mojang's
/// server, Fabric's server launcher, Paper's newest stable build (checked against its published
/// SHA-256), or a Forge/NeoForge server set up by its installer.
pub fn prepare_server(server_dir: &Path, meta: &ServerMeta, loaders: &LoaderMeta, mojang: &Mojang, paper_base: &str, java: &Path) -> Result<Vec<String>, McError> {
    std::fs::create_dir_all(server_dir)?;
    let mc = &meta.mc;
    let jar = match meta.kind {
        ServerKind::Forge | ServerKind::NeoForge => return loaders.install_server(meta.kind.loader(), mc, None, java, server_dir),
        ServerKind::Vanilla => {
            let jar = server_dir.join(format!("minecraft-server-{mc}.jar"));
            if !jar.is_file() {
                // shortcut: trusts HTTPS from Mojang without checking the SHA-1 it lists, until a sha1 crate is around
                download_to(&mojang.server_jar_url(mc)?, &jar)?;
            }
            jar
        }
        ServerKind::Fabric => {
            let loader = loaders
                .loader_versions(Loader::Fabric, mc)?
                .into_iter()
                .next()
                .ok_or_else(|| McError::NotFound(format!("No Fabric version for Minecraft {mc}")))?;
            let jar = server_dir.join(format!("fabric-server-{mc}-{loader}.jar"));
            if !jar.is_file() {
                let url = server_jar_url(&loaders.fabric_base, mc, &loader, &latest_installer(&loaders.fabric_base)?);
                let bytes = http()?.get(url).send()?.error_for_status()?.bytes()?;
                aurum_library::write_atomic(&jar, &bytes)?;
            }
            jar
        }
        ServerKind::Paper => {
            let builds: Vec<PaperBuild> = http()?
                .get(format!("{paper_base}/v3/projects/paper/versions/{mc}/builds"))
                .send()?
                .error_for_status()
                .map_err(|_| McError::NotFound(format!("No Paper for Minecraft {mc}")))?
                .json()?;
            let file = builds
                .into_iter()
                .filter(|b| b.channel == "STABLE")
                .find_map(|mut b| b.downloads.remove("server:default"))
                .ok_or_else(|| McError::NotFound(format!("No stable Paper for Minecraft {mc}")))?;
            check_file_name(&file.name, Content::Plugin)?;
            let jar = server_dir.join(&file.name);
            if !jar.is_file() {
                let bytes = download_to(&file.url, &jar)?;
                if format!("{:x}", Sha256::digest(&bytes)) != file.checksums.sha256 {
                    let _ = std::fs::remove_file(&jar);
                    return Err(McError::Hash { file: file.name });
                }
            }
            jar
        }
    };
    Ok(vec!["-jar".into(), jar.to_string_lossy().into_owned()])
}

/// Players without an account need a password login on the server: added when `cracked` is on
/// (EasyAuth on mod loaders, AuthMe on Paper), and the files we added go again when it is off.
pub fn login_plugin(server_dir: &Path, meta: &ServerMeta, cracked: bool, modrinth: &Modrinth) -> Result<(), McError> {
    let (c, project) = match meta.kind {
        ServerKind::Fabric | ServerKind::Forge | ServerKind::NeoForge => (Content::Mod, crate::server::EASYAUTH),
        ServerKind::Paper => (Content::Plugin, AUTHME),
        ServerKind::Vanilla if cracked => {
            return Err(McError::Invalid("Players without an account need a modded or Paper server".into()))
        }
        ServerKind::Vanilla => return Ok(()),
    };
    managed(server_dir, c, ".sovereign-login", cracked, || {
        add_from_modrinth(server_dir, meta, c, project, modrinth).map_err(|_| {
            McError::NotFound("No login plugin for this Minecraft version, so players without an account can't be let in".into())
        })
    })
}

/// Keeps an add-on in the server while `on`. `marker` lists the files it added, which go again
/// when it is off (files that were there before are the user's and stay).
fn managed(server_dir: &Path, c: Content, marker: &str, on: bool, add: impl FnOnce() -> Result<(), McError>) -> Result<(), McError> {
    let marker = server_dir.join(marker);
    let dir = content_dir(server_dir, c);
    let ours: Vec<String> = std::fs::read_to_string(&marker).map(|s| s.lines().map(str::to_string).collect()).unwrap_or_default();
    if !on {
        for f in &ours {
            let _ = remove_content(server_dir, c, f);
        }
        let _ = std::fs::remove_file(&marker);
        return Ok(());
    }
    if !ours.is_empty() && ours.iter().all(|f| dir.join(f).is_file()) {
        return Ok(());
    }
    let before = list_content(server_dir, c);
    add()?;
    let kept = ours.into_iter().filter(|f| dir.join(f).is_file());
    let added: Vec<String> = kept.chain(list_content(server_dir, c).into_iter().filter(|f| !before.contains(f))).collect();
    std::fs::create_dir_all(server_dir)?;
    aurum_library::write_atomic(&marker, added.join("\n").as_bytes())?;
    Ok(())
}

/// Simple Voice Chat on Modrinth (All Rights Reserved: downloaded to the user's server, never
/// shipped). Players need it in their game too.
pub const VOICECHAT: &str = "9eGKb6K1";
/// The UDP port it listens on (its default).
pub const VOICE_PORT: u16 = 24454;
const VOICE_MARK: &str = ".sovereign-voice";

pub fn voice_on(server_dir: &Path) -> bool {
    server_dir.join(VOICE_MARK).is_file()
}

/// Adds Simple Voice Chat while `on` (the plugin on Paper, else the mod for `loader`), or takes
/// away what it added.
pub fn voice_chat(server_dir: &Path, paper: bool, loader: Loader, mc: &str, on: bool, modrinth: &Modrinth) -> Result<(), McError> {
    if on && !paper && loader == Loader::Vanilla {
        return Err(McError::Invalid("Voice chat needs a modded or Paper server".into()));
    }
    let c = if paper { Content::Plugin } else { Content::Mod };
    managed(server_dir, c, VOICE_MARK, on, || {
        fetch(server_dir, c, loader, mc, VOICECHAT, modrinth)
            .map_err(|_| McError::NotFound(format!("No Simple Voice Chat for Minecraft {mc}")))
    })
}

/// Points Simple Voice Chat at the address players reach it on (`host:port`, the UDP tunnel);
/// the rest of its config is kept.
pub fn set_voice_host(server_dir: &Path, paper: bool, host: &str) -> Result<(), McError> {
    if host.is_empty() || host.contains(['\n', '\r', '\\']) {
        return Err(McError::Invalid("Invalid voice chat address".into()));
    }
    let f = server_dir.join(if paper { "plugins" } else { "config" }).join("voicechat").join("voicechat-server.properties");
    let old = std::fs::read_to_string(&f).unwrap_or_default();
    let mut lines: Vec<String> =
        old.lines().filter(|l| !l.starts_with("port=") && !l.starts_with("voice_host=")).map(str::to_string).collect();
    lines.push(format!("port={VOICE_PORT}"));
    lines.push(format!("voice_host={host}"));
    std::fs::create_dir_all(f.parent().unwrap_or(server_dir))?;
    aurum_library::write_atomic(&f, (lines.join("\n") + "\n").as_bytes())?;
    Ok(())
}

pub const PAPER_API: &str = "https://fill.papermc.io";
/// AuthMe Reloaded on Modrinth (GPL-3.0, downloaded to the user's server, not shipped): the
/// password login for Paper servers that let players without an account in.
pub const AUTHME: &str = "9js4IEHC";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_list_remove_keeps_the_world_in_the_trash() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let a = create(root, "Friends", "1.21.4", ServerKind::Paper, 100, 1).unwrap();
        let b = create(root, "Mods", "1.21.1", ServerKind::Fabric, 200, 2).unwrap();
        assert!(valid_id(&a.id) && a.id != b.id);
        assert_eq!(list(root).iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Mods", "Friends"]);
        std::fs::create_dir_all(dir(root, &a.id).join("world")).unwrap();
        remove(root, &a.id, 300).unwrap();
        assert_eq!(list(root).len(), 1);
        assert!(root.join("trash").join(format!("{}-300", a.id)).join("world").is_dir());
        assert!(create(root, " ", "1.21", ServerKind::Vanilla, 1, 3).is_err());
        assert!(create(root, "x", "../1", ServerKind::Vanilla, 1, 4).is_err());
        assert!(get(root, "../evil").is_none());
    }

    #[test]
    fn managed_add_on_goes_only_with_what_it_added() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let mods = d.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("mine.jar"), "").unwrap();
        managed(d, Content::Mod, VOICE_MARK, true, || {
            std::fs::write(mods.join("voicechat.jar"), "").map_err(Into::into)
        })
        .unwrap();
        assert!(voice_on(d));
        // Already there: nothing is fetched again.
        managed(d, Content::Mod, VOICE_MARK, true, || panic!("fetched twice")).unwrap();
        managed(d, Content::Mod, VOICE_MARK, false, || unreachable!()).unwrap();
        assert!(!voice_on(d) && !mods.join("voicechat.jar").exists() && mods.join("mine.jar").is_file());
        assert!(voice_chat(d, false, Loader::Vanilla, "1.21.1", true, &Modrinth::new()).is_err());
    }

    #[test]
    #[ignore = "network: downloads Simple Voice Chat from Modrinth"]
    fn voice_chat_comes_for_every_kind() {
        for (paper, loader) in [(true, Loader::Vanilla), (false, Loader::Fabric), (false, Loader::Forge), (false, Loader::NeoForge)] {
            let t = tempfile::tempdir().unwrap();
            voice_chat(t.path(), paper, loader, "1.21.1", true, &Modrinth::new()).unwrap();
            let c = if paper { Content::Plugin } else { Content::Mod };
            let files = list_content(t.path(), c);
            assert!(files.iter().any(|f| f.starts_with("voicechat-")), "{loader:?}: {files:?}");
        }
    }

    #[test]
    fn voice_host_keeps_the_rest_of_the_config() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("plugins/voicechat/voicechat-server.properties");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "# Simple Voice Chat\nport=24454\nvoice_host=\nmax_voice_distance=48\n").unwrap();
        set_voice_host(t.path(), true, "ex-ample.ply.gg:50061").unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text, "# Simple Voice Chat\nmax_voice_distance=48\nport=24454\nvoice_host=ex-ample.ply.gg:50061\n");
        assert!(set_voice_host(t.path(), false, "a\nport=1").is_err());
        set_voice_host(t.path(), false, "x.ply.gg:1").unwrap();
        assert!(t.path().join("config/voicechat/voicechat-server.properties").is_file());
    }

    #[test]
    fn content_goes_where_the_server_looks_and_only_fits_its_kind() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        assert_eq!(content_dir(d, Content::Mod), d.join("mods"));
        assert_eq!(content_dir(d, Content::Plugin), d.join("plugins"));
        assert_eq!(content_dir(d, Content::Datapack), d.join("world").join("datapacks"));
        assert!(Content::Mod.fits(ServerKind::Fabric) && !Content::Mod.fits(ServerKind::Paper));
        assert!(Content::Mod.fits(ServerKind::NeoForge) && !Content::Mod.fits(ServerKind::Vanilla));
        assert!(Content::Plugin.fits(ServerKind::Paper) && !Content::Plugin.fits(ServerKind::Vanilla));
        assert!(Content::Datapack.fits(ServerKind::Vanilla));

        let meta = ServerMeta { id: "srvx".into(), name: "x".into(), mc: "1.21.4".into(), kind: ServerKind::Paper, created: 0 };
        let src = d.join("LuckPerms.jar");
        std::fs::write(&src, "jar").unwrap();
        add_file(d, &meta, Content::Plugin, &src).unwrap();
        assert_eq!(list_content(d, Content::Plugin), ["LuckPerms.jar"]);
        assert!(add_file(d, &meta, Content::Mod, &src).is_err()); // Paper takes no mods
        assert!(remove_content(d, Content::Plugin, "../server.json").is_err());
        remove_content(d, Content::Plugin, "LuckPerms.jar").unwrap();
        assert!(list_content(d, Content::Plugin).is_empty());
    }
}
