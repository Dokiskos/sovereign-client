//! playit.gg for the Minecraft server: a free, stable public address with no port forwarding.
//! The user links their playit account once (claim in the browser); the app keeps the agent key,
//! makes a "Minecraft Java" tunnel to this PC's port 25565 (and a UDP one for Simple Voice Chat)
//! and runs playitd beside the server.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::commands::SharedState;

const API: &str = "https://api.playit.gg";
const DAEMON_URL: &str = "https://github.com/playit-cloud/playit-agent/releases/download/v2.1.0/playitd-windows-x86_64-signed.exe";
const DAEMON_SHA256: &str = "0d41b44091894fa9f4648264bf6a5dd3e11d17ba2ebcb9ebf7f5f5e0d7613fd6";

/// A kind of tunnel the app makes.
pub struct Tunnel {
    tunnel_type: &'static str,
    port_type: &'static str,
    port: u16,
    name: &'static str,
    /// matched by name too: another tunnel of the same type may be the user's own
    by_name: bool,
}

pub const GAME: Tunnel = Tunnel { tunnel_type: "minecraft-java", port_type: "tcp", port: 25565, name: "Sovereign Client", by_name: false };
/// Simple Voice Chat's UDP port: playit's own type for it (its site's id, 2026-12-08). The
/// Bedrock type the app used before passes only Bedrock's RakNet packets, so voice never got through.
pub const VOICE: Tunnel = Tunnel {
    tunnel_type: "mc-simple-voice-chat",
    port_type: "udp",
    port: aurum_minecraft::servers::VOICE_PORT,
    name: "Sovereign Voice",
    by_name: true,
};

impl Tunnel {
    fn is(&self, t: &Value) -> bool {
        t["tunnel_type"] == self.tunnel_type && (!self.by_name || t["name"] == self.name)
    }
}
pub const EMAIL_NOT_VERIFIED: &str = "Verify your playit.gg account's email (check your inbox), then start the server again";

pub fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let s = app.state::<SharedState>();
    let s = s.lock().map_err(|e| e.to_string())?;
    Ok(s.data_dir.join("playit"))
}

fn secret_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(dir(app)?.join("secret.txt"))
}

/// The agent key, once the account is linked.
pub fn secret(app: &AppHandle) -> Option<String> {
    let s = std::fs::read_to_string(secret_path(app).ok()?).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("SovereignClient/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

/// playit's API answers `{"status": "success" | "fail" | "error", "data": …}`.
pub fn unwrap<T: DeserializeOwned>(body: Value) -> Result<T, String> {
    let data = body.get("data").cloned().unwrap_or(Value::Null);
    match body.get("status").and_then(Value::as_str) {
        Some("success") => serde_json::from_value(data).map_err(|e| format!("playit: unexpected answer: {e}")),
        Some("fail") => Err(format!("playit: {}", data.as_str().map(str::to_string).unwrap_or_else(|| data.to_string()))),
        _ => Err(format!("playit: {}", data.get("message").and_then(Value::as_str).unwrap_or("request failed"))),
    }
}

fn call<T: DeserializeOwned>(path: &str, body: Value, key: Option<&str>) -> Result<T, String> {
    let mut rq = http()?.post(format!("{API}{path}")).json(&body);
    if let Some(k) = key {
        rq = rq.header("Authorization", format!("Agent-Key {k}"));
    }
    let v: Value = rq.send().and_then(|r| r.json()).map_err(|e| format!("playit: {e}"))?;
    unwrap(v)
}

/// Downloads playitd once from the official release (pinned version and hash).
fn install_daemon(app: &AppHandle) -> Result<PathBuf, String> {
    let exe = dir(app)?.join("playitd.exe");
    if exe.is_file() {
        return Ok(exe);
    }
    let bytes = reqwest::blocking::Client::builder()
        .user_agent("SovereignClient")
        .timeout(Duration::from_secs(300))
        .build()
        .and_then(|c| c.get(DAEMON_URL).send())
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| format!("playit download failed: {e}"))?;
    if format!("{:x}", Sha256::digest(&bytes)) != DAEMON_SHA256 {
        return Err("playit download is damaged".into());
    }
    std::fs::create_dir_all(exe.parent().unwrap()).map_err(|e| e.to_string())?;
    aurum_library::write_atomic(&exe, &bytes).map_err(|e| e.to_string())?;
    Ok(exe)
}

/// 10 hex characters, like playit's own `claim generate`.
fn claim_code() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    format!("{:010x}", h.finish() & 0xff_ffff_ffff)
}

/// Opens playit.gg in the browser to approve this PC, waits (up to 10 minutes), then keeps the key.
#[tauri::command]
pub async fn playit_link(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || link(&app)).await.map_err(|e| e.to_string())?
}

fn link(app: &AppHandle) -> Result<(), String> {
    install_daemon(app)?;
    let code = claim_code();
    let setup = || call::<String>("/claim/setup", json!({ "code": code, "agent_type": "self-managed", "version": "Sovereign Client" }), None);
    setup()?;
    let url = format!("https://playit.gg/claim/{code}");
    Command::new("explorer.exe").arg(&url).spawn().map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(600);
    loop {
        match setup()?.as_str() {
            "UserAccepted" => break,
            "UserRejected" => return Err("playit link was not approved".into()),
            _ if Instant::now() > end => return Err("playit link timed out".into()),
            _ => std::thread::sleep(Duration::from_secs(2)),
        }
    }
    let key = loop {
        #[derive(serde::Deserialize)]
        struct Key {
            secret_key: String,
        }
        match call::<Key>("/claim/exchange", json!({ "code": code }), None) {
            Ok(k) => break k.secret_key,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_secs(2)),
            Err(e) => return Err(e),
        }
    };
    aurum_library::write_atomic(&secret_path(app)?, key.as_bytes()).map_err(|e| e.to_string())?;
    log::info!("playit linked");
    Ok(())
}

/// That tunnel's public address in the agent's run data, if there is one yet.
/// `gone`: tunnels just deleted, which playit can still list for a while.
pub fn tunnel_address(rundata: &Value, kind: &Tunnel, gone: &[String]) -> Option<String> {
    rundata["tunnels"]
        .as_array()?
        .iter()
        .find(|t| kind.is(t) && !gone.iter().any(|id| t["id"] == id.as_str()))
        .and_then(|t| t["display_address"].as_str())
        .filter(|a| !a.is_empty())
        .map(str::to_string)
}

fn email_unverified(rundata: &Value) -> bool {
    rundata["permissions"]["account_status"] == "email-not-verified"
}

/// The account's Minecraft tunnels (live and pending), by id.
pub fn mc_tunnel_ids(rundata: &Value) -> Vec<String> {
    ["tunnels", "pending"]
        .iter()
        .flat_map(|k| rundata[*k].as_array().cloned().unwrap_or_default())
        .filter(|t| GAME.is(t))
        .filter_map(|t| t["id"].as_str().map(str::to_string))
        .collect()
}

/// The voice tunnel older versions made, as a Bedrock one: replaced by the voice chat type.
fn old_voice_ids(rundata: &Value) -> Vec<String> {
    rundata["tunnels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["tunnel_type"] == "minecraft-bedrock" && t["name"] == VOICE.name)
        .filter_map(|t| t["id"].as_str().map(str::to_string))
        .collect()
}

fn already_gone(error: &str) -> bool {
    let e = error.to_lowercase();
    e.contains("notfound") || e.contains("not found")
}

/// A different public address: the Minecraft tunnel is deleted and a new one made. The old
/// address stops working at once.
pub fn new_address(key: &str) -> Result<String, String> {
    let run: Value = call("/v1/agents/rundata", json!({}), Some(key))?;
    let old = mc_tunnel_ids(&run);
    for id in &old {
        // playit's list can still show a tunnel it already deleted: that one is gone, as wanted.
        if let Err(e) = call::<Value>("/tunnels/delete", json!({ "tunnel_id": id }), Some(key)) {
            if !already_gone(&e) {
                return Err(e);
            }
        }
    }
    // playit still lists a deleted tunnel for a while, and `address` would hand the old address
    // back instead of making a new tunnel: wait until it is gone.
    let end = Instant::now() + Duration::from_secs(60);
    while !old.is_empty() && mc_tunnel_ids(&call("/v1/agents/rundata", json!({}), Some(key))?).iter().any(|id| old.contains(id)) {
        if Instant::now() > end {
            return Err("playit: the old address is still being removed, try again in a minute".into());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    address(key, &GAME, &old)
}

/// The public address, making the tunnel the first time. A new tunnel can take a little while to
/// get its address.
pub fn address(key: &str, kind: &Tunnel, gone: &[String]) -> Result<String, String> {
    let run: Value = call("/v1/agents/rundata", json!({}), Some(key))?;
    if let Some(a) = tunnel_address(&run, kind, gone) {
        return Ok(a);
    }
    // playit opens no tunnel until the account's email is verified.
    if email_unverified(&run) {
        return Err(EMAIL_NOT_VERIFIED.into());
    }
    let pending = run["pending"].as_array().is_some_and(|p| p.iter().any(|t| kind.is(t) && !gone.iter().any(|id| t["id"] == id.as_str())));
    // The tunnel made here is looked for by its id: playit's list of tunnels can lag or flip.
    let mut made: Option<String> = None;
    if !pending {
        for id in old_voice_ids(&run).into_iter().filter(|_| kind.name == VOICE.name) {
            let _ = call::<Value>("/tunnels/delete", json!({ "tunnel_id": id }), Some(key));
        }
        let agent = run["agent_id"].as_str().ok_or("playit: no agent id")?;
        // This form of the request is the one playit accepts (its "/v1/tunnels/create" turned the
        // agent-config form down with "failed to parse body", checked 2026-12-07).
        let created: Value = call(
            "/tunnels/create",
            json!({
                "name": kind.name,
                "tunnel_type": kind.tunnel_type,
                "port_type": kind.port_type,
                "port_count": 1,
                "origin": { "type": "agent", "data": { "agent_id": agent, "local_ip": "127.0.0.1", "local_port": kind.port } },
                "enabled": true,
                "alloc": null,
                "firewall_id": null,
                "proxy_protocol": null,
            }),
            Some(key),
        )?;
        made = created["id"].as_str().map(str::to_string);
    }
    let end = Instant::now() + Duration::from_secs(90);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_secs(3));
        let run: Value = call("/v1/agents/rundata", json!({}), Some(key))?;
        let found = match &made {
            Some(id) => run["tunnels"].as_array().into_iter().flatten().find(|t| t["id"] == id.as_str()).and_then(|t| t["display_address"].as_str()).filter(|a| !a.is_empty()).map(str::to_string),
            None => tunnel_address(&run, kind, gone),
        };
        if let Some(a) = found {
            return Ok(a);
        }
    }
    Err("playit: the tunnel has no address yet, try again in a minute".into())
}

/// Runs playitd for the linked account (no window, no Windows service); it ends with the server.
pub fn start_daemon(app: &AppHandle) -> Result<Child, String> {
    let exe = install_daemon(app)?;
    let d = dir(app)?;
    let mut cmd = Command::new(exe);
    cmd.arg("--secret-path")
        .arg(d.join("secret.txt"))
        .arg("-l")
        .arg(d.join("playitd.log"))
        .arg("--socket-path")
        .arg(r"\\.\pipe\sovereign-playitd")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn().map_err(|e| format!("playit could not start: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_envelope() {
        assert_eq!(unwrap::<String>(json!({"status":"success","data":"WaitingForUserVisit"})).unwrap(), "WaitingForUserVisit");
        assert_eq!(unwrap::<String>(json!({"status":"fail","data":"CodeNotFound"})).unwrap_err(), "playit: CodeNotFound");
        assert_eq!(
            unwrap::<Value>(json!({"status":"error","data":{"type":"auth","message":"InvalidAgentKey"}})).unwrap_err(),
            "playit: InvalidAgentKey"
        );
    }

    #[test]
    fn unverified_email_is_noticed() {
        assert!(email_unverified(&json!({ "permissions": { "account_status": "email-not-verified" } })));
        assert!(!email_unverified(&json!({ "permissions": { "account_status": "verified" } })));
        assert!(!email_unverified(&json!({})));
    }

    #[test]
    fn deleting_a_tunnel_that_is_gone_is_fine() {
        assert!(already_gone("playit: TunnelNotFound"));
        assert!(already_gone("playit: tunnel not found"));
        assert!(!already_gone("playit: InvalidAgentKey"));
    }

    #[test]
    fn only_minecraft_tunnels_are_replaced() {
        let run = json!({
            "tunnels": [{ "id": "a", "tunnel_type": "minecraft-java" }, { "id": "b", "tunnel_type": "terraria" }],
            "pending": [{ "id": "c", "tunnel_type": "minecraft-java" }],
        });
        assert_eq!(mc_tunnel_ids(&run), ["a", "c"]);
        assert!(mc_tunnel_ids(&json!({})).is_empty());
    }

    #[test]
    fn minecraft_address_from_run_data() {
        let run = json!({ "tunnels": [
            { "tunnel_type": "terraria", "display_address": "x.ply.gg:1" },
            { "tunnel_type": "minecraft-java", "display_address": "brave-fox.gl.joinmc.link" },
        ]});
        assert_eq!(tunnel_address(&run, &GAME, &[]).as_deref(), Some("brave-fox.gl.joinmc.link"));
        assert_eq!(tunnel_address(&json!({ "tunnels": [] }), &GAME, &[]), None);
        // A Bedrock tunnel of the user's own is not the voice chat's.
        let run = json!({ "tunnels": [
            { "id": "u", "tunnel_type": "minecraft-bedrock", "name": "My Bedrock", "display_address": "a.ply.gg:1" },
            { "id": "old", "tunnel_type": "minecraft-bedrock", "name": "Sovereign Voice", "display_address": "b.ply.gg:2" },
            { "id": "new", "tunnel_type": "mc-simple-voice-chat", "name": "Sovereign Voice", "display_address": "c.ply.gg:3" },
        ]});
        assert_eq!(tunnel_address(&run, &VOICE, &[]).as_deref(), Some("c.ply.gg:3"));
        assert_eq!(tunnel_address(&run, &VOICE, &["new".into()]), None); // just deleted, still listed
        assert_eq!(old_voice_ids(&run), ["old"]); // the user's own Bedrock tunnel stays
    }

    #[test]
    fn claim_codes_are_10_hex_chars() {
        let c = claim_code();
        assert!(c.len() == 10 && c.chars().all(|c| c.is_ascii_hexdigit()), "{c}");
    }
}
