//! A generic singly linked list implemented from scratch with `Box`-allocated
//! nodes.
//!
//! Design notes:
//!
//! * The list keeps only a `head` pointer (`Option<Box<Node<T>>>`). A tail
//!   pointer cannot be maintained safely alongside `Box` nodes without
//!   `unsafe`/raw pointers, so `push_back` walks the list and is O(n), while
//!   `push_front` and `pop_front` are O(1).
//! * This trade-off is deliberate. It is the ideal shape for
//!   [`crate::model::CommandHistory`], where the newest entry is always pushed
//!   at the front and history is displayed newest-first. For the installed
//!   packages (insertion order matters) `push_back` is used; registries are
//!   small (tens of packages), so the linear append is negligible.
//! * Node-based ownership means every element is owned by exactly one
//!   predecessor link; dropping the list drops the whole chain automatically,
//!   which is why no manual memory management is needed.

use std::fmt::Debug;

struct Node<T> {
    value: T,
    next: Option<Box<Node<T>>>,
}

pub struct LinkedList<T> {
    head: Option<Box<Node<T>>>,
    len: usize,
}

impl<T> LinkedList<T> {
    /// Creates an empty list.
    pub fn new() -> Self {
        LinkedList { head: None, len: 0 }
    }

    /// Number of stored elements. O(1): the length is maintained eagerly.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the list holds no elements.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Inserts a value at the front. O(1).
    pub fn push_front(&mut self, value: T) {
        self.head = Some(Box::new(Node {
            value,
            next: self.head.take(),
        }));
        self.len += 1;
    }

    /// Appends a value at the end. O(n) because the whole list must be walked
    /// to find the last link (see module documentation for why there is no
    /// tail pointer).
    pub fn push_back(&mut self, value: T) {
        let mut cursor = &mut self.head;
        while let Some(node) = cursor {
            cursor = &mut node.next;
        }
        *cursor = Some(Box::new(Node {
            value,
            next: None,
        }));
        self.len += 1;
    }

    /// Removes and returns the first value. O(1).
    pub fn pop_front(&mut self) -> Option<T> {
        let head = self.head.take()?;
        self.head = head.next;
        self.len -= 1;
        Some(head.value)
    }

    /// Returns `true` if the list contains a value equal to `value`.
    /// O(n): used by the resolver for visited-set membership checks.
    pub fn contains(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.iter().any(|item| item == value)
    }

    /// Removes the first element matching `predicate` and returns it.
    ///
    /// The removal splices the predecessor's `next` link directly to the
    /// removed node's successor, so the rest of the list is untouched.
    /// O(n).
    pub fn remove_first_where(
        &mut self,
        mut predicate: impl FnMut(&T) -> bool,
    ) -> Option<T> {
        // `cursor` is a `&mut Option<Box<Node<T>>>` pointing at the link that
        // leads to the current node. Replacing that link is how the node is
        // unlinked; this is the classic safe pattern for node removal in a
        // singly linked list.
        //
        // The predicate check and the actual unlinking are done in two
        // separate steps on purpose: the mutable borrow used while inspecting
        // the node ends before `take()` re-borrows the same link, which is
        // what the borrow checker requires.
        let mut cursor = &mut self.head;
        loop {
            // The `?` returns `None` from this method when the list is
            // exhausted; it also ends the borrow used for the check before
            // `take()` re-borrows the same link below.
            let remove_here = predicate(&cursor.as_ref()?.value);
            if remove_here {
                // Unreachable-None guard: `cursor` was `Some` a moment ago,
                // so `take()` always returns `Some` here.
                let boxed = cursor.take()?;
                let Node { value, next } = *boxed;
                *cursor = next;
                self.len -= 1;
                return Some(value);
            }
            // Advance one link.
            if let Some(node) = cursor {
                cursor = &mut node.next;
            }
        }
    }

    /// Returns a mutable reference to the first element matching `predicate`.
    /// O(n). Used by `InstalledStore` to promote a package in place.
    pub fn find_mut_where(
        &mut self,
        mut predicate: impl FnMut(&T) -> bool,
    ) -> Option<&mut T> {
        let mut cursor = &mut self.head;
        while let Some(node) = cursor {
            if predicate(&node.value) {
                return Some(&mut node.value);
            }
            cursor = &mut node.next;
        }
        None
    }

    /// Iterates over references from front to back.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter {
            next: self.head.as_deref(),
        }
    }
}

impl<T> Default for LinkedList<T> {
    fn default() -> Self {
        LinkedList::new()
    }
}

/// Iterator over shared references to the list's elements.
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

impl<'a, T> IntoIterator for &'a LinkedList<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Consuming iterator: yields owned elements from front to back.
///
/// Used by the controller to move a completed plan (e.g. the list of packages
/// to install) out of the plan and into the installed store.
pub struct IntoIter<T> {
    next: Option<Box<Node<T>>>,
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        let mut node = self.next.take()?;
        self.next = node.next.take();
        Some(node.value)
    }
}

impl<T> IntoIterator for LinkedList<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        IntoIter {
            next: self.head,
        }
    }
}

impl<T: Debug> Debug for LinkedList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_back_keeps_insertion_order() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        list.push_back(3);
        let collected: Vec<i32> = list.iter().copied().collect();
        assert_eq!(collected, vec![1, 2, 3]);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn push_front_reverses_order() {
        let mut list = LinkedList::new();
        list.push_front(1);
        list.push_front(2);
        list.push_front(3);
        let collected: Vec<i32> = list.iter().copied().collect();
        assert_eq!(collected, vec![3, 2, 1]);
    }

    #[test]
    fn pop_front_is_fifo() {
        let mut list = LinkedList::new();
        list.push_back("a");
        list.push_back("b");
        assert_eq!(list.pop_front(), Some("a"));
        assert_eq!(list.pop_front(), Some("b"));
        assert_eq!(list.pop_front(), None);
        assert!(list.is_empty());
    }

    #[test]
    fn contains_finds_values() {
        let mut list = LinkedList::new();
        list.push_back("core");
        list.push_back("z");
        assert!(list.contains(&"core"));
        assert!(!list.contains(&"ghost"));
    }

    #[test]
    fn remove_first_where_removes_matching_node_only() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        list.push_back(3);
        list.push_back(2);
        let removed = list.remove_first_where(|v| *v == 2);
        assert_eq!(removed, Some(2));
        let collected: Vec<i32> = list.iter().copied().collect();
        assert_eq!(collected, vec![1, 3, 2]);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn remove_first_where_can_remove_head_and_tail() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        assert!(list.remove_first_where(|v| *v == 1).is_some());
        assert_eq!(list.iter().copied().collect::<Vec<i32>>(), vec![2]);
        assert!(list.remove_first_where(|v| *v == 2).is_some());
        assert!(list.is_empty());
        assert_eq!(list.remove_first_where(|v| *v == 9), None);
    }

    #[test]
    fn find_mut_where_allows_in_place_update() {
        let mut list = LinkedList::new();
        list.push_back(String::from("ui"));
        list.push_back(String::from("core"));
        let promoted = list.find_mut_where(|v| v == "core");
        assert!(promoted.is_some());
        if let Some(text) = promoted {
            *text = String::from("CORE");
        }
        assert!(list.contains(&String::from("CORE")));
    }

    #[test]
    fn into_iter_yields_owned_values() {
        let mut list = LinkedList::new();
        list.push_back(String::from("a"));
        list.push_back(String::from("b"));
        let collected: Vec<String> = list.into_iter().collect();
        assert_eq!(collected, vec![String::from("a"), String::from("b")]);
    }

    #[test]
    fn empty_list_behaves() {
        let mut list: LinkedList<i32> = LinkedList::new();
        assert!(list.is_empty());
        assert_eq!(list.pop_front(), None);
        assert!(!list.contains(&1));
    }
}
