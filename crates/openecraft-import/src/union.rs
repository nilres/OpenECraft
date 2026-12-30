//! Things that belong together.

use std::collections::HashMap;
use std::hash::Hash;

/// Sets that are joined.
pub struct Union<K> {
    index: HashMap<K, usize>,
    parent: Vec<usize>,
}

impl<K> Default for Union<K> {
    fn default() -> Union<K> {
        Union { index: HashMap::new(), parent: Vec::new() }
    }
}

impl<K: Hash + Eq> Union<K> {
    pub fn knows(&self, k: &K) -> bool {
        self.index.contains_key(k)
    }

    /// The set `k` is in.
    pub fn root(&mut self, k: K) -> usize {
        let next = self.parent.len();
        let mut x = *self.index.entry(k).or_insert(next);
        if x == next {
            self.parent.push(next);
        }
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    pub fn join(&mut self, a: K, b: K) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a] = b;
    }
}
