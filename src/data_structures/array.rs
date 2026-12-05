//! A hand-written dynamic array (`Array<T>`): the contiguous, automatically
//! growing buffer that backs [`super::stack::Stack`].
//!
//! This is the project's single deliberate use of `unsafe`: it manages a raw
//! pointer and grows the buffer with the allocator API (`alloc` / `realloc`),
//! the same strategy as `std::vec::Vec`, implemented from scratch. The
//! invariants that keep the `unsafe` sound:
//!
//! * `ptr` is either null (capacity 0) or valid for `capacity` elements,
//!   freshly allocated or `realloc`ed, so it is never dangling or misaligned;
//! * only slots below `len` are ever read, written or dropped, and a value
//!   moved out by `pop` leaves that range immediately, so nothing is dropped
//!   twice;
//! * [`Drop`] runs the destructor of every live element *before* freeing the
//!   buffer, and [`Index`] / [`IndexMut`] bounds-check, so safe code cannot
//!   reach beyond `len`.
//!
//! Limitation: zero-sized element types are not supported (allocating a
//! zero-size layout is undefined behaviour); irrelevant in this project,
//! where stacks hold `String`s and DFS frames.

use std::alloc::{Layout, alloc, dealloc, realloc};
use std::ops::{Index, IndexMut};
use std::ptr;

pub struct Array<T> {
    ptr: *mut T,
    len: usize,
    capacity: usize,
}

impl<T> Array<T> {
    pub fn new() -> Self {
        Self {
            ptr: ptr::null_mut(),
            len: 0,
            capacity: 0,
        }
    }

    fn grow(&mut self) {
        let new_capacity = if self.capacity == 0 {
            4
        } else {
            self.capacity * 2
        };

        let new_layout = Layout::array::<T>(new_capacity).unwrap();

        let new_ptr = unsafe {
            if self.capacity == 0 {
                alloc(new_layout) as *mut T
            } else {
                let old_layout = Layout::array::<T>(self.capacity).unwrap();

                realloc(self.ptr as *mut u8, old_layout, new_layout.size()) as *mut T
            }
        };

        if new_ptr.is_null() {
            std::alloc::handle_alloc_error(new_layout);
        }

        self.ptr = new_ptr;
        self.capacity = new_capacity;
    }

    pub fn push(&mut self, value: T) {
        if self.len == self.capacity {
            self.grow();
        }

        unsafe {
            self.ptr.add(self.len).write(value);
        }

        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }

        self.len -= 1;

        unsafe { Some(self.ptr.add(self.len).read()) }
    }

    pub fn top(&self) -> Option<&T> {
        if self.is_empty() {
            return None;
        }

        unsafe { Some(&*self.ptr.add(self.len - 1)) }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<T> Default for Array<T> {
    fn default() -> Self {
        Array::new()
    }
}

impl<T> Drop for Array<T> {
    fn drop(&mut self) {
        unsafe {
            for i in 0..self.len {
                ptr::drop_in_place(self.ptr.add(i));
            }

            if self.capacity > 0 {
                let layout = Layout::array::<T>(self.capacity).unwrap();

                dealloc(self.ptr as *mut u8, layout);
            }
        }
    }
}

impl<T> Index<usize> for Array<T> {
    type Output = T;

    fn index(&self, index: usize) -> &Self::Output {
        assert!(index < self.len, "index out of bounds");

        unsafe { &*self.ptr.add(index) }
    }
}

impl<T> IndexMut<usize> for Array<T> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        assert!(index < self.len, "index out of bounds");

        unsafe { &mut *self.ptr.add(index) }
    }
}
