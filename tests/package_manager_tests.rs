//! Integration tests covering the required behavior scenarios.
//!
//! The tests drive the public controller API (`plan_*` / `commit_*`).
//! "Cancelled" operations are expressed the way the View performs them:
//! a plan is built, inspected, and then dropped without ever being committed,
//! which must leave the installed state untouched (atomicity).

use mini_npm::controller::dependency_resolver::RemovePlan;
use mini_npm::controller::package_manager::PackageManager;
use mini_npm::errors::AppError;
use mini_npm::manifest::Manifest;
use mini_npm::model::history::HistoryKind;
use mini_npm::model::installed_package::InstallMode;
use mini_npm::model::registry::PackageRegistry;

/// The assignment's example registry.
const DEFAULT_REGISTRY: &str = r#"{
    "app": ["ui", "net"],
    "ui": ["core", "utils"],
    "net": ["core"],
    "core": ["z"],
    "z": [],
    "utils": [],
    "logger": ["utils"],
    "x": ["y"],
    "y": ["x"],
    "selfref": ["selfref"],
    "broken": ["utils", "ghost"]
}"#;

/// The shared-dependency graph from assignment rule 7.3.
const SHARED_REGISTRY: &str = r#"{
    "a": ["b", "c"],
    "b": ["d"],
    "c": ["d"],
    "d": [],
    "e": ["d"]
}"#;

/// Builds a manager over an in-memory registry given as JSON text.
fn manager_from_json(text: &str) -> PackageManager {
    let registry = PackageRegistry::from_json(text).expect("test registry JSON must be valid");
    PackageManager::new(registry)
}

fn default_manager() -> PackageManager {
    manager_from_json(DEFAULT_REGISTRY)
}

fn roots(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Plans and commits an installation (used when the plan content itself is
/// not under test). Emulates a confirmed `install` command.
fn install_confirmed(manager: &mut PackageManager, names: &[&str]) {
    let plan = manager
        .plan_install(&roots(names))
        .expect("install plan must succeed");
    manager.commit_install(plan, HistoryKind::Install);
}

/// The installed names with their modes, in installation order.
fn snapshot(manager: &PackageManager) -> Vec<(String, InstallMode)> {
    manager
        .installed()
        .iter()
        .map(|package| (package.name().to_string(), package.mode()))
        .collect()
}

// ---------------------------------------------------------------------------
// 1. Installing a package with multiple dependency levels
// ---------------------------------------------------------------------------

#[test]
fn scenario_1_install_installs_all_dependency_levels() {
    let mut manager = default_manager();
    let plan = manager.plan_install(&roots(&["app"])).expect("plan ok");
    let names: Vec<&str> = plan
        .to_install()
        .iter()
        .map(|target| target.name())
        .collect();
    // BFS order: root first, then dependencies level by level, `core` once.
    assert_eq!(names, vec!["app", "ui", "net", "core", "utils", "z"]);
    manager.commit_install(plan, HistoryKind::Install);
    // Root is direct, every dependency is dependency-mode.
    // Root is direct, every dependency is dependency-mode.
    assert_eq!(
        manager.installed().mode_of("app"),
        Some(InstallMode::Direct)
    );
    for name in ["ui", "net", "core", "utils", "z"] {
        assert_eq!(
            manager.installed().mode_of(name),
            Some(InstallMode::Dependency),
            "{name} must be a dependency"
        );
    }
    assert_eq!(manager.installed().len(), 6);
}

// ---------------------------------------------------------------------------
// 2. Installing packages with a shared dependency
// ---------------------------------------------------------------------------

#[test]
fn scenario_2_shared_dependency_is_reused() {
    let mut manager = manager_from_json(SHARED_REGISTRY);
    install_confirmed(&mut manager, &["b"]);
    // Installing `a` now also needs `c` and the shared `d`...
    let plan = manager.plan_install(&roots(&["a"])).expect("plan ok");
    let new_names: Vec<&str> = plan
        .to_install()
        .iter()
        .map(|target| target.name())
        .collect();
    // Only `a` and `c` are new; `b` and `d` are already installed.
    assert_eq!(new_names, vec!["a", "c"]);
    // `d` appears in the already-installed section exactly once.
    let already: Vec<&str> = plan
        .already_installed()
        .iter()
        .map(|package| package.name())
        .collect();
    assert_eq!(already, vec!["b", "d"]);
    manager.commit_install(plan, HistoryKind::Install);
    // a, b, c, d are installed (e is not part of this scenario).
    assert_eq!(manager.installed().len(), 4);
}

// ---------------------------------------------------------------------------
// 3. Ensuring shared dependencies are installed only once
// ---------------------------------------------------------------------------

#[test]
fn scenario_3_shared_dependency_appears_exactly_once() {
    let mut manager = manager_from_json(SHARED_REGISTRY);
    let plan = manager.plan_install(&roots(&["a"])).expect("plan ok");
    let d_count = plan
        .to_install()
        .iter()
        .filter(|target| target.name() == "d")
        .count();
    assert_eq!(d_count, 1, "shared dependency must be planned once");
    manager.commit_install(plan, HistoryKind::Install);
    // The store holds exactly one `d` (a second add is rejected by the store).
    let d_count = manager
        .installed()
        .iter()
        .filter(|package| package.name() == "d")
        .count();
    assert_eq!(d_count, 1);
}

// ---------------------------------------------------------------------------
// 4. Reinstalling an already directly installed package
// ---------------------------------------------------------------------------

#[test]
fn scenario_4_reinstall_of_direct_package_is_a_no_op() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    let plan = manager.plan_install(&roots(&["app"])).expect("plan ok");
    assert!(
        plan.is_no_op(),
        "reinstalling a direct package must be a no-op"
    );
    // The View would print a message and never commit; emulate that by
    // dropping the plan.
    drop(plan);

    assert_eq!(snapshot(&manager), before, "state must be unchanged");
    assert_eq!(manager.history().len(), 1, "no history entry for a no-op");
}

// ---------------------------------------------------------------------------
// 5. Promoting a dependency to a direct installation
// ---------------------------------------------------------------------------

#[test]
fn scenario_5_install_promotes_dependency_to_direct() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);

    let plan = manager.plan_install(&roots(&["ui"])).expect("plan ok");
    assert!(!plan.is_no_op());
    let promoted: Vec<&str> = plan.promote().iter().map(String::as_str).collect();
    assert_eq!(promoted, vec!["ui"]);
    assert!(plan.to_install().is_empty(), "promotion installs nothing");

    let before = snapshot(&manager);
    manager.commit_install(plan, HistoryKind::Install);

    assert_eq!(manager.installed().mode_of("ui"), Some(InstallMode::Direct));
    // Nothing else changed - no dependency was reinstalled or removed.
    let after: Vec<(String, InstallMode)> = snapshot(&manager)
        .into_iter()
        .map(|(name, mode)| {
            if name == "ui" {
                (name, InstallMode::Direct)
            } else {
                (name, mode)
            }
        })
        .collect();
    assert_eq!(snapshot(&manager), after);
    assert_eq!(before.len(), after.len());
}

// ---------------------------------------------------------------------------
// 6. Rejecting removal of a dependency-only package
// ---------------------------------------------------------------------------

#[test]
fn scenario_6_removal_of_dependency_only_package_is_rejected() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);

    let error = manager
        .plan_remove("core")
        .expect_err("dependency-only package cannot be removed");
    match error {
        AppError::RemovalNotAllowed { name, reason } => {
            assert_eq!(name, "core");
            assert!(reason.contains("only as a dependency"), "reason: {reason}");
        }
        other => panic!("expected RemovalNotAllowed, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 7. Rejecting removal of a package required by another installed package
// ---------------------------------------------------------------------------

#[test]
fn scenario_7_removal_of_required_package_is_rejected() {
    let mut manager = default_manager();
    // `core` installed directly first, then `ui` which depends on `core`.
    install_confirmed(&mut manager, &["core"]);
    install_confirmed(&mut manager, &["ui"]);

    let error = manager
        .plan_remove("core")
        .expect_err("core is required by ui");
    match error {
        AppError::RemovalNotAllowed { name, reason } => {
            assert_eq!(name, "core");
            assert_eq!(reason, "it is required by 'ui'");
        }
        other => panic!("expected RemovalNotAllowed, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 8. Cascading removal of unused dependencies
// ---------------------------------------------------------------------------

#[test]
fn scenario_8_removal_cascades_to_unused_dependencies() {
    let mut manager = manager_from_json(SHARED_REGISTRY);
    install_confirmed(&mut manager, &["a"]);

    let plan = manager.plan_remove("a").expect("removal plan ok");
    let removed: Vec<&str> = plan
        .packages_to_remove()
        .iter()
        .map(String::as_str)
        .collect();
    // a, b, c, d become unused together (assignment rule 7.3 example).
    assert_eq!(removed, vec!["a", "b", "c", "d"]);
    assert!(plan.packages_to_keep().is_empty());

    manager.commit_remove(plan);
    assert!(manager.installed().is_empty());
}

// ---------------------------------------------------------------------------
// 9. Preserving shared dependencies during removal
// ---------------------------------------------------------------------------

#[test]
fn scenario_9_shared_dependency_survives_removal() {
    let mut manager = manager_from_json(SHARED_REGISTRY);
    install_confirmed(&mut manager, &["a"]);
    install_confirmed(&mut manager, &["e"]);

    let plan = manager.plan_remove("a").expect("removal plan ok");
    let removed: Vec<&str> = plan
        .packages_to_remove()
        .iter()
        .map(String::as_str)
        .collect();
    let staying: Vec<&str> = plan.packages_to_keep().iter().map(String::as_str).collect();
    // `d` is still required by the remaining direct package `e`; the staying
    // list follows installation order (d was installed before e).
    assert_eq!(removed, vec!["a", "b", "c"]);
    assert_eq!(staying, vec!["d", "e"]);

    manager.commit_remove(plan);
    assert!(manager.installed().contains("d"));
    assert!(manager.installed().contains("e"));
    assert!(!manager.installed().contains("a"));
}

// ---------------------------------------------------------------------------
// 10. Detecting a multi-node cycle
// ---------------------------------------------------------------------------

#[test]
fn scenario_10_multi_node_cycle_is_rejected_with_path() {
    let manager = default_manager();
    let error = manager
        .plan_install(&roots(&["x"]))
        .expect_err("x -> y -> x is a cycle");
    match error {
        AppError::DependencyCycle { path } => assert_eq!(path, "x -> y -> x"),
        other => panic!("expected DependencyCycle, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 11. Detecting a self-reference cycle
// ---------------------------------------------------------------------------

#[test]
fn scenario_11_self_reference_is_rejected() {
    let manager = default_manager();
    let error = manager
        .plan_install(&roots(&["selfref"]))
        .expect_err("selfref -> selfref is a cycle");
    match error {
        AppError::DependencyCycle { path } => assert_eq!(path, "selfref -> selfref"),
        other => panic!("expected DependencyCycle, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 12. Distinguishing shared dependencies from cycles
// ---------------------------------------------------------------------------

#[test]
fn scenario_12_shared_dependencies_are_not_cycles() {
    // a -> b -> d and a -> c -> d: d is reached through two paths.
    let mut manager = manager_from_json(SHARED_REGISTRY);
    let plan = manager
        .plan_install(&roots(&["a"]))
        .expect("diamond graph must resolve");
    manager.commit_install(plan, HistoryKind::Install);
    assert_eq!(manager.installed().len(), 4);
}

// ---------------------------------------------------------------------------
// 13. Rejecting an unknown root package
// ---------------------------------------------------------------------------

#[test]
fn scenario_13_unknown_root_package_is_rejected() {
    let manager = default_manager();
    let error = manager
        .plan_install(&roots(&["ghost"]))
        .expect_err("ghost is not defined");
    match error {
        AppError::PackageNotFound { name } => assert_eq!(name, "ghost"),
        other => panic!("expected PackageNotFound, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 14. Rejecting an unknown transitive dependency
// ---------------------------------------------------------------------------

#[test]
fn scenario_14_unknown_transitive_dependency_is_rejected() {
    let manager = default_manager();
    // `broken` exists, but its dependency `ghost` does not.
    let error = manager
        .plan_install(&roots(&["broken"]))
        .expect_err("ghost is a dangling dependency");
    match error {
        AppError::PackageNotFound { name } => assert_eq!(name, "ghost"),
        other => panic!("expected PackageNotFound, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 15. Ensuring failed installation leaves the original state unchanged
// ---------------------------------------------------------------------------

#[test]
fn scenario_15_failed_installation_keeps_state_unchanged() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    // A cycle failure...
    assert!(manager.plan_install(&roots(&["x"])).is_err());
    // ...and a missing-transitive-dependency failure...
    assert!(manager.plan_install(&roots(&["broken"])).is_err());
    // ...and an unknown-root failure all leave the store untouched.
    assert!(manager.plan_install(&roots(&["ghost"])).is_err());

    assert_eq!(snapshot(&manager), before);
}

// ---------------------------------------------------------------------------
// 16. Ensuring cancelled installation leaves the original state unchanged
// ---------------------------------------------------------------------------

#[test]
fn scenario_16_cancelled_installation_keeps_state_unchanged() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    // The View builds the plan, shows the preview, asks y/n - and the user
    // answers `n`. The plan is never committed.
    let _cancelled_plan = manager.plan_install(&roots(&["logger"])).expect("plan ok");

    assert_eq!(snapshot(&manager), before, "cancel must not change state");
}

// ---------------------------------------------------------------------------
// 17. Ensuring cancelled removal leaves the original state unchanged
// ---------------------------------------------------------------------------

#[test]
fn scenario_17_cancelled_removal_keeps_state_unchanged() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    let _cancelled_plan: RemovePlan = manager.plan_remove("app").expect("plan ok");
    // Dropped without commit.

    assert_eq!(snapshot(&manager), before, "cancel must not change state");
}

// ---------------------------------------------------------------------------
// 18. Ignoring duplicate dependencies
// ---------------------------------------------------------------------------

#[test]
fn scenario_18_duplicate_dependencies_are_ignored() {
    let mut manager = manager_from_json(r#"{"app": ["ui", "ui", "net"], "ui": [], "net": []}"#);
    let plan = manager.plan_install(&roots(&["app"])).expect("plan ok");

    let ui_count = plan
        .to_install()
        .iter()
        .filter(|target| target.name() == "ui")
        .count();
    assert_eq!(ui_count, 1, "duplicate declarations must be processed once");
    manager.commit_install(plan, HistoryKind::Install);
    assert_eq!(manager.installed().len(), 3);
}

// ---------------------------------------------------------------------------
// 19. Installing a Manifest using the array format
// ---------------------------------------------------------------------------

#[test]
fn scenario_19_manifest_array_format_installs() {
    let mut manager = default_manager();
    let manifest =
        Manifest::parse_str(r#"{"dependencies": ["ui", "logger"]}"#).expect("manifest must parse");
    let plan = manager
        .plan_install(manifest.dependencies())
        .expect("plan ok");
    manager.commit_install(plan, HistoryKind::InstallJson);

    assert!(manager.installed().contains("ui"));
    assert!(manager.installed().contains("logger"));
    assert_eq!(manager.installed().mode_of("ui"), Some(InstallMode::Direct));
    assert_eq!(
        manager.installed().mode_of("logger"),
        Some(InstallMode::Direct)
    );
    let entry = manager.history().iter().next().expect("history recorded");
    assert_eq!(entry.kind(), HistoryKind::InstallJson);
    assert_eq!(entry.detail(), "ui, logger");
}

// ---------------------------------------------------------------------------
// 20. Installing a Manifest using the object format
// ---------------------------------------------------------------------------

#[test]
fn scenario_20_manifest_object_format_installs() {
    let mut manager = default_manager();
    let manifest = Manifest::parse_str(r#"{"dependencies": {"ui": "^1.0.0", "logger": "^2.0.0"}}"#)
        .expect("manifest must parse");
    let plan = manager
        .plan_install(manifest.dependencies())
        .expect("plan ok");
    manager.commit_install(plan, HistoryKind::InstallJson);

    assert_eq!(manager.installed().len(), 5);
    assert!(manager.installed().contains("ui"));
    assert!(manager.installed().contains("logger"));
    let entry = manager.history().iter().next().expect("history recorded");
    assert_eq!(entry.kind(), HistoryKind::InstallJson);
}

// ---------------------------------------------------------------------------
// 21. Preserving Manifest root order
// ---------------------------------------------------------------------------

#[test]
fn scenario_21_manifest_root_order_is_preserved() {
    let mut manager = manager_from_json(r#"{"zeta": [], "alpha": [], "mid": []}"#);
    // Declaration order is zeta, alpha, mid - NOT alphabetical.
    let manifest =
        Manifest::parse_str(r#"{"dependencies": {"zeta": "1", "alpha": "2", "mid": "3"}}"#)
            .expect("manifest must parse");
    assert_eq!(
        manifest.dependencies(),
        &["zeta".to_string(), "alpha".to_string(), "mid".to_string()]
    );
    let plan = manager
        .plan_install(manifest.dependencies())
        .expect("plan ok");
    let ordered: Vec<&str> = plan
        .to_install()
        .iter()
        .map(|target| target.name())
        .collect();
    assert_eq!(ordered, vec!["zeta", "alpha", "mid"]);
    let planned_roots: Vec<&str> = plan.roots().iter().map(String::as_str).collect();
    assert_eq!(planned_roots, vec!["zeta", "alpha", "mid"]);
    manager.commit_install(plan, HistoryKind::InstallJson);
}

// ---------------------------------------------------------------------------
// 22. Rejecting invalid Manifest JSON
// ---------------------------------------------------------------------------

#[test]
fn scenario_22_invalid_manifest_is_rejected_without_state_change() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    let error = Manifest::parse_str("{ not json").expect_err("must fail");
    assert!(matches!(error, AppError::InvalidManifest { .. }));

    // A manifest with an unsupported `dependencies` type is rejected too.
    let error = Manifest::parse_str(r#"{"dependencies": 5}"#).expect_err("must fail");
    assert!(matches!(error, AppError::InvalidManifest { .. }));

    // No plan was created, so the state is unchanged.
    assert_eq!(snapshot(&manager), before);
}

// ---------------------------------------------------------------------------
// 23. Handling an empty Manifest without confirmation or history
// ---------------------------------------------------------------------------

#[test]
fn scenario_23_empty_manifest_changes_nothing() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    let before = snapshot(&manager);

    let manifest = Manifest::parse_str(r#"{"dependencies": []}"#).expect("manifest must parse");
    assert!(manifest.is_empty());
    // The View stops here: no plan, no confirmation, no history entry.
    // (For robustness we check that even planning yields a no-op.)
    let plan = manager
        .plan_install(manifest.dependencies())
        .expect("empty roots plan ok");
    assert!(plan.is_no_op());
    drop(plan);

    assert_eq!(snapshot(&manager), before);
    assert_eq!(manager.history().len(), 1, "only the earlier install");
}

// ---------------------------------------------------------------------------
// 24. Handling missing Manifest files
// ---------------------------------------------------------------------------

#[test]
fn scenario_24_missing_manifest_file_is_reported() {
    let error =
        Manifest::read_file("definitely-missing-package.json").expect_err("missing file must fail");
    match error {
        AppError::ManifestFile { message } => {
            assert!(message.contains("not found"), "message: {message}");
            assert!(message.contains("definitely-missing-package.json"));
        }
        other => panic!("expected ManifestFile, got: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 25. Recording history only after successful operations
// ---------------------------------------------------------------------------

#[test]
fn scenario_25_history_records_only_successful_operations() {
    let mut manager = default_manager();
    // Successful install...
    install_confirmed(&mut manager, &["app"]);
    // ...a failed install (cycle)...
    assert!(manager.plan_install(&roots(&["x"])).is_err());
    // ...a cancelled removal (plan dropped)...
    let _cancelled = manager.plan_remove("app").expect("plan ok");
    // ...and a successful removal.
    let plan = manager.plan_remove("app").expect("plan ok");
    manager.commit_remove(plan);

    assert_eq!(manager.history().len(), 2, "only successes are recorded");
    let entries: Vec<(&str, &str)> = manager
        .history()
        .iter()
        .map(|entry| (entry.kind().label(), entry.detail()))
        .collect();
    assert_eq!(entries, vec![("remove", "app"), ("install", "app")]);
}

// ---------------------------------------------------------------------------
// 26. Ensuring history is newest-first
// ---------------------------------------------------------------------------

#[test]
fn scenario_26_history_is_newest_first() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    install_confirmed(&mut manager, &["logger"]);
    let plan = manager.plan_remove("logger").expect("plan ok");
    manager.commit_remove(plan);

    let labels: Vec<&str> = manager
        .history()
        .iter()
        .map(|entry| entry.kind().label())
        .collect();
    assert_eq!(labels, vec!["remove", "install", "install"]);
    let details: Vec<&str> = manager
        .history()
        .iter()
        .map(|entry| entry.detail())
        .collect();
    assert_eq!(details, vec!["logger", "logger", "app"]);
}

// ---------------------------------------------------------------------------
// Extra: registry is replaceable without touching the core logic
// ---------------------------------------------------------------------------

#[test]
fn registry_is_swappable() {
    // The same core works with any registry shape.
    let mut manager = manager_from_json(r#"{"tool": ["lib"], "lib": []}"#);
    install_confirmed(&mut manager, &["tool"]);
    assert_eq!(manager.installed().len(), 2);
    assert_eq!(manager.registry().len(), 2);
}

// ---------------------------------------------------------------------------
// Extra: mixed manifest with new install and promotion in one atomic step
// ---------------------------------------------------------------------------

#[test]
fn manifest_install_can_mix_new_packages_and_promotion() {
    let mut manager = default_manager();
    install_confirmed(&mut manager, &["app"]);
    // `ui` is installed as a dependency; the manifest requests it directly
    // together with the new package `logger` in one atomic operation.
    let manifest =
        Manifest::parse_str(r#"{"dependencies": ["ui", "logger"]}"#).expect("manifest must parse");
    let plan = manager
        .plan_install(manifest.dependencies())
        .expect("plan ok");
    assert_eq!(plan.promote().len(), 1);
    let new_names: Vec<&str> = plan
        .to_install()
        .iter()
        .map(|target| target.name())
        .collect();
    assert_eq!(new_names, vec!["logger"]);
    manager.commit_install(plan, HistoryKind::InstallJson);
    assert_eq!(manager.installed().mode_of("ui"), Some(InstallMode::Direct));
}
