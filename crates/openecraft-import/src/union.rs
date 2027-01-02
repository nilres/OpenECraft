//! Things that belong together.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// Sets of things by their number that are joined; the lowest number stands for its set.
#[derive(Default)]
pub struct Groups(Vec<usize>);

impl Groups {
    pub fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// One more thing, in a set of its own.
    pub fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }

    /// The set `i` is in.
    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// The same without shortening the way to it.
    pub fn find(&self, mut i: usize) -> usize {
        while self.0[i] != i {
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Sets of any things that are joined; each is numbered when it is first named.
pub struct Union<K> {
    index: HashMap<K, usize>,
    groups: Groups,
}

impl<K> Default for Union<K> {
    fn default() -> Union<K> {
        Union { index: HashMap::new(), groups: Groups::default() }
    }
}

impl<K: Clone + Eq + Hash> Union<K> {
    pub fn knows(&self, k: &K) -> bool {
        self.index.contains_key(k)
    }

    /// The set `k` is in; from now on one of its own where it was never named.
    pub fn root(&mut self, k: impl Borrow<K>) -> usize {
        let k = k.borrow();
        let i = self.index.get(k).copied().unwrap_or_else(|| {
            let i = self.groups.add();
            self.index.insert(k.clone(), i);
            i
        });
        self.groups.root(i)
    }

    /// The set `k` is in, if it was named.
    pub fn find(&self, k: &K) -> Option<usize> {
        self.index.get(k).map(|&i| self.groups.find(i))
    }

    pub fn join(&mut self, a: impl Borrow<K>, b: impl Borrow<K>) {
        let (a, b) = (self.root(a), self.root(b));
        self.groups.join(a, b);
    }

    /// The sets, and the things in each, in the order in which they were named.
    pub fn sets(&self) -> Vec<Vec<K>> {
        let mut all: Vec<_> = self.index.iter().map(|(k, &i)| (self.groups.find(i), i, k)).collect();
        all.sort_unstable_by_key(|k| (k.0, k.1));
        all.chunk_by(|a, b| a.0 == b.0).map(|set| set.iter().map(|k| k.2.clone()).collect()).collect()
    }
}

#[cfg(test)]
mod tests;
