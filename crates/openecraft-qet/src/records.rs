//! Cables, terminal strips, parts and the data of the project.

use crate::cable_type;
use crate::file::{below, Attributes, Element, Link};
use crate::names::{cores, full_tag, sorted};
use crate::title_block::references;
use crate::Reader;
use openecraft_import::model::{Cable, Core, Function, LossKind, Strip};
use openecraft_import::union::Union;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The most levels a terminal of the program has.
const LEVELS: usize = 9;

/// What the information of an element says of its part.
pub(crate) struct PartOf {
    pub number: String,
    pub manufacturer: String,
    pub order_number: String,
}

fn prefixed(manufacturer: &str, number: &str) -> String {
    let short: String = manufacturer.chars().take(3).collect::<String>().to_uppercase();
    if short.is_empty() { number.to_owned() } else { format!("{short}.{number}") }
}

/// The number of the part, else the start of its manufacturer and the order number.
pub(crate) fn part_of<'a>(info: impl Fn(&str) -> &'a str) -> Option<PartOf> {
    let (number, manufacturer) = (info("eplan_part_number"), info("manufacturer"));
    let order_number = [info("manufacturer_reference"), info("designation")].into_iter().find(|n| !n.is_empty()).unwrap_or("");
    let number = if number.is_empty() && !order_number.is_empty() { prefixed(manufacturer, order_number) } else { number.to_owned() };
    (!number.is_empty()).then(|| PartOf { number, manufacturer: manufacturer.into(), order_number: order_number.into() })
}

impl Reader<'_> {
    pub(crate) fn cables(&mut self) {
        let file = self.file;
        let page_of: HashMap<&str, usize> = file.folios.iter().enumerate().flat_map(|(page, f)| f.conductors.iter().map(move |c| (c.key.as_str(), page))).collect();
        let mut used: HashMap<String, usize> = HashMap::new();
        let mut unnamed = 0;
        for cable in below(file.root, &["cables", "cable"]) {
            let mut name = cable.text("designation").trim().to_owned();
            let wires = || cable.children("core").map(|c| (c.text("conductor"), c.number("index").max(0.0) as usize));
            let folio = wires().find_map(|(c, _)| page_of.get(c)).map(|&p| file.folios[p].node);
            if name.is_empty() {
                unnamed += 1;
                name = format!("W?{unnamed}");
                self.find(LossKind::Ambiguous, "cable without a name: numbered", name.clone());
            }
            let mut tag = full_tag(&name, folio.map_or("", |f| f.text("plant")), folio.map_or("", |f| f.text("locmach")));
            let n = used.entry(tag.clone()).or_default();
            *n += 1;
            if *n > 1 {
                tag = format!("{tag}.{n}");
                self.find(LossKind::Ambiguous, "several cables of one name: the later ones numbered", tag.clone());
            }
            let mut colors: Vec<String> = below(cable, &["colors", "color"]).into_iter().map(|c| c.text.trim().to_owned()).collect();
            if colors.is_empty() {
                colors = (1..=cable.number("cores").clamp(0.0, 1000.0) as usize).map(|i| i.to_string()).collect();
            }
            let names = cores(&colors);
            let length: String = cable.text("length").chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
            let kind = cable_type::read(cable.text("type"));
            let mut out = Cable { kind: cable.text("type").trim().into(), cross_section: kind.cross_section, length: crate::file::number(&length).unwrap_or(0.0), ..Default::default() };
            let count = |n: usize| if n > 0 { n.to_string() } else { String::new() };
            for (key, value) in [("cable.voltage_rating", kind.voltage), ("import.qet.cable_type_core_count", count(kind.cores)), ("import.qet.cable_type_pairs", count(kind.pairs))] {
                if !value.is_empty() {
                    out.values.insert(key.into(), value.into());
                }
            }
            if kind.cores > 0 && colors.iter().filter(|c| !c.eq_ignore_ascii_case("SH")).count() > kind.cores {
                self.find(LossKind::Different, "cable with more cores than its type says", tag.clone());
            }
            out.cores = names.iter().zip(&colors).map(|(name, color)| Core { name: name.clone(), color: if color.bytes().all(|b| b.is_ascii_digit()) { String::new() } else { color.clone() }, ..Default::default() }).collect();
            for (conductor, i) in wires() {
                let name = names.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
                self.cores.insert(conductor, (tag.clone(), name, colors.get(i).cloned().unwrap_or_default()));
            }
            self.out.cables.insert(tag, out);
        }
    }

    /// The strips with the order, the levels and the jumpers of their terminals.
    pub(crate) fn strips(&mut self) {
        let file = self.file;
        let mut jumpers: BTreeMap<String, Union<String>> = BTreeMap::new();
        let mut joined: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in &file.strips {
            let mut strips: BTreeMap<&str, Strip> = BTreeMap::new();
            for terminal in &s.terminals {
                for (level, uuid) in terminal.iter().enumerate() {
                    let Some(i) = file.linked(uuid).filter(|&i| !self.tags[i].is_empty()) else { continue };
                    let label = self.labels[i].clone();
                    let out = strips.entry(&self.tags[i]).or_default();
                    if level > 0 {
                        out.levels.insert(label.clone(), (level + 1).min(LEVELS) as u8);
                    }
                    out.terminals.push(label);
                }
            }
            let mut doubled = Vec::new();
            for (tag, mut strip) in strips {
                let mut seen = HashSet::new();
                let all = strip.terminals.len();
                strip.terminals.retain(|t| seen.insert(t.clone()));
                if strip.terminals.len() < all {
                    doubled.push(tag.to_owned());
                }
                self.out.strips.insert(tag.to_owned(), strip);
            }
            for tag in doubled {
                self.find(LossKind::Different, "strip with several terminals of one name: together at the place of the first", tag);
            }
            for bridge in &s.bridges {
                let ends: Vec<usize> = bridge.iter().filter_map(|u| file.linked(u)).filter(|&i| !self.labels[i].is_empty()).collect();
                for pair in ends.windows(2).filter(|p| self.tags[p[0]] == self.tags[p[1]]) {
                    let tag = &self.tags[pair[0]];
                    let [a, b] = [pair[0], pair[1]].map(|i| self.labels[i].clone());
                    joined.entry(tag.clone()).or_default().extend([a.clone(), b.clone()]);
                    jumpers.entry(tag.clone()).or_default().join(a, b);
                }
            }
        }
        for (tag, names) in joined {
            let sets = jumpers.entry(tag.clone()).or_default();
            let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for name in sorted(&names) {
                groups.entry(sets.root(name.clone())).or_default().push(name);
            }
            let mut groups: Vec<Vec<String>> = groups.into_values().collect();
            groups.sort_by(|a, b| openecraft_core::parts::natural_cmp(&a[0], &b[0]));
            self.out.strips.entry(tag).or_default().jumpers = groups;
        }
        // Strips that only their terminals name have no order.
        let mut named: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (i, _) in file.elements.iter().enumerate().filter(|(_, e)| e.is(Link::Terminal) && !e.info("terminal_strip").is_empty()) {
            if !self.out.strips.contains_key(&self.tags[i]) {
                named.entry(&self.tags[i]).or_default().push(self.labels[i].clone());
            }
        }
        for (tag, labels) in named {
            self.out.strips.insert(tag.to_owned(), Strip { terminals: sorted(&labels), ..Default::default() });
        }
    }

    /// The manufacturer of each order number that only one has.
    fn manufacturers(&self) -> HashMap<String, String> {
        let mut found: HashMap<String, HashSet<&str>> = HashMap::new();
        for e in &self.file.elements {
            let manufacturer = e.any_info("manufacturer");
            if manufacturer.is_empty() {
                continue;
            }
            let number = e.any_info("eplan_part_number");
            let short = number.split_once('.').filter(|(p, _)| (2..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_uppercase())).map_or(number, |(_, n)| n);
            for n in [e.any_info("manufacturer_reference"), e.any_info("designation"), short].into_iter().filter(|n| !n.is_empty()) {
                found.entry(n.to_owned()).or_default().insert(manufacturer);
            }
        }
        found.into_iter().filter(|(_, m)| m.len() == 1).filter_map(|(n, m)| Some((n, (*m.iter().next()?).to_owned()))).collect()
    }

    pub(crate) fn part(&mut self, part: &PartOf, supplier: &str, description: &str) {
        let known = self.out.parts.get(&part.number).map(|p| p["manufacturer"].as_str().unwrap_or("").to_owned());
        match known {
            None => {
                let v = json!({ "number": part.number, "type_number": part.order_number, "order_number": part.order_number, "manufacturer": part.manufacturer, "supplier": supplier, "description": description });
                self.out.parts.insert(part.number.clone(), v);
            }
            Some(first) if !first.is_empty() && !part.manufacturer.is_empty() && !first.eq_ignore_ascii_case(&part.manufacturer) => {
                self.find(LossKind::Ambiguous, "part number of two manufacturers: the first kept", format!("{} ({first} / {})", part.number, part.manufacturer));
            }
            Some(_) => {}
        }
    }

    fn give(&mut self, tag: &str, number: &str) {
        let parts = &mut self.out.devices.entry(tag.to_owned()).or_default().parts;
        if !parts.iter().any(|p| p.0 == number) {
            parts.push((number.to_owned(), 1.into()));
        }
    }

    pub(crate) fn devices(&mut self) {
        let file = self.file;
        let manufacturers = self.manufacturers();
        for (i, e) in file.elements.iter().enumerate() {
            if matches!(e.link(), Link::Report | Link::View) {
                continue;
            }
            let terminal = e.is(Link::Terminal);
            // The information of a terminal is that it got when it was placed; what it has none of the user deleted.
            let own = terminal && e.infos.values().any(|v| !v.trim().is_empty());
            let info = |name: &str| if own { e.info(name) } else { e.any_info(name) };
            let tag = if self.function(i) == Function::Graphic { String::new() } else { self.tags[i].clone() };
            let description = info("description");
            if !terminal && !tag.is_empty() && !description.is_empty() {
                let device = self.out.devices.entry(tag.clone()).or_default();
                if device.description.is_empty() {
                    device.description = description.into();
                }
            }
            if let Some(part) = part_of(info) {
                self.part(&part, info("supplier"), description);
                if tag.is_empty() {
                    self.at(LossKind::Different, "part at an element without a tag: in the parts, at no device", i);
                } else {
                    self.give(&tag, &part.number);
                }
            }
            if tag.is_empty() {
                continue;
            }
            for number in info("accessories").split([';', ',']).map(str::trim).filter(|n| !n.is_empty()) {
                let manufacturer = manufacturers.get(number).cloned().unwrap_or_default();
                if manufacturer.is_empty() {
                    self.find(LossKind::Missing, "accessory whose manufacturer the project does not say", format!("{number} {tag}"));
                }
                let part = PartOf { number: prefixed(&manufacturer, number), manufacturer, order_number: number.into() };
                self.part(&part, "", "");
                self.give(&tag, &part.number);
            }
            let further = |k: &str| k.strip_prefix("artikel_").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            for (_, number) in e.infos.iter().filter(|(k, v)| further(k) && !v.trim().is_empty()) {
                self.find(LossKind::Missing, "part number in a field of the user", format!("{} {tag}", number.trim()));
            }
        }
        self.views();
    }

    /// The device a view in a cabinet shows: that of its name, else the only one whose tag ends with it.
    fn viewed(&self, name: &str) -> Option<String> {
        let name = name.strip_prefix("strip:").unwrap_or(name).trim();
        let known: HashSet<&String> = self.tags.iter().chain(self.out.devices.keys()).filter(|t| !name.is_empty() && t.ends_with(name)).collect();
        if known.iter().any(|t| *t == name) {
            return Some(name.to_owned());
        }
        known.iter().next().filter(|_| known.len() == 1).map(|t| (*t).clone())
    }

    /// The part of a view belongs to the device it shows, once.
    fn views(&mut self) {
        let file = self.file;
        for (i, e) in file.elements.iter().enumerate().filter(|(_, e)| e.is(Link::View)) {
            let tag = self.viewed(e.info("panel_of"));
            let has = |r: &Self, number: &str| tag.as_ref().and_then(|t| r.out.devices.get(t)).is_some_and(|d| d.parts.iter().any(|p| p.0 == number));
            let part = part_of(|name| e.any_info(name));
            let mut number = None;
            match (&part, &tag) {
                (Some(p), _) if p.order_number.contains('/') => {
                    // `A / B (PE)`: several types, no number of a part.
                    let types = p.order_number.split('/').map(|t| prefixed(&p.manufacturer, t.split('(').next().unwrap_or("").trim()));
                    if !types.into_iter().all(|t| has(self, &t)) {
                        self.at(LossKind::Missing, "view of a device with several types in place of a part number", i);
                    }
                }
                (Some(p), _) => {
                    number = Some(p.number.clone());
                    if !has(self, &p.number) {
                        self.part(p, e.any_info("supplier"), e.any_info("description"));
                        if let Some(tag) = &tag {
                            self.give(tag, &p.number);
                            self.find(LossKind::Note, "part that only the view in the cabinet has", format!("{tag} {}", p.number));
                        } else {
                            self.at(LossKind::Different, "part at an element without a tag: in the parts, at no device", i);
                        }
                    }
                }
                (None, Some(tag)) => {
                    number = self.out.devices.get(tag).and_then(|d| if let [one] = &d.parts[..] { Some(one.0.clone()) } else { None });
                }
                (None, None) => {}
            }
            self.connection_points(i, e, number);
        }
    }

    /// The places of the connection points on the front of a device are those of its part.
    fn connection_points(&mut self, i: usize, e: &Element, number: Option<String>) {
        let text = e.info("panel_pins");
        if text.is_empty() {
            return;
        }
        let height = crate::file::number(e.info("height_mm")).unwrap_or(0.0);
        let (points, lost) = crate::panel::connection_points(text, height);
        if lost > 0 {
            self.at(LossKind::Missing, "connection point of a view without a name or a place", i);
        }
        let part = number.and_then(|n| self.out.parts.get_mut(&n)).filter(|_| height > 0.0);
        let Some(part) = part else {
            self.at(LossKind::Missing, "places of connection points at a view without a part or a height", i);
            return;
        };
        if part.get("connection_points").is_none() {
            part["connection_points"] = points.into();
        } else if part["connection_points"] != json!(points) {
            self.at(LossKind::Ambiguous, "places of connection points unlike those of another device of the part: the first kept", i);
        }
    }

    pub(crate) fn project(&mut self, name: &str) {
        let root = self.file.root;
        let title = root.text("title").trim();
        self.out.name = if title.is_empty() { name.into() } else { title.into() };
        self.out.format = "QElectroTech".into();
        let properties: Vec<(&str, &str)> = root.children("properties").flat_map(|p| &p.children).map(|p| (p.attr("name").unwrap_or(&p.name), p.text.trim())).filter(|p| !p.1.is_empty()).collect();
        for (key, value) in &properties {
            self.out.info.insert((*key).to_owned(), (*value).to_owned());
        }
        let description = ["description", "beschreibung"].iter().find_map(|n| properties.iter().find(|p| p.0.eq_ignore_ascii_case(n))).map_or(title, |p| p.1);
        self.out.info.insert("project.description".into(), description.into());
        let settings = below(root, &["newdiagrams", "xrefs", "xref"]);
        if let Some(xref) = references(&settings) {
            self.out.xref = xref;
        }
        let same = |key: &str| settings.windows(2).all(|p| p[0].text(key) == p[1].text(key));
        if !(same("master_label") && same("displayhas") && same("snapto")) {
            self.find(LossKind::Different, "cross references of several forms: those of the coils taken for all", String::new());
        }
        if !self.title_blocks.is_empty() {
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            for page in self.out.pages.iter().filter(|p| !p.form.is_empty()) {
                *count.entry(&page.form).or_default() += 1;
            }
            let most = count.iter().max_by_key(|c| c.1).map_or(String::new(), |c| (*c.0).to_owned());
            for page in &mut self.out.pages {
                if page.form.is_empty() {
                    page.form = openecraft_core::forms::STANDARD.into();
                } else if page.form == most {
                    page.form.clear();
                }
            }
            self.out.forms = json!({ "title_blocks": self.title_blocks, "default_title_block": most });
        }
        let mut nets: BTreeMap<usize, Vec<(String, usize)>> = BTreeMap::new();
        for (i, k) in self.ends.concat().into_iter().flatten().flatten() {
            let net = nets.entry(self.nets.root((i, k))).or_default();
            let node = (self.file.elements[i].key.clone(), k);
            if !net.contains(&node) {
                net.push(node);
            }
        }
        self.out.same_net = nets.into_values().collect();
        let simulation = self.file.elements.iter().filter(|e| e.infos.iter().any(|(k, v)| k.starts_with("sim_") && !v.trim().is_empty())).count();
        if simulation > 0 {
            self.find(LossKind::Missing, "data for the simulation at elements", simulation.to_string());
        }
        for (path, what) in [(["newdiagrams", "conductors_autonums", "conductor_autonum"], "conductors"), (["newdiagrams", "element_autonums", "element_autonum"], "elements"), (["newdiagrams", "folio_autonums", "folio_autonum"], "folios")] {
            if !below(root, &path).is_empty() {
                self.find(LossKind::Missing, "rules for numbering", what.into());
            }
        }
        for card in self.cards.values() {
            self.out.plc_cards.insert(card.clone(), json!({}));
        }
    }
}
