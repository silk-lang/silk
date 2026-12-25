//! Iteration over the trees of a token stream.

use crate::{TokenStream, TokenTree, Tree};
use std::rc::Rc;

/// The trees of a [`TokenStream`] in order.
#[derive(Clone)]
pub struct IntoIter {
    trees: Rc<Vec<Tree>>,
    next: usize,
}

impl Iterator for IntoIter {
    type Item = TokenTree;

    fn next(&mut self) -> Option<TokenTree> {
        let tree = self.trees.get(self.next)?;
        self.next += 1;
        Some(tree.tt.clone())
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.trees.len() - self.next;
        (left, Some(left))
    }

    fn count(self) -> usize {
        self.trees.len() - self.next
    }
}

impl IntoIterator for TokenStream {
    type Item = TokenTree;
    type IntoIter = IntoIter;

    fn into_iter(self) -> IntoIter {
        IntoIter { trees: self.0, next: 0 }
    }
}
