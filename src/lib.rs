//! mini-npm: an in-memory package manager implemented from scratch.
//!
//! The crate follows the MVC pattern required by the assignment:
//!
//! * [`model`] - application state (registry, installed packages, history)
//! * [`controller`] - dependency resolution, planning, committing, history
//! * [`view`] - interactive terminal interface
//! * [`data_structures`] - the hand-written generic collections
//!   (`Array`, `LinkedList`, `Queue`, `Stack`) used throughout the core logic
//! * [`manifest`] - JSON manifest parsing for the bonus feature
//! * [`errors`] - the shared application error type
//!
//! The binary (`main.rs`) only wires the layers together: it loads the
//! registry from a JSON file, builds the `PackageManager` and hands it to
//! the `CommandInterface`.

pub mod controller;
pub mod data_structures;
pub mod errors;
pub mod manifest;
pub mod model;
pub mod view;
