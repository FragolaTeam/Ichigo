//! Where gamescope comes from.
//!
//! The game runs in the launcher's sandbox, where a host binary cannot run (different glibc, Mesa
//! and Xwayland), so gamescope has to come from the
//! `org.freedesktop.Platform.VulkanLayer.gamescope` extension. It is only offered when that
//! extension is actually installed.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::GameLauncher;

/// Flatpak extension that provides gamescope inside the sandbox.
pub(crate) const EXTENSION_ID: &str = "org.freedesktop.Platform.VulkanLayer.gamescope";

/// Where Flatpak mounts the Vulkan-layer extensions: under the app (declared in the manifest) or
/// under the runtime (when the runtime itself declares the extension point).
const EXTENSION_BASES: [&str; 2] = ["/app/lib/extensions/vulkan", "/usr/lib/extensions/vulkan"];

/// The gamescope that a launch will use: the binary shipped by the Flatpak extension,
/// addressed by its full path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GamescopeSource(pub PathBuf);

impl GamescopeSource {
    /// What goes in front of gamescope's own options.
    pub fn program(&self) -> OsString {
        self.0.clone().into()
    }

    /// Short description for the launch log.
    pub fn describe(&self, game_env: &BTreeMap<String, String>) -> String {
        let binary = self.0.display();
        if Self::uses_x11_backend(game_env) {
            format!("Flatpak extension ({binary}), X11/SDL backend")
        } else {
            format!("Flatpak extension ({binary})")
        }
    }

    /// The extension's gamescope runs on X11 (`--backend sdl` + `SDL_VIDEODRIVER=x11`) instead
    /// of its Wayland backend, unless the game's environment asks for another backend with
    /// `ICHIGO_GAMESCOPE_BACKEND=wayland` (or `auto`).
    ///
    /// Why: in windowed mode the Wayland backend draws the window frame through libdecor's GTK
    /// plugin. That GTK instance loads its icons with glycin, which starts a loader through
    /// `flatpak-spawn --sandbox`; inside the launcher's own sandbox that loader exits at once,
    /// GTK treats the failed fallback icon as fatal (`Gtk:ERROR ... image-missing.svg`) and
    /// gamescope dies with SIGABRT a second after starting, taking the game with it. The X11
    /// backend needs neither libdecor nor GTK (the manifest grants the X socket).
    fn uses_x11_backend(game_env: &BTreeMap<String, String>) -> bool {
        !matches!(
            game_env
                .get("ICHIGO_GAMESCOPE_BACKEND")
                .map(|value| value.trim().to_ascii_lowercase())
                .as_deref(),
            Some("wayland" | "auto")
        )
    }

    /// Options that go in front of the user's own gamescope options, so those can still
    /// override them.
    pub(super) fn leading_options(&self, game_env: &BTreeMap<String, String>) -> Vec<String> {
        if Self::uses_x11_backend(game_env) {
            vec!["--backend".to_owned(), "sdl".to_owned()]
        } else {
            Vec::new()
        }
    }

    /// Environment gamescope needs besides its options. A variable the user set for the game
    /// is never overridden.
    pub(super) fn extra_env(&self, game_env: &BTreeMap<String, String>) -> Vec<(String, String)> {
        if Self::uses_x11_backend(game_env) && !game_env.contains_key("SDL_VIDEODRIVER") {
            vec![("SDL_VIDEODRIVER".to_owned(), "x11".to_owned())]
        } else {
            Vec::new()
        }
    }
}

/// `<base>/<layer>/bin/<binary>` of the first base that has an executable one. Shared with the
/// MangoHud extension, which is mounted the same way.
pub(super) fn extension_binary(layer: &str, binary: &str) -> Option<PathBuf> {
    extension_binary_in(&EXTENSION_BASES.map(PathBuf::from), layer, binary)
}

fn extension_binary_in(bases: &[PathBuf], layer: &str, binary: &str) -> Option<PathBuf> {
    bases
        .iter()
        .map(|base| base.join(layer).join("bin").join(binary))
        .find(|path| is_executable_file(path))
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

impl GameLauncher {
    /// The gamescope extension's binary, if the extension is installed.
    pub fn gamescope_extension_binary() -> Option<PathBuf> {
        extension_binary("gamescope", "gamescope")
    }

    /// Is gamescope available? Only with `org.freedesktop.Platform.VulkanLayer.gamescope`.
    pub fn gamescope_available() -> bool {
        Self::gamescope_extension_binary().is_some()
    }

    /// The full `gamescope <options> --` prefix that wraps the Proton / runtime chain.
    pub(super) fn gamescope_prefix(source: &GamescopeSource, options: &[String]) -> Vec<OsString> {
        let mut prefix: Vec<OsString> = vec![source.program()];
        prefix.extend(options.iter().map(OsString::from));
        prefix.push("--".into());
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_executable_extension_binary() {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("ichigo-extension-test-{}", std::process::id()));
        let first = base.join("first");
        let second = base.join("second");
        for root in [&first, &second] {
            std::fs::create_dir_all(root.join("layer").join("bin")).unwrap();
        }
        // Present but not executable: skipped.
        let skipped = first.join("layer").join("bin").join("tool");
        std::fs::write(&skipped, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&skipped, std::fs::Permissions::from_mode(0o644)).unwrap();
        let wanted = second.join("layer").join("bin").join("tool");
        std::fs::write(&wanted, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&wanted, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(
            extension_binary_in(&[first, second], "layer", "tool"),
            Some(wanted)
        );
        assert_eq!(
            extension_binary_in(&[base.join("nowhere")], "layer", "tool"),
            None
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
