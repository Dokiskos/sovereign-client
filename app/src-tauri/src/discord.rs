//! Discord Rich Presence. One thread owns the pipe to the Discord app; the rest of the app only sends
//! it what to show. Discord closed or missing is normal: the thread retries quietly.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

const CLIENT_ID: &str = "1578864482632081553";
/// Retry when Discord is closed, and re-send so a restarted Discord shows us again.
const TICK: Duration = Duration::from_secs(30);
/// Discord rejects activity strings longer than this.
const MAX_TEXT: usize = 128;

pub enum Msg {
    Enabled(bool),
    Playing(String),
    /// the second line, under the game: where in it the player is
    Detail(Option<String>),
    Idle,
}

pub struct Presence(Sender<Msg>);

impl Presence {
    pub fn send(&self, m: Msg) {
        let _ = self.0.send(m); // the thread only ends with the app
    }
}

pub fn start(enabled: bool) -> Presence {
    let (tx, rx) = channel();
    std::thread::spawn(move || run(rx, enabled));
    Presence(tx)
}

#[derive(Debug, PartialEq)]
struct Shown {
    game: Option<String>,
    detail: Option<String>,
    since: i64,
}

fn activity(s: &Shown) -> Activity<'_> {
    let a = Activity::new()
        .assets(Assets::new().large_image("doki").large_text("Sovereign Client"))
        .timestamps(Timestamps::new().start(s.since));
    match (&s.game, &s.detail) {
        (Some(g), Some(d)) => a.details(g.as_str()).state(d.as_str()),
        (Some(g), None) => a.details(g.as_str()),
        _ => a,
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn apply(m: Msg, enabled: &mut bool, shown: &mut Shown, opened: i64, at: i64) {
    match m {
        Msg::Enabled(e) => *enabled = e,
        Msg::Playing(g) => *shown = Shown { game: Some(g.chars().take(MAX_TEXT).collect()), detail: None, since: at },
        Msg::Detail(d) if shown.game.is_some() => shown.detail = d.map(|d| d.chars().take(MAX_TEXT).collect()),
        Msg::Detail(_) => {}
        Msg::Idle => *shown = Shown { game: None, detail: None, since: opened },
    }
}

fn run(rx: Receiver<Msg>, mut enabled: bool) {
    let opened = now();
    let mut shown = Shown { game: None, detail: None, since: opened };
    let mut client: Option<DiscordIpcClient> = None;
    loop {
        if enabled {
            if client.is_none() {
                let mut c = DiscordIpcClient::new(CLIENT_ID);
                client = c.connect().is_ok().then_some(c);
            }
            // recv drains Discord's reply, so the pipe never fills up.
            if let Some(c) = client.as_mut()
                && c.set_activity(activity(&shown)).and_then(|_| c.recv()).is_err()
            {
                client = None;
            }
        } else if let Some(mut c) = client.take() {
            let _ = c.clear_activity();
            let _ = c.close();
        }
        match rx.recv_timeout(TICK) {
            Ok(m) => apply(m, &mut enabled, &mut shown, opened, now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_shows_the_game_from_launch_and_idle_goes_back_to_the_launcher() {
        let (mut on, mut s) = (true, Shown { game: None, detail: None, since: 100 });
        apply(Msg::Detail(Some("Playing on X".into())), &mut on, &mut s, 100, 200);
        assert_eq!(s.detail, None); // nothing to put it under
        apply(Msg::Playing("Minecraft".into()), &mut on, &mut s, 100, 250);
        apply(Msg::Detail(Some("Playing on X".into())), &mut on, &mut s, 100, 300);
        assert_eq!(s, Shown { game: Some("Minecraft".into()), detail: Some("Playing on X".into()), since: 250 });
        apply(Msg::Idle, &mut on, &mut s, 100, 900);
        assert_eq!(s, Shown { game: None, detail: None, since: 100 });
        apply(Msg::Enabled(false), &mut on, &mut s, 100, 900);
        assert!(!on);
    }

    /// Needs the Discord app running: `cargo test -p aurum-app live_presence -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_presence() {
        let mut c = DiscordIpcClient::new(CLIENT_ID);
        c.connect().expect("Discord is not running");
        let shown = Shown { game: Some("Minecraft".into()), detail: Some("Playing on a server".into()), since: now() };
        c.set_activity(activity(&shown)).unwrap();
        let (_, reply) = c.recv().unwrap();
        println!("{reply}");
        assert_ne!(reply["evt"], "ERROR", "{reply}");
        let secs = std::env::var("DOKI_LIVE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        std::thread::sleep(Duration::from_secs(secs));
    }

    #[test]
    fn long_game_names_are_cut_to_what_discord_accepts() {
        let (mut on, mut s) = (true, Shown { game: None, detail: None, since: 0 });
        apply(Msg::Playing("é".repeat(300)), &mut on, &mut s, 0, 0);
        assert_eq!(s.game.unwrap().chars().count(), MAX_TEXT);
    }
}
