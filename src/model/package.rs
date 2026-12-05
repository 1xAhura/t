//! Static package definitions stored in the registry.

use crate::data_structures::linked_list::LinkedList;

/// The static definition of one package: its unique name and the names of its
/// direct dependencies.
///
/// Dependency names are kept in a [`LinkedList`] because the registry itself
/// is a linked-list-based collection and dependency lists must grow without a
/// fixed capacity. Duplicates are dropped at construction time, so every
/// dependency is processed exactly once (assignment rule 7.6).
#[derive(Debug)]
pub struct PackageDefinition {
    name: String,
    dependencies: LinkedList<String>,
}

impl PackageDefinition {
    /// Creates a definition. Duplicate dependency declarations are ignored
    /// while the original order is preserved.
    pub fn new(name: String, dependencies: Vec<String>) -> Self {
        let mut unique = LinkedList::new();
        for dependency in dependencies {
            // `contains` is O(k) on the dependency list, but dependency lists
            // are short, and deduplication happens once per definition.
            if !unique.contains(&dependency) {
                unique.push_back(dependency);
            }
        }
        PackageDefinition {
            name,
            dependencies: unique,
        }
    }

    /// The unique package name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Direct dependencies in declaration order, without duplicates.
    pub fn dependencies(&self) -> &LinkedList<String> {
        &self.dependencies
    }
}
