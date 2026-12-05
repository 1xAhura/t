//! One installed package and its installation mode.

/// Distinguishes why a package is present in the installed store.
///
/// * `Direct` - the user explicitly requested this package.
/// * `Dependency` - the package was pulled in because another installed
///   package requires it.
///
/// The two states must stay distinguishable (assignment section 2): removal
/// is only allowed for direct packages, and `install` on a dependency-mode
/// package promotes it to direct instead of reinstalling anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// Explicitly requested by the user.
    Direct,
    /// Installed automatically as a dependency of another package.
    Dependency,
}

impl InstallMode {
    /// Short label used by the `list` command.
    pub fn label(&self) -> &'static str {
        match self {
            InstallMode::Direct => "direct",
            InstallMode::Dependency => "dependency",
        }
    }
}

/// A package that is currently installed, together with its mode.
#[derive(Debug, Clone)]
pub struct InstalledPackage {
    name: String,
    mode: InstallMode,
}

impl InstalledPackage {
    /// Only the [`crate::model::installed_store::InstalledStore`] creates and
    /// mutates installed packages, so the constructor stays crate-private.
    pub(crate) fn new(name: String, mode: InstallMode) -> Self {
        InstalledPackage { name, mode }
    }

    /// The package name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Why this package is installed.
    pub fn mode(&self) -> InstallMode {
        self.mode
    }

    /// Switches the package from dependency mode to direct mode. Called only
    /// by `InstalledStore::promote`.
    pub(crate) fn set_mode(&mut self, mode: InstallMode) {
        self.mode = mode;
    }
}
