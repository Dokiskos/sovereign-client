use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Steam,
    Epic,
    Gog,
    Riot,
    Minecraft,
    Roblox,
    Ubisoft,
    Ea,
    Battlenet,
    Xbox,
    Manual,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Steam => "steam",
            Source::Epic => "epic",
            Source::Gog => "gog",
            Source::Riot => "riot",
            Source::Minecraft => "minecraft",
            Source::Roblox => "roblox",
            Source::Ubisoft => "ubisoft",
            Source::Ea => "ea",
            Source::Battlenet => "battlenet",
            Source::Xbox => "xbox",
            Source::Manual => "manual",
        }
    }
}

/// "<source>:<native id>", e.g. "steam:1091500".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameId(pub String);

impl GameId {
    pub fn new(source: Source, native: &str) -> Self {
        Self(format!("{}:{}", source.as_str(), native))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LaunchTarget {
    Uri { uri: String },
    Exe { path: PathBuf, args: Vec<String> },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Art {
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    /// 640 px wide thumbnail of `hero` for grid cards (generated, not scanned).
    #[serde(default)]
    pub card: Option<PathBuf>,
    /// "#rrggbb" dominant color of `card` (else `hero`), for buttons and tints (generated).
    #[serde(default)]
    pub accent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub id: GameId,
    pub name: String,
    pub source: Source,
    pub install_dir: PathBuf,
    pub launch: LaunchTarget,
    pub art: Art,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_id_format() {
        assert_eq!(GameId::new(Source::Steam, "1091500").0, "steam:1091500");
        assert_eq!(GameId::new(Source::Manual, "abc").0, "manual:abc");
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn serde_names_match_as_str() {
        use Source::*;
        for s in [Steam, Epic, Gog, Riot, Minecraft, Roblox, Ubisoft, Ea, Battlenet, Xbox, Manual] {
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{}\"", s.as_str()));
        }
    }
}
