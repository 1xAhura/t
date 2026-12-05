//! Binary entry point: wires the MVC layers together.
//!
//! Responsibilities kept deliberately tiny:
//! 1. Optionally take a registry path from the command line
//!    (`cargo run -- path/to/registry.json`), defaulting to
//!    `data/registry.json` so the instructor can swap the registry without
//!    touching any code.
//! 2. Load the registry; on failure print the error and exit with a nonzero
//!    status (no panic, no backtrace).
//! 3. Build the Model/Controller (`PackageManager`), wrap it in the View
//!    (`CommandInterface`) and run the interactive session.

use mini_npm::controller::package_manager::PackageManager;
use mini_npm::errors::AppError;
use mini_npm::model::registry::PackageRegistry;
use mini_npm::view::command_interface::CommandInterface;

/// The registry location used when no command line argument is given.
const DEFAULT_REGISTRY_PATH: &str = "data/registry.json";

fn main() {
    // First optional argument: custom registry path.
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        DEFAULT_REGISTRY_PATH.to_string()
    });

    let registry = match PackageRegistry::load_from_file(&path) {
        Ok(registry) => registry,
        // Registry problems are handled gracefully: a clear message and a
        // clean exit, no panic and no stack trace.
        Err(error) => exit_with_error(&error),
    };
    println!(
        "Loaded {} package definitions from '{path}'.",
        registry.len()
    );

    let mut manager = PackageManager::new(registry);
    let mut interface = CommandInterface::new(&mut manager);
    interface.run();
    // Everything (registry, installed store, history) is released here by
    // normal ownership and drop - nothing needs explicit cleanup.
}

/// Prints the error and terminates with exit code 1.
fn exit_with_error(error: &AppError) -> ! {
    println!("Error: {error}");
    std::process::exit(1);
}
