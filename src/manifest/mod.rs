//! JSON manifest (bonus feature): parsing both accepted formats while
//! preserving the original declaration order of the requested packages.

mod parser;

pub use parser::Manifest;
