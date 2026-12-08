pub mod paths;
pub mod profile;

pub use paths::McPaths;
pub use profile::{new_profile_id, Loader, McProfile, PackOrigin, ProfileKind, ProfileStore};
pub mod crash;
pub mod curseforge;
pub mod doki_client;
pub mod error;
pub mod fabric_deps;
pub mod loader;
pub mod modrinth;
pub mod mods;
pub mod mojang;
pub mod mrpack;
pub mod packs;
pub mod server;
pub mod servers;
pub mod worlds;
pub mod official;
pub mod version;

pub use crash::{latest_crash, CrashSummary};
pub use doki_client::{
    doki_client_optional_info, doki_client_versions, install_doki_client, install_doki_client_with, DokiClientVersion,
    OptionalInfo, OptionalMod,
};
pub use error::McError;
pub use loader::{install, loader_versions, JavaFinder, LoaderMeta};
pub use mojang::Mojang;
pub use official::Official;
pub use version::cmp_mc;
