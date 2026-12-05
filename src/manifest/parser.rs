//! Manifest parsing for the JSON installation bonus feature.
//!
//! Two formats must be accepted for the required `dependencies` field:
//!
//! * Format A - an array of package names: `{"dependencies": ["ui", "logger"]}`
//! * Format B - an object mapping names to informational version strings:
//!   `{"dependencies": {"ui": "^1.0.0", "logger": "^2.0.0"}}`
//!
//! ## Why a hand-written `Deserialize` implementation?
//!
//! Root packages must be processed in their original declaration order
//! (assignment section 9.2). `serde_json`'s default maps sort keys
//! alphabetically, so deserializing format B into a map and iterating it
//! would silently reorder `{"zeta": ..., "alpha": ...}` into
//! `["alpha", "zeta"]`. `serde_json` streams map keys in document order
//! through `MapAccess`, so a custom `Deserialize` implementation collects the
//! names exactly as they were written in the JSON text - no external
//! order-preserving map crate needed.
//!
//! The parsed names are kept in a `Vec<String>`, which is allowed here: the
//! manifest is a transient parsing result (a "simple parsing task"), and its
//! contents are handed to the resolver immediately after parsing.

use serde::de::{
    Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
};

use crate::errors::AppError;

/// A parsed manifest: the requested root packages in declaration order,
/// duplicates removed.
#[derive(Debug, Clone)]
pub struct Manifest {
    dependencies: Vec<String>,
}

impl Manifest {
    /// Parses manifest JSON text (`install-json`).
    pub fn parse_str(text: &str) -> Result<Self, AppError> {
        serde_json::from_str::<Manifest>(text).map_err(|error| {
            AppError::InvalidManifest {
                message: error.to_string(),
            }
        })
    }

    /// Reads and parses a manifest file (`install-file`).
    ///
    /// File-level problems (missing file, permission errors) become
    /// [`AppError::ManifestFile`]; JSON/structure problems become
    /// [`AppError::InvalidManifest`].
    pub fn read_file(path: &str) -> Result<Self, AppError> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            let message = if error.kind() == std::io::ErrorKind::NotFound {
                format!("'{path}' not found")
            } else {
                format!("could not read '{path}' ({error})")
            };
            AppError::ManifestFile { message }
        })?;
        Self::parse_str(&text)
    }

    /// The requested root packages in their original declaration order,
    /// without duplicates.
    pub fn dependencies(&self) -> &[String] {
        &self.dependencies
    }

    /// `true` when the manifest requests no packages at all. Such a manifest
    /// produces a message, never a confirmation and never a history entry
    /// (assignment section 9.2).
    pub fn is_empty(&self) -> bool {
        self.dependencies.is_empty()
    }
}

/// The `dependencies` field before flattening: either format A or format B.
///
/// The version strings of format B are informational only and are discarded;
/// only the (order-preserving) key sequence matters.
enum RawDependencies {
    Names(Vec<String>),
    Pairs(Vec<(String, String)>),
}

/// Visitor for the `dependencies` field, accepting both formats.
struct RawDependenciesVisitor;

impl<'de> Visitor<'de> for RawDependenciesVisitor {
    type Value = RawDependencies;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "an array of package names or an object of name/version pairs",
        )
    }

    // Format A: an array of package name strings.
    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut names = Vec::new();
        while let Some(name) = seq.next_element::<String>()? {
            if name.is_empty() {
                return Err(serde::de::Error::custom(
                    "package names must not be empty",
                ));
            }
            names.push(name);
        }
        Ok(RawDependencies::Names(names))
    }

    // Format B: an object of name -> version string pairs. Keys are visited
    // in document order, which is what preserves the declaration order.
    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut pairs = Vec::new();
        while let Some(name) = map.next_key::<String>()? {
            if name.is_empty() {
                return Err(serde::de::Error::custom(
                    "package names must not be empty",
                ));
            }
            // Versions are informational only; they must still be strings so
            // unsupported types are rejected explicitly.
            let version: String = map.next_value()?;
            pairs.push((name, version));
        }
        Ok(RawDependencies::Pairs(pairs))
    }
}

impl<'de> Deserialize<'de> for RawDependencies {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // `deserialize_any` inspects the first JSON token: `[` -> visit_seq,
        // `{` -> visit_map, anything else -> the visitor's default error
        // ("invalid type: ... expected an array of package names or ..."),
        // which satisfies the "do not silently accept unsupported data
        // types" requirement.
        deserializer.deserialize_any(RawDependenciesVisitor)
    }
}

/// Visitor for the manifest root object.
struct ManifestVisitor;

impl<'de> Visitor<'de> for ManifestVisitor {
    type Value = Manifest;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a manifest object with a 'dependencies' field")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut dependencies: Option<RawDependencies> = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == "dependencies" {
                if dependencies.is_some() {
                    return Err(serde::de::Error::duplicate_field(
                        "dependencies",
                    ));
                }
                dependencies = Some(map.next_value()?);
            } else {
                // Real npm manifests carry other top-level fields (name,
                // version, ...). They are skipped explicitly; `IgnoredAny`
                // still validates that the value is well-formed JSON.
                map.next_value::<IgnoredAny>()?;
            }
        }
        match dependencies {
            Some(raw) => Ok(Manifest::flatten(raw)),
            None => Err(serde::de::Error::missing_field("dependencies")),
        }
    }
}

impl<'de> Deserialize<'de> for Manifest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // The manifest root must be a JSON object.
        deserializer.deserialize_map(ManifestVisitor)
    }
}

impl Manifest {
    /// Converts either raw format into a single ordered, deduplicated name
    /// list. First occurrences win, and the order of first occurrences is
    /// kept (assignment rules 7.6 and 9.2).
    fn flatten(raw: RawDependencies) -> Self {
        let names = match raw {
            RawDependencies::Names(names) => names,
            // Format B: the version values are dropped, only the
            // (document-ordered) names are kept.
            RawDependencies::Pairs(pairs) => {
                pairs.into_iter().map(|(name, _version)| name).collect()
            }
        };
        // Drop duplicates while preserving the order of first occurrences.
        let mut unique: Vec<String> = Vec::new();
        for name in names {
            if !unique.contains(&name) {
                unique.push(name);
            }
        }
        Manifest {
            dependencies: unique,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_format_preserves_order() {
        let manifest =
            Manifest::parse_str(r#"{"dependencies": ["ui", "logger"]}"#)
                .expect("valid manifest");
        assert_eq!(
            manifest.dependencies(),
            &["ui".to_string(), "logger".to_string()]
        );
        assert!(!manifest.is_empty());
    }

    #[test]
    fn object_format_preserves_original_key_order() {
        // Alphabetically "alpha" < "zeta"; the document order must win.
        let manifest = Manifest::parse_str(
            r#"{"dependencies": {"zeta": "^1.0.0", "alpha": "^2.0.0"}}"#,
        )
        .expect("valid manifest");
        assert_eq!(
            manifest.dependencies(),
            &["zeta".to_string(), "alpha".to_string()]
        );
    }

    #[test]
    fn duplicate_requested_packages_are_ignored() {
        let manifest =
            Manifest::parse_str(r#"{"dependencies": ["ui", "ui", "logger", "ui"]}"#)
                .expect("valid manifest");
        assert_eq!(
            manifest.dependencies(),
            &["ui".to_string(), "logger".to_string()]
        );
    }

    #[test]
    fn empty_array_manifest_is_empty() {
        let manifest =
            Manifest::parse_str(r#"{"dependencies": []}"#).expect("valid manifest");
        assert!(manifest.is_empty());
        assert_eq!(manifest.dependencies().len(), 0);
    }

    #[test]
    fn empty_object_manifest_is_empty() {
        let manifest =
            Manifest::parse_str(r#"{"dependencies": {}}"#).expect("valid manifest");
        assert!(manifest.is_empty());
    }

    #[test]
    fn unknown_top_level_fields_are_ignored() {
        let manifest = Manifest::parse_str(
            r#"{"name": "my-project", "version": "1.0.0", "dependencies": ["ui"]}"#,
        )
        .expect("valid manifest");
        assert_eq!(manifest.dependencies(), &["ui".to_string()]);
    }

    #[test]
    fn invalid_json_is_rejected() {
        let error = Manifest::parse_str("{ not json").expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
    }

    #[test]
    fn missing_dependencies_field_is_rejected() {
        let error = Manifest::parse_str(r#"{"name": "x"}"#).expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
    }

    #[test]
    fn unsupported_dependency_types_are_rejected() {
        // A number instead of array/object.
        let error = Manifest::parse_str(r#"{"dependencies": 5}"#)
            .expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
        // Numbers inside the array.
        let error = Manifest::parse_str(r#"{"dependencies": [1, 2]}"#)
            .expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
        // Non-string version values.
        let error = Manifest::parse_str(r#"{"dependencies": {"ui": 3}}"#)
            .expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
        // A bare string instead of an object root.
        let error = Manifest::parse_str(r#""ui""#).expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
    }

    #[test]
    fn missing_manifest_file_is_reported_as_file_error() {
        let error = Manifest::read_file("/definitely/not/package.json")
            .expect_err("must fail");
        assert!(matches!(error, AppError::ManifestFile { .. }));
    }

    #[test]
    fn malformed_manifest_file_is_reported_as_invalid_manifest() {
        // Set up a scratch file in the system temp directory.
        let path = std::env::temp_dir().join("mini-npm-test-bad-manifest.json");
        std::fs::write(&path, "{ not json").expect("write scratch file");
        let error =
            Manifest::read_file(path.to_str().expect("utf-8 path")).expect_err("must fail");
        assert!(matches!(error, AppError::InvalidManifest { .. }));
        std::fs::remove_file(&path).expect("cleanup scratch file");
    }
}
