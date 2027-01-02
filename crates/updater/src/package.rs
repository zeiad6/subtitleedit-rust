//! Explicit package-manager and installer detection with handoff guidance.
//!
//! In-app replacement is only safe for a portable, user-writable executable.
//! When the running binary lives inside a package-manager or installer-owned
//! tree, the updater refuses to overwrite it in place and tells the user which
//! system mechanism owns the installation instead. Detection is deterministic
//! and path-based (plus `/etc/os-release` for Linux distributions) so it can
//! be tested for every supported manager without touching the host system.

use std::path::Path;

/// The installation owner detected for an executable path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageManager {
    /// A user-controlled portable installation that can be replaced in place.
    Portable,
    /// Debian/Ubuntu APT package.
    Apt,
    /// Fedora/RHEL-family DNF package.
    Dnf,
    /// RPM-based package (for example openSUSE).
    Rpm,
    /// Arch Linux pacman package.
    Pacman,
    /// Flatpak application.
    Flatpak,
    /// Snap package.
    Snap,
    /// Homebrew formula or cask.
    Homebrew,
    /// macOS `.app` bundle installed under Applications.
    MacOsBundle,
    /// Windows installer-managed location (NSIS/MSI under Program Files).
    WindowsInstaller,
    /// Nix store path.
    Nix,
    /// A Linux system path under `/usr` whose distribution could not be
    /// identified; still package-managed, never replaced in place.
    LinuxSystem,
}

impl PackageManager {
    /// Stable machine-readable name used in diagnostics and tests.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Portable => "portable",
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::Rpm => "rpm",
            Self::Pacman => "pacman",
            Self::Flatpak => "flatpak",
            Self::Snap => "snap",
            Self::Homebrew => "homebrew",
            Self::MacOsBundle => "macos-bundle",
            Self::WindowsInstaller => "windows-installer",
            Self::Nix => "nix",
            Self::LinuxSystem => "linux-system-package",
        }
    }

    /// True when the installation is owned by a package manager or installer
    /// and must not be overwritten in place.
    pub fn is_package_managed(self) -> bool {
        !matches!(self, Self::Portable)
    }
}

/// Guidance for handing an update to the mechanism that owns the install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageHandoff {
    /// Detected installation owner.
    pub manager: PackageManager,
    /// Short human-readable instruction.
    pub instruction: String,
    /// Suggested command when the owner offers a CLI upgrade path. This is
    /// guidance only; the updater never executes a package manager itself.
    pub command: Option<String>,
}

impl PackageHandoff {
    /// Render the handoff as a single diagnostic line without secrets.
    pub fn summary(&self) -> String {
        match &self.command {
            Some(command) => format!(
                "{}: {} (suggested: {command})",
                self.manager.as_str(),
                self.instruction
            ),
            None => format!("{}: {}", self.manager.as_str(), self.instruction),
        }
    }
}

fn os_release_contents() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        use std::io::Read as _;
        // `/etc/os-release` is tiny in practice; cap the read so a hostile or
        // misconfigured file cannot make detection allocate without bound.
        const MAX_OS_RELEASE_BYTES: u64 = 64 * 1024;
        let file = std::fs::File::open("/etc/os-release").ok()?;
        let mut contents = String::new();
        file.take(MAX_OS_RELEASE_BYTES)
            .read_to_string(&mut contents)
            .ok()?;
        Some(contents)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn os_release_value<'a>(contents: &'a str, key: &str) -> Option<&'a str> {
    contents.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name.trim() != key {
            return None;
        }
        Some(value.trim().trim_matches('"'))
    })
}

fn classify_linux_distro(os_release: Option<&str>) -> PackageManager {
    let Some(contents) = os_release else {
        return PackageManager::LinuxSystem;
    };
    let id = os_release_value(contents, "ID")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let like = os_release_value(contents, "ID_LIKE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let families = format!("{id} {like}");
    let has = |name: &str| families.split_whitespace().any(|word| word == name);
    if has("debian") || has("ubuntu") {
        PackageManager::Apt
    } else if has("fedora")
        || has("rhel")
        || has("centos")
        || has("rocky")
        || has("almalinux")
        || has("ol")
    {
        PackageManager::Dnf
    } else if has("suse") || has("opensuse") || has("sles") || has("rpm") {
        PackageManager::Rpm
    } else if has("arch") || has("manjaro") || has("endeavouros") {
        PackageManager::Pacman
    } else {
        PackageManager::LinuxSystem
    }
}

/// Detect who owns `target` using the host's `/etc/os-release` on Linux.
pub fn detect_package_manager(target: &Path) -> PackageManager {
    let os_release = os_release_contents();
    detect_package_manager_with(target, os_release.as_deref())
}

/// Deterministic detection with an injected `/etc/os-release` body.
pub fn detect_package_manager_with(target: &Path, os_release: Option<&str>) -> PackageManager {
    let raw = target.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let normalized = stripped.replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();

    // Containerised package formats are identified by their own trees first.
    if lower.starts_with("/snap/") || lower.contains("/snapd/snap/") || lower.contains("/snap/bin/")
    {
        return PackageManager::Snap;
    }
    if lower.contains("/var/lib/flatpak/")
        || lower.contains("/.local/share/flatpak/")
        || lower.starts_with("/app/")
    {
        return PackageManager::Flatpak;
    }
    if lower.starts_with("/nix/store/") {
        return PackageManager::Nix;
    }
    if lower.starts_with("/opt/homebrew/")
        || lower.starts_with("/usr/local/cellar/")
        || lower.starts_with("/usr/local/opt/")
        || lower.contains("/linuxbrew/")
    {
        return PackageManager::Homebrew;
    }
    if lower.contains("/applications/") && lower.contains(".app/contents/") {
        return PackageManager::MacOsBundle;
    }
    if lower.contains("/program files/") || lower.contains("/program files (x86)/") {
        return PackageManager::WindowsInstaller;
    }
    if lower.starts_with("/usr/bin/")
        || lower.starts_with("/usr/sbin/")
        || lower.starts_with("/usr/lib/")
        || lower.starts_with("/usr/libexec/")
    {
        return classify_linux_distro(os_release);
    }
    PackageManager::Portable
}

/// Handoff guidance for a detected non-portable installation.
///
/// Returns `None` for a portable installation, which the updater may replace
/// in place after its writable/disk-space/journal checks pass.
pub fn package_handoff(manager: PackageManager, target: &Path) -> Option<PackageHandoff> {
    let handoff = match manager {
        PackageManager::Portable => return None,
        PackageManager::Apt => PackageHandoff {
            manager,
            instruction: format!(
                "update the installed package for {} through APT instead of replacing it in place",
                target.display()
            ),
            command: Some(
                "sudo apt update && sudo apt install --only-upgrade subtitle-edit".to_string(),
            ),
        },
        PackageManager::Dnf => PackageHandoff {
            manager,
            instruction: format!(
                "update the installed package for {} through DNF instead of replacing it in place",
                target.display()
            ),
            command: Some("sudo dnf upgrade subtitle-edit".to_string()),
        },
        PackageManager::Rpm => PackageHandoff {
            manager,
            instruction: format!(
                "update the RPM-managed installation for {} with the distribution package manager or the signed RPM package",
                target.display()
            ),
            command: Some("sudo rpm -U <downloaded-subtitle-edit.rpm>".to_string()),
        },
        PackageManager::Pacman => PackageHandoff {
            manager,
            instruction: format!(
                "update the pacman-managed installation for {} with pacman",
                target.display()
            ),
            command: Some("sudo pacman -Syu subtitle-edit".to_string()),
        },
        PackageManager::Flatpak => PackageHandoff {
            manager,
            instruction: format!(
                "update the Flatpak application for {} through flatpak",
                target.display()
            ),
            command: Some("flatpak update <app-id>".to_string()),
        },
        PackageManager::Snap => PackageHandoff {
            manager,
            instruction: format!(
                "update the snap package for {} through snapd",
                target.display()
            ),
            command: Some("sudo snap refresh <snap-name>".to_string()),
        },
        PackageManager::Homebrew => PackageHandoff {
            manager,
            instruction: format!(
                "update the Homebrew installation for {} with brew",
                target.display()
            ),
            command: Some("brew upgrade --cask subtitle-edit".to_string()),
        },
        PackageManager::MacOsBundle => PackageHandoff {
            manager,
            instruction: format!(
                "replace the macOS application bundle containing {} with the signed release bundle",
                target.display()
            ),
            command: None,
        },
        PackageManager::WindowsInstaller => PackageHandoff {
            manager,
            instruction: format!(
                "run the signed Windows installer to upgrade the installation containing {}",
                target.display()
            ),
            command: None,
        },
        PackageManager::Nix => PackageHandoff {
            manager,
            instruction: format!(
                "update the Nix profile or system generation that provides {}",
                target.display()
            ),
            command: Some("nix profile upgrade <profile-element>".to_string()),
        },
        PackageManager::LinuxSystem => PackageHandoff {
            manager,
            instruction: format!(
                "update the distribution package that owns {} through the system package manager",
                target.display()
            ),
            command: None,
        },
    };
    Some(handoff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_distribution_families_are_detected_from_os_release() {
        let target = Path::new("/usr/bin/subtitle-edit-desktop");
        assert_eq!(
            detect_package_manager_with(target, Some("ID=ubuntu\nID_LIKE=debian\n")),
            PackageManager::Apt
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=\"debian\"\n")),
            PackageManager::Apt
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=fedora\n")),
            PackageManager::Dnf
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=\"rhel\"\nID_LIKE=\"fedora\"\n")),
            PackageManager::Dnf
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=\"opensuse-leap\"\nID_LIKE=\"suse\"\n")),
            PackageManager::Rpm
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=arch\n")),
            PackageManager::Pacman
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=manjaro\nID_LIKE=arch\n")),
            PackageManager::Pacman
        );
        assert_eq!(
            detect_package_manager_with(target, Some("ID=alpine\n")),
            PackageManager::LinuxSystem
        );
        assert_eq!(
            detect_package_manager_with(target, None),
            PackageManager::LinuxSystem
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("/usr/libexec/subtitle-edit"),
                Some("ID=ubuntu\n")
            ),
            PackageManager::Apt
        );
        assert_eq!(
            detect_package_manager_with(Path::new("/usr/sbin/subtitle-edit"), Some("ID=arch\n")),
            PackageManager::Pacman
        );
    }

    #[test]
    fn containerized_and_installer_trees_are_detected_explicitly() {
        assert_eq!(
            detect_package_manager_with(Path::new("/snap/subtitle-edit/current/bin/app"), None),
            PackageManager::Snap
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new(
                    "/var/lib/flatpak/app/org.example.SubtitleEdit/current/active/files/bin/app"
                ),
                None
            ),
            PackageManager::Flatpak
        );
        assert_eq!(
            detect_package_manager_with(Path::new("/app/bin/app"), None),
            PackageManager::Flatpak
        );
        assert_eq!(
            detect_package_manager_with(Path::new("/nix/store/abcd-subtitle-edit/bin/app"), None),
            PackageManager::Nix
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("/opt/homebrew/Cellar/subtitle-edit/1.0/bin/app"),
                None
            ),
            PackageManager::Homebrew
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("/usr/local/Cellar/subtitle-edit/1.0/bin/app"),
                None
            ),
            PackageManager::Homebrew
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("/Applications/Subtitle Edit.app/Contents/MacOS/subtitle-edit-desktop"),
                None
            ),
            PackageManager::MacOsBundle
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new(
                    "C:\\Program Files\\ZeidexSoft\\Subtitle Edit\\subtitle-edit-desktop.exe"
                ),
                None
            ),
            PackageManager::WindowsInstaller
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("/home/user/Apps/subtitle-edit-desktop"),
                Some("ID=ubuntu\n")
            ),
            PackageManager::Portable
        );
        assert_eq!(
            detect_package_manager_with(
                Path::new("C:\\Users\\user\\Apps\\subtitle-edit-desktop.exe"),
                None
            ),
            PackageManager::Portable
        );
    }

    #[test]
    fn every_managed_install_has_handoff_guidance_and_portable_does_not() {
        let target = Path::new("/usr/bin/subtitle-edit-desktop");
        assert!(package_handoff(PackageManager::Portable, target).is_none());
        let managers = [
            PackageManager::Apt,
            PackageManager::Dnf,
            PackageManager::Rpm,
            PackageManager::Pacman,
            PackageManager::Flatpak,
            PackageManager::Snap,
            PackageManager::Homebrew,
            PackageManager::MacOsBundle,
            PackageManager::WindowsInstaller,
            PackageManager::Nix,
            PackageManager::LinuxSystem,
        ];
        for manager in managers {
            assert!(manager.is_package_managed());
            let handoff = package_handoff(manager, target).expect("managed handoff");
            assert_eq!(handoff.manager, manager);
            assert!(!handoff.instruction.is_empty());
            assert!(!handoff.summary().is_empty());
            assert!(handoff.summary().starts_with(manager.as_str()));
        }
        assert!(
            package_handoff(PackageManager::Apt, target)
                .unwrap()
                .command
                .unwrap()
                .contains("apt")
        );
        assert!(
            package_handoff(PackageManager::Homebrew, target)
                .unwrap()
                .command
                .unwrap()
                .contains("brew upgrade")
        );
    }
}
