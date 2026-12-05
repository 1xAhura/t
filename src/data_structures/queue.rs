//! A generic FIFO queue implemented from scratch.
//!
//! ## Why two stacks?
//!
//! A singly linked list with `Box` nodes gives O(1) removal at the head but
//! O(n) insertion at the tail, because a safe tail pointer cannot be kept
//! without `unsafe` code (see `linked_list.rs`). A naive list-based queue
//! would therefore cost O(n) per enqueue.
//!
//! Instead this queue is built from two hand-written [`Stack`]s, the classic
//! "two-stack queue" construction:
//!
//! * `enqueue` pushes onto the `inbox` stack - O(1).
//! * `dequeue` pops from the `outbox` stack. When the outbox is empty, the
//!   whole inbox is popped and pushed onto the outbox, which reverses the
//!   order exactly once - so every element is moved at most once during its
//!   lifetime. This gives **amortised O(1)** enqueue and dequeue, correct FIFO
//!   semantics, and it reuses the required `Stack` structure meaningfully.
//!
//! In this project the queue drives the breadth-first dependency traversal in
//! [`crate::controller::dependency_resolver::DependencyResolver`]: packages
//! are dequeued in the order they are discovered, producing a level-by-level
//! installation order (root packages first, then their dependencies, ...).

use super::stack::Stack;

pub struct Queue<T> {
    inbox: Stack<T>,
    outbox: Stack<T>,
}

impl<T> Queue<T> {
    /// Creates an empty queue.
    pub fn new() -> Self {
        Queue {
            inbox: Stack::new(),
            outbox: Stack::new(),
        }
    }

    /// Adds a value to the back of the queue. Amortised O(1).
    pub fn enqueue(&mut self, value: T) {
        self.inbox.push(value);
    }

    /// Removes and returns the value at the front, or `None` when empty.
    /// Amortised O(1): each element is moved between the stacks at most once.
    pub fn dequeue(&mut self) -> Option<T> {
        if self.outbox.is_empty() {
            // Drain the inbox into the outbox. The second LIFO reversal
            // restores the original FIFO order.
            while let Some(value) = self.inbox.pop() {
                self.outbox.push(value);
            }
        }
        self.outbox.pop()
    }

    /// Returns `true` if the queue holds no values.
    pub fn is_empty(&self) -> bool {
        self.inbox.is_empty() && self.outbox.is_empty()
    }

    /// Total number of queued values.
    pub fn len(&self) -> usize {
        self.inbox.len() + self.outbox.len()
    }
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dequeue_is_fifo() {
        let mut queue = Queue::new();
        queue.enqueue(1);
        queue.enqueue(2);
        queue.enqueue(3);
        assert_eq!(queue.dequeue(), Some(1));
        assert_eq!(queue.dequeue(), Some(2));
        assert_eq!(queue.dequeue(), Some(3));
        assert_eq!(queue.dequeue(), None);
    }

    #[test]
    fn interleaved_enqueue_dequeue_preserves_fifo() {
        // Exercises the inbox-to-outbox transfer while values are still
        // arriving: FIFO order must hold across interleaving.
        let mut queue = Queue::new();
        queue.enqueue("a");
        assert_eq!(queue.dequeue(), Some("a"));
        queue.enqueue("b");
        queue.enqueue("c");
        assert_eq!(queue.dequeue(), Some("b"));
        queue.enqueue("d");
        assert_eq!(queue.dequeue(), Some("c"));
        assert_eq!(queue.dequeue(), Some("d"));
        assert_eq!(queue.dequeue(), None);
    }

    #[test]
    fn empty_queue_behaves() {
        let mut queue: Queue<i32> = Queue::new();
        assert!(queue.is_empty());
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.dequeue(), None);
        queue.enqueue(7);
        assert!(!queue.is_empty());
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.dequeue(), Some(7));
        assert!(queue.is_empty());
    }

    #[test]
    fn large_volume_keeps_order() {
        // Enough elements to exercise many transfer cycles between the two
        // stacks.
        let mut queue = Queue::new();
        for value in 0..500i32 {
            queue.enqueue(value);
        }
        assert_eq!(queue.len(), 500);
        for expected in 0..500i32 {
            assert_eq!(queue.dequeue(), Some(expected));
        }
        assert!(queue.is_empty());
    }
}
