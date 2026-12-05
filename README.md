# mini-npm — an in-memory package manager in Rust

A university project that implements a simplified, npm-style package manager
as an interactive command-line application. Everything runs **entirely in
memory**: dependency resolution, installation with confirmation, safe
cascading removal, cycle detection, command history and JSON manifest
installation. No network access and no real software installation are
performed.

The project is a demonstration of:

- a clean **MVC architecture** enforced by module boundaries,
- four **generic data structures implemented from scratch**
  (`Array`, `LinkedList`, `Queue`, `Stack`) that drive all core logic,
- classic **graph algorithms** (BFS reachable_packages, DFS with three-state coloring
  for cycle detection),
- **atomic, plan-then-commit** state management,
- idiomatic Rust: custom error types, no `unsafe`, no `unwrap()` in
  application logic, minimal visibility.

---

## Features

- `install <package>` – installs a package with **all** direct and transitive
  dependencies after showing a preview and asking for confirmation.
- `remove <package>` – removes a directly installed package plus every
  dependency that becomes unused, while keeping shared dependencies.
- `list` – shows every installed package with its mode
  (`direct` vs `dependency`).
- `history` – shows successful state-changing commands, newest first.
- `install-json <manifest>` – installs all packages requested by an inline
  JSON manifest (array or object format) in one atomic operation.
- `install-file [path]` – same workflow, reading the manifest from a file
  (default: `package.json`).
- `help`, `exit`, `quit` – help text and safe termination.
- Cycle detection with a readable cycle path, including self-references.
- Duplicate dependency declarations are ignored everywhere.
- Graceful handling of every malformed input: no panics, no stack traces.

## Requirements

- Rust **stable 1.70 or newer** (the project uses edition 2021 and no
  nightly features; it was developed and tested on stable `rustc 1.100`).
- Cargo (bundled with Rust).
- Dependencies (fetched automatically by Cargo): `serde` and `serde_json`
  for JSON parsing. No other external crates are used.

## Build and test

```bash
cargo check      # fast type/lint check
cargo test       # 44 unit tests + 28 integration tests
cargo build      # build the debug binary
cargo run        # build and start the interactive session
```

## Run

```bash
cargo run
```

Optionally pass a different registry file as the first argument:

```bash
cargo run -- path/to/other-registry.json
```

The interactive prompt is `mini-npm> `. Typing an empty line just shows the
prompt again. When standard input reaches EOF (Ctrl-D, or a closed pipe) the
application exits safely as if `exit` had been typed.

## Registry configuration

The package registry is loaded at startup from an external JSON file,
`data/registry.json` by default. It maps package names to arrays of direct
dependency names:

```json
{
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
}
```

Notes:

- The registry is **replaceable without touching any code** – pass another
  file as a command line argument or overwrite `data/registry.json`.
- A dependency may name a package that is not itself defined (see
  `broken -> ghost`). This is accepted by the loader and only fails if an
  installation actually reaches the dangling name.
- Duplicate dependency declarations in one list are ignored.
- A missing or malformed registry file produces a clear error message and a
  clean exit (exit code 1), never a panic.

## CLI commands

| Command | Syntax | Description |
| --- | --- | --- |
| install | `install <package>` | Install a package and all its dependencies |
| remove | `remove <package>` | Remove a directly installed package and newly unused dependencies |
| list | `list` | Show all installed packages and their mode |
| history | `history` | Show successful commands, newest first |
| install-json | `install-json <manifest-json>` | Install packages from an inline JSON manifest |
| install-file | `install-file [path]` | Install packages from a manifest file (default `package.json`) |
| help | `help` | Show the command list |
| exit / quit | `exit` or `quit` | Leave the application |

### Installation example

```text
mini-npm> install app
Installation plan for: app
The following packages will be installed:
  app (directly requested)
  ui (dependency)
  net (dependency)
  core (dependency)
  utils (dependency)
  z (dependency)
Proceed with installation? [y/n] y
Successfully installed 6 package(s).
```

The breadth-first traversal guarantees `core` is planned exactly once even
though both `ui` and `net` depend on it.

### Installation cancellation

```text
mini-npm> install logger
Installation plan for: logger
The following packages will be installed:
  logger (directly requested)
Already installed (no changes):
  utils (dependency)
Proceed with installation? [y/n] n
Installation cancelled. No changes were made.
```

### Reinstall and promotion (rule 7.2)

```text
mini-npm> install app
Package 'app' is already directly installed; nothing to do.

mini-npm> install ui            # ui was installed as a dependency of app
Installation plan for: ui
Already installed (no changes):
  core (dependency)
  utils (dependency)
  z (dependency)
Will be promoted from dependency to directly installed:
  ui
Proceed with installation? [y/n] y
Promoted 1 package(s) to direct installation.
```

A no-op reinstall asks nothing, changes nothing and is not recorded in
history. A promotion changes the package mode, so it asks for confirmation
and is recorded.

### Safe removal and cascading removal (rule 7.3)

```text
mini-npm> remove core
Error: Cannot remove 'core'; it is required by 'ui'.

mini-npm> remove ui
Removal plan for: ui
The following packages will be removed:
  ui
  utils
The following packages will remain installed:
  core
  z
Proceed with removal? [y/n] y
Removed 2 package(s).
```

With the diamond graph `a -> b, c; b -> d; c -> d`, `remove a` removes all
four packages when nothing else needs them. If `e -> d` is also directly
installed, `d` stays installed because a remaining package still requires it.

### Cycle and error handling (rule 7.4, section 8)

```text
mini-npm> install x
Error: Circular dependency detected: x -> y -> x.

mini-npm> install selfref
Error: Circular dependency detected: selfref -> selfref.

mini-npm> install ghost
Error: Package 'ghost' does not exist.

mini-npm> install broken
Error: Package 'ghost' does not exist.

mini-npm> instal
Error: Invalid command 'instal'.
Type 'help' to see the available commands.
```

Every rejected operation leaves the installed state exactly as it was.

### JSON manifest installation (bonus feature)

Both formats are accepted; versions are informational only.

```text
mini-npm> install-json {"dependencies":["ui","logger"]}
Installation plan for: ui, logger
The following packages will be installed:
  ui (directly requested)
  logger (directly requested)
  core (dependency)
  utils (dependency)
  z (dependency)
Proceed with installation? [y/n] y
Successfully installed 5 package(s).

mini-npm> install-json {"dependencies": {"net": "^1.2.3", "core": "^2.0.0"}}
Installation plan for: net, core
...
```

The requested root packages are processed in their **original declaration
order** – `{"zeta": ..., "alpha": ...}` plans `zeta` before `alpha`, not
alphabetically.

From a file (default path `package.json`, or an explicit path):

```text
mini-npm> install-file
mini-npm> install-file custom-package.json
```

The `examples/` folder ships two ready-made manifests
(`examples/package.json` in array format and
`examples/custom-package.json` in object format). An empty manifest
(`{"dependencies": []}`) prints a message, never asks for confirmation,
never changes state and never creates a history entry.

---

## Architecture (MVC)

```text
src/
├── main.rs                     binary entry point (wires the layers)
├── lib.rs                      crate root / module tree
├── errors.rs                   AppError shared by all layers
├── data_structures/            the four hand-written generic collections
│   ├── array.rs                contiguous growing buffer (backs the stack)
│   ├── linked_list.rs
│   ├── queue.rs
│   └── stack.rs
├── model/                      Model: data and state, no I/O, no algorithms
│   ├── package.rs              PackageDefinition (name + direct deps)
│   ├── registry.rs             PackageRegistry (lookup, JSON loading)
│   ├── installed_package.rs    InstalledPackage (name + InstallMode)
│   ├── installed_store.rs      InstalledStore (owns installed state)
│   └── history.rs              CommandHistory (successful commands)
├── controller/                 Controller: algorithms and coordination
│   ├── dependency_resolver.rs  BFS reachable_packages, DFS cycle detection, planning
│   └── package_manager.rs      plan/commit coordination + history
├── view/                       View: terminal I/O only
│   └── command_interface.rs    CommandInterface (prompt, parsing, previews)
└── manifest/                   bonus feature: manifest parsing
    └── parser.rs               both formats, order-preserving
```

How the separation is enforced:

- **Model** (`model/`): stores data and answers queries. It never reads
  stdin, never prints, and never walks the dependency graph. The installed
  store is the *only* component that mutates installed state, and its `add`
  is idempotent so the "never installed twice" invariant is enforced in one
  place.
- **Controller** (`controller/`): `DependencyResolver` implements the graph
  algorithms and produces *plans*; `PackageManager` exposes `plan_install` /
  `plan_remove` / `commit_install` / `commit_remove` and owns the history.
  It contains no terminal I/O.
- **View** (`view/`): reads commands, parses arguments, displays previews
  and errors, asks `y/n`. It has no access to the graph algorithms and no
  direct access to the installed store – every change goes through the
  controller's commit methods.

The composition root `main.rs` loads the registry, builds
`PackageManager` (Model + Controller) and hands it to `CommandInterface`
(View).

## The four hand-written data structures

All four are generic (`Array<T>`, `LinkedList<T>`, `Queue<T>`, `Stack<T>`)
and grow without a fixed capacity. `LinkedList` and `Queue` are built from
`Box`-allocated nodes; `Stack` is backed by `Array`, a hand-written
contiguous buffer - the project's single deliberate use of `unsafe` (raw
pointer + allocator API), isolated in one reviewed module. The standard
library's `Vec` (as a core-state replacement), `std::collections::LinkedList`,
`VecDeque`, `HashMap`, `HashSet`, `BTreeMap` and `BTreeSet` are deliberately
not used in the core logic.

### `LinkedList<T>` (singly linked, head only)

- **Where it is used:** `InstalledStore` (the installed packages),
  `CommandHistory` (the recorded commands), the resolver's visited set and
  plan lists, and the dependency lists inside every `PackageDefinition`.
- **Why:** the application needs ordered, dynamically sized collections and
  stable display order. History is displayed *newest first*, and `record`
  pushes at the front, so the required order falls out of the structure
  itself (O(1) per entry, no sorting at display time). The installed store
  keeps insertion order, which makes `list` deterministic.
- **Trade-off:** with a head-only `Box<Node>` chain, `push_front` /
  `pop_front` are O(1) but `push_back` is O(n), because a safe tail pointer
  cannot be maintained without `unsafe`. Registries are small (tens of
  packages), so this is negligible; the limitation is stated honestly
  rather than hidden behind hash maps.

### `Queue<T>` (FIFO, built from two stacks)

- **Where it is used:** the breadth-first dependency reachable_packages in
  `DependencyResolver::collect_reachable_packages` – the installation order of
  `install`, `install-json` and `install-file`, and the "what must stay"
  computation of `remove`.
- **Why:** BFS is *the* natural algorithm for "install roots first, then
  dependencies level by level", and a FIFO frontier is exactly what a queue
  expresses. The queue is built from two manual stacks (the classic
  two-stack construction): `enqueue` pushes on the inbox; `dequeue` pops
  from the outbox, refilling it from the inbox when empty. Every element is
  moved between the stacks at most once, giving amortised O(1) for both
  operations – better than a naive O(n) `push_back` on a head-only linked
  list, and still 100% safe Rust with no tail pointer.

### `Stack<T>` (LIFO, backed by `Array<T>`)

- **Where it is used:** the depth-first cycle detection in
  `DependencyResolver::ensure_acyclic`. Two stacks run in lock-step: a
  frame stack (`DfsFrame`: package name + iterator over its remaining
  dependencies) drives the traversal, and a *path* stack holds the packages
  currently being visited. `contains` on the path stack is the "Visiting"
  test; popping the path stack rebuilds the cycle path for the error
  message (`x -> y -> x`).
- **Why:** DFS with explicit traversal state is the standard way to detect
  directed cycles, and keeping the path in a stack means the cycle path is
  available exactly when the cycle is found, with no parent-map bookkeeping.
- **Backing store:** the hand-written `Array<T>` (see below): `push` is
  amortised O(1) (occasionally the buffer doubles and every element moves
  once), `pop` / `peek` are O(1) on the last slot, and there is one
  allocation per doubling instead of one heap node per element.

### `Array<T>` (contiguous buffer, backs the stack)

- A hand-written dynamic array in the spirit of `std::vec::Vec`: a raw
  pointer plus `len` / `capacity`. When `push` finds the buffer full, the
  capacity doubles (4 -> 8 -> 16 -> ...); growth uses `alloc` for the first
  allocation and `realloc` afterwards, moving every element once.
- Soundness: only slots below `len` are ever touched; `pop` moves a value
  out of that range before it can be reached again; `Drop` runs every
  element's destructor before freeing the buffer; `Index` bounds-checks.
  Zero-sized element types are unsupported (allocating a zero-size layout
  is UB) - irrelevant here, as stacks hold `String`s and DFS frames.

## Cycle detection in short

Each package is conceptually *Unvisited*, *Visiting* or *Visited*
(rule 7.4). In the implementation: *Visiting* ⇔ the package is currently on
the DFS path stack, *Visited* ⇔ it is in the `done` list. An edge to a
**Visiting** package is a back edge → real cycle (self-references included).
An edge to a **Visited** package is a shared dependency → skipped, not a
cycle. This is exactly why the diamond graph `a -> b -> d`, `a -> c -> d`
resolves while `x -> y -> x` is rejected.

## Atomic operations in short

The application never mutates state "while it goes along". Every operation
is planned first: the resolver validates package existence (roots and
transitive dependencies), detects cycles, computes the complete change set
(`InstallPlan` / `RemovePlan`) and the View displays it. Only after the user
answers `y` does `commit_install` / `commit_remove` apply the plan. If any
validation fails, the plan object is dropped and nothing happened. If the
user answers `n`, the plan is dropped and nothing happened. There is no
rollback and no partial installation – mutation simply starts after all
validation has succeeded. The same mechanism covers manifest installation.

## Time complexity

Honest complexity of the actual implementation (n = registry size, k =
installed packages, D = package degree):

| Operation | Complexity | Why |
| --- | --- | --- |
| `PackageRegistry::lookup` | O(n) | linear scan over a linked list |
| `InstalledStore::contains/get` | O(k) | linear scan over a linked list |
| `LinkedList::push_front` / `pop_front` | O(1) | head-only list |
| `LinkedList::push_back` | O(n) | no tail pointer (see above) |
| `LinkedList::remove_first_where` | O(n) | walk + unlink |
| `Queue::enqueue` / `dequeue` | O(1) amortised | two-stack construction |
| `Stack::push` / `pop` | push O(1) amortised, pop O(1) | contiguous `Array`, doubling growth |
| BFS reachable_packages (`collect_reachable_packages`) | O(n·(n + e)) | each `visited.contains` is a list scan |
| DFS cycle check (`ensure_acyclic`) | O(n·(n + e)) | `path.contains` / `done.contains` are list scans |
| `plan_install` | O(n·(n + e)) | BFS + DFS + one pass over the reachable_packages |
| `plan_remove` | O(k·(n + e)) | reachable_packages of remaining directs + reject scan |
| `commit_install` / `commit_remove` | O(p·k) | p packages added/removed, each O(k) on the store |
| `CommandHistory::record` | O(1) | push front |
| Manifest parsing | O(m²) | m requested names, first-occurrence dedup scan |

The quadratic factors all come from visited-set membership checks on linked
lists. For the intended data scale (a registry with tens of packages) they
are unobservable; a production implementation would trade the manual
list-based structures for hash maps and get O(n + e) traversal, at the cost
of the data-structure exercises this project is built around.

## Testing

- 44 unit tests inside the modules: the three data structures (FIFO/LIFO
  order, interleaving, empty behavior, in-place updates), registry parsing
  (dedup, duplicates, malformed JSON, missing file), manifest parsing (both
  formats, order preservation, duplicates, unsupported types), installed
  store (idempotent add, promotion, removal), history (newest first), view
  helpers (confirmation parsing, command splitting).
- 28 integration tests in `tests/package_manager_tests.rs` covering all 26
  required scenarios: multi-level install, shared dependencies, no-op
  reinstall, promotion, dependency-only/required-by removal rejection,
  cascading removal, shared dependencies surviving removal, multi-node and
  self-reference cycles, unknown roots and transitive dependencies, failed
  and cancelled operations leaving state untouched, duplicate dependencies,
  manifest array/object formats, root order preservation, invalid and empty
  manifests, missing manifest files, and history recording rules.

## Known limitations

- Lookup operations are O(n) scans because the core state uses the manually
  implemented collections (intentional, see complexity section).
- `LinkedList::push_back` is O(n) – the price of a safe, tail-less singly
  linked list.
- The DFS is iterative, so there is no recursion-depth limit, but its
  auxiliary structures make cycle detection O(n·(n + e)) rather than the
  textbook O(n + e).
- Version strings in object-format manifests are parsed and validated but
  otherwise ignored – version resolution is out of scope by assignment.
- The registry is loaded once at startup; there is no reload command.
- Package names are case-sensitive, and everything lives in memory: closing
  the program discards installed state and history.
