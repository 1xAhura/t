//! The package registry: static definitions loaded from an external JSON
//! file, kept fully in memory.

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};

use crate::data_structures::linked_list::LinkedList;
use crate::errors::AppError;
use crate::model::package::PackageDefinition;

/// Stores all [`PackageDefinition`]s and answers lookups by name.
///
/// The registry is the Model's read-only source of truth for "which packages
/// exist and what do they depend on". It deliberately does NOT validate that
/// dependency names point to defined packages: the assignment's example
/// registry itself contains `broken -> ghost`, and dangling dependencies are
/// reported as [`AppError::PackageNotFound`] at resolution time instead.
///
/// Lookup is a linear scan over a linked list (O(n)). A hash map would be
/// faster, but the assignment forbids hash-based collections as the primary
/// storage of core state, and registries used for this project are small, so
/// the scan is negligible.
#[derive(Debug)]
pub struct PackageRegistry {
    packages: LinkedList<PackageDefinition>,
}

impl PackageRegistry {
    /// Builds a registry from definitions, rejecting duplicate or empty
    /// package names and empty dependency names.
    pub fn new(definitions: Vec<PackageDefinition>) -> Result<Self, AppError> {
        let mut packages = LinkedList::new();
        for definition in definitions {
            let name = definition.name();
            if name.is_empty() {
                return Err(AppError::RegistryLoad {
                    message: "package names must not be empty".to_string(),
                });
            }
            for dependency in definition.dependencies() {
                if dependency.is_empty() {
                    return Err(AppError::RegistryLoad {
                        message: format!(
                            "package '{name}' declares an empty dependency name"
                        ),
                    });
                }
            }
            if packages
                .iter()
                .any(|existing: &PackageDefinition| existing.name() == name)
            {
                return Err(AppError::RegistryLoad {
                    message: format!("duplicate package definition '{name}'"),
                });
            }
            packages.push_back(definition);
        }
        Ok(PackageRegistry { packages })
    }

    /// Parses a registry from JSON text of the form
    /// `{ "name": ["dep", ...], ... }`.
    ///
    /// Deserializes through [`RawRegistry`] (document order, duplicate keys
    /// rejected), then converts the temporary parse buffer into the real
    /// linked-list-backed model.
    pub fn from_json(text: &str) -> Result<Self, AppError> {
        let raw: RawRegistry = serde_json::from_str(text).map_err(|error| {
            AppError::RegistryLoad {
                message: format!("invalid registry JSON: {error}"),
            }
        })?;
        let definitions = raw
            .entries
            .into_iter()
            .map(|(name, dependencies)| PackageDefinition::new(name, dependencies))
            .collect();
        PackageRegistry::new(definitions)
    }

    /// Loads the registry from a file, mapping all failures (missing file,
    /// read errors, malformed JSON, duplicate names) to
    /// [`AppError::RegistryLoad`] with a message naming the file.
    pub fn load_from_file(path: &str) -> Result<Self, AppError> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            let reason = if error.kind() == std::io::ErrorKind::NotFound {
                "file not found".to_string()
            } else {
                format!("could not read file ({error})")
            };
            AppError::RegistryLoad {
                message: format!("'{path}': {reason}"),
            }
        })?;
        Self::from_json(&text)
    }

    /// Finds a definition by name. O(n) linear scan.
    pub fn lookup(&self, name: &str) -> Option<&PackageDefinition> {
        self.packages
            .iter()
            .find(|definition| definition.name() == name)
    }

    /// Returns `true` if a package with this name exists. O(n).
    pub fn contains(&self, name: &str) -> bool {
        self.lookup(name).is_some()
    }

    /// Number of defined packages.
    pub fn len(&self) -> usize {
        self.packages.len()
    }

    /// Returns `true` if the registry defines no packages.
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }

    /// Iterates over all definitions in file order.
    pub fn iter(&self) -> impl Iterator<Item = &PackageDefinition> {
        self.packages.iter()
    }
}

// ---------------------------------------------------------------------------
// Custom deserialization
//
// A plain `#[derive(Deserialize)]` over a map type cannot work here: hash
// maps are forbidden as core state, they lose the document order, and they
// would silently swallow duplicate package names instead of reporting them.
// This hand-written `Deserialize` implementation receives keys in document
// order through `MapAccess`, detects duplicates, and collects the entries
// into a `Vec`, which is used purely as a temporary parsing buffer before
// the data moves into the linked-list-backed model.
// ---------------------------------------------------------------------------

/// Exists only during JSON parsing; converted into
/// [`PackageDefinition`] values afterwards.
struct RawRegistry {
    entries: Vec<(String, Vec<String>)>,
}

struct RawRegistryVisitor;

impl<'de> Visitor<'de> for RawRegistryVisitor {
    type Value = RawRegistry;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an object mapping package names to dependency arrays")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut entries = Vec::new();
        while let Some(name) = map.next_key::<String>()? {
            if entries.iter().any(|(existing, _)| *existing == name) {
                return Err(serde::de::Error::custom(format!(
                    "duplicate package definition '{name}'"
                )));
            }
            let dependencies: Vec<String> = map.next_value()?;
            entries.push((name, dependencies));
        }
        Ok(RawRegistry { entries })
    }
}

impl<'de> Deserialize<'de> for RawRegistry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(RawRegistryVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_json_keeps_definitions_and_dedups_dependencies() {
        let registry =
            PackageRegistry::from_json(r#"{"ui": ["core", "core", "utils"], "z": []}"#)
                .expect("valid registry");
        assert_eq!(registry.len(), 2);
        let ui = registry.lookup("ui").expect("ui exists");
        let deps: Vec<&str> = ui.dependencies().iter().map(String::as_str).collect();
        assert_eq!(deps, vec!["core", "utils"]);
    }

    #[test]
    fn from_json_rejects_malformed_json() {
        let error = PackageRegistry::from_json("{ not json").expect_err("must fail");
        assert!(matches!(error, AppError::RegistryLoad { .. }));
    }

    #[test]
    fn from_json_rejects_duplicate_package_names() {
        let error = PackageRegistry::from_json(r#"{"a": [], "a": []}"#)
            .expect_err("duplicates must fail");
        assert!(matches!(error, AppError::RegistryLoad { .. }));
    }

    #[test]
    fn from_json_allows_dangling_dependency_names() {
        // `broken -> ghost` is valid registry data; ghost only fails when
        // something actually tries to install through it.
        let registry =
            PackageRegistry::from_json(r#"{"broken": ["utils", "ghost"]}"#)
                .expect("dangling deps are allowed");
        assert!(registry.contains("broken"));
        assert!(!registry.contains("ghost"));
    }

    #[test]
    fn load_from_file_reports_missing_file() {
        let error =
            PackageRegistry::load_from_file("/definitely/not/a/registry.json")
                .expect_err("missing file must fail");
        assert!(matches!(error, AppError::RegistryLoad { .. }));
        let message = error.to_string();
        assert!(message.contains("not found"), "message: {message}");
    }
}
