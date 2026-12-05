//! Model layer: application data and state.
//!
//! * [`package::PackageDefinition`] - static registry definition of a package
//! * [`registry::PackageRegistry`] - name -> definition lookup
//! * [`installed_package::InstalledPackage`] - one installed package with its
//!   installation mode (direct vs dependency)
//! * [`installed_store::InstalledStore`] - the single owner of installed state
//! * [`history::CommandHistory`] - successful state-changing commands
//!
//! Everything below is pure data and state manipulation; no terminal I/O and
//! no graph algorithms happen here.

pub mod history;
pub mod installed_package;
pub mod installed_store;
pub mod package;
pub mod registry;
