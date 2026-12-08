use std::path::{Path, PathBuf};

use keyvalues_parser::Vdf;

pub struct SteamProfile {
    pub name: String,
    pub avatar: Option<PathBuf>,
}

/// The Steam account used last: `MostRecent` = 1, else the highest `Timestamp`, else the first.
pub fn steam_profile(steam_root: &Path) -> Option<SteamProfile> {
    let text = std::fs::read_to_string(steam_root.join("config/loginusers.vdf")).ok()?;
    let vdf = keyvalues_parser::parse(&text).map(Vdf::from).ok()?;
    let users = vdf.value.get_obj()?;
    let field = |u: &keyvalues_parser::Obj, k: &str| u.get(k)?.first()?.get_str().map(str::to_owned);
    let (id, user) = users
        .iter()
        .flat_map(|(id, vs)| vs.iter().filter_map(move |v| Some((id.as_ref(), v.get_obj()?))))
        .max_by_key(|(_, u)| {
            let ts = field(u, "Timestamp").and_then(|t| t.parse::<u64>().ok()).unwrap_or(0);
            (field(u, "MostRecent").as_deref() == Some("1"), ts)
        })?;
    let avatar = Some(steam_root.join("config/avatarcache").join(format!("{id}.png"))).filter(|p| p.is_file());
    Some(SteamProfile { name: field(user, "PersonaName")?, avatar })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(vdf: Option<&str>) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("config")).unwrap();
        if let Some(v) = vdf {
            std::fs::write(d.path().join("config/loginusers.vdf"), v).unwrap();
        }
        d
    }

    fn user(id: &str, name: &str, recent: &str, ts: &str) -> String {
        format!("\"{id}\" {{ \"PersonaName\" \"{name}\" \"MostRecent\" \"{recent}\" \"Timestamp\" \"{ts}\" }}")
    }

    #[test]
    fn picks_most_recent_user() {
        let d = root(Some(&format!("\"users\" {{ {} {} }}", user("1", "Eski", "0", "999"), user("2", "Doki", "1", "5"))));
        assert_eq!(steam_profile(d.path()).unwrap().name, "Doki");
    }

    #[test]
    fn falls_back_to_latest_timestamp() {
        let d = root(Some(&format!("\"users\" {{ {} {} }}", user("1", "Eski", "0", "10"), user("2", "Yeni", "0", "20"))));
        assert_eq!(steam_profile(d.path()).unwrap().name, "Yeni");
    }

    #[test]
    fn avatar_none_when_missing() {
        let d = root(Some(&format!("\"users\" {{ {} }}", user("7", "Doki", "1", "1"))));
        assert!(steam_profile(d.path()).unwrap().avatar.is_none());
        std::fs::create_dir_all(d.path().join("config/avatarcache")).unwrap();
        std::fs::write(d.path().join("config/avatarcache/7.png"), b"x").unwrap();
        assert!(steam_profile(d.path()).unwrap().avatar.is_some());
    }

    #[test]
    fn none_without_loginusers() {
        assert!(steam_profile(root(None).path()).is_none());
    }
}
