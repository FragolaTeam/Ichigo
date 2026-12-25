//! Where MangoHud comes from.
//!
//! MangoHud is not a toggle like gamescope: the user asks for it by writing `mangohud` in the
//! game's *command prefix*. The launcher does **not** run the `mangohud` script, though. That
//! script puts `LD_PRELOAD=libMangoHud.so` on everything it starts, and in front of the Steam
//! Linux Runtime / pressure-vessel chain the preload lands in the runtime's own helpers, which
//! then crash with a segmentation fault (exit status 139) a second after starting. Games run by
//! Proton draw through Vulkan (DXVK, VKD3D), where MangoHud is an implicit Vulkan layer that only
//! needs `MANGOHUD=1`; so the word (also as a path such as `/usr/bin/mangohud`) is removed from
//! the prefix and the variable is set instead
//! (see the `prefix` module). What this module still decides is whether MangoHud is installed
//! where the game runs: the game runs in the launcher's sandbox, where a host binary cannot run
//! (different glibc and Mesa), so MangoHud has to come from the
//! `org.freedesktop.Platform.VulkanLayer.MangoHud` extension, which also provides the layer.
//!
//! When the command prefix asks for MangoHud and the extension is not installed,
//! the launch is refused with a message that says what to install (see
//! [`GameLauncher::mangohud_missing_message`]) instead of failing with a bare "No such file".

use std::path::{Path, PathBuf};

use super::gamescope::extension_binary;
use super::GameLauncher;

/// Flatpak extension that provides MangoHud inside the sandbox.
pub(crate) const EXTENSION_ID: &str = "org.freedesktop.Platform.VulkanLayer.MangoHud";

/// Short description of the extension's `mangohud` binary for the launch log.
pub(super) fn describe(binary: &Path) -> String {
    format!(
        "Flatpak extension ({}), Vulkan layer, MANGOHUD=1",
        binary.display()
    )
}

/// Must the launcher add `MANGOHUD=1` to the game's environment? Not when `--mangoapp` is in
/// use (gamescope sets the layer up itself and a second one would draw the overlay twice), and
/// not when the user already set `MANGOHUD` (to `0`, say, or to a value of their own).
pub(super) fn needs_layer_variable(env: &[(String, String)], gamescope_mangoapp: bool) -> bool {
    !gamescope_mangoapp && !env.iter().any(|(key, _)| key == "MANGOHUD")
}

impl GameLauncher {
    /// The MangoHud extension's binary, if the extension is installed.
    pub fn mangohud_extension_binary() -> Option<PathBuf> {
        extension_binary("MangoHud", "mangohud")
    }

    /// Is MangoHud available? Only with `org.freedesktop.Platform.VulkanLayer.MangoHud`.
    pub fn mangohud_available() -> bool {
        Self::mangohud_extension_binary().is_some()
    }

    /// Does this command prefix text (as typed in the settings) ask for MangoHud?
    pub fn wrapper_uses_mangohud(wrapper: &str) -> bool {
        super::prefix::CommandPrefix::parse(wrapper).mangohud
    }

    /// What to tell the user when the command prefix asks for MangoHud and it is not there.
    pub fn mangohud_missing_message() -> String {
        ichigo_locale::fl!("mangohud-missing-sandbox")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layer_variable_yields_to_the_user_and_to_mangoapp() {
        let env = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert!(needs_layer_variable(&env(&[("WINEPREFIX", "/x")]), false));
        assert!(!needs_layer_variable(&env(&[("MANGOHUD", "0")]), false));
        assert!(!needs_layer_variable(&env(&[]), true));
    }

    #[test]
    fn the_missing_message_exists_in_both_languages() {
        for (language, source) in [
            ("en", include_str!("../../ichigo-locale/i18n/en/ichigo.ftl")),
            ("es", include_str!("../../ichigo-locale/i18n/es/ichigo.ftl")),
        ] {
            assert!(
                source
                    .lines()
                    .any(|line| line.starts_with("mangohud-missing-sandbox = ")),
                "mangohud-missing-sandbox is missing from the {language} translation"
            );
            // The sandbox message has to name the extension the user must install.
            assert!(source.contains(EXTENSION_ID));
        }
    }
}
