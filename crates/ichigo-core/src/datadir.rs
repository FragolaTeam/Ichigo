//! Where the installed data files are, so the same binary runs from any installation tree
//! (`/app` in the Flatpak bundle, `/app/extra/ichigo` when shipped as extra-data).

use std::path::{Path, PathBuf};

/// File that proves a directory is Ichigo's data directory.
const MARKER: &str = "ichigo.gresource";

/// `<tree>/share/ichigo` when the running binary is `<tree>/bin/<name>` and the data is there,
/// else `compiled`, the directory Meson built in.
pub fn resolve_pkgdatadir(executable: Option<&Path>, compiled: &Path) -> PathBuf {
    executable
        .and_then(Path::parent)
        .filter(|bin| bin.file_name().is_some_and(|name| name == "bin"))
        .and_then(Path::parent)
        .map(|tree| tree.join("share").join("ichigo"))
        .filter(|data| data.join(MARKER).is_file())
        .unwrap_or_else(|| compiled.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ichigo-datadir-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("share/ichigo")).expect("scratch folder");
        dir
    }

    #[test]
    fn a_relocated_tree_uses_its_own_data() {
        let tree = scratch("relocated");
        std::fs::write(tree.join("share/ichigo").join(MARKER), b"x").expect("marker");
        let found = resolve_pkgdatadir(
            Some(&tree.join("bin/ichigo")),
            Path::new("/app/share/ichigo"),
        );
        assert_eq!(found, tree.join("share/ichigo"));
        let _ = std::fs::remove_dir_all(tree);
    }

    #[test]
    fn everything_else_uses_the_compiled_directory() {
        let tree = scratch("fallback");
        let compiled = Path::new("/app/share/ichigo");
        // No data next to the binary, a binary outside `bin/`, or an unknown path.
        for executable in [
            Some(tree.join("bin/ichigo")),
            Some(tree.join("ichigo")),
            None,
        ] {
            assert_eq!(
                resolve_pkgdatadir(executable.as_deref(), compiled),
                compiled
            );
        }
        let _ = std::fs::remove_dir_all(tree);
    }
}
