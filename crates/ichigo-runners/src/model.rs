use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunnerProvider {
    DwProton,
    CachyOs,
    GeProton,
    Wineland,
}

impl RunnerProvider {
    pub const ALL: [Self; 4] = [
        Self::DwProton,
        Self::CachyOs,
        Self::Wineland,
        Self::GeProton,
    ];

    pub fn source_url(self) -> &'static str {
        match self {
            Self::DwProton =>
                "https://dawn.wine/api/v1/repos/dawn-winery/dwproton/releases?limit=100",
            Self::CachyOs =>
                "https://api.github.com/repos/CachyOS/proton-cachyos/releases?per_page=100",
            Self::GeProton =>
                "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=100",
            Self::Wineland =>
                "https://api.github.com/repos/nanomatters/proton-cachyos/releases?per_page=100",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DwProton => "DWProton",
            Self::CachyOs => "CachyOS Proton",
            Self::GeProton => "GE-Proton",
            Self::Wineland => "Proton Wineland",
        }
    }

    /// Whether the runner turns its native Wayland driver on by itself. Proton Wineland sets
    /// `PROTON_ENABLE_WAYLAND=1` on its own, so the launcher has nothing to enable for it.
    pub fn wayland_by_default(self) -> bool {
        matches!(self, Self::Wineland)
    }

    pub fn directory_name(self) -> &'static str {
        match self {
            Self::DwProton => "dwproton",
            Self::CachyOs => "cachyos-proton",
            Self::GeProton => "proton-ge",
            Self::Wineland => "proton-wineland",
        }
    }

    /// Name of the single prefix a provider uses in the *updatable runners* mode
    /// (`dwproton-rolling`, `proton-ge-rolling`, ...). It does not contain a version, so the
    /// prefix survives every runner update; each provider keeps its own, because the Wine builds
    /// of different providers should not share one.
    pub fn rolling_prefix_name(self) -> String {
        format!("{}-rolling", self.directory_name())
    }
}

/// Name of the directory (inside the game's `prefixes/<game>/` folder) that holds the prefix a
/// game uses with `runner`.
///
/// * Versioned prefixes: one prefix per runner version, so the name is the runner's.
/// * Updatable runners (`rolling`): one prefix per provider, whatever the version
///   ([`RunnerProvider::rolling_prefix_name`]). Without a known provider there is nothing to
///   share, so the runner's own name is used.
pub fn prefix_name(runner: &str, provider: Option<RunnerProvider>, rolling: bool) -> String {
    match (rolling, provider) {
        (true, Some(provider)) => provider.rolling_prefix_name(),
        _ => runner.to_owned(),
    }
}

/// Where an installation or an update of a runner is. Reported while it runs so the interface
/// can show every step, not only the download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerStage {
    /// The archive is being downloaded. `total` is `None` when the server did not say how big
    /// it is; `speed` is in bytes per second (0 until it can be measured).
    Downloading {
        received: u64,
        total: Option<u64>,
        speed: u64,
    },
    /// The archive is being unpacked.
    Extracting,
    /// The previous versions are being deleted (updatable runners mode only).
    RemovingOld,
}

impl fmt::Display for RunnerProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone)]
pub struct Runner {
    pub provider: RunnerProvider,
    pub name: String,
    pub filename: String,
    pub download_url: String,
    pub installed: bool,
    pub busy: bool,
}

impl Runner {
    pub fn new(
        provider: RunnerProvider,
        name: String,
        filename: String,
        download_url: String,
    ) -> Self {
        Self {
            provider,
            name,
            filename,
            download_url,
            installed: false,
            busy: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rolling_prefix_has_no_version_and_is_one_per_provider() {
        let mut names = Vec::new();
        for provider in RunnerProvider::ALL {
            let name = provider.rolling_prefix_name();
            assert!(name.ends_with("-rolling"), "{name}");
            assert!(!name.chars().any(|c| c.is_ascii_digit()), "{name}");
            names.push(name);
        }
        names.sort();
        names.dedup();
        assert_eq!(names.len(), RunnerProvider::ALL.len());
        assert_eq!(
            RunnerProvider::DwProton.rolling_prefix_name(),
            "dwproton-rolling"
        );
    }

    #[test]
    fn the_prefix_follows_the_runner_version_unless_runners_are_updatable() {
        let dw = Some(RunnerProvider::DwProton);
        // Default mode: one prefix per runner version.
        assert_eq!(
            prefix_name("dwproton-11.15-1", dw, false),
            "dwproton-11.15-1"
        );
        assert_eq!(
            prefix_name("dwproton-11.16-1", dw, false),
            "dwproton-11.16-1"
        );
        // Updatable runners: the version does not matter any more.
        assert_eq!(
            prefix_name("dwproton-11.15-1", dw, true),
            "dwproton-rolling"
        );
        assert_eq!(
            prefix_name("dwproton-11.16-1", dw, true),
            "dwproton-rolling"
        );
        // Another provider has its own prefix.
        assert_eq!(
            prefix_name("GE-Proton10-25", Some(RunnerProvider::GeProton), true),
            "proton-ge-rolling"
        );
        // Without a provider there is nothing to share.
        assert_eq!(prefix_name("unknown-1", None, true), "unknown-1");
    }

    #[test]
    fn only_wineland_enables_wayland_by_itself() {
        for provider in RunnerProvider::ALL {
            assert_eq!(
                provider.wayland_by_default(),
                provider == RunnerProvider::Wineland,
                "{provider}"
            );
        }
    }
}
