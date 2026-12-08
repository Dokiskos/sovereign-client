//! FPS profiles: what to change around a game launch, and the apply / revert engine.
pub mod engine;
pub mod journal;
pub mod ops;
pub mod profile;

pub use engine::Engine;
pub use journal::{Change, Journal};
pub use ops::{SystemOps, WindowsOps};
pub use profile::{is_protected_process, Priority, Profile};
