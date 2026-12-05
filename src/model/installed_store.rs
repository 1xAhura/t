//! The single owner of the installed-package collection.

use crate::data_structures::linked_list::LinkedList;
use crate::model::installed_package::{InstallMode, InstalledPackage};

/// Owns every installed package and is the ONLY component allowed to mutate
/// installed state (assignment section 3). All other layers go through its
/// methods, which keeps the "never installed twice" invariant in one place.
///
/// The collection is stored in the hand-written [`LinkedList`] in insertion
/// order, so `list` displays packages in the order they were installed.
pub struct InstalledStore {
    packages: LinkedList<InstalledPackage>,
}

impl InstalledStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        InstalledStore {
            packages: LinkedList::new(),
        }
    }

    /// Adds a package with the given mode.
    ///
    /// Returns `true` if the package was added, `false` if it was already
    /// installed. The operation is deliberately idempotent: a package can
    /// never be added twice, no matter what a caller does.
    pub fn add(&mut self, name: String, mode: InstallMode) -> bool {
        if self.contains(&name) {
            return false;
        }
        // O(n) append keeps installation order; registries are small.
        self.packages.push_back(InstalledPackage::new(name, mode));
        true
    }

    /// Returns `true` if a package with this name is installed. O(n).
    pub fn contains(&self, name: &str) -> bool {
        self.packages
            .iter()
            .any(|package| package.name() == name)
    }

    /// Looks up an installed package by name. O(n).
    pub fn get(&self, name: &str) -> Option<&InstalledPackage> {
        self.packages
            .iter()
            .find(|package| package.name() == name)
    }

    /// The installation mode of a package, if installed. O(n).
    pub fn mode_of(&self, name: &str) -> Option<InstallMode> {
        self.get(name).map(InstalledPackage::mode)
    }

    /// Removes a package by name and returns it, or `None` if it was not
    /// installed. O(n).
    pub fn remove(&mut self, name: &str) -> Option<InstalledPackage> {
        self.packages
            .remove_first_where(|package| package.name() == name)
    }

    /// Promotes an existing dependency-mode package to direct mode.
    ///
    /// Returns `true` if the package existed and was a dependency (it is now
    /// direct), `false` otherwise. Promotion never adds or removes packages,
    /// so no dependency is reinstalled (assignment rule 7.2, case B).
    pub fn promote(&mut self, name: &str) -> bool {
        let target = self
            .packages
            .find_mut_where(|package| package.name() == name);
        match target {
            Some(package) if package.mode() == InstallMode::Dependency => {
                package.set_mode(InstallMode::Direct);
                true
            }
            _ => false,
        }
    }

    /// Iterates over all installed packages in installation order.
    pub fn iter(&self) -> impl Iterator<Item = &InstalledPackage> {
        self.packages.iter()
    }

    /// Number of installed packages.
    pub fn len(&self) -> usize {
        self.packages.len()
    }

    /// Returns `true` if nothing is installed.
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }
}

impl Default for InstalledStore {
    fn default() -> Self {
        InstalledStore::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_is_idempotent() {
        let mut store = InstalledStore::new();
        assert!(store.add(String::from("app"), InstallMode::Direct));
        // A second add must not duplicate the package.
        assert!(!store.add(String::from("app"), InstallMode::Direct));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn get_reports_mode() {
        let mut store = InstalledStore::new();
        store.add(String::from("ui"), InstallMode::Dependency);
        assert_eq!(
            store.mode_of("ui"),
            Some(InstallMode::Dependency)
        );
        assert_eq!(store.mode_of("ghost"), None);
    }

    #[test]
    fn promote_switches_mode_once() {
        let mut store = InstalledStore::new();
        store.add(String::from("core"), InstallMode::Dependency);
        assert!(store.promote("core"));
        assert_eq!(store.mode_of("core"), Some(InstallMode::Direct));
        // Already direct: promotion is a no-op and returns false.
        assert!(!store.promote("core"));
        assert!(!store.promote("ghost"));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn remove_returns_package_and_keeps_others() {
        let mut store = InstalledStore::new();
        store.add(String::from("a"), InstallMode::Direct);
        store.add(String::from("b"), InstallMode::Dependency);
        let removed = store.remove("a").expect("a is installed");
        assert_eq!(removed.name(), "a");
        assert_eq!(removed.mode(), InstallMode::Direct);
        assert!(!store.contains("a"));
        assert!(store.contains("b"));
        assert!(store.remove("a").is_none());
    }

    #[test]
    fn iteration_preserves_insertion_order() {
        let mut store = InstalledStore::new();
        store.add(String::from("first"), InstallMode::Direct);
        store.add(String::from("second"), InstallMode::Dependency);
        let names: Vec<&str> = store.iter().map(InstalledPackage::name).collect();
        assert_eq!(names, vec!["first", "second"]);
    }
}
