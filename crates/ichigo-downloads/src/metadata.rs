use anyhow::Result;
use std::path::Path;

use ichigo_games::catalog::GameCatalogEntry;

pub use ichigo_installer::game::installed_version;
use ichigo_installer::game::{self, write_version};

/// Persist the installed version. Errors are propagated so a half-written install is never
/// reported as complete (the caller keeps the in-progress marker on failure).
pub(super) fn write_install_metadata(
    game: &GameCatalogEntry,
    destination: &Path,
    version: &str,
) -> Result<()> {
    if let Some(file) = game.version_file() {
        ichigo_installer::fsutil::atomic_write(
            &destination.join(&file.path),
            file.render(version).as_bytes(),
        )?;
    }
    // Written last: it takes precedence in `installed_version`.
    write_version(destination, version)?;
    Ok(())
}

/// Flag an install as in progress. Its presence after a crash makes the game resumable.
pub(super) fn begin_install(destination: &Path) -> Result<()> {
    Ok(game::begin_install(destination)?)
}

pub(super) fn finish_install(destination: &Path) -> Result<()> {
    Ok(game::finish_install(destination)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ichigo_games::catalog::by_id;

    fn write(id: &str) -> tempfile::TempDir {
        ichigo_games::fixtures::install();
        let dir = tempfile::tempdir().unwrap();
        write_install_metadata(by_id(id).unwrap(), dir.path(), "7.1.0").unwrap();
        dir
    }

    #[test]
    fn the_version_file_follows_the_manifest() {
        let dir = write("genshin-impact");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("config.ini")).unwrap(),
            "[general]\nchannel=1\ncps=hoyoverse_PC\ngame_version=7.1.0\nsub_channel=0\n"
        );
        assert_eq!(installed_version(dir.path()).as_deref(), Some("7.1.0"));
        assert!(!write("wuthering-waves").path().join("config.ini").exists());
    }
}
