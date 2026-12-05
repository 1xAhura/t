//! A generic LIFO stack implemented from scratch on top of the hand-written
//! [`Array`] (`super::array::Array`), a contiguous buffer that doubles its
//! capacity when full.
//!
//! ## Why an `Array` backing instead of `Box` nodes?
//!
//! A stack only ever touches one end, which is exactly the access pattern a
//! contiguous buffer serves best: `push` writes into the next free slot,
//! `pop` and `peek` read the last slot - both O(1), with one allocation per
//! doubling instead of one heap node per element, and all elements sitting
//! side by side in memory. The trade-off is that `push` is amortised O(1):
//! occasionally the buffer is full, its capacity doubles, and every element
//! moves once into the new buffer.
//!
//! In this project the stack drives the depth-first cycle detection in
//! [`crate::controller::dependency_resolver::DependencyResolver`]: every frame
//! on the stack is a package whose dependencies are currently being explored,
//! so the stack contents form the current traversal path. A dependency that is
//! already on the stack means a cycle, and the stack is also popped to rebuild
//! the human-readable cycle path for the error message.

use super::array::Array;

pub struct Stack<T> {
    items: Array<T>,
}

impl<T> Stack<T> {
    /// Creates an empty stack.
    pub fn new() -> Self {
        Stack {
            items: Array::new(),
        }
    }

    /// Pushes a value on top. Amortised O(1): when the buffer is full, its
    /// capacity doubles and every element moves once into the new buffer.
    pub fn push(&mut self, value: T) {
        self.items.push(value);
    }

    /// Removes and returns the top value, or `None` when empty. O(1).
    pub fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }

    /// Returns a shared reference to the top value without removing it. O(1).
    pub fn peek(&self) -> Option<&T> {
        self.items.top()
    }

    /// Returns `true` if the stack holds no values.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of stored values. O(1).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the stack contains a value equal to `value`.
    /// O(n) from the top downwards.
    pub fn contains(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.iter().any(|item| item == value)
    }

    /// Iterates from the top of the stack towards the bottom.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter {
            items: &self.items,
            next_index: self.items.len(),
        }
    }
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Stack::new()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Stack<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Printed top first, matching the order of `iter`.
        f.debug_list().entries(self.iter()).finish()
    }
}

/// Iterator over shared references, in top-to-bottom order.
pub struct Iter<'a, T> {
    items: &'a Array<T>,
    /// Index of the next element to yield; counts down from `len` to 0.
    /// Index `len - 1` is the top of the stack, index `0` the bottom.
    next_index: usize,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next_index == 0 {
            return None;
        }
        self.next_index -= 1;
        Some(&self.items[self.next_index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pop_is_lifo() {
        let mut stack = Stack::new();
        stack.push(1);
        stack.push(2);
        stack.push(3);
        assert_eq!(stack.pop(), Some(3));
        assert_eq!(stack.pop(), Some(2));
        assert_eq!(stack.pop(), Some(1));
        assert_eq!(stack.pop(), None);
    }

    #[test]
    fn peek_does_not_remove() {
        let mut stack = Stack::new();
        assert_eq!(stack.peek(), None);
        stack.push("top");
        assert_eq!(stack.peek(), Some(&"top"));
        assert_eq!(stack.peek(), Some(&"top"));
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.pop(), Some("top"));
        assert!(stack.is_empty());
    }

    #[test]
    fn iter_walks_top_to_bottom() {
        let mut stack = Stack::new();
        stack.push(1);
        stack.push(2);
        let seen: Vec<i32> = stack.iter().copied().collect();
        assert_eq!(seen, vec![2, 1]);
    }

    #[test]
    fn contains_detects_values_on_the_path() {
        let mut stack = Stack::new();
        stack.push(String::from("a"));
        stack.push(String::from("b"));
        assert!(stack.contains(&String::from("a")));
        assert!(!stack.contains(&String::from("x")));
    }

    #[test]
    fn grow_reallocs_and_keeps_lifo_order() {
        // Capacity starts at 0 and doubles 4 -> 8 -> ... -> 128, so this
        // exercises the first `alloc` inside `Array::grow` plus every later
        // `realloc` move of the whole buffer.
        let mut stack = Stack::new();
        for value in 0..100i32 {
            stack.push(value);
        }
        assert_eq!(stack.len(), 100);
        for expected in (0..100i32).rev() {
            assert_eq!(stack.pop(), Some(expected));
        }
        assert_eq!(stack.pop(), None);
    }

    #[test]
    fn strings_move_in_and_out_safely() {
        // `String` owns heap memory, so this exercises `Array`'s `Drop`
        // (destructors for live elements) and the move out of the buffer.
        let mut stack = Stack::new();
        stack.push(String::from("bottom"));
        stack.push(String::from("top"));
        assert_eq!(stack.pop(), Some(String::from("top")));
        assert_eq!(stack.peek(), Some(&String::from("bottom")));
        assert_eq!(stack.pop(), Some(String::from("bottom")));
        assert!(stack.pop().is_none());
    }
}
