//! Controller: command coordination. The `PackageManager` is the single
//! component the View talks to.

use crate::controller::dependency_resolver::{
    DependencyResolver, InstallPlan, RemovePlan,
};
use crate::errors::AppError;
use crate::model::history::{CommandHistory, HistoryKind};
use crate::model::installed_store::InstalledStore;
use crate::model::registry::PackageRegistry;

/// Summary counts of a committed installation.
#[derive(Debug, Clone, Copy)]
pub struct InstallOutcome {
    /// Newly added packages.
    pub newly_installed: usize,
    /// Packages promoted from dependency to direct.
    pub promoted: usize,
}

/// Summary counts of a committed removal.
#[derive(Debug, Clone, Copy)]
pub struct RemoveOutcome {
    /// Removed packages (target plus newly unused dependencies).
    pub removed: usize,
}

/// Coordinates registry queries, dependency resolution, planning, committing
/// and history (assignment section 3, Controller).
///
/// It contains no terminal I/O. The View calls a `plan_*` method, displays
/// the returned plan, asks for confirmation, and only then calls the
/// matching `commit_*` method. If planning fails or the user cancels, the
/// plan object is simply dropped - because no commit method was called, the
/// installed state is untouched. That is the whole atomicity mechanism
/// (assignment rule 7.5): there is no rollback, state changes happen only in
/// the commit step, after all validation succeeded.
pub struct PackageManager {
    registry: PackageRegistry,
    installed: InstalledStore,
    history: CommandHistory,
}

impl PackageManager {
    /// Creates a manager over a loaded registry. Nothing is installed yet.
    pub fn new(registry: PackageRegistry) -> Self {
        PackageManager {
            registry,
            installed: InstalledStore::new(),
            history: CommandHistory::new(),
        }
    }

    /// Plans an installation (see [`DependencyResolver::plan_install`]).
    pub fn plan_install(
        &self,
        roots: &[String],
    ) -> Result<InstallPlan, AppError> {
        let resolver = DependencyResolver::new(&self.registry);
        resolver.plan_install(roots, &self.installed)
    }

    /// Plans a removal (see [`DependencyResolver::plan_remove`]).
    pub fn plan_remove(&self, name: &str) -> Result<RemovePlan, AppError> {
        let resolver = DependencyResolver::new(&self.registry);
        resolver.plan_remove(name, &self.installed)
    }

    /// Applies a validated installation plan and records one history entry.
    ///
    /// `kind` distinguishes the command that produced the plan (`install`,
    /// `install-json`, `install-file`); the summary lists the requested
    /// roots. The store's `add` is idempotent, so the "never install twice"
    /// invariant cannot be violated even by a defective plan.
    pub fn commit_install(
        &mut self,
        plan: InstallPlan,
        kind: HistoryKind,
    ) -> InstallOutcome {
        // The history summary is built from the roots before the plan is
        // consumed by the loops below.
        let summary = join_names(plan.roots.iter());
        let mut newly_installed = 0usize;
        let mut promoted = 0usize;
        for target in plan.to_install {
            let (name, mode) = target.into_parts();
            if self.installed.add(name, mode) {
                newly_installed += 1;
            }
        }
        for name in plan.promote {
            if self.installed.promote(&name) {
                promoted += 1;
            }
        }
        self.history.record(kind, summary);
        InstallOutcome {
            newly_installed,
            promoted,
        }
    }

    /// Applies a validated removal plan and records one history entry.
    pub fn commit_remove(&mut self, plan: RemovePlan) -> RemoveOutcome {
        let mut removed = 0usize;
        for name in plan.removal {
            if self.installed.remove(&name).is_some() {
                removed += 1;
            }
        }
        self.history
            .record(HistoryKind::Remove, plan.target.clone());
        RemoveOutcome { removed }
    }

    /// Read-only access for the View (`list`, `history`) and for tests.
    pub fn installed(&self) -> &InstalledStore {
        &self.installed
    }

    /// Read-only access for the View (`history`) and for tests.
    pub fn history(&self) -> &CommandHistory {
        &self.history
    }

    /// Read-only access to the registry (used by the startup banner).
    pub fn registry(&self) -> &PackageRegistry {
        &self.registry
    }
}

/// Joins names with `", "` for history summaries like `ui, logger`.
fn join_names<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let mut joined = String::new();
    for (index, name) in names.enumerate() {
        if index > 0 {
            joined.push_str(", ");
        }
        joined.push_str(name);
    }
    joined
}
