//! Video codecs for games that play movies (Genshin Impact's character demos, cutscenes...).
//!
//! Wine plays those movies through GStreamer (`winegstreamer`), and they are H.264 + AAC. The
//! GNOME runtime ships GStreamer and `gst-libav`, but its `libavcodec` is the stripped one with
//! no H.264 decoder (patents). The complete one comes from the runtime extension
//! `org.freedesktop.Platform.codecs-extra` (`ffmpeg-full` up to freedesktop 24.08). From 25.08
//! on the runtime itself declares and auto-installs it, so the app's manifest needs nothing; the
//! runtime's own `gst-libav` then finds the full `libavcodec` and the movies play.
//!
//! The extension can be missing, though (a sandbox without access to Flathub, a manual
//! installation, GNOME Builder's runtime).
//!
//! Having the decoder in the sandbox is not enough, though. Proton sets
//! `GST_PLUGIN_SYSTEM_PATH_1_0` to its own plugin folders, which *replaces* GStreamer's default
//! system path, so Wine never looks at the runtime's `/usr/lib/x86_64-linux-gnu/gstreamer-1.0`.
//! The plugins that Proton ships are built for Valve's own runtime: its `libgstlibav.so`
//! needs `libvpx.so.9`, `libnettle.so.8`... which do not exist in the sandbox, so it fails to
//! load and Wine ends up with no H.264 decoder (`GStreamer-WARNING: Failed to load plugin ...
//! libgstlibav.so: libvpx.so.9`). [`GameLauncher::gstreamer_plugin_env`] fixes that by handing
//! Wine the sandbox's own `libgstlibav.so` through `GST_PLUGIN_PATH_1_0`, which Proton leaves
//! alone and GStreamer scans first.
//!
//! The module also asks GStreamer whether an H.264 decoder exists and reports the answer, so a
//! missing extension shows up in the log with the fix instead of as a silent black screen.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tracing::{info, warn};

use super::GameLauncher;

/// Flatpak extension with the complete FFmpeg (`org.freedesktop.Platform.ffmpeg-full` before 25.08).
pub(crate) const EXTENSION_ID: &str = "org.freedesktop.Platform.codecs-extra";

/// GStreamer element that decodes H.264 (from `gst-libav`, backed by FFmpeg).
const H264_DECODER: &str = "avdec_h264";

/// Name of the plugin file that carries the FFmpeg decoders.
const LIBAV_PLUGIN: &str = "libgstlibav.so";

/// Where the sandbox's GStreamer plugins live (the runtime, and an app-provided folder).
const PLUGIN_DIRS: [&str; 2] = [
    "/app/lib/gstreamer-1.0",
    "/usr/lib/x86_64-linux-gnu/gstreamer-1.0",
];

/// Environment variable that adds plugin folders without replacing the system path.
const PLUGIN_PATH_VARIABLE: &str = "GST_PLUGIN_PATH_1_0";

/// What the launcher knows about video codecs for one launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CodecSupport {
    /// The sandbox's GStreamer has an H.264 decoder.
    Available,
    /// The sandbox's GStreamer has no H.264 decoder: in-game videos will not play.
    Missing,
    /// `gst-inspect-1.0` could not be run, so nothing can be said.
    Unknown,
}

impl CodecSupport {
    /// Line for the launch log header.
    pub fn describe(&self) -> String {
        match self {
            Self::Available => format!("H.264 decoder ({H264_DECODER}) found in the sandbox"),
            Self::Missing => format!(
                "NOT available: no H.264 decoder ({H264_DECODER}) in the sandbox, in-game videos will not play. Install {EXTENSION_ID} with: {}",
                Self::install_command()
            ),
            Self::Unknown => "could not be checked (gst-inspect-1.0 did not run)".to_owned(),
        }
    }

    pub fn install_command() -> String {
        format!("flatpak install flathub {EXTENSION_ID}")
    }
}

/// Reads the result of `gst-inspect-1.0 <element>`: it exits with 0 when the element exists
/// and 1 when it does not. Anything else (killed, not found) says nothing.
pub(super) fn support_from_status(code: Option<i32>) -> CodecSupport {
    match code {
        Some(0) => CodecSupport::Available,
        Some(1) => CodecSupport::Missing,
        _ => CodecSupport::Unknown,
    }
}

/// The first of `dirs` that holds the libav plugin, as the path of the plugin file.
pub(super) fn libav_plugin_in(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(LIBAV_PLUGIN))
        .find(|plugin| plugin.is_file())
}

/// `dir` in front of what the variable already holds, without repeating it.
pub(super) fn prepend_plugin_dir(existing: Option<&str>, dir: &Path) -> String {
    let dir = dir.to_string_lossy();
    let mut entries = vec![dir.to_string()];
    entries.extend(
        existing
            .unwrap_or_default()
            .split(':')
            .filter(|entry| !entry.is_empty() && *entry != dir)
            .map(str::to_owned),
    );
    entries.join(":")
}

/// Folder that holds only a link to the sandbox's libav plugin. Pointing GStreamer at it, and not
/// at the whole runtime folder, adds the decoders and nothing else, so Proton's other bundled
/// plugins keep working as they do today.
fn plugin_link_dir() -> PathBuf {
    ichigo_core::settings::data_dir().join("gstreamer-plugins")
}

/// Links `plugin` into [`plugin_link_dir`] (replacing an older link) and returns that folder.
fn link_plugin(plugin: &Path) -> std::io::Result<PathBuf> {
    let dir = plugin_link_dir();
    std::fs::create_dir_all(&dir)?;
    let link = dir.join(LIBAV_PLUGIN);
    if link.symlink_metadata().is_ok() {
        std::fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(plugin, &link)?;
    Ok(dir)
}

impl GameLauncher {
    /// `GST_PLUGIN_PATH_1_0` for the game, so Wine uses the runtime's `libgstlibav.so` (see the
    /// module documentation). Empty when the sandbox has no libav plugin.
    pub(super) fn gstreamer_plugin_env() -> Vec<(String, String)> {
        let dirs: Vec<PathBuf> = PLUGIN_DIRS.iter().map(PathBuf::from).collect();
        let Some(plugin) = libav_plugin_in(&dirs) else {
            warn!(
                "[launch] {LIBAV_PLUGIN} was not found in the sandbox; in-game videos may not play"
            );
            return Vec::new();
        };
        match link_plugin(&plugin) {
            Ok(dir) => {
                info!(
                    "[launch] gstreamer: {} offered to Wine ({})",
                    plugin.display(),
                    dir.display()
                );
                let value =
                    prepend_plugin_dir(std::env::var(PLUGIN_PATH_VARIABLE).ok().as_deref(), &dir);
                vec![(PLUGIN_PATH_VARIABLE.to_owned(), value)]
            }
            Err(error) => {
                warn!("[launch] could not link {LIBAV_PLUGIN} for Wine: {error}");
                Vec::new()
            }
        }
    }

    /// Video codec situation of the sandbox.
    pub(super) fn codec_support() -> CodecSupport {
        match Command::new("gst-inspect-1.0")
            .arg(H264_DECODER)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) => support_from_status(status.code()),
            Err(_) => CodecSupport::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gst_inspect_exit_codes_map_to_a_state() {
        assert_eq!(support_from_status(Some(0)), CodecSupport::Available);
        assert_eq!(support_from_status(Some(1)), CodecSupport::Missing);
        assert_eq!(support_from_status(Some(127)), CodecSupport::Unknown);
        assert_eq!(support_from_status(None), CodecSupport::Unknown);
    }

    #[test]
    fn the_plugin_dir_goes_first_and_is_not_repeated() {
        let dir = Path::new("/data/gstreamer-plugins");
        assert_eq!(prepend_plugin_dir(None, dir), "/data/gstreamer-plugins");
        assert_eq!(prepend_plugin_dir(Some(""), dir), "/data/gstreamer-plugins");
        assert_eq!(
            prepend_plugin_dir(Some("/a:/data/gstreamer-plugins:/b"), dir),
            "/data/gstreamer-plugins:/a:/b"
        );
    }

    #[test]
    fn the_libav_plugin_is_found_by_file_name() {
        let empty = std::env::temp_dir().join(format!("ichigo-gst-empty-{}", std::process::id()));
        let full = std::env::temp_dir().join(format!("ichigo-gst-full-{}", std::process::id()));
        for dir in [&empty, &full] {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).expect("test directory");
        }
        std::fs::write(full.join(LIBAV_PLUGIN), b"").expect("test file");
        let dirs = vec![
            PathBuf::from("/definitely/not/here"),
            empty.clone(),
            full.clone(),
        ];
        assert_eq!(libav_plugin_in(&dirs), Some(full.join(LIBAV_PLUGIN)));
        assert_eq!(libav_plugin_in(&dirs[..2]), None);
        let _ = std::fs::remove_dir_all(empty);
        let _ = std::fs::remove_dir_all(full);
    }

    #[test]
    fn a_missing_decoder_says_how_to_install_it() {
        let text = CodecSupport::Missing.describe();
        assert!(text.contains("flatpak install flathub org.freedesktop.Platform.codecs-extra"));
        assert!(!CodecSupport::Unknown.describe().contains("NOT"));
    }
}
