//! Where the launcher can (and cannot) reach a folder.
//!
//! Inside a Flatpak sandbox the launcher only sees the folders its permissions share with it.
//! A game folder outside them is simply *not there* for the launcher and for the game, and the
//! failure shows up late and far from its cause ("executable not found", Wine errors, a failed
//! install). This module answers the question early and with a reason:
//!
//! * [`diagnose`] looks at a folder the way the sandboxed process does: it really tries to read
//!   and write it. That *probe* is the authority. The permission list of the sandbox
//!   (`/.flatpak-info`) is only used to explain a failure and to suggest the right fix.
//! * [`Location`] is how a chosen folder is stored. The file chooser of a sandboxed app hands
//!   back a path inside the *document portal* (`/run/user/<uid>/doc/<id>/<name>`) when the folder
//!   is not shared. That path is private to the sandbox, tied to one portal entry, and does not
//!   mean anything on the host. A [`Location`] keeps the real host path (what the user knows and
//!   what survives a later `flatpak override`) and, next to it, the portal path to use while
//!   the host path is not reachable.
//!
//! Everything here is plain `std`: no GTK, no D-Bus. Without a `/.flatpak-info` (unit tests) no
//! permission list is known, so only the real probe (does it exist, can it be written) remains.

use std::ffi::{CString, OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use crate::settings::APP_ID;

// ---------------------------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------------------------

/// Makes `path` absolute and tidy without touching the disk: a leading `~` becomes the home
/// folder, `.` and `//` disappear, `..` is applied to the text and a trailing `/` is dropped.
/// A relative path stays relative (it is reported as [`Status::NotAbsolute`]).
///
/// Symbolic links are *not* resolved: a folder reached through a link keeps the name the user
/// gave it.
pub fn normalize(path: &Path) -> PathBuf {
    let expanded = expand_tilde(path);
    let mut out = PathBuf::new();
    for component in expanded.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                // `/..` is `/`; a relative path keeps the `..` it cannot resolve.
                match out.components().next_back() {
                    Some(Component::Normal(_)) => {
                        out.pop();
                    }
                    Some(Component::RootDir) => {}
                    _ => out.push(".."),
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn expand_tilde(path: &Path) -> PathBuf {
    let mut parts = path.components();
    match parts.next() {
        Some(Component::Normal(first)) if first == "~" => {
            let mut home = home_dir();
            home.extend(parts);
            home
        }
        _ => path.to_path_buf(),
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The user's id, read from the owner of `/proc/self`.
fn current_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(1000)
}

// ---------------------------------------------------------------------------------------------
// Document portal paths
// ---------------------------------------------------------------------------------------------

/// A path inside the document portal, split into the entry's root and what is below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalPath {
    /// `/run/user/<uid>/doc/<id>`
    pub root: PathBuf,
    /// The path below the root; its first component is the name of the shared file or folder.
    pub rest: PathBuf,
}

/// Splits `path` when it lives in the document portal: `/run/user/<uid>/doc/<id>/...` (the
/// mount point inside a sandbox) or the older `/run/flatpak/doc/<id>/...`.
pub fn portal_split(path: &Path) -> Option<PortalPath> {
    let mut parts = path.components();
    if parts.next()? != Component::RootDir {
        return None;
    }
    let first = parts.next()?;
    let mut root = PathBuf::from("/");
    root.push(first.as_os_str());
    if first.as_os_str() == "run" {
        let second = parts.next()?;
        root.push(second.as_os_str());
        match second.as_os_str().to_str()? {
            "user" => {
                let uid = parts.next()?;
                if uid.as_os_str().to_str()?.parse::<u32>().is_err() {
                    return None;
                }
                root.push(uid.as_os_str());
                let doc = parts.next()?;
                if doc.as_os_str() != "doc" {
                    return None;
                }
                root.push(doc.as_os_str());
            }
            "flatpak" => {
                let doc = parts.next()?;
                if doc.as_os_str() != "doc" {
                    return None;
                }
                root.push(doc.as_os_str());
            }
            _ => return None,
        }
    } else {
        return None;
    }
    // Document ids are short hexadecimal-ish names; anything else is not a portal entry.
    let id = parts.next()?;
    let id_text = id.as_os_str().to_str()?;
    if id_text.is_empty() || !id_text.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    root.push(id.as_os_str());
    let rest: PathBuf = parts.collect();
    Some(PortalPath { root, rest })
}

pub fn is_portal_path(path: &Path) -> bool {
    portal_split(path).is_some()
}

/// Name of the extended attribute through which the document portal tells the host path of an
/// entry it shares.
const HOST_PATH_XATTR: &str = "user.document-portal.host-path";

/// The real path on the host behind a document portal path, as the portal reports it.
///
/// `None` when the path is not a portal path or the portal does not say (older versions, or an
/// entry that cannot be read any more). The deepest entry that answers wins, and the part of the
/// path below it is appended.
pub fn portal_host_path(path: &Path) -> Option<PathBuf> {
    let split = portal_split(path)?;
    // Candidates, deepest first, never shallower than `<id>/<name>`: the id directory itself is
    // the portal's bookkeeping, not the shared folder.
    let rest: Vec<&OsStr> = split
        .rest
        .components()
        .filter_map(|c| match c {
            Component::Normal(part) => Some(part),
            _ => None,
        })
        .collect();
    if rest.is_empty() {
        return None;
    }
    for keep in (1..=rest.len()).rev() {
        let mut candidate = split.root.clone();
        candidate.extend(&rest[..keep]);
        if let Some(host) = read_xattr(&candidate, HOST_PATH_XATTR) {
            let mut host = PathBuf::from(host);
            if !host.is_absolute() {
                return None;
            }
            host.extend(&rest[keep..]);
            return Some(normalize(&host));
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn read_xattr(path: &Path, name: &str) -> Option<OsString> {
    use std::os::raw::{c_char, c_void};

    extern "C" {
        fn getxattr(
            path: *const c_char,
            name: *const c_char,
            value: *mut c_void,
            size: usize,
        ) -> isize;
    }

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let c_name = CString::new(name).ok()?;
    let mut buffer = vec![0u8; 4096];
    // SAFETY: both strings are valid and NUL-terminated for the whole call, and `buffer` is
    // writable for exactly `buffer.len()` bytes.
    let length = unsafe {
        getxattr(
            c_path.as_ptr(),
            c_name.as_ptr(),
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len(),
        )
    };
    if length <= 0 {
        return None;
    }
    buffer.truncate(length as usize);
    // The value may carry a terminating NUL.
    while buffer.last() == Some(&0) {
        buffer.pop();
    }
    (!buffer.is_empty()).then(|| OsString::from_vec(buffer))
}

#[cfg(not(target_os = "linux"))]
fn read_xattr(_path: &Path, _name: &str) -> Option<OsString> {
    None
}

// ---------------------------------------------------------------------------------------------
// What the sandbox shares
// ---------------------------------------------------------------------------------------------

/// How much of a folder the sandbox's permissions give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    ReadWrite,
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// A folder and everything below it.
    Tree(PathBuf),
    /// `--filesystem=host`: the whole file system apart from what Flatpak always hides.
    Host,
}

/// The `filesystems` permission of the running sandbox (`[Context]` of `/.flatpak-info`, which
/// already holds the manifest, the user's overrides and the command line merged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPermissions {
    allowed: Vec<(Scope, Grant)>,
    denied: Vec<PathBuf>,
    home: PathBuf,
    app_id: String,
}

/// Folders Flatpak never exposes through `--filesystem=host`.
const HOST_HIDDEN: &[&str] = &[
    "/app", "/bin", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/libx32", "/proc", "/sbin",
    "/sys", "/usr",
];

impl SandboxPermissions {
    /// The permissions of this process, or `None` when `/.flatpak-info` cannot be read.
    pub fn current() -> Option<&'static SandboxPermissions> {
        static CURRENT: OnceLock<Option<SandboxPermissions>> = OnceLock::new();
        CURRENT
            .get_or_init(|| {
                let text = std::fs::read_to_string("/.flatpak-info").ok()?;
                Some(Self::parse(&text, &HostDirs::detect()))
            })
            .as_ref()
    }

    /// Parses the text of a `.flatpak-info` file.
    pub fn parse(text: &str, dirs: &HostDirs) -> Self {
        let mut section = "";
        let mut filesystems = "";
        let mut app_id = None;
        for line in text.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name;
            } else if let Some((key, value)) = line.split_once('=') {
                match (section, key.trim()) {
                    ("Context", "filesystems") => filesystems = value.trim(),
                    ("Application", "name") => app_id = Some(value.trim().to_owned()),
                    _ => {}
                }
            }
        }
        let mut allowed = Vec::new();
        let mut denied = Vec::new();
        for entry in filesystems
            .split(';')
            .map(str::trim)
            .filter(|e| !e.is_empty())
        {
            let (negated, entry) = match entry.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, entry),
            };
            let (spec, grant) = match entry.rsplit_once(':') {
                Some((spec, "ro")) => (spec, Grant::ReadOnly),
                Some((spec, "rw" | "create")) => (spec, Grant::ReadWrite),
                _ => (entry, Grant::ReadWrite),
            };
            let Some(scope) = dirs.resolve(spec) else {
                continue;
            };
            if negated {
                if let Scope::Tree(path) = scope {
                    denied.push(path);
                }
            } else {
                allowed.push((scope, grant));
            }
        }
        Self {
            allowed,
            denied,
            home: dirs.home.clone(),
            app_id: app_id.unwrap_or_else(|| APP_ID.to_owned()),
        }
    }

    /// Application id of the sandbox (the one `flatpak override` has to name).
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// What the permissions say about `path`: `None` when nothing shares it with the sandbox.
    pub fn grant_for(&self, path: &Path) -> Option<Grant> {
        let path = normalize(path);
        if self.denied.iter().any(|denied| path.starts_with(denied)) {
            return None;
        }
        // Always there: the app's own data, scratch space and the document portal.
        let own = self.home.join(".var/app").join(&self.app_id);
        if path.starts_with(&own)
            || path.starts_with("/tmp")
            || path.starts_with("/var/tmp")
            || is_portal_path(&path)
        {
            return Some(Grant::ReadWrite);
        }
        // The data of *other* Flatpak apps is never part of `home` or `host`: only a permission
        // that names it explicitly opens it.
        let other_apps = self.home.join(".var/app");
        let explicit_only = path.starts_with(&other_apps);
        let mut best: Option<Grant> = None;
        for (scope, grant) in &self.allowed {
            let covers = match scope {
                Scope::Tree(base) => {
                    path.starts_with(base) && (!explicit_only || base.starts_with(&other_apps))
                }
                Scope::Host => {
                    !explicit_only
                        && !HOST_HIDDEN.iter().any(|root| path.starts_with(root))
                        && (!path.starts_with("/run") || path.starts_with("/run/media"))
                }
            };
            if covers {
                best = match (best, grant) {
                    (Some(Grant::ReadWrite), _) | (_, Grant::ReadWrite) => Some(Grant::ReadWrite),
                    _ => Some(Grant::ReadOnly),
                };
            }
        }
        best
    }

    /// The Flatpak application whose private data `path` lies in, when it is not this one's.
    pub fn other_app_data(&self, path: &Path) -> Option<String> {
        let path = normalize(path);
        let rest = path.strip_prefix(self.home.join(".var/app")).ok()?;
        let app = rest.components().next()?.as_os_str().to_str()?.to_owned();
        (app != self.app_id).then_some(app)
    }
}

/// The folders the shortcuts of a `--filesystem` permission stand for, on the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDirs {
    pub home: PathBuf,
    pub uid: u32,
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub state: PathBuf,
    /// `(shortcut, folder)`, e.g. `("xdg-download", "/home/me/Downloads")`.
    pub user_dirs: Vec<(String, PathBuf)>,
}

impl HostDirs {
    /// The folders as this process can tell. Inside Flatpak the `XDG_*` variables point into
    /// the app's own data, so the host ones come from `HOST_XDG_*` when Flatpak sets them and
    /// from the standard locations otherwise.
    pub fn detect() -> Self {
        let home = home_dir();
        let host_var = |name: &str, fallback: &str| {
            std::env::var_os(format!("HOST_{name}"))
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(fallback))
        };
        let config = host_var("XDG_CONFIG_HOME", ".config");
        let user_dirs = Self::read_user_dirs(&home, &config);
        Self {
            data: host_var("XDG_DATA_HOME", ".local/share"),
            cache: host_var("XDG_CACHE_HOME", ".cache"),
            state: host_var("XDG_STATE_HOME", ".local/state"),
            config,
            uid: current_uid(),
            home,
            user_dirs,
        }
    }

    fn read_user_dirs(home: &Path, config: &Path) -> Vec<(String, PathBuf)> {
        // Inside Flatpak `config` is the host's config folder, which the sandbox cannot read
        // (without a permission for it). Flatpak shows the host's `user-dirs.dirs` in the app's
        // own `XDG_CONFIG_HOME` instead, so that is the second place to look; without it every
        // folder would be guessed (`Pictures` for a user whose folder is `Imágenes`).
        let own_config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from);
        let file = [Some(config.to_path_buf()), own_config]
            .into_iter()
            .flatten()
            .find_map(|folder| std::fs::read_to_string(folder.join("user-dirs.dirs")).ok())
            .unwrap_or_default();
        parse_user_dirs(&file, home)
    }

    fn resolve(&self, spec: &str) -> Option<Scope> {
        let (name, sub) = match spec.split_once('/') {
            Some((name, sub)) if !name.is_empty() => (name, Some(sub)),
            _ => (spec, None),
        };
        let join = |base: &Path| {
            Scope::Tree(match sub {
                Some(sub) => base.join(sub),
                None => base.to_path_buf(),
            })
        };
        match name {
            "host" => Some(Scope::Host),
            "home" => Some(join(&self.home)),
            "~" => Some(join(&self.home)),
            "xdg-data" => Some(join(&self.data)),
            "xdg-config" => Some(join(&self.config)),
            "xdg-cache" => Some(join(&self.cache)),
            "xdg-state" => Some(join(&self.state)),
            "xdg-run" => Some(join(Path::new(&format!("/run/user/{}", self.uid)))),
            "host-os" | "host-etc" | "host-root" => None,
            _ => {
                if let Some((_, folder)) = self.user_dirs.iter().find(|(key, _)| key == name) {
                    return Some(join(folder));
                }
                spec.starts_with('/')
                    .then(|| Scope::Tree(normalize(Path::new(spec))))
            }
        }
    }
}

/// The user folders named by the text of a `user-dirs.dirs` file, as `(shortcut, folder)`; a
/// folder the file does not mention is the English default under `home`.
fn parse_user_dirs(file: &str, home: &Path) -> Vec<(String, PathBuf)> {
    const NAMES: [(&str, &str, &str); 8] = [
        ("xdg-desktop", "XDG_DESKTOP_DIR", "Desktop"),
        ("xdg-documents", "XDG_DOCUMENTS_DIR", "Documents"),
        ("xdg-download", "XDG_DOWNLOAD_DIR", "Downloads"),
        ("xdg-music", "XDG_MUSIC_DIR", "Music"),
        ("xdg-pictures", "XDG_PICTURES_DIR", "Pictures"),
        ("xdg-public-share", "XDG_PUBLICSHARE_DIR", "Public"),
        ("xdg-templates", "XDG_TEMPLATES_DIR", "Templates"),
        ("xdg-videos", "XDG_VIDEOS_DIR", "Videos"),
    ];
    NAMES
        .iter()
        .map(|(shortcut, key, default)| {
            let configured = file.lines().find_map(|line| {
                let (name, value) = line.trim().split_once('=')?;
                (name.trim() == *key).then(|| value.trim().trim_matches('"').to_owned())
            });
            let folder = match configured {
                Some(value) => match value.strip_prefix("$HOME/") {
                    Some(rest) => home.join(rest),
                    None => PathBuf::from(value),
                },
                None => home.join(default),
            };
            ((*shortcut).to_owned(), folder)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Diagnosis
// ---------------------------------------------------------------------------------------------

/// What a folder is like for the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Exists, can be read and written.
    Ready,
    /// Exists and can be read, but not written (a read-only mount or permission).
    ReadOnly,
    /// Flatpak only: no permission shares this folder with the sandbox, so it does not exist for
    /// the launcher and the game.
    OutsideSandbox,
    /// Flatpak only: the folder belongs to another Flatpak app (`~/.var/app/<id>`), which no
    /// `home` or `host` permission ever opens.
    OtherAppData { app: String },
    /// The folder exists but the user may not read it.
    PermissionDenied,
    /// Nothing there (and nothing says it would be hidden).
    Missing,
    /// There is a file where a folder was expected.
    NotADirectory,
    /// No path at all.
    Empty,
    /// A relative path is not a location.
    NotAbsolute,
}

impl Status {
    /// The folder can be used to install and to run a game.
    pub fn is_ready(&self) -> bool {
        matches!(self, Status::Ready)
    }
}

/// Result of [`diagnose`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The path that was examined, tidied by [`normalize`].
    pub path: PathBuf,
    pub status: Status,
    /// The path is inside the document portal: it works for this sandbox only.
    pub via_portal: bool,
    /// Where the folder really is on the host, when it is a portal path and the portal said.
    pub host_path: Option<PathBuf>,
    /// The sandbox permission that covers the folder, when there is one.
    pub grant: Option<Grant>,
    /// The folder does not exist yet, but the closest existing folder above it can be written,
    /// so an install can create it.
    pub creatable: bool,
}

impl Report {
    pub fn is_ready(&self) -> bool {
        self.status.is_ready()
    }

    /// An install can write here: the folder is ready, or it can be created.
    pub fn is_installable(&self) -> bool {
        self.is_ready() || (self.status == Status::Missing && self.creatable)
    }

    /// The path to show to the user: the host path when it is known.
    pub fn display_path(&self) -> &Path {
        self.host_path.as_deref().unwrap_or(&self.path)
    }

    /// `flatpak override` command that shares the folder with the launcher, when that is the
    /// fix for this report.
    pub fn override_command(&self) -> Option<String> {
        // A permission only helps when the sandbox is the reason: a folder it hides, or one it
        // shares read-only. A read-only disk stays read-only whatever the permissions say.
        let helps = match self.status {
            Status::OutsideSandbox | Status::OtherAppData { .. } => true,
            Status::ReadOnly => self.grant == Some(Grant::ReadOnly),
            _ => false,
        };
        if !helps {
            return None;
        }
        let target = match (&self.host_path, self.via_portal) {
            (Some(host), _) => host.as_path(),
            (None, true) => return None,
            (None, false) => self.path.as_path(),
        };
        Some(override_command(target))
    }
}

/// `flatpak override --user --filesystem=<folder> <app id>`, with the folder quoted for a shell.
pub fn override_command(folder: &Path) -> String {
    let app = SandboxPermissions::current()
        .map(SandboxPermissions::app_id)
        .unwrap_or(APP_ID);
    let argument = format!("--filesystem={}", folder.display());
    format!("flatpak override --user {} {app}", shell_quote(&argument))
}

fn shell_quote(text: &str) -> String {
    let safe = text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c));
    if safe {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// Looks at `path` as this process sees it. Does not create or change anything.
pub fn diagnose(path: &Path) -> Report {
    diagnose_with(path, SandboxPermissions::current())
}

/// [`diagnose`] against explicit sandbox permissions (`None`: not sandboxed).
pub fn diagnose_with(path: &Path, sandbox: Option<&SandboxPermissions>) -> Report {
    let mut report = Report {
        path: normalize(path),
        status: Status::Empty,
        via_portal: false,
        host_path: None,
        grant: None,
        creatable: false,
    };
    if path.as_os_str().is_empty() {
        return report;
    }
    if !report.path.is_absolute() {
        report.status = Status::NotAbsolute;
        return report;
    }
    report.via_portal = is_portal_path(&report.path);
    if report.via_portal {
        report.host_path = portal_host_path(&report.path);
    }
    report.grant = sandbox.and_then(|sandbox| sandbox.grant_for(&report.path));
    report.status = probe(&report.path, sandbox, report.grant);
    if report.status == Status::Missing {
        report.creatable = report
            .path
            .ancestors()
            .skip(1)
            .find(|ancestor| ancestor.exists())
            .is_some_and(|ancestor| ancestor.is_dir() && can_write(ancestor));
    }
    report
}

fn probe(path: &Path, sandbox: Option<&SandboxPermissions>, grant: Option<Grant>) -> Status {
    // What a missing or unreadable folder means depends on whether the sandbox hides it.
    let not_visible = |error_kind: std::io::ErrorKind| match sandbox {
        Some(sandbox) if grant.is_none() => match sandbox.other_app_data(path) {
            Some(app) => Status::OtherAppData { app },
            None => Status::OutsideSandbox,
        },
        _ if error_kind == std::io::ErrorKind::PermissionDenied => Status::PermissionDenied,
        _ => Status::Missing,
    };
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) => return not_visible(error.kind()),
    };
    if !meta.is_dir() {
        return Status::NotADirectory;
    }
    if std::fs::read_dir(path).is_err() {
        return not_visible(std::io::ErrorKind::PermissionDenied);
    }
    if can_write(path) {
        Status::Ready
    } else {
        Status::ReadOnly
    }
}

/// `access(path, W_OK)`: honours read-only mounts and permissions, creates nothing.
fn can_write(path: &Path) -> bool {
    use std::os::raw::{c_char, c_int};
    extern "C" {
        fn access(path: *const c_char, mode: c_int) -> c_int;
    }
    const W_OK: c_int = 2;
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `c_path` is a valid NUL-terminated string for the whole call.
    unsafe { access(c_path.as_ptr(), W_OK) == 0 }
}

// ---------------------------------------------------------------------------------------------
// Stored locations
// ---------------------------------------------------------------------------------------------

/// A game folder as the launcher keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Location {
    /// The folder as it is on the host. This is what is shown and stored first, and what any
    /// later permission change makes reachable by itself.
    pub path: PathBuf,
    /// The document portal path of the same folder, from when the user picked it in the file
    /// chooser of a sandbox that did not share it. Only used while `path` cannot be reached.
    pub portal: Option<PathBuf>,
}

impl Location {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            portal: None,
        }
    }

    /// The location of a folder returned by a file chooser (or loaded from an old settings file
    /// that stored the chooser's answer as it was).
    ///
    /// A document portal path is turned into the host path behind it. When the portal does not
    /// say, the portal path itself is kept as the path: it still works for this sandbox, and
    /// [`diagnose`] flags it as `via_portal`.
    pub fn from_picked(picked: &Path) -> Self {
        let picked = normalize(picked);
        match portal_host_path(&picked) {
            Some(host) => Self {
                path: host,
                portal: Some(picked),
            },
            None => Self {
                path: picked,
                portal: None,
            },
        }
    }

    /// The path this process has to use: the host path while it is reachable, otherwise the
    /// portal path, otherwise the host path again (so that [`diagnose`] can say what is wrong).
    pub fn effective(&self) -> PathBuf {
        let reachable = |path: &Path| std::fs::metadata(path).is_ok_and(|meta| meta.is_dir());
        if self.path.as_os_str().is_empty() || reachable(&self.path) {
            return self.path.clone();
        }
        match &self.portal {
            Some(portal) if reachable(portal) => portal.clone(),
            _ => self.path.clone(),
        }
    }

    /// [`diagnose`] of [`effective`](Self::effective), with the host path filled in.
    pub fn diagnose(&self) -> Report {
        self.diagnose_with(SandboxPermissions::current())
    }

    pub fn diagnose_with(&self, sandbox: Option<&SandboxPermissions>) -> Report {
        let mut report = diagnose_with(&self.effective(), sandbox);
        if report.via_portal && report.host_path.is_none() {
            report.host_path = Some(self.path.clone()).filter(|path| !is_portal_path(path));
        }
        report
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const SPANISH_USER_DIRS: &str = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Escritorio\"\nXDG_PICTURES_DIR=\"$HOME/Imágenes\"\nXDG_MUSIC_DIR=\"/data/Música\"\n";

    #[test]
    fn user_dirs_come_from_the_file_and_default_to_english_names() {
        let found = parse_user_dirs(SPANISH_USER_DIRS, Path::new("/home/me"));
        let folder = |shortcut: &str| {
            found
                .iter()
                .find(|(name, _)| name == shortcut)
                .map(|(_, folder)| folder.clone())
        };
        assert_eq!(
            folder("xdg-pictures"),
            Some(PathBuf::from("/home/me/Imágenes"))
        );
        assert_eq!(
            folder("xdg-desktop"),
            Some(PathBuf::from("/home/me/Escritorio"))
        );
        assert_eq!(folder("xdg-music"), Some(PathBuf::from("/data/Música")));
        assert_eq!(folder("xdg-videos"), Some(PathBuf::from("/home/me/Videos")));
        assert_eq!(found.len(), 8);
        // No file at all (the sandbox could not read one): every folder is the default.
        let guessed = parse_user_dirs("", Path::new("/home/me"));
        assert!(guessed.contains(&(
            "xdg-pictures".to_string(),
            PathBuf::from("/home/me/Pictures")
        )));
    }

    #[test]
    fn a_sandbox_permission_for_pictures_covers_the_real_pictures_folder() {
        let dirs = HostDirs {
            user_dirs: parse_user_dirs(SPANISH_USER_DIRS, Path::new("/home/me")),
            ..dirs()
        };
        let sandbox = SandboxPermissions::parse(
            "[Application]\nname=io.github.FragolaTeam.Ichigo\n[Context]\nfilesystems=xdg-pictures;\n",
            &dirs,
        );
        assert_eq!(
            sandbox.grant_for(Path::new("/home/me/Imágenes/Ichigo/G")),
            Some(Grant::ReadWrite)
        );
        assert_eq!(
            sandbox.grant_for(Path::new("/home/me/Pictures/Ichigo/G")),
            None,
            "a folder that is not the user's Pictures is not shared"
        );
    }

    fn dirs() -> HostDirs {
        HostDirs {
            home: PathBuf::from("/home/me"),
            uid: 1000,
            data: PathBuf::from("/home/me/.local/share"),
            config: PathBuf::from("/home/me/.config"),
            cache: PathBuf::from("/home/me/.cache"),
            state: PathBuf::from("/home/me/.local/state"),
            user_dirs: vec![
                ("xdg-documents".into(), PathBuf::from("/home/me/Documentos")),
                ("xdg-download".into(), PathBuf::from("/home/me/Downloads")),
            ],
        }
    }

    fn info(filesystems: &str) -> String {
        format!(
            "[Application]\nname=io.github.FragolaTeam.Ichigo\n\n[Context]\nshared=network;\nfilesystems={filesystems}\n"
        )
    }

    fn sandbox(filesystems: &str) -> SandboxPermissions {
        SandboxPermissions::parse(&info(filesystems), &dirs())
    }

    #[test]
    fn normalize_tidies_the_text_only() {
        assert_eq!(normalize(Path::new("/a/./b//c/")), Path::new("/a/b/c"));
        assert_eq!(normalize(Path::new("/a/b/../c")), Path::new("/a/c"));
        assert_eq!(normalize(Path::new("/../a")), Path::new("/a"));
        assert_eq!(normalize(Path::new("rel/../../x")), Path::new("../x"));
        assert_eq!(normalize(Path::new("")), Path::new(""));
    }

    #[test]
    fn normalize_expands_the_home_shortcut() {
        let home = home_dir();
        assert_eq!(normalize(Path::new("~/Games")), home.join("Games"));
        assert_eq!(normalize(Path::new("~")), home);
        // `~user` is not ours to expand.
        assert_eq!(normalize(Path::new("/x/~/y")), Path::new("/x/~/y"));
    }

    #[test]
    fn portal_paths_are_recognised() {
        let split =
            portal_split(Path::new("/run/user/1000/doc/a1b2c3d4/Genshin Impact/x")).unwrap();
        assert_eq!(split.root, Path::new("/run/user/1000/doc/a1b2c3d4"));
        assert_eq!(split.rest, Path::new("Genshin Impact/x"));
        assert!(is_portal_path(Path::new("/run/flatpak/doc/ff00/Folder")));
        assert!(is_portal_path(Path::new("/run/user/1000/doc/ab12")));
        for other in [
            "/run/user/1000/doc",
            "/run/user/abc/doc/ab12/x",
            "/run/user/1000/app/ab12/x",
            "/run/media/me/doc/ab12/x",
            "/home/me/doc/ab12/x",
            "/run/user/1000/doc/not-hex!/x",
            "relative/run/user/1000/doc/ab12",
        ] {
            assert!(!is_portal_path(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn portal_host_path_is_none_without_the_portal() {
        // No such mount in the test machine: no answer, no panic.
        assert_eq!(
            portal_host_path(Path::new("/run/user/1000/doc/ab12/Game")),
            None
        );
        assert_eq!(portal_host_path(Path::new("/home/me/Game")), None);
    }

    #[test]
    fn parses_the_permission_list() {
        let permissions = sandbox(
            "/media;xdg-data/Steam:rw;~/.steam;xdg-download:ro;home;!xdg-data/Secret;xdg-documents/Games:create;host-os;",
        );
        assert_eq!(permissions.app_id(), "io.github.FragolaTeam.Ichigo");
        let grant = |p: &str| permissions.grant_for(Path::new(p));
        assert_eq!(grant("/media/me/disk/Game"), Some(Grant::ReadWrite));
        assert_eq!(
            grant("/home/me/.local/share/Steam/steamapps"),
            Some(Grant::ReadWrite)
        );
        assert_eq!(grant("/home/me/Downloads/Game"), Some(Grant::ReadWrite)); // `home` also covers it
        assert_eq!(grant("/home/me/.local/share/Secret/Game"), None);
        assert_eq!(
            grant("/home/me/Documentos/Games/Genshin"),
            Some(Grant::ReadWrite)
        );
        assert_eq!(grant("/mnt/disk"), None);
    }

    #[test]
    fn read_only_and_read_write_grants_combine() {
        let permissions = sandbox("xdg-download:ro;");
        assert_eq!(
            permissions.grant_for(Path::new("/home/me/Downloads/Game")),
            Some(Grant::ReadOnly)
        );
        let both = sandbox("xdg-download:ro;/home/me/Downloads/Game;");
        assert_eq!(
            both.grant_for(Path::new("/home/me/Downloads/Game/Data")),
            Some(Grant::ReadWrite)
        );
    }

    #[test]
    fn the_apps_own_folders_are_always_there() {
        let permissions = sandbox("");
        for path in [
            "/home/me/.var/app/io.github.FragolaTeam.Ichigo/data/Ichigo/games/x",
            "/tmp/x",
            "/run/user/1000/doc/ab12/Game",
        ] {
            assert_eq!(
                permissions.grant_for(Path::new(path)),
                Some(Grant::ReadWrite),
                "{path}"
            );
        }
        assert_eq!(permissions.grant_for(Path::new("/home/me/Games")), None);
    }

    #[test]
    fn other_apps_data_needs_an_explicit_permission() {
        let broad = sandbox("home;host;");
        let other = Path::new("/home/me/.var/app/moe.launcher.an-anime-game-launcher/data/game");
        assert_eq!(broad.grant_for(other), None);
        assert_eq!(
            broad.other_app_data(other).as_deref(),
            Some("moe.launcher.an-anime-game-launcher")
        );
        assert_eq!(broad.other_app_data(Path::new("/home/me/Games")), None);
        assert_eq!(
            broad.other_app_data(Path::new(
                "/home/me/.var/app/io.github.FragolaTeam.Ichigo/data"
            )),
            None
        );
        let explicit = sandbox("home;~/.var/app/com.valvesoftware.Steam;");
        assert_eq!(
            explicit.grant_for(Path::new(
                "/home/me/.var/app/com.valvesoftware.Steam/data/x"
            )),
            Some(Grant::ReadWrite)
        );
        assert_eq!(explicit.grant_for(other), None);
    }

    #[test]
    fn host_permission_hides_the_system_folders() {
        let permissions = sandbox("host;");
        assert_eq!(
            permissions.grant_for(Path::new("/data/games")),
            Some(Grant::ReadWrite)
        );
        assert_eq!(
            permissions.grant_for(Path::new("/run/media/me/x")),
            Some(Grant::ReadWrite)
        );
        assert_eq!(permissions.grant_for(Path::new("/usr/share")), None);
        assert_eq!(permissions.grant_for(Path::new("/run/foo")), None);
        let ro = sandbox("host:ro;");
        assert_eq!(
            ro.grant_for(Path::new("/data/games")),
            Some(Grant::ReadOnly)
        );
    }

    #[test]
    fn negation_wins() {
        let permissions = sandbox("home;!~/Private;");
        assert_eq!(permissions.grant_for(Path::new("/home/me/Private/x")), None);
        assert_eq!(
            permissions.grant_for(Path::new("/home/me/Public/x")),
            Some(Grant::ReadWrite)
        );
    }

    #[test]
    fn xdg_run_and_missing_info_are_handled() {
        let permissions = sandbox("xdg-run/app/foo;");
        assert_eq!(
            permissions.grant_for(Path::new("/run/user/1000/app/foo/x")),
            Some(Grant::ReadWrite)
        );
        // A `.flatpak-info` without sections still parses (and shares nothing).
        let empty = SandboxPermissions::parse("", &dirs());
        assert_eq!(empty.app_id(), APP_ID);
        assert_eq!(empty.grant_for(Path::new("/home/me/Games")), None);
    }

    #[test]
    fn shell_quoting() {
        assert_eq!(
            shell_quote("--filesystem=/home/me/Games"),
            "--filesystem=/home/me/Games"
        );
        assert_eq!(
            shell_quote("--filesystem=/home/me/My Games"),
            "'--filesystem=/home/me/My Games'"
        );
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn an_ordinary_folder_is_ready_and_a_read_only_one_is_not() {
        let dir = tempfile_dir("ready");
        let report = diagnose_with(&dir, None);
        assert_eq!(report.status, Status::Ready);
        assert!(report.is_ready());
        assert!(!report.via_portal);

        // `access` is answered by the kernel: as root a mode change changes nothing, so only
        // assert the read-only case when it can happen.
        let readonly = dir.join("ro");
        std::fs::create_dir(&readonly).unwrap();
        let mut permissions = std::fs::metadata(&readonly).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o555);
        std::fs::set_permissions(&readonly, permissions).unwrap();
        if !can_write(&readonly) {
            assert_eq!(diagnose_with(&readonly, None).status, Status::ReadOnly);
        }
        let mut permissions = std::fs::metadata(&readonly).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&readonly, permissions).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn simple_failures() {
        assert_eq!(diagnose_with(Path::new(""), None).status, Status::Empty);
        assert_eq!(
            diagnose_with(Path::new("games/x"), None).status,
            Status::NotAbsolute
        );
        let dir = tempfile_dir("simple");
        let missing = diagnose_with(&dir.join("nope/deeper"), None);
        assert_eq!(missing.status, Status::Missing);
        // The closest existing folder above it can be written, so an install can create it.
        assert!(missing.creatable);
        assert!(missing.is_installable());
        assert!(!missing.is_ready());
        let file = dir.join("file");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(diagnose_with(&file, None).status, Status::NotADirectory);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_the_sandbox_hides_is_outside_it() {
        let permissions = sandbox("/media;");
        let report = diagnose_with(
            Path::new("/definitely/not/shared/Genshin"),
            Some(&permissions),
        );
        assert_eq!(report.status, Status::OutsideSandbox);
        assert_eq!(report.grant, None);

        // The same folder, missing but shared, is just missing.
        let shared = sandbox("/definitely/not/shared;");
        let report = diagnose_with(Path::new("/definitely/not/shared/Genshin"), Some(&shared));
        assert_eq!(report.status, Status::Missing);
        assert_eq!(report.grant, Some(Grant::ReadWrite));

        let other = SandboxPermissions::parse(
            &info("home;"),
            &HostDirs {
                home: PathBuf::from("/definitely"),
                ..dirs()
            },
        );
        let report = diagnose_with(
            Path::new("/definitely/.var/app/moe.launcher.x/data/game"),
            Some(&other),
        );
        assert_eq!(
            report.status,
            Status::OtherAppData {
                app: "moe.launcher.x".into()
            }
        );
    }

    #[test]
    fn a_visible_folder_is_ready_whatever_the_permission_list_says() {
        // The probe is the authority: a folder that can really be used is usable even when the
        // list (which is only an explanation) does not mention it. The scratch folder is under
        // `/tmp`, which the model always grants, so only the status is asserted.
        let dir = tempfile_dir("authority");
        let permissions = sandbox("/media;");
        let report = diagnose_with(&dir, Some(&permissions));
        assert_eq!(report.status, Status::Ready);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn location_prefers_the_host_path_while_it_is_reachable() {
        let dir = tempfile_dir("loc");
        let location = Location {
            path: dir.clone(),
            portal: Some(PathBuf::from("/run/user/1000/doc/ab12/Game")),
        };
        assert_eq!(location.effective(), dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn location_falls_back_to_the_portal_path() {
        let dir = tempfile_dir("portal-fallback");
        let location = Location {
            path: PathBuf::from("/definitely/not/shared/Game"),
            portal: Some(dir.clone()),
        };
        assert_eq!(location.effective(), dir);
        // Nothing reachable: the host path stays, so the diagnosis names it.
        let lost = Location {
            path: PathBuf::from("/definitely/not/shared/Game"),
            portal: Some(PathBuf::from("/also/gone")),
        };
        assert_eq!(lost.effective(), Path::new("/definitely/not/shared/Game"));
        assert_eq!(Location::default().effective(), Path::new(""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picked_ordinary_path_is_only_tidied() {
        let location = Location::from_picked(Path::new("/home/me/Games/./Genshin/"));
        assert_eq!(location.path, Path::new("/home/me/Games/Genshin"));
        assert_eq!(location.portal, None);
        // A portal path the portal cannot explain is kept as it is.
        let kept = Location::from_picked(Path::new("/run/user/1000/doc/ab12/Game"));
        assert_eq!(kept.path, Path::new("/run/user/1000/doc/ab12/Game"));
        assert_eq!(kept.portal, None);
    }

    fn tempfile_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ichigo-access-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
