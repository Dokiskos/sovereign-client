//! Resolves hero/logo art: existing -> disk cache -> Epic catalog -> Steam store -> SteamGridDB -> exe icon.
use crate::{Game, LaunchTarget, Source};
use reqwest::blocking::{Client, Response};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);

pub struct ArtResolver {
    pub cache_dir: PathBuf,
    pub api_key: Option<String>,
    /// e.g. "https://www.steamgriddb.com/api/v2" (the only host that gets the key)
    pub base_url: String,
    /// e.g. "https://catalog-public-service-prod06.ol.epicgames.com" (no key)
    pub epic_url: String,
    /// e.g. "https://store.steampowered.com" (no key)
    pub store_url: String,
    /// e.g. "https://cdn.cloudflare.steamstatic.com" (no key)
    pub cdn_url: String,
}

#[derive(Deserialize)]
struct Resp<T> {
    data: Vec<T>,
}
#[derive(Deserialize)]
struct Id {
    id: u64,
}
#[derive(Deserialize)]
struct Img {
    url: String,
}
#[derive(Deserialize)]
struct EpicItem {
    #[serde(default, rename = "keyImages")]
    key_images: Vec<EpicImage>,
}
#[derive(Deserialize)]
struct EpicImage {
    #[serde(rename = "type")]
    kind: String,
    url: String,
}
#[derive(Deserialize)]
struct StoreResp {
    #[serde(default)]
    items: Vec<StoreItem>,
}
#[derive(Deserialize)]
struct StoreItem {
    id: u64,
    name: String,
}

type Get<'a> = &'a dyn Fn(&str) -> Result<Response, String>;
type Download<'a> = &'a dyn Fn(&str, &str, &str) -> Result<PathBuf, String>;

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn cached(dir: &Path, stem: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.file_stem().is_some_and(|s| s == stem))
}

impl ArtResolver {
    /// Production endpoints; tests inject mock URLs through the public fields.
    pub fn new(cache_dir: PathBuf, api_key: Option<String>) -> Self {
        Self {
            cache_dir,
            api_key,
            base_url: "https://www.steamgriddb.com/api/v2".into(),
            epic_url: "https://catalog-public-service-prod06.ol.epicgames.com".into(),
            store_url: "https://store.steampowered.com".into(),
            cdn_url: "https://cdn.cloudflare.steamstatic.com".into(),
        }
    }

    /// Fills missing hero/logo from the disk cache only (no network).
    pub fn fill_from_cache(&self, game: &mut Game) {
        let dir = self.cache_dir.join(game.id.0.replace(':', "_"));
        if game.art.hero.is_none() {
            game.art.hero = cached(&dir, "hero");
        }
        if game.art.logo.is_none() {
            game.art.logo = cached(&dir, "logo");
        }
    }

    /// Fills missing hero/logo (Epic catalog, Steam store, SteamGridDB, then the exe icon);
    /// never panics, failures leave the field `None`.
    pub fn fill(&self, game: &mut Game) {
        let dir = self.cache_dir.join(game.id.0.replace(':', "_"));
        self.fill_from_cache(game);
        if game.art.hero.is_some() && game.art.logo.is_some() {
            return;
        }
        // One deadline shared by every request of this call.
        let deadline = Instant::now() + TIMEOUT;
        if let Ok(client) = Client::builder().build() {
            let get = |url: &str| {
                let left = deadline.checked_duration_since(Instant::now()).ok_or("timeout")?;
                let mut rq = client.get(url).timeout(left);
                if let (Some(key), true) = (&self.api_key, url.starts_with(&self.base_url)) {
                    rq = rq.bearer_auth(key); // never leak the key to anything but SteamGridDB
                }
                let r = rq.send().map_err(|e| e.to_string())?;
                r.error_for_status().map_err(|e| e.to_string())
            };
            let download = |what: &str, url: &str, default_ext: &str| -> Result<PathBuf, String> {
                let ext = url
                    .split(['?', '#'])
                    .next()
                    .and_then(|u| u.rsplit('/').next())
                    .and_then(|f| f.rsplit_once('.'))
                    .map(|(_, e)| e)
                    .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
                    .unwrap_or(default_ext);
                let bytes = get(url)?.bytes().map_err(|e| e.to_string())?;
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = dir.join(format!("{what}.{ext}"));
                crate::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
                Ok(path)
            };
            let id = game.id.0.clone();
            let set = |slot: &mut Option<PathBuf>, what: &str, url: Option<String>, ext: &str| {
                if let (None, Some(url)) = (&*slot, url) {
                    match download(what, &url, ext) {
                        Ok(p) => *slot = Some(p),
                        Err(e) => log::warn!("art {what} failed for {id}: {e}"),
                    }
                }
            };
            // Epic catalog (no key).
            if let Some((hero, logo)) = self.epic_images(game, &get) {
                set(&mut game.art.hero, "hero", hero, "jpg");
                set(&mut game.art.logo, "logo", logo, "png");
            }
            // Steam store by exact name, non-Steam games only (no key).
            if game.source != Source::Steam && (game.art.hero.is_none() || game.art.logo.is_none()) {
                if let Some(app) = self.store_app_id(&game.name, &get) {
                    let base = format!("{}/steam/apps/{app}", self.cdn_url);
                    set(&mut game.art.hero, "hero", Some(format!("{base}/library_hero.jpg")), "jpg");
                    set(&mut game.art.logo, "logo", Some(format!("{base}/logo.png")), "png");
                }
            }
            if self.api_key.is_some() && (game.art.hero.is_none() || game.art.logo.is_none()) {
                self.fill_sgdb(game, &get, &download);
            }
        }
        // Local fallback (no network): the exe's own icon as logo.
        if game.art.logo.is_none() {
            if let LaunchTarget::Exe { path, .. } = &game.launch {
                let icon = dir.join("icon.png");
                let _ = std::fs::create_dir_all(&dir);
                if icon.exists() || crate::icon::extract_exe_icon(path, &icon) {
                    game.art.logo = Some(icon);
                }
            }
        }
    }

    /// (hero url, logo url) from the Epic catalog; ids come from the launch URI `ns%3Aitem%3Aapp`.
    fn epic_images(&self, game: &Game, get: Get) -> Option<(Option<String>, Option<String>)> {
        let LaunchTarget::Uri { uri } = &game.launch else { return None };
        if game.source != Source::Epic {
            return None;
        }
        let mut parts = uri.strip_prefix("com.epicgames.launcher://apps/")?.split("%3A");
        let (ns, item) = (parts.next()?, parts.next()?);
        let url = format!(
            "{}/catalog/api/shared/namespace/{ns}/bulk/items?id={item}&includeDLCDetails=false&includeMainGameDetails=true&country=US&locale=en-US",
            self.epic_url
        );
        let res = get(&url)
            .and_then(|r| r.json::<std::collections::HashMap<String, EpicItem>>().map_err(|e| e.to_string()));
        let items = res.inspect_err(|e| log::warn!("epic catalog failed for {}: {e}", game.id.0)).ok()?;
        let images = items.into_values().next()?.key_images;
        let find = |t: &str| images.iter().find(|i| i.kind == t).map(|i| i.url.clone());
        let hero = ["DieselGameBox", "OfferImageWide", "DieselStoreFrontWide"].iter().find_map(|t| find(t));
        Some((hero, find("DieselGameBoxLogo")))
    }

    /// Steam app id whose store name equals `name` (alphanumerics only, case-insensitive).
    fn store_app_id(&self, name: &str, get: Get) -> Option<u64> {
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let want = norm(name);
        let res = get(&format!("{}/api/storesearch/?term={}&cc=us&l=en", self.store_url, encode(name)))
            .and_then(|r| r.json::<StoreResp>().map_err(|e| e.to_string()));
        match res {
            Ok(r) => r.items.into_iter().find(|i| !want.is_empty() && norm(&i.name) == want).map(|i| i.id),
            Err(e) => {
                log::warn!("steam store search failed for {name}: {e}");
                None
            }
        }
    }

    fn fill_sgdb(&self, game: &mut Game, get: Get, download: Download) {
        let kind = match (game.source, game.id.0.strip_prefix("steam:")) {
            (Source::Steam, Some(appid)) => Ok(format!("steam/{}", encode(appid))),
            _ => get(&format!("{}/search/autocomplete/{}", self.base_url, encode(&game.name)))
                .and_then(|r| r.json::<Resp<Id>>().map_err(|e| e.to_string()))
                .and_then(|r| r.data.first().map(|i| format!("game/{}", i.id)).ok_or("no search result".into())),
        };
        let kind = match kind {
            Ok(k) => k,
            Err(e) => return log::warn!("art search failed for {}: {e}", game.id.0),
        };
        for (what, slot, plural, default_ext) in
            [("hero", &mut game.art.hero, "heroes", "jpg"), ("logo", &mut game.art.logo, "logos", "png")]
        {
            if slot.is_some() {
                continue;
            }
            let res = (|| -> Result<PathBuf, String> {
                let list: Resp<Img> =
                    get(&format!("{}/{plural}/{kind}", self.base_url))?.json().map_err(|e| e.to_string())?;
                download(what, &list.data.first().ok_or("no image")?.url, default_ext)
            })();
            match res {
                Ok(p) => *slot = Some(p),
                Err(e) => log::warn!("art {what} failed for {}: {e}", game.id.0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Art, Game, GameId, LaunchTarget, Source};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn game(source: Source, native: &str, name: &str) -> Game {
        Game {
            id: GameId::new(source, native),
            name: name.into(),
            source,
            install_dir: PathBuf::new(),
            launch: LaunchTarget::Uri { uri: "x://1".into() },
            art: Art::default(),
        }
    }

    fn resolver(dir: &std::path::Path, key: Option<&str>, url: String) -> ArtResolver {
        // Keyless sources point at an unreachable port unless a test overrides them.
        let dead = || "http://127.0.0.1:1".to_string();
        ArtResolver {
            cache_dir: dir.to_path_buf(),
            api_key: key.map(Into::into),
            base_url: url,
            epic_url: dead(),
            store_url: dead(),
            cdn_url: dead(),
        }
    }

    #[test]
    fn keeps_existing_art() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let m = s.mock("GET", mockito::Matcher::Any).expect(0).create();
        let mut g = game(Source::Steam, "1", "A");
        g.art = Art { hero: Some(PathBuf::from("h.png")), logo: Some(PathBuf::from("l.png")), card: None, accent: None };
        resolver(d.path(), Some("k"), s.url()).fill(&mut g);
        assert_eq!(g.art.hero, Some(PathBuf::from("h.png")));
        assert_eq!(g.art.logo, Some(PathBuf::from("l.png")));
        m.assert();
    }

    #[test]
    fn uses_cache_before_network() {
        let d = tempfile::tempdir().unwrap();
        let c = d.path().join("steam_1");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("hero.png"), b"x").unwrap();
        std::fs::write(c.join("logo.png"), b"x").unwrap();
        let mut s = mockito::Server::new();
        let m = s.mock("GET", mockito::Matcher::Any).expect(0).create();
        let mut g = game(Source::Steam, "1", "A");
        resolver(d.path(), Some("k"), s.url()).fill(&mut g);
        assert_eq!(g.art.hero, Some(c.join("hero.png")));
        assert_eq!(g.art.logo, Some(c.join("logo.png")));
        m.assert();
    }

    #[test]
    fn fill_from_cache_never_uses_network() {
        let d = tempfile::tempdir().unwrap();
        let c = d.path().join("steam_1");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("hero.jpg"), b"x").unwrap();
        let mut s = mockito::Server::new();
        let m = s.mock("GET", mockito::Matcher::Any).expect(0).create();
        let mut g = game(Source::Steam, "1", "A");
        resolver(d.path(), Some("k"), s.url()).fill_from_cache(&mut g);
        assert_eq!(g.art.hero, Some(c.join("hero.jpg")));
        assert_eq!(g.art.logo, None);
        m.assert();
    }

    fn steam_mocks(s: &mut mockito::Server) -> Vec<mockito::Mock> {
        let u = s.url();
        vec![
            s.mock("GET", "/heroes/steam/42")
                .match_header("authorization", "Bearer k")
                .with_body(format!(r#"{{"success":true,"data":[{{"url":"{u}/img/h.png"}}]}}"#))
                .create(),
            s.mock("GET", "/logos/steam/42")
                .with_body(format!(r#"{{"success":true,"data":[{{"url":"{u}/img/l.webp"}}]}}"#))
                .create(),
            s.mock("GET", "/img/h.png").with_body("HERO").create(),
            s.mock("GET", "/img/l.webp").with_body("LOGO").create(),
        ]
    }

    #[test]
    fn fetches_steam_hero_and_logo() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let ms = steam_mocks(&mut s);
        let mut g = game(Source::Steam, "42", "A");
        resolver(d.path(), Some("k"), s.url()).fill(&mut g);
        let h = g.art.hero.unwrap();
        let l = g.art.logo.unwrap();
        assert_eq!(h, d.path().join("steam_42").join("hero.png"));
        assert_eq!(l, d.path().join("steam_42").join("logo.webp"));
        assert_eq!(std::fs::read(h).unwrap(), b"HERO");
        assert_eq!(std::fs::read(l).unwrap(), b"LOGO");
        ms.iter().for_each(|m| m.assert());
    }

    #[test]
    fn searches_by_name_for_non_steam() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let u = s.url();
        let ms = [s.mock("GET", "/search/autocomplete/Ate%C5%9F%20Oyunu")
                .with_body(r#"{"success":true,"data":[{"id":7}]}"#)
                .create(),
            s.mock("GET", "/heroes/game/7")
                .with_body(format!(r#"{{"data":[{{"url":"{u}/h.jpg"}}]}}"#))
                .create(),
            s.mock("GET", "/logos/game/7")
                .with_body(format!(r#"{{"data":[{{"url":"{u}/l.png"}}]}}"#))
                .create(),
            s.mock("GET", "/h.jpg").with_body("H").create(),
            s.mock("GET", "/l.png").with_body("L").create()];
        let mut g = game(Source::Epic, "e1", "Ateş Oyunu");
        resolver(d.path(), Some("k"), u).fill(&mut g);
        assert!(g.art.hero.unwrap().ends_with("epic_e1/hero.jpg"));
        assert!(g.art.logo.is_some());
        ms.iter().for_each(|m| m.assert());
    }

    #[test]
    fn no_api_key_leaves_none() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let m = s.mock("GET", mockito::Matcher::Any).expect(0).create();
        let mut g = game(Source::Steam, "42", "A");
        resolver(d.path(), None, s.url()).fill(&mut g);
        assert_eq!(g.art, Art::default());
        m.assert();
    }

    #[test]
    fn http_404_leaves_none() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let _m = s.mock("GET", mockito::Matcher::Any).with_status(404).create();
        let mut g = game(Source::Steam, "42", "A");
        resolver(d.path(), Some("k"), s.url()).fill(&mut g);
        assert_eq!(g.art, Art::default());
    }

    #[test]
    fn sgdb_timeout_returns_none() {
        // Accepts connections but never responds.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let _hold = std::thread::spawn(move || {
            let held: Vec<_> = l.incoming().take(4).collect();
            std::thread::sleep(Duration::from_secs(8));
            drop(held);
        });
        let d = tempfile::tempdir().unwrap();
        let mut g = game(Source::Steam, "42", "A");
        let t = Instant::now();
        resolver(d.path(), Some("k"), url).fill(&mut g);
        assert!(t.elapsed() < Duration::from_secs(6), "took {:?}", t.elapsed());
        assert_eq!(g.art, Art::default());
    }

    fn epic_game(name: &str) -> Game {
        let mut g = game(Source::Epic, "app", name);
        g.launch = LaunchTarget::Uri {
            uri: "com.epicgames.launcher://apps/ns1%3Aitem1%3Aapp?action=launch&silent=true".into(),
        };
        g
    }

    fn epic_mock(s: &mut mockito::Server, images: &str) -> mockito::Mock {
        s.mock("GET", "/catalog/api/shared/namespace/ns1/bulk/items")
            .match_query(mockito::Matcher::UrlEncoded("id".into(), "item1".into()))
            .with_body(format!(r#"{{"item1":{{"keyImages":[{images}]}}}}"#))
            .create()
    }

    fn epic_resolver(d: &std::path::Path, u: String) -> ArtResolver {
        let mut r = resolver(d, None, "http://127.0.0.1:1".into());
        r.epic_url = u;
        r
    }

    #[test]
    fn epic_catalog_hero_and_logo() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let u = s.url();
        let ms = [epic_mock(
                &mut s,
                &format!(
                    r#"{{"type":"Thumbnail","url":"{u}/t.jpg"}},{{"type":"DieselGameBox","url":"{u}/h.jpg"}},{{"type":"DieselGameBoxLogo","url":"{u}/l.png"}}"#
                ),
            ),
            s.mock("GET", "/h.jpg").with_body("H").create(),
            s.mock("GET", "/l.png").with_body("L").create()];
        let mut g = epic_game("Among Us");
        epic_resolver(d.path(), u).fill(&mut g);
        assert_eq!(std::fs::read(g.art.hero.unwrap()).unwrap(), b"H");
        assert_eq!(std::fs::read(g.art.logo.unwrap()).unwrap(), b"L");
        ms.iter().for_each(|m| m.assert());
    }

    #[test]
    fn epic_catalog_falls_back_to_offer_image_wide() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let u = s.url();
        let _c = epic_mock(&mut s, &format!(r#"{{"type":"OfferImageWide","url":"{u}/o.jpg"}}"#));
        let _o = s.mock("GET", "/o.jpg").with_body("O").create();
        let mut g = epic_game("Among Us");
        epic_resolver(d.path(), u).fill(&mut g);
        assert_eq!(std::fs::read(g.art.hero.unwrap()).unwrap(), b"O");
    }

    fn store_mocks(s: &mut mockito::Server, name: &str) -> Vec<mockito::Mock> {
        vec![
            s.mock("GET", "/api/storesearch/")
                .match_query(mockito::Matcher::Any)
                .with_body(format!(r#"{{"total":1,"items":[{{"id":99,"name":"{name}"}}]}}"#))
                .create(),
            s.mock("GET", "/steam/apps/99/library_hero.jpg").with_body("H").create(),
            s.mock("GET", "/steam/apps/99/logo.png").with_body("L").create(),
        ]
    }

    fn store_resolver(d: &std::path::Path, u: String) -> ArtResolver {
        let mut r = resolver(d, Some("k"), "http://127.0.0.1:1".into());
        (r.store_url, r.cdn_url) = (u.clone(), u);
        r
    }

    #[test]
    fn steam_store_exact_name_match_only() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let _ms = store_mocks(&mut s, "ROBLOX: Deluxe");
        let mut g = game(Source::Roblox, "r", "Roblox");
        store_resolver(d.path(), s.url()).fill(&mut g);
        assert_eq!(g.art, Art::default()); // near-miss rejected
        let mut s = mockito::Server::new();
        let ms = store_mocks(&mut s, "Among  Us!");
        let mut g = game(Source::Manual, "m", "among us");
        store_resolver(d.path(), s.url()).fill(&mut g);
        assert!(g.art.hero.is_some() && g.art.logo.is_some());
        ms.iter().for_each(|m| m.assert());
    }

    #[test]
    fn steam_store_used_for_non_steam_only() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let m = s.mock("GET", mockito::Matcher::Any).expect(0).create();
        let mut g = game(Source::Steam, "5", "Among Us");
        store_resolver(d.path(), s.url()).fill(&mut g);
        m.assert();
    }

    #[test]
    fn sgdb_key_not_sent_to_keyless_sources() {
        let d = tempfile::tempdir().unwrap();
        let mut s = mockito::Server::new();
        let m = s
            .mock("GET", mockito::Matcher::Any)
            .match_header("authorization", mockito::Matcher::Missing)
            .expect_at_least(1)
            .with_body(r#"{"items":[]}"#)
            .create();
        let mut g = game(Source::Manual, "m", "X");
        store_resolver(d.path(), s.url()).fill(&mut g);
        m.assert();
    }
}
