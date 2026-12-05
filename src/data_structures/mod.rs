//! Generic data structures implemented manually for this project.
//!
//! The package manager deliberately avoids the standard library's ready-made
//! collections (`std::collections::LinkedList`, `VecDeque`, `HashMap`, ...) for
//! its core state. Instead it relies on the three hand-written structures in
//! this module:
//!
//! * [`linked_list::LinkedList`] - ordered storage (installed packages, history)
//! * [`queue::Queue`] - FIFO traversal (breadth-first dependency resolution)
//! * [`stack::Stack`] - LIFO traversal (depth-first cycle detection, DFS path)
//!
//! All three are generic, grow without a fixed capacity, and are safe Rust
//! (no `unsafe`, no raw pointers).

pub mod linked_list;
pub mod queue;
pub mod stack;
