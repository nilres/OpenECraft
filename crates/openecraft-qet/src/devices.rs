//! Which device an element is of and what it is there.

use crate::file::{Attributes, Definition, Element, Link};
use crate::names::{full_tag, own_part};
use crate::Reader;
use openecraft_core::symbols::ContactKind;
use openecraft_import::model::{Function, LossKind};
use openecraft_import::union::Union;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Whether an element only draws a branch, a corner or a mark on a conductor, by its own name: the program does not
/// join its connection points. An element whose name only starts like that (`Abzweigdose`) is a device.
pub(crate) fn drawing_aid(d: &Definition) -> bool {
    const NAMES: [&str; 4] = ["abzweig", "ecke", "querschnitt-strich", "leitungsunterbrechung"];
    let named = |name: &str, end: &[char]| NAMES.iter().any(|n| name.to_lowercase().strip_prefix(n).is_some_and(|rest| rest.is_empty() || rest.starts_with(end)));
    d.link == Link::Simple && !d.terminals.is_empty() && (named(d.name.trim(), &[' ', '(']) || named(d.path.rsplit('/').next().unwrap_or(""), &['_', '.']))
}

fn is_branch(d: &Definition) -> bool {
    let name = |n: &str| n.to_lowercase().starts_with("abzweig") || n.to_lowercase().starts_with("ecke");
    drawing_aid(d) && d.terminals.len() > 1 && (name(d.name.trim()) || name(d.path.rsplit('/').next().unwrap_or("")))
}

fn contact(d: &Definition) -> ContactKind {
    let kind = d.kind.get("type").map_or("", |k| k);
    match (d.kind.get("state").map_or("NO", |s| s), kind) {
        ("SW", _) => ContactKind::Changeover,
        ("NC", "delayOn") => ContactKind::NcOnDelay,
        ("NC", "delayOff") => ContactKind::NcOffDelay,
        ("NC", _) => ContactKind::Nc,
        (_, "power") => ContactKind::MainNo,
        (_, "delayOn") => ContactKind::NoOnDelay,
        (_, "delayOff") => ContactKind::NoOffDelay,
        _ => ContactKind::No,
    }
}

pub(crate) fn is_plc(e: &Element, link: Link) -> bool {
    e.is(link) && e.definition.as_ref().is_some_and(|d| d.kind.get("type").is_some_and(|k| k == "plc"))
}

impl Reader<'_> {
    fn folio_tag(&self, label: &str, page: usize) -> String {
        let folio = self.file.folios[page].node;
        full_tag(label, folio.text("plant"), folio.text("locmach"))
    }

    pub(crate) fn masters(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let file = self.file;
        file.elements[i].links.iter().filter_map(|l| file.linked(&l.0)).filter(|&m| file.elements[m].is(Link::Master))
    }

    pub(crate) fn assign_tags(&mut self) {
        let file = self.file;
        self.name_reports();
        let strips = self.strip_tags();
        let mut in_strip: HashMap<&str, usize> = HashMap::new();
        for (i, s) in file.strips.iter().enumerate() {
            in_strip.extend(s.terminals.iter().flatten().map(|u| (u.as_str(), i)));
        }
        let mut unnamed: HashMap<String, usize> = HashMap::new();
        let mut unlinked = Vec::new();
        for (i, e) in file.elements.iter().enumerate() {
            let label = e.info("label");
            match e.link() {
                Link::Report | Link::Junction | Link::View => {}
                Link::Terminal => self.terminal(i, in_strip.get(e.uuid.as_str()).map(|&s| strips[s].as_str()), &mut unnamed),
                Link::Slave if self.slave(i) => {}
                link => {
                    if e.definition.as_ref().is_some_and(|d| is_branch(d)) {
                        self.at(LossKind::Different, "branch drawn by an element that joins nothing, as in QElectroTech: the net ends there", i);
                    }
                    if e.definition.as_ref().is_some_and(|d| drawing_aid(d)) {
                        continue;
                    }
                    self.tags[i] = self.folio_tag(label, e.page);
                    if link == Link::Slave && !label.is_empty() && !label.starts_with(['=', '+']) {
                        unlinked.push(i);
                    }
                }
            }
        }
        self.unlinked_slaves(&unlinked);
        self.main_functions();
    }

    /// Reports that are linked get one name; one without a partner has a name of its own.
    fn name_reports(&mut self) {
        let file = self.file;
        let mut groups: Union<usize> = Union::default();
        let mut linked = HashSet::new();
        for (i, e) in file.elements.iter().enumerate().filter(|(_, e)| e.is(Link::Report)) {
            for (uuid, _) in &e.links {
                match file.linked(uuid) {
                    Some(other) if file.elements[other].is(Link::Report) => {
                        groups.join(i, other);
                        linked.extend([i, other]);
                    }
                    Some(_) => {}
                    None => self.at(LossKind::Missing, "folio report whose partner is not in the project", i),
                }
            }
        }
        let mut names: HashMap<usize, String> = HashMap::new();
        for (i, _) in file.elements.iter().enumerate().filter(|(_, e)| e.is(Link::Report)) {
            let next = names.len() + 1;
            let alone = !linked.contains(&i);
            self.labels[i] = names.entry(groups.root(i)).or_insert_with(|| format!("V{next}{}", if alone { "?" } else { "" })).clone();
            if alone {
                self.at(LossKind::Ambiguous, "folio report without a partner", i);
            }
        }
    }

    /// The tag of each terminal strip; a second one of the same name gets a name of its own.
    pub(crate) fn strip_tags(&mut self) -> Vec<String> {
        let mut used: HashMap<String, usize> = HashMap::new();
        self.file.strips.iter().map(|s| {
            let part = |sign: &str, text: &str| if text.is_empty() { String::new() } else { format!("{sign}{text}") };
            let tag = part("=", &s.installation) + &part("+", &s.location) + "-" + s.name.trim_start_matches('-');
            let n = used.entry(tag.clone()).or_default();
            *n += 1;
            if *n > 1 { format!("{tag}?{n}") } else { tag }
        }).collect()
    }

    fn terminal(&mut self, i: usize, strip: Option<&str>, unnamed: &mut HashMap<String, usize>) {
        let e = &self.file.elements[i];
        let label = e.info("label");
        let (tag, name) = if let Some(tag) = strip {
            (tag.to_owned(), label)
        } else if !e.info("terminal_strip").is_empty() {
            (self.folio_tag(e.info("terminal_strip"), e.page), label)
        } else if let Some((strip, number)) = label.rsplit_once(':') {
            (self.folio_tag(strip, e.page), number)
        } else {
            (self.folio_tag("-X?", e.page), label)
        };
        self.tags[i] = tag.clone();
        self.labels[i] = name.trim().to_owned();
        if strip.is_none() && e.info("terminal_strip").is_empty() {
            let text = if label.contains(':') { "terminal without a strip: that of its label taken" } else { "terminal without a strip: put into the strip -X?" };
            self.at(LossKind::Ambiguous, text, i);
        }
        if self.labels[i].is_empty() {
            // Terminals of one name are one terminal.
            let n = unnamed.entry(tag).or_default();
            *n += 1;
            self.labels[i] = format!("?{n}");
            self.at(LossKind::Ambiguous, "terminal without a name: numbered", i);
        }
    }

    /// A slave has the tag of its master, on whatever folio that is; whether it has one.
    fn slave(&mut self, i: usize) -> bool {
        let file = self.file;
        let e = &file.elements[i];
        let Some(m) = self.masters(i).next() else { return false };
        let (master, label) = (&file.elements[m], e.info("label"));
        if master.info("label").is_empty() {
            return label.is_empty();
        }
        let tag = self.folio_tag(master.info("label"), master.page);
        let own = self.folio_tag(label, e.page);
        self.tags[i].clone_from(&tag);
        if !own.is_empty() && own_part(&own) != own_part(&tag) {
            self.at(LossKind::Different, "contact whose label is not that of its master: tag of the master taken", i);
        }
        if is_plc(e, Link::Slave) && is_plc(master, Link::Master) {
            let group = e.links.iter().find(|l| l.0 == master.uuid).and_then(|l| l.1);
            if group.is_some() {
                self.cards.insert(i, tag);
            } else {
                self.at(LossKind::Ambiguous, "PLC contact in no group of its card: no channel", i);
            }
        }
        true
    }

    /// A slave without a link belongs to a master where only one has its name and its part.
    fn unlinked_slaves(&mut self, slaves: &[usize]) {
        let file = self.file;
        let mut masters: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
        for (m, e) in file.elements.iter().enumerate().filter(|(_, e)| e.is(Link::Master)) {
            let (tag, part) = (self.tags[m].as_str(), e.part_reference());
            if !tag.is_empty() && !part.is_empty() {
                masters.entry((own_part(tag), part)).or_default().push(tag);
            }
        }
        let found: Vec<(usize, Option<String>)> = slaves.iter().map(|&i| {
            let of = masters.get(&(own_part(&self.tags[i]), file.elements[i].part_reference()));
            (i, of.filter(|of| of.iter().all(|t| *t == of[0])).map(|of| of[0].to_owned()))
        }).collect();
        for (i, tag) in found {
            if let Some(tag) = tag {
                self.tags[i] = tag;
                self.at(LossKind::Note, "contact without a link: joined to the one master with its name and part", i);
            } else {
                self.at(LossKind::Ambiguous, "contact without a master", i);
            }
        }
    }

    /// A device has one main function: the first master by its place, else the first element with connection points.
    fn main_functions(&mut self) {
        let file = self.file;
        let mut devices: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for i in 0..file.elements.len() {
            if matches!(self.function(i), Function::Main | Function::Coil) && !self.tags[i].is_empty() {
                devices.entry(self.tags[i].clone()).or_default().push(i);
            }
        }
        for (tag, mut all) in devices {
            all.sort_by(|&a, &b| {
                let (a, b) = (&file.elements[a], &file.elements[b]);
                let rank = |e: &Element| (e.points() == 0, !e.is(Link::Master), e.page);
                rank(a).cmp(&rank(b)).then(a.at.0.total_cmp(&b.at.0)).then(a.at.1.total_cmp(&b.at.1)).then(a.key.cmp(&b.key))
            });
            self.main.insert(tag, all[0]);
            if let Some(&second) = all.get(1).filter(|&&i| file.elements[i].points() > 0) {
                self.at(LossKind::Different, "device with several main functions: the first kept, the others auxiliary functions", second);
            }
        }
    }

    pub(crate) fn function(&self, i: usize) -> Function {
        let e = &self.file.elements[i];
        let other = self.main.get(&self.tags[i]).is_some_and(|&m| m != i);
        let Some(d) = &e.definition else { return if other { Function::Auxiliary } else { Function::Main } };
        let main = match d.link {
            Link::Master if matches!(d.kind.get("type").map(String::as_str), Some("coil" | "protection" | "commutator")) => Function::Coil,
            Link::Master => Function::Main,
            Link::Slave if self.cards.contains_key(&i) => return Function::Plc,
            Link::Slave if is_plc(e, Link::Slave) => return Function::Auxiliary,
            Link::Slave => return Function::Contact(contact(d)),
            Link::Terminal => return Function::Terminal,
            Link::Junction => return Function::Junction,
            Link::Report => return Function::Interruption,
            Link::View => return Function::Graphic,
            Link::Simple if drawing_aid(d) => return Function::Junction,
            // A picture of a device or its housing.
            Link::Simple if d.terminals.is_empty() && own_part(&self.tags[i]).is_empty() => return Function::Graphic,
            Link::Simple => Function::Main,
        };
        if other { Function::Auxiliary } else { main }
    }

    /// The names of the connection points. Those of a slave are the names its master has for the group it is linked to.
    pub(crate) fn point_names(&self, i: usize) -> Vec<String> {
        let e = &self.file.elements[i];
        let Some(d) = &e.definition else { return e.terminals.iter().map(|t| t.text("name").to_owned()).collect() };
        let names: Vec<String> = d.terminals.iter().map(|t| e.names.get(&t.uuid).filter(|_| !t.uuid.is_empty()).unwrap_or(&t.name).clone()).collect();
        if d.link != Link::Slave {
            return names;
        }
        let Some((master, labels)) = self.masters(i).find_map(|m| Some((m, self.file.group(i, m)?))) else { return names };
        let mut out = names.clone();
        if d.terminals.iter().any(|t| t.label.is_some()) {
            for (name, t) in out.iter_mut().zip(&d.terminals) {
                if let Some(label) = t.label.and_then(|l| labels.get(l)) {
                    name.clone_from(label);
                }
            }
            return out;
        }
        let plc = self.file.elements[master].groups.as_ref().is_some_and(|g| g.plc);
        let distinct = names.iter().collect::<HashSet<_>>().len() == names.len() && !names.iter().any(String::is_empty);
        if !plc && !(distinct && labels.len() == names.len()) {
            // An older file: only the name the conductor keeps says which it is.
            for (k, name) in out.iter_mut().enumerate() {
                if let Some(own) = self.named_by_wire.get(&(i, k)).filter(|n| labels.iter().any(|l| l == *n)) {
                    *name = (*own).to_owned();
                }
            }
            return out;
        }
        let mut order: Vec<usize> = (0..names.len()).collect();
        order.sort_by(|&a, &b| openecraft_core::parts::natural_cmp(&names[a], &names[b]));
        for (k, label) in order.into_iter().zip(labels) {
            out[k].clone_from(label);
        }
        out
    }
}
