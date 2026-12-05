//! View: interactive terminal interface.

use std::io::Write;

use crate::controller::dependency_resolver::{InstallPlan, RemovePlan};
use crate::controller::package_manager::PackageManager;
use crate::errors::AppError;
use crate::manifest::Manifest;
use crate::model::history::HistoryKind;

/// The result of an interactive `y/n` confirmation.
enum Confirmation {
    /// The user agreed; the caller may commit the plan.
    Confirmed,
    /// The user declined; the plan is dropped and nothing changes.
    Cancelled,
    /// Standard input reached EOF; the caller cancels and the session ends.
    Eof,
}

/// Reads commands from standard input, parses them, displays previews,
/// results and errors, and asks for confirmations.
///
/// The View contains NO dependency-graph logic and NO direct access to the
/// installed state: every state change goes through
/// `PackageManager::plan_*` followed by `PackageManager::commit_*`, exactly
/// the MVC boundary required by the assignment.
pub struct CommandInterface<'m> {
    manager: &'m mut PackageManager,
}

impl<'m> CommandInterface<'m> {
    /// Creates the interface on top of a package manager.
    pub fn new(manager: &'m mut PackageManager) -> Self {
        CommandInterface { manager }
    }

    /// Main read-eval-print loop.
    ///
    /// Exits on `exit`, `quit`, EOF or an input read failure - in every case
    /// through the normal end of `run`, letting owned state (registry,
    /// installed store, history) drop naturally.
    pub fn run(&mut self) {
        self.show_help();
        loop {
            self.show_prompt();
            let Some(line) = self.read_line() else {
                // EOF or read failure: exit safely as if the user typed exit.
                println!("\nGoodbye.");
                return;
            };
            let trimmed = line.trim();
            // An empty input line just shows the prompt again.
            if trimmed.is_empty() {
                continue;
            }
            let (command, rest) = split_command(trimmed);
            match command {
                "install" => self.command_install(rest),
                "remove" => self.command_remove(rest),
                "list" => self.command_list(rest),
                "history" => self.command_history(rest),
                "install-json" => self.command_install_json(rest),
                "install-file" => self.command_install_file(rest),
                "help" => self.show_help(),
                "exit" | "quit" => {
                    println!("Goodbye.");
                    return;
                }
                other => {
                    self.show_error(&AppError::InvalidCommand {
                        message: format!("Invalid command '{other}'."),
                    });
                    println!("Type 'help' to see the available commands.");
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Command handlers
    // ------------------------------------------------------------------

    /// `install <package>`
    fn command_install(&mut self, rest: &str) {
        let name = match require_single_argument("install", rest) {
            Ok(name) => name,
            Err(error) => return self.show_error(&error),
        };
        let roots = vec![name.clone()];
        let plan = match self.manager.plan_install(&roots) {
            Ok(plan) => plan,
            Err(error) => return self.show_error(&error),
        };
        if plan.is_no_op() {
            // Rule 7.2 case A: already directly installed -> no-op, no
            // confirmation needed, no history entry (nothing changed).
            println!("Package '{name}' is already directly installed; nothing to do.");
            return;
        }
        self.show_install_preview(&plan);
        match self.confirm("Proceed with installation?") {
            Confirmation::Confirmed => {
                let outcome = self
                    .manager
                    .commit_install(plan, HistoryKind::Install);
                self.show_install_result(&outcome);
            }
            Confirmation::Cancelled => {
                println!("Installation cancelled. No changes were made.");
            }
            Confirmation::Eof => {
                println!("Installation cancelled. No changes were made.");
            }
        }
    }

    /// `remove <package>`
    fn command_remove(&mut self, rest: &str) {
        let name = match require_single_argument("remove", rest) {
            Ok(name) => name,
            Err(error) => return self.show_error(&error),
        };
        let plan = match self.manager.plan_remove(&name) {
            Ok(plan) => plan,
            Err(error) => return self.show_error(&error),
        };
        self.show_remove_preview(&plan);
        match self.confirm("Proceed with removal?") {
            Confirmation::Confirmed => {
                let outcome = self.manager.commit_remove(plan);
                println!("Removed {} package(s).", outcome.removed);
            }
            Confirmation::Cancelled | Confirmation::Eof => {
                println!("Removal cancelled. No changes were made.");
            }
        }
    }

    /// `list`
    fn command_list(&self, rest: &str) {
        if let Err(error) = require_no_arguments("list", rest) {
            return self.show_error(&error);
        }
        let installed = self.manager.installed();
        if installed.is_empty() {
            println!("No packages are installed.");
            return;
        }
        println!("Installed packages ({}):", installed.len());
        for package in installed.iter() {
            println!("  {} [{}]", package.name(), package.mode().label());
        }
    }

    /// `history`
    fn command_history(&self, rest: &str) {
        if let Err(error) = require_no_arguments("history", rest) {
            return self.show_error(&error);
        }
        let history = self.manager.history();
        if history.is_empty() {
            println!("No successful commands recorded yet.");
            return;
        }
        println!("History (newest first):");
        for (index, entry) in history.iter().enumerate() {
            println!(
                "  {}. {} {}",
                index + 1,
                entry.kind().label(),
                entry.detail()
            );
        }
    }

    /// `install-json <manifest>`
    fn command_install_json(&mut self, rest: &str) {
        if rest.is_empty() {
            let error = AppError::InvalidCommand {
                message: "Invalid usage; expected: install-json <manifest-json>"
                    .to_string(),
            };
            return self.show_error(&error);
        }
        // The rest of the line is the manifest, so spaces inside the JSON
        // are preserved by `split_command`.
        let manifest = match Manifest::parse_str(rest) {
            Ok(manifest) => manifest,
            Err(error) => return self.show_error(&error),
        };
        self.run_manifest_install(manifest, HistoryKind::InstallJson);
    }

    /// `install-file [path]`
    fn command_install_file(&mut self, rest: &str) {
        // One optional path argument; parsing file paths from a whitespace
        // split is a simple parsing task, so a Vec is fine here.
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        let path = match tokens.as_slice() {
            [] => "package.json",
            [path] => path,
            _ => {
                let error = AppError::InvalidCommand {
                    message: "Invalid usage; expected: install-file [path]"
                        .to_string(),
                };
                return self.show_error(&error);
            }
        };
        let manifest = match Manifest::read_file(path) {
            Ok(manifest) => manifest,
            Err(error) => return self.show_error(&error),
        };
        self.run_manifest_install(manifest, HistoryKind::InstallFile);
    }

    /// Shared manifest installation workflow for `install-json` and
    /// `install-file` (assignment section 9.3: both commands reuse one
    /// engine, only the history kind differs).
    fn run_manifest_install(
        &mut self,
        manifest: Manifest,
        kind: HistoryKind,
    ) {
        if manifest.is_empty() {
            // Empty manifest: message only - no confirmation, no state
            // change, no history entry.
            println!("The manifest contains no dependencies; nothing to install.");
            return;
        }
        let plan = match self.manager.plan_install(manifest.dependencies()) {
            Ok(plan) => plan,
            Err(error) => return self.show_error(&error),
        };
        if plan.is_no_op() {
            println!("All requested packages are already directly installed; nothing to do.");
            return;
        }
        self.show_install_preview(&plan);
        match self.confirm("Proceed with installation?") {
            Confirmation::Confirmed => {
                let outcome = self.manager.commit_install(plan, kind);
                self.show_install_result(&outcome);
            }
            Confirmation::Cancelled | Confirmation::Eof => {
                println!("Installation cancelled. No changes were made.");
            }
        }
    }

    // ------------------------------------------------------------------
    // Display helpers
    // ------------------------------------------------------------------

    /// Prints the prompt. A flush failure is non-fatal and ignored.
    fn show_prompt(&self) {
        print!("mini-npm> ");
        let _ = std::io::stdout().flush();
    }

    /// Reads one line of input; `None` on EOF or read failure.
    fn read_line(&self) -> Option<String> {
        let mut buffer = String::new();
        match std::io::stdin().read_line(&mut buffer) {
            // Ok(0) means end of input.
            Ok(0) => None,
            Ok(_) => Some(buffer),
            Err(_) => None,
        }
    }

    /// Prints an error in the uniform `Error: ...` format. Errors never
    /// escape the interface loop, so the program cannot crash on bad input.
    fn show_error(&self, error: &AppError) {
        println!("Error: {error}");
    }

    /// Interactive `y/n` question. Invalid answers are reported and the
    /// question is repeated; EOF cancels the operation.
    fn confirm(&mut self, prompt: &str) -> Confirmation {
        loop {
            print!("{prompt} [y/n] ");
            let _ = std::io::stdout().flush();
            let Some(text) = self.read_line() else {
                println!();
                return Confirmation::Eof;
            };
            match parse_confirmation(&text) {
                Ok(true) => return Confirmation::Confirmed,
                Ok(false) => return Confirmation::Cancelled,
                Err(error) => self.show_error(&error),
            }
        }
    }

    /// Install preview: what will be installed, what is already there and
    /// what will be promoted.
    fn show_install_preview(&self, plan: &InstallPlan) {
        let roots = join_roots(plan.roots());
        println!("Installation plan for: {roots}");
        if !plan.to_install().is_empty() {
            println!("The following packages will be installed:");
            for target in plan.to_install() {
                let role = match target.mode() {
                    crate::model::installed_package::InstallMode::Direct => {
                        "(directly requested)"
                    }
                    crate::model::installed_package::InstallMode::Dependency => {
                        "(dependency)"
                    }
                };
                println!("  {} {role}", target.name());
            }
        }
        if !plan.already_installed().is_empty() {
            println!("Already installed (no changes):");
            for package in plan.already_installed() {
                println!("  {} ({})", package.name(), package.mode().label());
            }
        }
        if !plan.promote().is_empty() {
            println!("Will be promoted from dependency to directly installed:");
            for name in plan.promote() {
                println!("  {name}");
            }
        }
    }

    /// Removal preview: what will be removed and what stays.
    fn show_remove_preview(&self, plan: &RemovePlan) {
        println!("Removal plan for: {}", plan.target());
        println!("The following packages will be removed:");
        for name in plan.removal() {
            println!("  {name}");
        }
        if plan.staying().is_empty() {
            println!("No packages will remain installed.");
        } else {
            println!("The following packages will remain installed:");
            for name in plan.staying() {
                println!("  {name}");
            }
        }
    }

    /// Success message after a committed installation.
    fn show_install_result(
        &self,
        outcome: &crate::controller::package_manager::InstallOutcome,
    ) {
        if outcome.promoted > 0 {
            println!(
                "Promoted {} package(s) to direct installation.",
                outcome.promoted
            );
        }
        if outcome.newly_installed > 0 {
            println!(
                "Successfully installed {} package(s).",
                outcome.newly_installed
            );
        }
    }

    /// `help` text.
    fn show_help(&self) {
        println!("Available commands:");
        println!("  install <package>        Install a package and all its dependencies");
        println!("  remove <package>         Remove a directly installed package and unused dependencies");
        println!("  list                     Show all installed packages and their mode");
        println!("  history                  Show successful commands, newest first");
        println!("  install-json <manifest>  Install packages from an inline JSON manifest");
        println!("  install-file [path]      Install packages from a manifest file (default: package.json)");
        println!("  help                     Show this help text");
        println!("  exit | quit              Leave the application");
    }
}

/// Parses a confirmation answer: y/yes accept, n/no decline, everything else
/// is an [`AppError::InvalidConfirmation`]. Extracted as a pure function so
/// it can be unit-tested without stdin.
pub fn parse_confirmation(text: &str) -> Result<bool, AppError> {
    let answer = text.trim();
    match answer.to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(true),
        "n" | "no" => Ok(false),
        _ => Err(AppError::InvalidConfirmation {
            input: answer.to_string(),
        }),
    }
}

/// Splits `install app` into `("install", "app")`, keeping the remainder
/// intact (with spaces) for `install-json`.
fn split_command(line: &str) -> (&str, &str) {
    match line.find(char::is_whitespace) {
        Some(index) => (&line[..index], line[index..].trim()),
        None => (line, ""),
    }
}

/// Validates that a command received exactly one argument.
fn require_single_argument(command: &str, rest: &str) -> Result<String, AppError> {
    // Parsing arguments is a simple parsing task, so a temporary Vec is
    // acceptable here (it is not application state).
    let arguments: Vec<&str> = rest.split_whitespace().collect();
    match arguments.as_slice() {
        [name] => Ok((*name).to_string()),
        [] => Err(AppError::InvalidCommand {
            message: format!("Invalid usage; expected: {command} <package>"),
        }),
        _ => Err(AppError::InvalidCommand {
            message: format!(
                "Invalid usage; {command} takes exactly one package name"
            ),
        }),
    }
}

/// Validates that a command received no arguments.
fn require_no_arguments(command: &str, rest: &str) -> Result<(), AppError> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err(AppError::InvalidCommand {
            message: format!("Invalid usage; {command} takes no arguments"),
        })
    }
}

/// Joins the requested root names for the preview header.
fn join_roots(roots: &crate::data_structures::linked_list::LinkedList<String>) -> String {
    let mut joined = String::new();
    for (index, name) in roots.iter().enumerate() {
        if index > 0 {
            joined.push_str(", ");
        }
        joined.push_str(name);
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_accepts_y_yes_n_no() {
        assert!(parse_confirmation("y").unwrap());
        assert!(parse_confirmation(" YES ").unwrap());
        assert!(!parse_confirmation("n").unwrap());
        assert!(!parse_confirmation("No").unwrap());
    }

    #[test]
    fn confirmation_rejects_anything_else() {
        let error = parse_confirmation("maybe").expect_err("must fail");
        assert!(matches!(error, AppError::InvalidConfirmation { .. }));
        assert!(parse_confirmation("").is_err());
    }

    #[test]
    fn split_command_keeps_json_payload_intact() {
        let (command, rest) = split_command(
            "install-json {\"dependencies\": [\"ui\", \"logger\"]}",
        );
        assert_eq!(command, "install-json");
        assert_eq!(rest, "{\"dependencies\": [\"ui\", \"logger\"]}");
    }

    #[test]
    fn split_command_without_arguments() {
        let (command, rest) = split_command("list");
        assert_eq!(command, "list");
        assert_eq!(rest, "");
    }
}
