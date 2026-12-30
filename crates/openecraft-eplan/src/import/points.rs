//! Interruptions and points that define a potential, and what is one net without a connection.

use super::functions::is_terminal;
use super::symbols::{Role, Wanted};
use openecraft_import::union::Union;
use openecraft_import::sort::natural;
use super::{Import};
use crate::project::{EndKind, Point};
use openecraft_import::model::{LossKind, Node, Placement};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Sort code of an interruption that has none.
const SORT_CODE: i64 = 100;

impl Import<'_> {
    pub(super) fn points(&mut self) {
        let project = self.project;
        for (id, p) in project.interruptions.iter() {
            let Some((sheet, mut q)) = self.point("I", id, p, Role::Interruption) else { continue };
            // One without a name joins nothing.
            q.label = if p.tag.is_empty() { format!("?{id}") } else { p.tag.clone() };
            if let Some(code) = p.order.filter(|&c| c != SORT_CODE) {
                q.values.insert("function.interruption_sort".into(), code.to_string().into());
            }
            self.place_point(sheet, q);
        }
        for (id, p) in project.potentials.iter() {
            if let Some((sheet, q)) = self.point("P", id, p, Role::Junction) {
                self.place_point(sheet, q);
            }
        }
    }

    fn place_point(&mut self, sheet: usize, q: Placement) {
        let placements = &mut self.out.pages[sheet].placements;
        self.placed.insert(q.id.clone(), (sheet, placements.len()));
        placements.push(q);
    }

    fn point(&mut self, letter: &str, id: u32, p: &Point, role: Role) -> Option<(usize, Placement)> {
        if !p.readable {
            self.find(LossKind::Missing, if letter == "I" { "interruption that is not readable" } else { "definition point that is not readable" }, "");
            return None;
        }
        let (sheet, pos) = (*self.sheets.get(&p.page?)?, p.pos?);
        let definition = self.definition(&Wanted { symbol: p.symbol, scale: self.drawn_scale(p.page), role, pins: 1, joined: None, frame: None, show_tag: None });
        Some((sheet, Placement { id: format!("{letter}{id}"), definition, at: self.on_sheet(pos, p.page), ..Default::default() }))
    }

    /// Connection points that are one inside a device, and interruptions with one name.
    pub(super) fn same_nets(&mut self) {
        let mut devices: Vec<Vec<Node>> = Vec::new();
        for (id, f) in self.project.functions.iter().filter(|(_, f)| f.readable && f.pins.len() > 1) {
            let node = |i: usize| (format!("F{id}"), i);
            match self.definitions.joined(f) {
                Some(groups) => devices.extend(groups.iter().map(|g| g.iter().map(|&i| node(i)).collect())),
                None if is_terminal(f) => devices.push((0..f.pins.len()).map(node).collect()),
                None => {}
            }
        }
        let mut names: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for (id, p) in self.project.interruptions.iter().filter(|(_, p)| p.readable && !p.tag.is_empty()) {
            names.entry(&p.tag).or_default().push(id);
        }
        for (name, label, ids) in self.interruptions_by_plant(names, &devices) {
            let nodes: Vec<Node> = ids.iter().map(|id| (format!("I{id}"), 0)).collect();
            for node in &nodes {
                self.out.net_names.push((node.clone(), label.clone()));
                if let Some(&(sheet, i)) = self.placed.get(&node.0).filter(|_| label != name) {
                    self.out.pages[sheet].placements[i].label.clone_from(&label);
                }
            }
            if nodes.len() > 1 {
                self.out.same_net.push(nodes);
            }
        }
        self.out.same_net.extend(devices);
    }

    fn plant(&self, interruption: u32) -> &str {
        self.project.interruptions.get(interruption).and_then(|p| self.project.pages.get(p.page?)).map_or("", |p| p.plant.as_str())
    }

    /// Interruptions of one name with the label they get. Without an own structure on sheets of several plants they
    /// are one net only where connections of the source say so.
    fn interruptions_by_plant<'n>(&mut self, names: BTreeMap<&'n str, Vec<u32>>, devices: &[Vec<Node>]) -> Vec<(&'n str, String, Vec<u32>)> {
        let doubtful = |ids: &[u32]| {
            let own = ids.first().and_then(|&i| self.project.interruptions.get(i)).is_some_and(|p| !p.structure.is_empty());
            !own && ids.iter().any(|&i| self.plant(i) != self.plant(ids[0]))
        };
        let mut nets: Union<Node> = Union::default();
        if names.values().any(|ids| doubtful(ids)) {
            for (_, c) in self.project.connections.iter().filter(|(_, c)| c.readable) {
                let [Some(a), Some(b)] = c.ends else { continue };
                if [a, b].iter().any(|e| e.kind == EndKind::Function && self.project.functions.get(e.id).is_none()) {
                    continue;
                }
                // Objects that are no functions do not join their connection points.
                let node = |e| self.node(e).or_else(|| (e.pin >= 0).then(|| (format!("{:?} {}", e.kind, e.id), e.pin as usize)));
                if let (Some(a), Some(b)) = (node(a), node(b)) {
                    nets.join(a, b);
                }
            }
            for g in devices {
                g[1..].iter().for_each(|k| nets.join(&g[0], k));
            }
        }
        let mut taken: BTreeSet<String> = names.keys().map(|n| n.to_string()).collect();
        let (mut out, mut apart) = (Vec::new(), Vec::new());
        for (name, ids) in names {
            if ids.len() < 2 || !doubtful(&ids) {
                out.push((name, name.to_string(), ids));
                continue;
            }
            let mut plants: Union<&str> = Union::default();
            let mut net_of: HashMap<usize, &str> = HashMap::new();
            for &id in &ids {
                let plant = self.plant(id);
                plants.root(plant);
                let node = (format!("I{id}"), 0);
                if nets.knows(&node) {
                    let first = *net_of.entry(nets.root(&node)).or_insert(plant);
                    plants.join(first, plant);
                }
            }
            let mut parts: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
            for &id in &ids {
                parts.entry(plants.root(self.plant(id))).or_default().push(id);
            }
            if parts.len() < 2 {
                out.push((name, name.to_string(), ids));
                continue;
            }
            let mut labels = Vec::new();
            for ids in parts.into_values() {
                let plant = ids.iter().map(|&i| self.plant(i)).min_by_key(|p| natural(p)).unwrap_or_default();
                let mut label = if plant.is_empty() { name.to_string() } else { format!("={plant}{name}") };
                if label != name && taken.contains(&label) {
                    label = format!("{name} (={plant})");
                }
                taken.insert(label.clone());
                labels.push(label.clone());
                out.push((name, label, ids));
            }
            apart.push(format!("{name}: {}", labels.join(", ")));
        }
        for place in apart {
            self.find(LossKind::Different, "interruptions of one name in several plants without a connection between them, kept apart", place);
        }
        out
    }
}
