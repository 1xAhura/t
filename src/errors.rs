//! Application error types shared by every layer.
//!
//! The program must never panic on ordinary user input or invalid package
//! configuration, so all recoverable failure paths flow through
//! [`AppError`]. Each variant maps to one distinguishable situation, and its
//! `Display` implementation produces the final user-facing sentence, so the
//! view layer only has to print `Error: {error}`.

use std::fmt;

#[derive(Debug)]
pub enum AppError {
    /// A requested package (root or transitive dependency) is not defined in
    /// the registry.
    PackageNotFound { name: String },

    /// A directed cycle was found during resolution. `path` is the cycle in
    /// the form `a -> b -> c -> a`.
    DependencyCycle { path: String },

    /// The command targeted a package that is not installed.
    PackageNotInstalled { name: String },

    /// Removal was rejected, either because the package was installed only as
    /// a dependency or because another remaining package still requires it.
    RemovalNotAllowed { name: String, reason: String },

    /// Defensive guard against installing a package twice; the planning layer
    /// normally makes this unreachable.
    AlreadyInstalled { name: String },

    /// An unknown or malformed CLI command.
    InvalidCommand { message: String },

    /// The manifest text is not valid JSON or violates the manifest structure.
    InvalidManifest { message: String },

    /// The registry file is missing, unreadable or not a valid registry.
    RegistryLoad { message: String },

    /// The manifest file could not be read (missing, permission, ...).
    ManifestFile { message: String },

    /// The user answered something other than y/yes/n/no.
    InvalidConfirmation { input: String },
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::PackageNotFound { name } => {
                write!(f, "Package '{name}' does not exist.")
            }
            AppError::DependencyCycle { path } => {
                write!(f, "Circular dependency detected: {path}.")
            }
            AppError::PackageNotInstalled { name } => {
                write!(f, "Package '{name}' is not installed.")
            }
            AppError::RemovalNotAllowed { name, reason } => {
                write!(f, "Cannot remove '{name}'; {reason}.")
            }
            AppError::AlreadyInstalled { name } => {
                write!(f, "Package '{name}' is already installed.")
            }
            AppError::InvalidCommand { message } => {
                write!(f, "{message}")
            }
            AppError::InvalidManifest { message } => {
                write!(f, "Invalid manifest: {message}")
            }
            AppError::RegistryLoad { message } => {
                write!(f, "Failed to load registry: {message}")
            }
            AppError::ManifestFile { message } => {
                write!(f, "Manifest file error: {message}")
            }
            AppError::InvalidConfirmation { input } => {
                write!(
                    f,
                    "Invalid confirmation '{input}'; please answer 'y' or 'n'."
                )
            }
        }
    }
}

impl std::error::Error for AppError {}
