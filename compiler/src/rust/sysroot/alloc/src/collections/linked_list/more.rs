//! `LinkedList` methods that build on the basic ones, and `ExtractIf`.

use core::fmt;
use core::marker::PhantomData;
use core::ptr;

use super::{Iter, IterMut, LinkedList, Node};
use crate::boxed::Box;

impl<T> LinkedList<T> {
    /// Adds `elt` at the front and returns where it is.
    pub fn push_front_mut(&mut self, elt: T) -> &mut T {
        self.push_front(elt);
        unsafe { &mut (*self.head).element }
    }

    /// Adds `elt` at the back and returns where it is.
    pub fn push_back_mut(&mut self, elt: T) -> &mut T {
        self.push_back(elt);
        unsafe { &mut (*self.tail).element }
    }

    /// Takes the values for which `filter` holds, as the iterator goes over them.
    pub fn extract_if<F: FnMut(&mut T) -> bool>(&mut self, filter: F) -> ExtractIf<'_, T, F> {
        let (at, left) = (self.head, self.len);
        ExtractIf { list: self, at, left, pred: filter }
    }

    /// Removes `node`, which belongs to this list.
    unsafe fn unlink(&mut self, node: *mut Node<T>) -> T {
        let node = Box::into_inner(Box::from_raw(node));
        if node.prev.is_null() {
            self.head = node.next;
        } else {
            (*node.prev).next = node.next;
        }
        if node.next.is_null() {
            self.tail = node.prev;
        } else {
            (*node.next).prev = node.prev;
        }
        self.len -= 1;
        node.element
    }
}

/// Iterator that takes the matching values, see `LinkedList::extract_if`.
pub struct ExtractIf<'a, T, F> {
    list: &'a mut LinkedList<T>,
    at: *mut Node<T>,
    left: usize,
    pred: F,
}

impl<T, F: FnMut(&mut T) -> bool> Iterator for ExtractIf<'_, T, F> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        while !self.at.is_null() {
            let node = self.at;
            unsafe {
                self.at = (*node).next;
                self.left -= 1;
                if (self.pred)(&mut (*node).element) {
                    return Some(self.list.unlink(node));
                }
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.left))
    }
}

impl<T: fmt::Debug, F> fmt::Debug for ExtractIf<'_, T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let next = if self.at.is_null() { None } else { unsafe { Some(&(*self.at).element) } };
        f.debug_struct("ExtractIf").field("list", &self.list).field("peek", &next).finish_non_exhaustive()
    }
}

impl<T> Default for Iter<'_, T> {
    fn default() -> Self {
        Iter { head: ptr::null_mut(), tail: ptr::null_mut(), len: 0, marker: PhantomData }
    }
}

impl<T> Default for IterMut<'_, T> {
    fn default() -> Self {
        IterMut { head: ptr::null_mut(), tail: ptr::null_mut(), len: 0, marker: PhantomData }
    }
}

impl<T> Default for super::IntoIter<T> {
    fn default() -> Self {
        LinkedList::new().into_iter()
    }
}

impl<T: fmt::Debug> fmt::Debug for IterMut<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// The elements that the iterator has not given yet.
        struct Rest<'a, T>(Iter<'a, T>);

        impl<T: fmt::Debug> fmt::Debug for Rest<'_, T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_list().entries(self.0.clone()).finish()
            }
        }

        let rest = Iter { head: self.head, tail: self.tail, len: self.len, marker: PhantomData };
        f.debug_tuple("IterMut").field(&Rest(rest)).field(&self.len).finish()
    }
}
