//! Sets of things that belong together.

use std::collections::HashMap;
use std::hash::Hash;

pub(crate) struct Union<K> {
    parent: HashMap<K, K>,
}

impl<K> Default for Union<K> {
    fn default() -> Self {
        Union { parent: HashMap::new() }
    }
}

impl<K: Clone + Eq + Hash> Union<K> {
    pub(crate) fn root(&mut self, k: &K) -> K {
        let Some(mut at) = self.parent.get(k).cloned() else {
            self.parent.insert(k.clone(), k.clone());
            return k.clone();
        };
        while let Some(next) = self.parent.get(&at).filter(|n| **n != at).cloned() {
            at = next;
        }
        self.parent.insert(k.clone(), at.clone());
        at
    }

    pub(crate) fn join(&mut self, a: &K, b: &K) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.parent.insert(a, b);
        }
    }

    pub(crate) fn knows(&self, k: &K) -> bool {
        self.parent.contains_key(k)
    }
}
