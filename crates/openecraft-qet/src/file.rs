//! What a project file says: its elements with their definitions, the conductors between them and the folios they are on.

use openecraft_i18n::tr_fmt;
use openecraft_core::xml::Element as Node;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub(crate) type Infos = BTreeMap<String, String>;

/// How far a connection point that was moved in the definition later is looked for.
const REACH: f64 = 5.0;
/// From a connection point to where the line of the element starts, by the direction of the point.
const DOCK: [(f64, f64); 4] = [(0.0, 4.0), (-4.0, 0.0), (0.0, -4.0), (4.0, 0.0)];

pub(crate) fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) trait Attributes {
    fn text(&self, name: &str) -> &str;
    fn number(&self, name: &str) -> f64;
    fn number_or(&self, name: &str, default: f64) -> f64;
    /// The text of a child.
    fn content(&self, name: &str) -> &str;
    fn at(&self) -> (f64, f64);
}

impl Attributes for Node {
    fn text(&self, name: &str) -> &str {
        self.attr(name).unwrap_or_default()
    }

    fn number(&self, name: &str) -> f64 {
        self.number_or(name, 0.0)
    }

    fn number_or(&self, name: &str, default: f64) -> f64 {
        self.attr(name).and_then(number).unwrap_or(default)
    }

    fn content(&self, name: &str) -> &str {
        self.child(name).map_or("", |c| &c.text)
    }

    fn at(&self) -> (f64, f64) {
        (self.number("x"), self.number("y"))
    }
}

/// The nodes at the end of `path` below `node`.
pub(crate) fn below<'a>(node: &'a Node, path: &[&str]) -> Vec<&'a Node> {
    path.iter().fold(vec![node], |found, name| found.into_iter().flat_map(|n| &n.children).filter(|c| c.name == *name).collect())
}

pub(crate) fn font_size(font: &str) -> Option<f64> {
    font.split(',').nth(1).and_then(number).filter(|s| *s > 0.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Link {
    #[default]
    Simple,
    Master,
    Slave,
    Terminal,
    Junction,
    Report,
    /// A view of a device in a cabinet.
    View,
}

#[derive(Debug, Default)]
pub(crate) struct Terminal {
    pub uuid: String,
    pub id: String,
    pub name: String,
    pub at: (f64, f64),
    /// Quarter turns clockwise from upwards.
    pub direction: usize,
    pub potential: String,
    /// It is named by this label of the group of its master.
    pub label: Option<usize>,
}

/// The names of the connection points of each group of contacts or channel of a master.
#[derive(Clone, Debug, Default)]
pub(crate) struct Groups {
    pub plc: bool,
    pub names: Vec<Vec<String>>,
}

#[derive(Debug, Default)]
pub(crate) struct Definition<'a> {
    pub path: String,
    pub name: String,
    pub uuid: String,
    pub link: Link,
    pub kind: BTreeMap<String, String>,
    pub infos: Infos,
    pub terminals: Vec<Terminal>,
    pub drawing: Vec<&'a Node>,
    pub hotspot: (f64, f64),
    pub groups: Option<Groups>,
    pub fluid: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Text {
    /// `UserText`, `ElementInfo` or `CompositeText`.
    pub from: String,
    pub info: String,
    pub text: String,
    pub composite: String,
    pub at: (f64, f64),
    pub size: f64,
    pub angle: f64,
    pub align: String,
    /// Not positive: as wide as the text.
    pub width: f64,
    pub color: String,
    pub turns_around_middle: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Element<'a> {
    pub uuid: String,
    /// Unique in the project.
    pub key: String,
    pub kind: String,
    pub page: usize,
    pub at: (f64, f64),
    /// Quarter turns clockwise.
    pub turn: usize,
    pub infos: Infos,
    pub texts: Vec<Text>,
    /// The uuids of linked elements with the number of the group.
    pub links: Vec<(String, Option<usize>)>,
    pub terminals: Vec<&'a Node>,
    /// Names of connection points by the uuid of the point.
    pub names: HashMap<String, String>,
    pub groups: Option<Groups>,
    /// The uuid of the contact it shows once more.
    pub shows: String,
    pub definition: Option<Rc<Definition<'a>>>,
}

impl Element<'_> {
    pub fn info(&self, name: &str) -> &str {
        self.infos.get(name).map_or("", |v| v.trim())
    }

    /// The information of the element, else that of its definition.
    pub fn any_info(&self, name: &str) -> &str {
        let own = self.info(name);
        if own.is_empty() { self.definition.as_ref().and_then(|d| d.infos.get(name)).map_or("", |v| v.trim()) } else { own }
    }

    pub fn part_reference(&self) -> &str {
        self.any_info("manufacturer_reference")
    }

    pub fn link(&self) -> Link {
        self.definition.as_ref().map_or(Link::Simple, |d| d.link)
    }

    pub fn is(&self, link: Link) -> bool {
        self.definition.is_some() && self.link() == link
    }

    pub fn points(&self) -> usize {
        self.definition.as_ref().map_or(self.terminals.len(), |d| d.terminals.len())
    }

    /// The connection point a conductor names: by its uuid, in old files by its number in the element.
    pub fn point(&self, name: &str) -> Option<usize> {
        let Some(d) = &self.definition else {
            return self.terminals.iter().position(|t| t.attr("id") == Some(name) || t.attr("uuid") == Some(name));
        };
        let known = |t: &str| !name.is_empty() && t == name;
        if let Some(i) = d.terminals.iter().position(|t| known(&t.uuid)) {
            return Some(i);
        }
        if self.terminals.iter().any(|t| t.attr("id") == Some(name)) {
            return self.numbered_points(d).get(name).copied();
        }
        d.terminals.iter().position(|t| known(&t.id))
    }

    /// The connection points of the definition by their numbers in the element. The element has their places as they
    /// were when it was saved: points moved since are found where all moved alike or only one can be meant.
    fn numbered_points(&self, d: &Definition) -> HashMap<String, usize> {
        type Place = (f64, f64);
        let same = |a: Place, b: Place| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        let now: Vec<(Place, usize)> = d.terminals.iter().map(|t| ((t.at.0 + DOCK[t.direction].0, t.at.1 + DOCK[t.direction].1), t.direction)).collect();
        let mut out = HashMap::new();
        let mut taken = vec![false; now.len()];
        let mut open: Vec<(&str, Place, usize)> = Vec::new();
        for t in &self.terminals {
            let (id, at, direction) = (t.text("id"), t.at(), direction(t.text("orientation")));
            match (0..now.len()).find(|&i| !taken[i] && now[i].1 == direction && same(now[i].0, at)) {
                Some(i) => {
                    taken[i] = true;
                    out.insert(id.to_owned(), i);
                }
                None => open.push((id, at, direction)),
            }
        }
        if open.is_empty() {
            return out;
        }
        let near: Vec<Vec<usize>> = open.iter().map(|(_, at, direction)| {
            (0..now.len()).filter(|&i| !taken[i] && now[i].1 == *direction && (now[i].0 .0 - at.0).abs() <= REACH && (now[i].0 .1 - at.1).abs() <= REACH).collect()
        }).collect();
        let mut shifts: Vec<Place> = Vec::new();
        for (o, near) in open.iter().zip(&near) {
            for &i in near {
                let shift = (now[i].0 .0 - o.1 .0, now[i].0 .1 - o.1 .1);
                if !shifts.iter().any(|&s| same(s, shift)) {
                    shifts.push(shift);
                }
            }
        }
        let alike: Vec<Vec<usize>> = shifts.iter().filter_map(|s| {
            let mut used = Vec::new();
            for (o, near) in open.iter().zip(&near) {
                let i = near.iter().copied().find(|i| !used.contains(i) && same(now[*i].0, (o.1 .0 + s.0, o.1 .1 + s.1)))?;
                used.push(i);
            }
            Some(used)
        }).collect();
        if let [one] = &alike[..] {
            out.extend(open.iter().zip(one).map(|(o, &i)| (o.0.to_owned(), i)));
            return out;
        }
        for (k, o) in open.iter().enumerate() {
            // Points at one place belong together.
            let group: Vec<usize> = (0..open.len()).filter(|&j| open[j].2 == o.2 && same(open[j].1, o.1)).collect();
            if near[k].is_empty() || group[0] != k || near[k].len() != group.len() {
                continue;
            }
            let claimed = |i: usize| (0..open.len()).filter(|&j| near[j].contains(&i)).collect::<Vec<_>>();
            if near[k].iter().all(|&i| same(now[i].0, now[near[k][0]].0) && claimed(i) == group) {
                out.extend(group.iter().zip(&near[k]).map(|(&j, &i)| (open[j].0.to_owned(), i)));
            }
        }
        out
    }
}

#[derive(Debug)]
pub(crate) struct Conductor<'a> {
    pub key: String,
    pub node: &'a Node,
    /// The element and the name of its connection point.
    pub ends: [(Option<usize>, &'a str); 2],
    /// Why an end is open although the file names one.
    pub problem: Option<&'static str>,
}

pub(crate) struct Folio<'a> {
    pub node: &'a Node,
    pub elements: Vec<usize>,
    pub conductors: Vec<Conductor<'a>>,
}

pub(crate) struct Strip {
    pub name: String,
    pub location: String,
    pub installation: String,
    /// The uuids of the levels of each terminal.
    pub terminals: Vec<Vec<String>>,
    pub bridges: Vec<Vec<String>>,
}

pub(crate) struct File<'a> {
    pub root: &'a Node,
    pub elements: Vec<Element<'a>>,
    pub by_uuid: HashMap<String, usize>,
    /// Elements whose uuid another one has, and elements without one.
    pub doubled: Vec<usize>,
    pub folios: Vec<Folio<'a>>,
    pub strips: Vec<Strip>,
}

fn direction(text: &str) -> usize {
    match text.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('e' | '1') => 1,
        Some('s' | '2') => 2,
        Some('w' | '3') => 3,
        _ => 0,
    }
}

fn informations(node: &Node) -> Infos {
    below(node, &["elementInformations", "elementInformation"]).into_iter().map(|i| (i.text("name").to_owned(), i.text.clone())).collect()
}

/// The names in the language of the program, else the English ones.
pub(crate) fn translated<'a>(nodes: &[&'a Node]) -> Option<&'a str> {
    let lang = openecraft_i18n::lang().code();
    [lang, "en"].iter().find_map(|l| nodes.iter().find(|n| n.attr("lang") == Some(l))).or(nodes.first()).map(|n| n.text.as_str()).filter(|n| !n.trim().is_empty())
}

fn groups(node: &Node) -> Option<Groups> {
    let find = |name| node.child(name).or_else(|| node.child("kindInformations")?.child(name));
    if let Some(contacts) = find("slaveContactGroups") {
        return Some(Groups { plc: false, names: contacts.children("group").map(|g| g.children("label").map(|l| l.text.clone()).collect()).collect() });
    }
    let channels = below(find("plcMasterData")?, &["plcIOs", "plcIO"]);
    let names = channels.into_iter().map(|io| {
        let own: Vec<String> = io.children("terminal").map(|t| t.text.clone()).collect();
        let count = (io.number_or("terminalCount", 1.0) as usize).clamp(1, 4);
        if own.is_empty() { (1..=count).map(|i| format!("T{i}")).collect() } else { own }
    });
    Some(Groups { plc: true, names: names.collect() })
}

pub(crate) fn definition<'a>(path: &str, node: &'a Node) -> Definition<'a> {
    let file = path.rsplit('/').next().unwrap_or(path);
    let parts = || node.child("description").into_iter().flat_map(|d| &d.children);
    let terminal = |t: &Node| Terminal {
        uuid: t.text("uuid").into(),
        id: t.text("id").into(),
        name: t.text("name").into(),
        at: t.at(),
        direction: direction(t.text("orientation")),
        potential: t.text("potential").into(),
        label: (t.text("use_master_label") == "true").then(|| t.number("master_label_index").max(0.0) as usize),
    };
    Definition {
        path: path.into(),
        name: translated(&below(node, &["names", "name"])).unwrap_or(file.strip_suffix(".elmt").unwrap_or(file)).trim().into(),
        uuid: node.child("uuid").map_or("", |u| u.text("uuid")).into(),
        link: match node.text("link_type") {
            "master" => Link::Master,
            "slave" => Link::Slave,
            "terminal" => Link::Terminal,
            "junction" => Link::Junction,
            "next_report" | "previous_report" => Link::Report,
            "thumbnail" => Link::View,
            _ => Link::Simple,
        },
        kind: below(node, &["kindInformations", "kindInformation"]).into_iter().map(|k| (k.text("name").to_owned(), k.text.trim().to_owned())).collect(),
        infos: informations(node),
        terminals: parts().filter(|p| p.name == "terminal").map(terminal).collect(),
        drawing: parts().filter(|p| p.name != "terminal").collect(),
        hotspot: (node.number("hotspot_x"), node.number("hotspot_y")),
        groups: groups(node),
        fluid: node.child("fluid").is_some(),
    }
}

fn definitions<'a>(node: &'a Node, path: &str, out: &mut HashMap<String, Rc<Definition<'a>>>) {
    let inner = |name: &str| if path.is_empty() { name.to_owned() } else { format!("{path}/{name}") };
    for category in node.children("category") {
        definitions(category, &inner(category.text("name")), out);
    }
    for e in node.children("element") {
        if let Some(d) = e.child("definition") {
            let path = inner(e.text("name"));
            let d = definition(&path, d);
            out.insert(path, Rc::new(d));
        }
    }
}

pub(crate) fn text(t: &Node, group: Option<&Node>) -> Text {
    let (x, y) = t.at();
    let (dx, dy) = group.map_or((0.0, 0.0), Attributes::at);
    Text {
        from: t.text("text_from").into(),
        info: t.content("info_name").into(),
        text: t.content("text").into(),
        composite: t.content("composite_text").into(),
        at: (x + dx, y + dy),
        size: font_size(t.text("font")).unwrap_or(9.0),
        angle: group.unwrap_or(t).number("rotation"),
        align: if group.is_some() { "AlignLeft" } else { t.text("Halignment") }.into(),
        width: t.number_or("text_width", -1.0),
        color: t.text("color").into(),
        turns_around_middle: t.text("rotation_point_center") == "true",
    }
}

fn element<'a>(node: &'a Node, page: usize, key: String, known: &HashMap<String, Rc<Definition<'a>>>) -> Element<'a> {
    let kind = node.text("type");
    let definition = kind.strip_prefix("embed://").and_then(|path| known.get(path)).cloned();
    let mut texts: Vec<Text> = below(node, &["dynamic_texts", "dynamic_elmt_text"]).into_iter().map(|t| text(t, None)).collect();
    for group in below(node, &["texts_groups", "texts_group"]) {
        texts.extend(below(group, &["texts", "dynamic_elmt_text"]).into_iter().chain(group.children("dynamic_elmt_text")).map(|t| text(t, Some(group))));
    }
    let link = |l: &Node| (l.attr("uuid").filter(|u| !u.is_empty()).unwrap_or(&l.text).trim().to_owned(), l.attr("group_index").and_then(|g| g.trim().parse().ok()));
    Element {
        uuid: node.text("uuid").into(),
        key,
        kind: kind.into(),
        page,
        at: node.at(),
        turn: node.number("orientation").rem_euclid(4.0) as usize,
        infos: informations(node),
        texts,
        links: below(node, &["links_uuids", "link_uuid"]).into_iter().map(link).collect(),
        terminals: below(node, &["terminals", "terminal"]),
        names: below(node, &["terminalLabels", "terminalLabel"]).into_iter().map(|l| (l.text("terminal").trim().to_owned(), l.text("name").to_owned())).collect(),
        groups: groups(node).or_else(|| definition.as_ref().and_then(|d| d.groups.clone())),
        shows: node.text("pairOf").trim().into(),
        definition,
    }
}

impl<'a> File<'a> {
    pub fn read(root: &'a Node) -> Result<File<'a>, String> {
        if root.name != "project" {
            return Err(tr_fmt!("no QElectroTech project: its root element is <{}>", root.name));
        }
        let mut known = HashMap::new();
        if let Some(collection) = root.child("collection") {
            definitions(collection, "", &mut known);
        }
        let mut out = File { root, elements: Vec::new(), by_uuid: HashMap::new(), doubled: Vec::new(), folios: Vec::new(), strips: Vec::new() };
        for (page, node) in root.children("diagram").enumerate() {
            let first = out.elements.len();
            for (i, e) in below(node, &["elements", "element"]).into_iter().enumerate() {
                let uuid = e.text("uuid");
                let mut key = uuid.to_owned();
                if uuid.is_empty() || out.by_uuid.contains_key(uuid) {
                    key = format!("{uuid}#{page}-{i}");
                    out.doubled.push(out.elements.len());
                } else {
                    out.by_uuid.insert(key.clone(), out.elements.len());
                }
                out.elements.push(element(e, page, key, &known));
            }
            out.folios.push(Folio { node, elements: (first..out.elements.len()).collect(), conductors: Vec::new() });
        }
        let mut keys = std::collections::HashSet::new();
        for page in 0..out.folios.len() {
            let conductors = out.conductors(page, &mut keys);
            out.folios[page].conductors = conductors;
        }
        out.strips = below(root, &["terminal_strips", "terminal_strip"]).into_iter().map(strip).collect();
        Ok(out)
    }

    /// The conductors of a folio. The program looks for their ends on that folio only; old files name just the number
    /// of the connection point there.
    fn conductors(&self, page: usize, keys: &mut std::collections::HashSet<String>) -> Vec<Conductor<'a>> {
        let folio = &self.folios[page];
        let mut here: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut numbers: HashMap<&str, Vec<usize>> = HashMap::new();
        for &i in &folio.elements {
            let e = &self.elements[i];
            if !e.uuid.is_empty() {
                here.entry(&e.uuid).or_default().push(i);
            }
            for t in e.terminals.iter().filter_map(|t| t.attr("id")).filter(|t| !t.is_empty()) {
                numbers.entry(t).or_default().push(i);
            }
        }
        below(folio.node, &["conductors", "conductor"]).into_iter().enumerate().map(|(i, node)| {
            let mut problem = None;
            let mut end = |element: &str, terminal: &str| {
                let point = node.attr(terminal).unwrap_or_default();
                let (found, doubled, gone) = match node.attr(element) {
                    Some(uuid) if self.by_uuid.contains_key(uuid) => (here.get(uuid), "conductor to an element whose uuid several have: not joined", "conductor to an element of another page: not joined, as in QElectroTech"),
                    Some(uuid) => (here.get(uuid), "", "conductor to an element that is not there"),
                    None => (numbers.get(point), "conductor to a connection point whose number several have: not joined", "conductor to a connection point that is not there"),
                };
                match found.map_or(&[][..], |f| f) {
                    [one] => (Some(*one), point),
                    several => {
                        problem = Some(if several.is_empty() { gone } else { doubled });
                        (None, point)
                    }
                }
            };
            let ends = [end("element1", "terminal1"), end("element2", "terminal2")];
            let uuid = node.text("uuid");
            let key = if uuid.is_empty() || !keys.insert(uuid.into()) { format!("conductor-{page}-{i}") } else { uuid.into() };
            Conductor { key, node, ends, problem }
        }).collect()
    }

    pub fn linked(&self, uuid: &str) -> Option<usize> {
        self.by_uuid.get(uuid).copied()
    }

    /// The master of a slave with the names of the group it is linked to.
    pub fn group(&self, slave: usize, master: usize) -> Option<&[String]> {
        let (s, m) = (&self.elements[slave], &self.elements[master]);
        let number = |of: &Element, to: &str| of.links.iter().find(|l| l.0 == to).and_then(|l| l.1);
        let i = number(s, &m.uuid).or_else(|| number(m, &s.uuid))?;
        m.groups.as_ref()?.names.get(i).map(|g| &g[..])
    }
}

fn strip(node: &Node) -> Strip {
    let data = node.child("terminal_strip_data");
    let info = |name: &str| data.and_then(|d| below(d, &["informations", "information"]).into_iter().find(|i| i.attr("name") == Some(name))).map_or("", |i| i.text.trim()).to_owned();
    let ends = |n: &Node| n.children.iter().map(|t| ["uuid", "element_uuid"].iter().find_map(|k| t.attr(k)).unwrap_or(&t.text).to_owned()).collect::<Vec<_>>();
    Strip {
        name: info("name"),
        location: info("location"),
        installation: info("installation"),
        terminals: below(node, &["layout", "physical_terminal"]).into_iter().map(|t| t.children("real_terminal").map(|r| r.text("element_uuid").to_owned()).collect()).collect(),
        bridges: below(node, &["layout", "bridge"]).into_iter().map(ends).collect(),
    }
}
