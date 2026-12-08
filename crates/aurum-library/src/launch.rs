//! Game launching. Does not wait for the child.
use crate::{Game, LaunchTarget};
use std::{io, process::Command};

pub fn build_command(game: &Game) -> Command {
    match &game.launch {
        // explorer.exe, not `cmd /C start`: cmd splits URIs on `&` (Epic).
        LaunchTarget::Uri { uri } => {
            let mut c = Command::new("explorer.exe");
            c.arg(uri);
            c
        }
        LaunchTarget::Exe { path, args } => {
            let mut c = Command::new(path);
            c.args(args);
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                c.current_dir(dir);
            }
            c
        }
    }
}

pub fn launch(game: &Game) -> io::Result<()> {
    build_command(game).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Art, Game, GameId, LaunchTarget, Source};
    use std::ffi::OsStr;
    use std::path::PathBuf;

    fn game(launch: LaunchTarget) -> Game {
        Game {
            id: GameId::new(Source::Manual, "1"),
            name: "G".into(),
            source: Source::Manual,
            install_dir: PathBuf::new(),
            launch,
            art: Art::default(),
        }
    }

    #[test]
    fn uri_command_uses_explorer() {
        let uri = "com.epicgames.launcher://apps/x?action=launch&silent=true";
        let c = build_command(&game(LaunchTarget::Uri { uri: uri.into() }));
        assert_eq!(c.get_program(), "explorer.exe");
        assert_eq!(c.get_args().collect::<Vec<_>>(), [OsStr::new(uri)]);
    }

    #[test]
    fn exe_command_sets_cwd_and_args() {
        let p = PathBuf::from(r"C:\Games\Foo\foo.exe");
        let c = build_command(&game(LaunchTarget::Exe { path: p.clone(), args: vec!["-a".into(), "b c".into()] }));
        assert_eq!(c.get_program(), p.as_os_str());
        assert_eq!(c.get_args().collect::<Vec<_>>(), [OsStr::new("-a"), OsStr::new("b c")]);
        assert_eq!(c.get_current_dir(), Some(PathBuf::from(r"C:\Games\Foo").as_path()));
    }
}
