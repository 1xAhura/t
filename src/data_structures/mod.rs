//! Generic data structures implemented manually for this project.
//!
//! The package manager deliberately avoids the standard library's ready-made
//! collections (`std::collections::LinkedList`, `VecDeque`, `HashMap`, ...) for
//! its core state. Instead it relies on the hand-written structures in
//! this module:
//!
//! * [`linked_list::LinkedList`] - ordered storage (installed packages, history)
//! * [`queue::Queue`] - FIFO traversal (breadth-first dependency resolution)
//! * [`stack::Stack`] - LIFO traversal (depth-first cycle detection, DFS path)
//! * [`array::Array`] - contiguous growing buffer, backs [`stack::Stack`]
//!
//! Every structure is generic and grows without a fixed capacity. The linked
//! list and queue are safe Rust; [`array::Array`] is the project's single
//! deliberate use of `unsafe` (raw pointer + allocator API), kept to one
//! small, self-contained module.

pub mod array;
pub mod linked_list;
pub mod queue;
pub mod stack;
