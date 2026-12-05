//! Controller: dependency graph algorithms (BFS reachable_packages, DFS cycle detection,
//! packages_to_remove planning).

use crate::data_structures::linked_list::{Iter, LinkedList};
use crate::data_structures::queue::Queue;
use crate::data_structures::stack::Stack;
use crate::errors::AppError;
use crate::model::installed_package::{InstallMode, InstalledPackage};
use crate::model::installed_store::InstalledStore;
use crate::model::package::PackageDefinition;
use crate::model::registry::PackageRegistry;

/// One package scheduled for installation by an [`InstallPlan`].
#[derive(Debug, Clone)]
pub struct InstallTarget {
    name: String,
    mode: InstallMode,
}

impl InstallTarget {
    /// The package to install.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether it will be installed directly or as a dependency.
    pub fn mode(&self) -> InstallMode {
        self.mode
    }

    /// Consuming accessor: committing a plan moves the target into the
    /// installed store without cloning the name.
    pub(crate) fn into_parts(self) -> (String, InstallMode) {
        (self.name, self.mode)
    }
}

/// The complete change set for an installation, computed BEFORE any state is
/// modified (plan-then-commit architecture; see `PackageManager`).
///
/// Building the plan validates everything (existence, missing transitive
/// dependencies, cycles). If plan construction fails, the installed store has
/// not been touched, which is what makes operations atomic.
#[derive(Debug)]
pub struct InstallPlan {
    /// Requested root packages in original order (used for the preview
    /// header and the history summary).
    pub(crate) roots: LinkedList<String>,
    /// New packages to add, in breadth-first discovery order: requested
    /// roots first (in declaration order), then dependencies level by level.
    pub(crate) to_install: LinkedList<InstallTarget>,
    /// Packages that are already installed and will not change.
    pub(crate) already_installed: LinkedList<InstalledPackage>,
    /// Requested roots that are currently installed only as a dependency and
    /// will be promoted to direct installations.
    pub(crate) promote: LinkedList<String>,
}

impl InstallPlan {
    /// `true` when committing the plan would change nothing (all requested
    /// packages are already directly installed). Such a plan is reported to
    /// the user without confirmation and without a history entry.
    pub fn is_no_op(&self) -> bool {
        self.to_install.is_empty() && self.promote.is_empty()
    }

    /// Requested root packages in original order.
    pub fn roots(&self) -> &LinkedList<String> {
        &self.roots
    }

    /// Packages that will be newly installed.
    pub fn to_install(&self) -> &LinkedList<InstallTarget> {
        &self.to_install
    }

    /// Packages that are already installed and remain unchanged.
    pub fn already_installed(&self) -> &LinkedList<InstalledPackage> {
        &self.already_installed
    }

    /// Packages that will be promoted from dependency to direct.
    pub fn promote(&self) -> &LinkedList<String> {
        &self.promote
    }
}

/// The complete change set for a packages_to_remove, computed BEFORE any state is
/// modified.
#[derive(Debug)]
pub struct RemovePlan {
    /// The directly installed package the user asked to remove.
    pub(crate) target: String,
    /// The target plus every dependency that becomes unused. In packages_to_remove
    /// order (target first, then installation order).
    pub(crate) packages_to_remove: LinkedList<String>,
    /// Installed packages that will remain, in installation order.
    pub(crate) packages_to_keep: LinkedList<String>,
}

impl RemovePlan {
    /// The package the user asked to remove.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Everything that will be removed (target included).
    pub fn packages_to_remove(&self) -> &LinkedList<String> {
        &self.packages_to_remove
    }

    /// Everything that will remain installed.
    pub fn packages_to_keep(&self) -> &LinkedList<String> {
        &self.packages_to_keep
    }
}

/// One depth-first-search frame: the package being explored plus an iterator
/// over its remaining direct dependencies.
///
/// Keeping the iterator in the frame is what makes the DFS fully iterative:
/// popping a frame, taking one dependency and pushing the frame back resumes
/// the traversal exactly where it stopped, without recursion and without
/// re-scanning the dependency list.
struct DfsFrame<'a> {
    name: String,
    deps: Iter<'a, String>,
}

/// Performs dependency resolution against a registry.
///
/// The resolver is stateless - it borrows the registry and the current
/// installed store for the duration of one planning call and never mutates
/// anything itself. That is what keeps the Controller free of state changes
/// and the operations atomic: plan first, commit separately.
pub struct DependencyResolver<'a> {
    registry: &'a PackageRegistry,
}

impl<'a> DependencyResolver<'a> {
    /// Creates a resolver that reads dependency information from `registry`.
    pub fn new(registry: &'a PackageRegistry) -> Self {
        DependencyResolver { registry }
    }

    // ------------------------------------------------------------------
    // Breadth-first traversal
    // ------------------------------------------------------------------

    /// Computes every package reachable from `roots` in the registry graph,
    /// in breadth-first discovery order (roots first in the given order, then
    /// dependencies level by level).
    ///
    /// The Queue drives the FIFO frontier and the returned `LinkedList`
    /// doubles as the visited set, so shared dependencies (`A -> B -> D`,
    /// `A -> C -> D`) are collected exactly once. An unknown package - a
    /// requested root or any transitive dependency such as `broken -> ghost`
    /// - aborts the traversal with [`AppError::PackageNotFound`].
    fn collect_reachable_packages(
        &self,
        roots: impl IntoIterator<Item = String>,
    ) -> Result<LinkedList<String>, AppError> {
        let mut visited = LinkedList::new();
        let mut queue = Queue::new();
        for root in roots {
            if !self.registry.contains(&root) {
                return Err(AppError::PackageNotFound { name: root });
            }
            // Duplicate roots (or a root that is also a dependency of an
            // earlier root) are enqueued only once.
            if !visited.contains(&root) {
                visited.push_back(root.clone());
                queue.enqueue(root);
            }
        }
        while let Some(current) = queue.dequeue() {
            let definition =
                self.registry
                    .lookup(&current)
                    .ok_or_else(|| AppError::PackageNotFound {
                        name: current.clone(),
                    })?;
            for dependency in definition.dependencies() {
                // Dangling dependency names (like `ghost` in the example
                // registry) fail here, before anything is planned.
                if !self.registry.contains(dependency) {
                    return Err(AppError::PackageNotFound {
                        name: dependency.clone(),
                    });
                }
                if !visited.contains(dependency) {
                    // One clone per newly discovered package: the reachable_packages
                    // must own its names because the plan is returned to the
                    // caller.
                    visited.push_back(dependency.clone());
                    queue.enqueue(dependency.clone());
                }
            }
        }
        Ok(visited)
    }

    // ------------------------------------------------------------------
    // Depth-first traversal and cycle detection
    // ------------------------------------------------------------------

    /// Detects directed cycles in the subgraph reachable from `roots`.
    ///
    /// Traversal state is exactly the three-state model from the assignment:
    ///
    /// * *Unvisited* - the package is in none of the tracking structures.
    /// * *Visiting* (grey) - the package is on the DFS `path` stack: it is an
    ///   ancestor of the node currently being expanded.
    /// * *Visited* (black) - the package is in `done`; its whole subtree was
    ///   explored without problems.
    ///
    /// A cycle exists only when an edge leads to a *Visiting* node. Reaching
    /// a *Visited* node is the shared-dependency case (`A -> B -> D`,
    /// `A -> C -> D`: the second path to D finds D already black and simply
    /// skips it) - it is NOT a cycle. When a cycle is found, the `path` stack
    /// is popped until the entry point is reached, which rebuilds the cycle
    /// in path order for the error message, e.g. `x -> y -> x`.
    fn ensure_acyclic(&self, roots: &[String]) -> Result<(), AppError> {
        let mut done = LinkedList::new();
        for start in roots {
            if done.contains(start) {
                continue;
            }
            let definition =
                self.registry
                    .lookup(start)
                    .ok_or_else(|| AppError::PackageNotFound {
                        name: start.clone(),
                    })?;
            let mut frames: Stack<DfsFrame<'_>> = Stack::new();
            // `path` is the Visiting set and the current traversal path in
            // one structure: bottom = DFS root, top = node being expanded.
            let mut path: Stack<String> = Stack::new();
            frames.push(DfsFrame {
                name: start.clone(),
                deps: definition.dependencies().iter(),
            });
            path.push(start.clone());

            while let Some(mut frame) = frames.pop() {
                match frame.deps.next() {
                    Some(dependency) => {
                        // Push the frame back first: it still has work to do
                        // when this dependency is fully handled.
                        frames.push(frame);
                        if path.contains(dependency) {
                            // The dependency is Visiting -> back edge -> real
                            // cycle (covers self-references too).
                            let cycle = Self::pop_cycle(&mut path, dependency);
                            return Err(AppError::DependencyCycle { path: cycle });
                        }
                        if !done.contains(dependency) {
                            // Unvisited: descend into it (mark it Visiting).
                            let child = self.registry.lookup(dependency).ok_or_else(|| {
                                AppError::PackageNotFound {
                                    name: dependency.clone(),
                                }
                            })?;
                            path.push(dependency.clone());
                            frames.push(DfsFrame {
                                name: dependency.clone(),
                                deps: child.dependencies().iter(),
                            });
                        }
                        // Already in `done`: shared dependency, nothing to do.
                    }
                    None => {
                        // All dependencies handled: mark Visited and leave
                        // the traversal path.
                        done.push_back(frame.name);
                        path.pop();
                    }
                }
            }
        }
        Ok(())
    }

    /// Pops the traversal path until `entry` is popped and formats the cycle
    /// as `entry -> ... -> current -> entry`.
    ///
    /// The stack yields names from the current node backwards, so pushing
    /// every popped name at the FRONT of a list rebuilds the path in forward
    /// order; appending `entry` closes the loop.
    fn pop_cycle(path: &mut Stack<String>, entry: &str) -> String {
        let mut cycle = LinkedList::new();
        while let Some(name) = path.pop() {
            let is_entry = name == entry;
            cycle.push_front(name);
            if is_entry {
                break;
            }
        }
        cycle.push_back(entry.to_string());
        let mut joined = String::new();
        for (index, name) in cycle.iter().enumerate() {
            if index > 0 {
                joined.push_str(" -> ");
            }
            joined.push_str(name);
        }
        joined
    }

    // ------------------------------------------------------------------
    // Planning operations
    // ------------------------------------------------------------------

    /// Plans the installation of the requested root packages plus every
    /// transitive dependency.
    ///
    /// Validation order: unknown roots, missing transitive dependencies
    /// (during the BFS), cycles (during the DFS). Only a fully validated plan
    /// is returned; the caller commits it via
    /// [`crate::controller::package_manager::PackageManager::commit_install`].
    pub fn plan_install(
        &self,
        roots: &[String],
        installed: &InstalledStore,
    ) -> Result<InstallPlan, AppError> {
        // Step 1: the reachable_packages BFS validates existence of roots and of every
        // transitive dependency.
        let reachable_packages = self.collect_reachable_packages(roots.iter().cloned())?;
        // Step 2: the DFS validates that the reachable_packages is acyclic.
        let reachable_packages_names: Vec<String> = reachable_packages.iter().cloned().collect();
        self.ensure_acyclic(&reachable_packages_names)?;
        // Step 3: split the reachable_packages into new packages, already-installed
        // packages and promotions.
        let mut plan = InstallPlan {
            roots: LinkedList::new(),
            to_install: LinkedList::new(),
            already_installed: LinkedList::new(),
            promote: LinkedList::new(),
        };
        for root in roots {
            plan.roots.push_back(root.clone());
        }
        for name in reachable_packages.iter() {
            let is_root = roots.iter().any(|root| root == name);
            match installed.mode_of(name) {
                None => {
                    let mode = if is_root {
                        InstallMode::Direct
                    } else {
                        InstallMode::Dependency
                    };
                    plan.to_install.push_back(InstallTarget {
                        name: name.clone(),
                        mode,
                    });
                }
                Some(mode @ InstallMode::Dependency) => {
                    if is_root {
                        // Rule 7.2 case B: explicitly requesting a package
                        // that is currently only a dependency promotes it.
                        plan.promote.push_back(name.clone());
                    } else {
                        plan.already_installed
                            .push_back(InstalledPackage::new(name.clone(), mode));
                    }
                }
                Some(mode @ InstallMode::Direct) => {
                    // Rule 7.2 case A: already directly installed, both for
                    // requested roots and for packages reached as
                    // dependencies of a new root.
                    plan.already_installed
                        .push_back(InstalledPackage::new(name.clone(), mode));
                }
            }
        }
        Ok(plan)
    }

    /// Plans the packages_to_remove of a directly installed package plus every
    /// dependency that becomes unused.
    ///
    /// The plan is based on the complete remaining dependency graph
    /// (assignment rule 7.3): first every package that will REMAIN is
    /// collected (the remaining direct packages plus their full transitive
    /// dependency reachable_packages), then everything installed that is not in that
    /// set is scheduled for packages_to_remove. Shared dependencies stay installed
    /// because a remaining direct package still reaches them.
    pub fn plan_remove(
        &self,
        name: &str,
        installed: &InstalledStore,
    ) -> Result<RemovePlan, AppError> {
        // Rule: only directly installed packages can be removed.
        let target = installed
            .get(name)
            .ok_or_else(|| AppError::PackageNotInstalled {
                name: name.to_string(),
            })?;
        if target.mode() == InstallMode::Dependency {
            return Err(AppError::RemovalNotAllowed {
                name: name.to_string(),
                reason: "it is installed only as a dependency".to_string(),
            });
        }

        // Every direct package that will remain after this packages_to_remove (the
        // target itself is excluded).
        let mut remaining_directs = LinkedList::new();
        for package in installed.iter() {
            if package.mode() == InstallMode::Direct && package.name() != name {
                remaining_directs.push_back(package.name().to_string());
            }
        }

        // What must stay: the remaining direct packages plus their complete
        // transitive dependency reachable_packages in the registry graph.
        let packages_to_keep = self.collect_reachable_packages(remaining_directs)?;

        // Rule: another package that will REMAIN may not depend on the
        // target. Packages outside `packages_to_keep` are removed themselves, so their
        // dependencies do not block the packages_to_remove.
        for package in installed.iter() {
            if package.name() == name || !packages_to_keep.iter().any(|item| item == package.name())
            {
                continue;
            }
            // Installed packages are always defined in the registry; the
            // error branch is a defensive guard for inconsistent stores.
            let definition: &PackageDefinition =
                self.registry
                    .lookup(package.name())
                    .ok_or_else(|| AppError::PackageNotFound {
                        name: package.name().to_string(),
                    })?;
            if definition.dependencies().iter().any(|dep| dep == name) {
                return Err(AppError::RemovalNotAllowed {
                    name: name.to_string(),
                    reason: format!("it is required by '{}'", package.name()),
                });
            }
        }

        // Split the installed store: anything the remaining graph does not
        // reach is now unused and is removed together with the target.
        let mut packages_to_remove = LinkedList::new();
        packages_to_remove.push_back(name.to_string());
        let mut packages_to_keep = LinkedList::new();
        for package in installed.iter() {
            if package.name() == name {
                continue;
            }
            if packages_to_keep.iter().any(|item| item == package.name()) {
                packages_to_keep.push_back(package.name().to_string());
            } else {
                packages_to_remove.push_back(package.name().to_string());
            }
        }
        Ok(RemovePlan {
            target: name.to_string(),
            packages_to_remove,
            packages_to_keep,
        })
    }
}
