//! Which connection points of the source are one net.

use super::{Placed, Writer};
use crate::model::Function;
use std::collections::HashMap;

impl Writer<'_> {
    pub(super) fn source_nets(&mut self) {
        let src = self.src;
        for page in &src.pages {
            for q in &page.placements {
                if self.placed.insert(&q.id, Placed { placement: q, definition: src.definitions.get(&q.definition) }).is_none() {
                    self.order.push(&q.id);
                }
            }
        }
        for c in &src.connections {
            self.nets.join(c.a.clone(), c.b.clone());
        }
        for group in &src.same_net {
            for node in group.iter().skip(1) {
                self.nets.join(group[0].clone(), node.clone());
            }
        }
        let mut names: HashMap<&str, &str> = HashMap::new();
        for id in &self.order {
            let Placed { placement, definition: Some(d) } = &self.placed[id] else { continue };
            for &(i, j) in &d.bridges {
                self.nets.join((id.to_string(), i), (id.to_string(), j));
            }
            if d.function == Function::Interruption && !placement.label.is_empty() {
                let first = *names.entry(&placement.label).or_insert(id);
                self.nets.join((first.to_string(), 0), (id.to_string(), 0));
            }
        }
        for (node, name) in &src.net_names {
            let root = self.nets.root(node.clone());
            self.names.entry(root).or_insert_with(|| name.clone());
        }
        for id in &self.order {
            let label = &self.placed[id].placement.label;
            if self.is_interruption(id) && !label.is_empty() {
                let root = self.nets.root((id.to_string(), 0));
                self.names.entry(root).or_insert_with(|| label.clone());
            }
        }
    }

    /// The name of a net, a new one where the source has none.
    pub(super) fn net_name(&mut self, net: usize) -> String {
        if let Some(name) = self.names.get(&net) {
            return name.clone();
        }
        let number = self.counts.entry("net named").or_default();
        *number += 1;
        let name = format!("{}-N{number}", self.src.format.to_uppercase());
        self.names.insert(net, name.clone());
        name
    }
}
