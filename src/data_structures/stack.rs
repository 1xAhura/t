//! A generic LIFO stack implemented from scratch with `Box`-allocated nodes.
//!
//! All operations are O(1) because they only touch the top link. In this
//! project the stack drives the depth-first cycle detection in
//! [`crate::controller::dependency_resolver::DependencyResolver`]: every frame
//! on the stack is a package whose dependencies are currently being explored,
//! so the stack contents form the current traversal path. A dependency that is
//! already on the stack means a cycle, and the stack is also popped to rebuild
//! the human-readable cycle path for the error message.

struct Node<T> {
    value: T,
    next: Option<Box<Node<T>>>,
}

pub struct Stack<T> {
    top: Option<Box<Node<T>>>,
    len: usize,
}

impl<T> Stack<T> {
    /// Creates an empty stack.
    pub fn new() -> Self {
        Stack {
            top: None,
            len: 0,
        }
    }

    /// Pushes a value on top. O(1).
    pub fn push(&mut self, value: T) {
        self.top = Some(Box::new(Node {
            value,
            next: self.top.take(),
        }));
        self.len += 1;
    }

    /// Removes and returns the top value, or `None` when empty. O(1).
    pub fn pop(&mut self) -> Option<T> {
        let top = self.top.take()?;
        self.top = top.next;
        self.len -= 1;
        Some(top.value)
    }

    /// Returns a shared reference to the top value without removing it. O(1).
    pub fn peek(&self) -> Option<&T> {
        self.top.as_ref().map(|node| &node.value)
    }

    /// Returns `true` if the stack holds no values.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of stored values. O(1): the length is maintained eagerly.
    pub fn len(&self) -> usize {
        self.len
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
            next: self.top.as_deref(),
        }
    }
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Stack::new()
    }
}

/// Iterator over shared references, in top-to-bottom order.
pub struct Iter<'a, T> {
    next: Option<&'a Node<T>>,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.next?;
        self.next = node.next.as_deref();
        Some(&node.value)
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
}
