//! Cables, their conductors and lengths, and which conductor a connection runs in.

use super::terminals::number;
use super::{Core, Import, TAG, TEXTS};
use crate::eod::Prop;
use crate::project::{Connection, EndKind, Props};
use openecraft_import::model::{self, LossKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Class of a conductor, category of a shield.
pub(super) const CONDUCTOR: u16 = 0x3B;
const SHIELD: i64 = 401;
/// Unit of a length: metre.
const METRE: i64 = 4;
/// User property of a connection: the shield around it.
const SHIELDED_BY: u16 = 31049;

fn unit(number: &str) -> &'static str {
    match number {
        "2" => "sqmm",
        "3" => "AWG",
        "4" => "mm",
        "5" => "KCM",
        "6" => "MCM",
        "7" => "Zoll",
        "8" => "\"",
        "9" => "inch",
        "10" => "µm",
        "11" => "kcmil",
        "12" => "µm²",
        _ => "",
    }
}

/// The first text of a property in the lists of an object, by its index.
pub(super) fn first_text(p: &[Prop], id: u16) -> &str {
    let mut found: Vec<(u16, &str)> = [TEXTS, TAG].iter().flat_map(|&l| p.entries(l)).filter(|e| e.0 == id && !e.2.trim().is_empty()).map(|e| (e.1, e.2.trim())).collect();
    found.sort_by_key(|f| f.0);
    found.first().map_or("", |f| f.1)
}

/// Which conductor a connection runs in.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice {
    None,
    Conductor(u32),
    /// Several of one cable.
    Cable(String),
}

impl Import<'_> {
    pub(super) fn cables(&mut self) {
        let project = self.project;
        let mut owner: HashMap<u32, String> = HashMap::new();
        for c in &project.cables {
            let id = c.functions.first().or(c.conductor_ids.first()).copied().unwrap_or_default();
            let tag = if c.tag.is_empty() { format!("-W?{id}") } else { c.tag.clone() };
            if c.tag.is_empty() {
                self.find(LossKind::Missing, "cable without a tag, given a name", tag.clone());
            }
            owner.extend(c.functions.iter().map(|&f| (f, tag.clone())));
            let section = match unit(c.unit.trim()) {
                "" => c.section.trim().to_string(),
                _ if c.section.trim().is_empty() => String::new(),
                unit => format!("{} {unit}", c.section.trim()),
            };
            let mut cable = model::Cable { kind: c.kind.clone(), cross_section: section, ..Default::default() };
            if !c.voltage.trim().is_empty() {
                cable.values.insert("cable.voltage_rating".into(), c.voltage.trim().into());
            }
            let mut ids = c.conductor_ids.clone();
            ids.sort_unstable();
            let stated = c.conductors.split_whitespace().next().and_then(|n| n.parse::<usize>().ok()).unwrap_or_default();
            self.find_some(LossKind::Missing, "conductor a cable has by its number of them, but that is not in the project", stated.saturating_sub(ids.len()), tag.clone());
            let mut names: BTreeMap<String, usize> = BTreeMap::new();
            for id in ids {
                let data = project.functions.get(id).map(|f| f.cable.clone()).unwrap_or_default();
                let (color, section) = (data.color.trim().to_string(), data.conductor_section.trim().to_string());
                let name = if color.is_empty() { "?".to_string() } else { color.split_whitespace().collect::<Vec<_>>().join("_") };
                let n = names.entry(name.clone()).or_default();
                *n += 1;
                let name = if *n > 1 { format!("{name}#{n}") } else { name };
                cable.cores.push(model::Core { id: id.to_string(), name: name.clone(), color: color.clone(), cross_section: section.clone() });
                self.cores.insert(id, Core { cable: tag.clone(), name, section, color });
            }
            for (name, _) in names.into_iter().filter(|n| n.1 > 1) {
                self.find(LossKind::Ambiguous, "several conductors of a cable with one name, kept apart as name, name#2 …", format!("{tag}: {name}"));
            }
            self.out.cables.insert(tag, cable);
        }
        for (id, f) in project.functions.iter().filter(|(_, f)| f.readable && f.class == CONDUCTOR) {
            self.cores.entry(id).or_insert_with(|| Core { section: f.cable.conductor_section.trim().into(), color: f.cable.color.trim().into(), ..Default::default() });
        }
        self.lengths(&owner);
        self.shields(&owner);
    }

    fn lengths(&mut self, owner: &HashMap<u32, String>) {
        let mut lengths: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for (id, f) in self.project.functions.iter().filter(|(_, f)| f.readable && !f.length.trim().is_empty()) {
            let Some(tag) = owner.get(&id).cloned().or_else(|| Some(f.tag.clone()).filter(|t| !t.is_empty() && self.out.cables.contains_key(t))) else { continue };
            match number(&f.length) {
                // Not given.
                Some(0.0) => {}
                Some(v) if v > 0.0 && f.length_unit == Some(METRE) => {
                    let all = lengths.entry(tag).or_default();
                    if !all.contains(&v) {
                        all.push(v);
                    }
                }
                _ => self.find(LossKind::Missing, "length of a cable in a unit that is not known", format!("{tag}: {}", f.length.trim())),
            }
        }
        for (tag, all) in lengths {
            if let [length] = all[..] {
                self.out.cables.entry(tag).or_default().length = length;
            } else {
                self.find(LossKind::Ambiguous, "different lengths of a cable, none taken over", format!("{tag}: {} m", all.iter().map(f64::to_string).collect::<Vec<_>>().join(" / ")));
            }
        }
    }

    /// A cable has a shield as a whole where one symbol of a shield belongs to it, or where the same shield is around
    /// all its connections.
    fn shields(&mut self, owner: &HashMap<u32, String>) {
        let mut around: BTreeMap<String, Vec<(&str, BTreeSet<String>)>> = BTreeMap::new();
        let mut unclear = BTreeSet::new();
        for (id, c) in self.project.connections.iter().filter(|(_, c)| c.readable) {
            let conductors = conductors(c);
            let cores: Vec<&Core> = conductors.iter().filter_map(|a| self.cores.get(a)).filter(|k| !k.cable.is_empty()).collect();
            let Some(first) = cores.first() else { continue };
            if cores.len() < conductors.len() || cores.iter().any(|k| k.cable != first.cable) {
                unclear.extend(cores.iter().map(|k| k.cable.clone()));
                continue;
            }
            let props = self.project.tables.get("Connection").and_then(|t| t.get(id)?.props.as_deref()).unwrap_or_default();
            let shield = first_text(props, SHIELDED_BY);
            around.entry(first.cable.clone()).or_default().push((shield, cores.iter().map(|k| k.name.clone()).collect()));
        }
        let mut shielded = BTreeSet::new();
        for (tag, all) in around {
            let names: BTreeSet<&str> = all.iter().map(|a| a.0).filter(|n| !n.is_empty()).collect();
            // The connections of the shield itself have its name as that of their conductor.
            let shield = |a: &&(&str, BTreeSet<String>)| a.1.iter().any(|n| names.contains(n.as_str()));
            if all.iter().filter(shield).any(|a| a.1.len() > 1) {
                unclear.insert(tag.clone());
            }
            let mut inside = all.iter().filter(|a| !shield(a)).map(|a| a.0).peekable();
            let first = inside.peek().copied().unwrap_or_default();
            if !first.is_empty() && !unclear.contains(&tag) && inside.all(|s| s == first) {
                shielded.insert(tag);
            } else if !names.is_empty() {
                self.find(LossKind::Missing, "shield around some conductors of a cable only", format!("{tag}: {}", names.into_iter().collect::<Vec<_>>().join(", ")));
            }
        }
        // The cables each symbol of a shield can belong to.
        let mut symbols: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
        for (id, f) in self.project.functions.iter().filter(|(_, f)| f.readable && f.definition.0 == Some(SHIELD)) {
            let own = Some(f.tag.clone()).filter(|t| self.out.cables.contains_key(t));
            symbols.insert(id, owner.get(&id).cloned().into_iter().chain(own).collect());
        }
        for (_, c) in self.project.connections.iter().filter(|(_, c)| c.readable) {
            for e in c.ends.iter().flatten().filter(|e| e.kind == EndKind::Function) {
                if let Some(cables) = symbols.get_mut(&e.id) {
                    cables.extend(conductors(c).iter().filter_map(|a| self.cores.get(a)).map(|k| k.cable.clone()).filter(|t| !t.is_empty()));
                }
            }
        }
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for cables in symbols.values() {
            // One that can belong to several makes it unclear for all of them.
            let n = if cables.len() == 1 { 1 } else { 2 };
            cables.iter().for_each(|t| *count.entry(t.as_str()).or_default() += n);
        }
        shielded.extend(count.into_iter().filter(|s| s.1 == 1).map(|s| s.0.to_string()));
        // A shield alone is no cable, though the program may have one for it.
        let only_shield = |tag: &String| {
            let mut own = owner.iter().filter(|o| o.1 == tag).filter_map(|o| self.project.functions.get(*o.0)).peekable();
            own.peek().is_some() && own.all(|f| f.definition.0 == Some(SHIELD))
        };
        shielded.retain(|t| !only_shield(t));
        for tag in shielded {
            if let Some(c) = self.out.cables.get_mut(&tag) {
                c.shielded = Some(true);
            }
        }
    }

    /// The conductor of a connection. Where it names several, one of a cable goes before single wires, and one with a
    /// color or the color of the connection before others; without such a reason none is chosen.
    pub(super) fn conductor(&mut self, id: u32, c: &Connection) -> Choice {
        let all = conductors(c);
        let core = |id: u32| self.cores.get(&id).cloned().unwrap_or_default();
        match all[..] {
            [] => return Choice::None,
            [one] => return Choice::Conductor(one),
            _ => {}
        }
        let (mut cable, single): (Vec<u32>, Vec<u32>) = all.iter().partition(|&&a| !core(a).cable.is_empty());
        let one_cable = cable.iter().all(|&a| core(a).cable == core(cable[0]).cable);
        if cable.len() > 1 && one_cable {
            let with_color: Vec<u32> = cable.iter().copied().filter(|&a| !core(a).color.is_empty()).collect();
            if with_color.len() == 1 {
                cable = with_color;
            }
        }
        if cable.len() > 1 {
            let own = c.color.trim();
            let mut matching = cable.iter().filter(|&&a| !own.is_empty() && core(a).color == own);
            if let (Some(&a), None) = (matching.next(), matching.next()) {
                self.find(LossKind::Ambiguous, "connection with several conductors of a cable, that with its color taken", format!("C{id}"));
                return Choice::Conductor(a);
            }
            if c.page.is_none() && cable.iter().all(|a| self.users.get(a).is_some_and(|&n| n > 1)) {
                // The sum of others that have their conductors.
                return Choice::None;
            }
            let choice = if one_cable { Choice::Cable(core(cable[0]).cable) } else { Choice::None };
            let place = format!("C{id} {}: {}", self.sheet_name(c.page), cable.iter().map(|&a| core(a)).map(|k| format!("{}/{}", k.cable, k.name)).collect::<Vec<_>>().join(", "));
            self.find(LossKind::Ambiguous, "connection with several conductors of cables, none chosen", place);
            return choice;
        }
        if let [one] = cable[..] {
            return Choice::Conductor(one);
        }
        let values = |f: fn(Core) -> String| single.iter().map(|&a| f(core(a))).filter(|v| !v.is_empty()).collect::<BTreeSet<_>>();
        if values(|k| k.color).len() > 1 || values(|k| k.section).len() > 1 {
            self.find(LossKind::Ambiguous, "connection with several different wires, none chosen", format!("C{id}"));
            return Choice::None;
        }
        Choice::Conductor(single.iter().copied().find(|&a| !core(a).color.is_empty()).unwrap_or(single[0]))
    }
}

/// The conductors a connection names, each once.
pub(super) fn conductors(c: &Connection) -> Vec<u32> {
    let mut out = c.conductors.clone();
    if out.is_empty() {
        out.extend(c.conductor);
    }
    let mut seen = BTreeSet::new();
    out.retain(|a| seen.insert(*a));
    out
}
