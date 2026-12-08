//! What the player is doing inside a game, for the second line of the Discord status: the
//! Minecraft server they joined, or the Roblox experience. Read from the game's own log.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Something the log says happened.
#[derive(Debug, PartialEq)]
enum Event {
    /// Minecraft joined this host; Roblox joined this place id.
    Joined(String),
    Singleplayer,
    Left,
}

/// Where to read it from.
pub enum Source {
    /// a Minecraft game folder (`logs/latest.log`, `servers.dat`)
    Minecraft(PathBuf),
    /// Roblox's log folder (a new log per session)
    Roblox(PathBuf),
}

/// The last thing the new lines say, if they say anything.
fn minecraft_event(text: &str) -> Option<Event> {
    text.lines().rev().find_map(|l| {
        if let Some(rest) = l.split("Connecting to ").nth(1) {
            let host = rest.split(',').next()?.trim();
            return (!host.is_empty()).then(|| Event::Joined(host.to_string()));
        }
        if l.contains("Starting integrated minecraft server") {
            return Some(Event::Singleplayer);
        }
        // shortcut: leaving a multiplayer server logs nothing reliable, so its name stays until the next join or the game ends
        l.contains("Stopping server").then_some(Event::Left)
    })
}

fn roblox_event(text: &str) -> Option<Event> {
    text.lines().rev().find_map(|l| {
        if let Some(rest) = l.split("! Joining game ").nth(1) {
            let place = rest.split(" place ").nth(1)?.split_whitespace().next()?;
            return place.chars().all(|c| c.is_ascii_digit()).then(|| Event::Joined(place.to_string()));
        }
        (l.contains("Time to disconnect replication data") || l.contains("leaveUGCGameInternal")).then_some(Event::Left)
    })
}

/// The names in Minecraft's server list, by address (`host` or `host:port`, lowercase).
// shortcut: reads servers.dat's string tags in order instead of parsing NBT; fine while every entry has one name and one ip
fn server_names(dat: &[u8]) -> HashMap<String, String> {
    let strings = |key: &str| -> Vec<String> {
        let mut tag = vec![8u8, 0, key.len() as u8];
        tag.extend_from_slice(key.as_bytes());
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(at) = dat[i..].windows(tag.len()).position(|w| w == tag.as_slice()) {
            let start = i + at + tag.len();
            let Some(len) = dat.get(start..start + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize) else { break };
            let Some(v) = dat.get(start + 2..start + 2 + len) else { break };
            out.push(String::from_utf8_lossy(v).into_owned());
            i = start + 2 + len;
        }
        out
    };
    let (names, ips) = (strings("name"), strings("ip"));
    if names.len() != ips.len() {
        return HashMap::new();
    }
    ips.into_iter().map(|ip| ip.to_lowercase()).zip(names).collect()
}

/// What to show for a Minecraft server: its host name (server list names are mostly the default
/// "Minecraft Server"). A bare IP address (someone's home, maybe) or this PC is never shown: its
/// name in the server list instead, if it has one.
fn minecraft_label(host: &str, names: &HashMap<String, String>) -> String {
    let host = host.to_lowercase();
    if host.contains('.') && host.parse::<std::net::IpAddr>().is_err() {
        let short = ["play.", "mc.", "www."].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(&host);
        return format!("Playing on {short}");
    }
    let named = names.iter().find(|(ip, _)| ip.as_str() == host || ip.split(':').next() == Some(host.as_str()));
    match named {
        Some((_, n)) if !n.trim().is_empty() => format!("Playing on {}", n.trim()),
        _ => "Playing on a server".into(),
    }
}

/// A Roblox experience's name from its place id (Roblox's public API).
fn roblox_name(place: &str) -> Option<String> {
    let http = reqwest::blocking::Client::builder()
        .user_agent("SovereignClient")
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let u: serde_json::Value = http.get(format!("https://apis.roblox.com/universes/v1/places/{place}/universe")).send().ok()?.json().ok()?;
    let universe = u["universeId"].as_u64()?;
    let g: serde_json::Value = http.get(format!("https://games.roblox.com/v1/games?universeIds={universe}")).send().ok()?.json().ok()?;
    g["data"][0]["name"].as_str().map(str::to_string)
}

fn newest_log(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(m, p)| *m >= since && p.extension().is_some_and(|x| x == "log"))
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

/// Reads what a log gained since `pos`; a new or shorter file is read from its start.
fn read_new(path: &Path, file: &mut Option<PathBuf>, pos: &mut u64) -> Option<String> {
    if file.as_deref() != Some(path) {
        *file = Some(path.to_path_buf());
        *pos = 0;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len < *pos {
        *pos = 0;
    }
    f.seek(SeekFrom::Start(*pos)).ok()?;
    let mut buf = Vec::new();
    f.take(len - *pos).read_to_end(&mut buf).ok()?;
    *pos = len;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Calls `show` with the status line each time it changes, until `alive` says the game ended.
/// Only logs written since `started` count: the one left from the last session says nothing.
pub fn follow(source: Source, started: SystemTime, alive: impl Fn() -> bool, show: impl Fn(Option<String>)) {
    let (mut file, mut pos, mut shown) = (None, 0u64, None::<String>);
    let mut names: HashMap<String, String> = HashMap::new();
    while alive() {
        std::thread::sleep(Duration::from_secs(10));
        let next = match &source {
            Source::Minecraft(dir) => {
                let log = dir.join("logs").join("latest.log");
                let fresh = std::fs::metadata(&log).and_then(|m| m.modified()).is_ok_and(|m| m >= started);
                match fresh.then(|| read_new(&log, &mut file, &mut pos)).flatten().and_then(|t| minecraft_event(&t)) {
                    Some(Event::Joined(host)) => {
                        let dat = std::fs::read(dir.join("servers.dat")).unwrap_or_default();
                        Some(Some(minecraft_label(&host, &server_names(&dat))))
                    }
                    Some(Event::Singleplayer) => Some(Some("Singleplayer".into())),
                    Some(Event::Left) => Some(None),
                    None => None,
                }
            }
            Source::Roblox(dir) => match newest_log(dir, started).and_then(|l| read_new(&l, &mut file, &mut pos)).and_then(|t| roblox_event(&t)) {
                Some(Event::Joined(place)) => {
                    if !names.contains_key(&place) {
                        let n = roblox_name(&place).unwrap_or_default();
                        names.insert(place.clone(), n);
                    }
                    Some(names.get(&place).filter(|n| !n.is_empty()).cloned())
                }
                Some(_) => Some(None),
                None => None,
            },
        };
        if let Some(next) = next.filter(|n| *n != shown) {
            show(next.clone());
            shown = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minecraft_log_tells_the_server_joined() {
        let log = "[19:01:02] [Render thread/INFO]: Connecting to play.unstablesmp.net, 25565\n[19:05:00] [Render thread/INFO]: [System] [CHAT] hi";
        assert_eq!(minecraft_event(log), Some(Event::Joined("play.unstablesmp.net".into())));
        let later = format!("{log}\n[19:10:00] [Server thread/INFO]: Starting integrated minecraft server version 1.21.1");
        assert_eq!(minecraft_event(&later), Some(Event::Singleplayer));
        assert_eq!(minecraft_event("[Render thread/INFO]: Loaded 12 advancements"), None);
    }

    #[test]
    fn roblox_log_tells_the_place() {
        let log = "2026-12-07T19:00:00.1Z,1.2,a,6 [FLog::Output] ! Joining game 'b3e1-77' place 2753915549 at 128.116.1.2\n";
        assert_eq!(roblox_event(log), Some(Event::Joined("2753915549".into())));
        let left = format!("{log}2026-12-07T19:30:00.1Z,1.2,a,6 [FLog::Network] Time to disconnect replication data: 0.1");
        assert_eq!(roblox_event(&left), Some(Event::Left));
    }

    fn entry(name: &str, ip: &str) -> Vec<u8> {
        let mut v = Vec::new();
        for (k, val) in [("name", name), ("ip", ip)] {
            v.extend([8u8, 0, k.len() as u8]);
            v.extend(k.as_bytes());
            v.extend((val.len() as u16).to_be_bytes());
            v.extend(val.as_bytes());
        }
        v.push(0);
        v
    }

    #[test]
    fn server_list_names_and_no_bare_ips() {
        let mut dat = vec![10u8, 0, 0, 9, 0, 7];
        dat.extend(b"servers");
        dat.extend(entry("Minecraft Server", "unstablesmp.net"));
        dat.extend(entry("Friend", "192.168.1.20:25570"));
        let names = server_names(&dat);
        assert_eq!(minecraft_label("UnstableSMP.net", &names), "Playing on unstablesmp.net");
        assert_eq!(minecraft_label("mc.hypixel.net", &names), "Playing on hypixel.net");
        assert_eq!(minecraft_label("192.168.1.20", &names), "Playing on Friend");
        assert_eq!(minecraft_label("203.0.113.9", &names), "Playing on a server");
        assert_eq!(minecraft_label("localhost", &names), "Playing on a server");
    }
}
