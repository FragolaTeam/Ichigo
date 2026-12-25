//! Native Wayland for Proton, as an alternative to XWayland.
//!
//! Wine and Proton talk to the display through X11 by default, which on a Wayland desktop means
//! XWayland. Proton builds that ship Wine's `winewayland.drv` switch to it when the game's
//! environment has `PROTON_ENABLE_WAYLAND=1`, like AAGL's Wayland option does. What decides
//! whether that can work for a launch:
//!
//! * **The Wayland socket.** `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY` has to exist in the sandbox,
//!   where it only exists when the app was granted `--socket=wayland`.
//! * **The runner.** Proton Wineland enables Wayland by itself, so the launcher sets nothing
//!   for it and the option is meaningless (see `RunnerProvider::wayland_by_default`).
//! * **gamescope.** A game inside gamescope talks to gamescope's own display, not to the
//!   desktop's. gamescope only offers a Wayland socket to its clients with `--expose-wayland`,
//!   so without it the option would leave the game without any display.

use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

use super::GameLauncher;

/// Variable that makes a Proton build use its Wayland driver.
pub const ENABLE_VARIABLE: &str = "PROTON_ENABLE_WAYLAND";

/// What the launcher does about Wayland for one launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaylandPlan {
    /// Not asked for: the runner keeps its default (XWayland, except for Wineland).
    Off,
    /// Asked for and possible: `PROTON_ENABLE_WAYLAND=1` is set.
    Enabled,
    /// The runner uses Wayland on its own; nothing is set and the user's choice is ignored.
    RunnerDefault,
    /// Asked for, but there is no Wayland socket where the game runs; XWayland is used.
    NoSocket,
    /// Asked for, but the game runs inside gamescope without `--expose-wayland`; XWayland is used.
    GamescopeWithoutWayland,
}

impl WaylandPlan {
    /// Decides the plan. `gamescope_args` is `Some` when the game runs inside gamescope.
    /// `socket` is only consulted when it matters, so a launch that does not need it never
    /// pays for the probe.
    pub fn decide(
        requested: bool,
        runner_default: bool,
        gamescope_args: Option<&[String]>,
        socket: impl FnOnce() -> bool,
    ) -> Self {
        if runner_default {
            return Self::RunnerDefault;
        }
        if !requested {
            return Self::Off;
        }
        match gamescope_args {
            Some(args) if args.iter().any(|arg| arg == "--expose-wayland") => Self::Enabled,
            Some(_) => Self::GamescopeWithoutWayland,
            None if socket() => Self::Enabled,
            None => Self::NoSocket,
        }
    }

    /// Variables this plan adds to the game's environment.
    pub fn env(self) -> Vec<(String, String)> {
        match self {
            Self::Enabled => vec![(ENABLE_VARIABLE.to_owned(), "1".to_owned())],
            _ => Vec::new(),
        }
    }

    /// One line for the launch log.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Off => "off (XWayland)",
            Self::Enabled => "on (PROTON_ENABLE_WAYLAND=1)",
            Self::RunnerDefault => "the runner uses Wayland by default (nothing is set)",
            Self::NoSocket => "requested but NOT active (no Wayland socket where the game runs; XWayland is used)",
            Self::GamescopeWithoutWayland => "requested but NOT active (gamescope needs --expose-wayland in its arguments; XWayland is used)",
        }
    }
}

/// Path of the Wayland socket for the given `WAYLAND_DISPLAY` / `XDG_RUNTIME_DIR`, following
/// libwayland: the display defaults to `wayland-0`, an absolute value is the socket itself, and
/// without a runtime directory a relative one cannot be resolved.
fn socket_path(display: Option<&str>, runtime_dir: Option<&str>) -> Option<PathBuf> {
    let display = display
        .filter(|value| !value.is_empty())
        .unwrap_or("wayland-0");
    if display.starts_with('/') {
        return Some(PathBuf::from(display));
    }
    let runtime_dir = runtime_dir.filter(|value| !value.is_empty())?;
    Some(Path::new(runtime_dir).join(display))
}

fn is_socket(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.file_type().is_socket())
        .unwrap_or(false)
}

impl GameLauncher {
    /// Is there a Wayland socket in the sandbox (granted by `--socket=wayland`)?
    pub fn wayland_socket_available() -> bool {
        socket_path(
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
            std::env::var("XDG_RUNTIME_DIR").ok().as_deref(),
        )
        .is_some_and(|path| is_socket(&path))
    }

    /// What to tell the user when the option cannot be used because there is no Wayland socket.
    pub fn wayland_missing_message() -> String {
        ichigo_locale::fl!("settings-wayland-missing-sandbox")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn the_socket_path_follows_libwayland() {
        assert_eq!(
            socket_path(Some("wayland-1"), Some("/run/user/1000")),
            Some(PathBuf::from("/run/user/1000/wayland-1"))
        );
        // No display: libwayland tries `wayland-0`. An empty one counts as unset.
        for display in [None, Some("")] {
            assert_eq!(
                socket_path(display, Some("/run/user/1000")),
                Some(PathBuf::from("/run/user/1000/wayland-0"))
            );
        }
        // An absolute display is the socket itself and needs no runtime directory.
        assert_eq!(
            socket_path(Some("/tmp/wl.sock"), None),
            Some(PathBuf::from("/tmp/wl.sock"))
        );
        assert_eq!(socket_path(Some("wayland-0"), None), None);
        assert_eq!(socket_path(Some("wayland-0"), Some("")), None);
    }

    #[test]
    fn only_a_real_socket_counts() {
        let dir = std::env::temp_dir().join(format!("ichigo-wayland-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let regular = dir.join("regular");
        std::fs::write(&regular, "").unwrap();
        let socket = dir.join("wayland-test");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(is_socket(&socket));
        assert!(!is_socket(&regular), "a regular file is not a socket");
        assert!(!is_socket(&dir), "a directory is not a socket");
        assert!(!is_socket(&dir.join("missing")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_plan_follows_the_runner_the_socket_and_gamescope() {
        let plan = |requested, runner_default, gamescope: Option<&[String]>, socket| {
            WaylandPlan::decide(requested, runner_default, gamescope, || socket)
        };
        assert_eq!(plan(false, false, None, true), WaylandPlan::Off);
        assert_eq!(plan(true, false, None, true), WaylandPlan::Enabled);
        assert_eq!(plan(true, false, None, false), WaylandPlan::NoSocket);
        // Wineland: nothing to enable, whatever was stored.
        for requested in [false, true] {
            assert_eq!(
                plan(requested, true, None, false),
                WaylandPlan::RunnerDefault
            );
        }
        // gamescope brings its own display: the desktop's socket is irrelevant.
        let exposed = args(&["-f", "--expose-wayland"]);
        assert_eq!(
            plan(true, false, Some(&exposed), false),
            WaylandPlan::Enabled
        );
        let plain = args(&["-f"]);
        assert_eq!(
            plan(true, false, Some(&plain), true),
            WaylandPlan::GamescopeWithoutWayland
        );
        assert_eq!(plan(false, false, Some(&plain), true), WaylandPlan::Off);
    }

    #[test]
    fn the_socket_is_not_probed_when_it_does_not_matter() {
        let probe = || -> bool { panic!("the socket must not be probed") };
        WaylandPlan::decide(false, false, None, probe);
        WaylandPlan::decide(true, true, None, probe);
        WaylandPlan::decide(true, false, Some(&args(&["-f"])), probe);
    }

    #[test]
    fn only_an_enabled_plan_sets_the_variable() {
        assert_eq!(
            WaylandPlan::Enabled.env(),
            vec![("PROTON_ENABLE_WAYLAND".to_owned(), "1".to_owned())]
        );
        for plan in [
            WaylandPlan::Off,
            WaylandPlan::RunnerDefault,
            WaylandPlan::NoSocket,
            WaylandPlan::GamescopeWithoutWayland,
        ] {
            assert!(plan.env().is_empty(), "{plan:?}");
        }
    }

    #[test]
    fn every_missing_message_exists_in_both_languages() {
        for (language, source) in [
            ("en", include_str!("../../ichigo-locale/i18n/en/ichigo.ftl")),
            ("es", include_str!("../../ichigo-locale/i18n/es/ichigo.ftl")),
        ] {
            for id in [
                "settings-wayland-missing-sandbox",
                "settings-wayland-runner-default",
            ] {
                assert!(
                    source
                        .lines()
                        .any(|line| line.starts_with(&format!("{id} = "))),
                    "{id} is missing from the {language} translation"
                );
            }
            // The sandbox message has to name the permission the user must grant.
            assert!(source.contains("--socket=wayland"));
        }
    }
}
