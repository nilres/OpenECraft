//! What belongs together: sets that grow into each other.

use std::collections::HashMap;
use std::hash::Hash;

#[derive(Default)]
pub(crate) struct Groups<K> {
    index: HashMap<K, usize>,
    parent: Vec<usize>,
}

impl<K: Hash + Eq> Groups<K> {
    pub fn new() -> Groups<K> {
        Groups { index: HashMap::new(), parent: Vec::new() }
    }

    pub fn root(&mut self, key: K) -> usize {
        let n = self.parent.len();
        let mut i = *self.index.entry(key).or_insert(n);
        if i == n {
            self.parent.push(n);
        }
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    pub fn join(&mut self, a: K, b: K) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a] = b;
    }
}
