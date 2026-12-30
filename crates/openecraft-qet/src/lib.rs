//! Projects of QElectroTech: a folio holds elements, each drawn by the definition its project has of it, and
//! conductors between their connection points. What is joined follows from the conductors, the linked folio reports,
//! terminals and junctions; the lines are only their drawing.

mod cable_type;
mod container;
mod devices;
mod element;
mod file;
mod names;
mod panel;
mod plc;
mod records;
mod sheet;
mod symbols;
mod title_block;
mod wires;

pub use element::read_elements;
use openecraft_i18n::tr;
use file::{Attributes, File, Link};
use openecraft_import::model::{Definition, Loss, LossKind, Source};
use openecraft_import::union::Union;
use std::collections::{BTreeMap, HashMap, HashSet};

/// How many places a report names.
const PLACES: usize = 30;

/// A conductor in its cable: the tag of that, the name of the core and its colour.
type Core = (String, String, String);

/// The connection points a conductor ends at, where both are known.
type Ends = Option<[(usize, usize); 2]>;

struct Reader<'a> {
    file: &'a File<'a>,
    out: Source,
    report: Vec<(LossKind, &'static str, Vec<String>)>,
    /// Connection points by the number of their element.
    nets: Union<(usize, usize)>,
    /// Both ends of each conductor, by the folio.
    ends: Vec<Vec<Ends>>,
    /// Elements a conductor ends at, and the nets of these ends.
    wired: HashSet<usize>,
    wired_nets: HashSet<usize>,
    /// The names conductors keep of the connection points they end at.
    named_by_wire: HashMap<(usize, usize), &'a str>,
    folio_names: Vec<String>,
    /// By the number of the element.
    tags: Vec<String>,
    labels: Vec<String>,
    /// The element that is the main function of a device.
    main: HashMap<String, usize>,
    /// The PLC card of an element that is a channel of it.
    cards: HashMap<usize, String>,
    /// The first element that shows an address of a card.
    channels: HashMap<(String, String), usize>,
    /// The keys of the definitions by what they show.
    symbols: HashMap<String, String>,
    cores: HashMap<&'a str, Core>,
    /// The height of the title blocks by the name of their template; `None`: there is no such template.
    forms: HashMap<String, Option<f64>>,
    title_blocks: Vec<serde_json::Value>,
    /// The report blocks by the first table of a chain.
    tables: HashMap<String, String>,
}

impl<'a> Reader<'a> {
    fn new(file: &'a File<'a>) -> Reader<'a> {
        let count = file.elements.len();
        Reader {
            file,
            out: Source::default(),
            report: Vec::new(),
            nets: Union::default(),
            ends: Vec::new(),
            wired: HashSet::new(),
            wired_nets: HashSet::new(),
            named_by_wire: HashMap::new(),
            folio_names: Vec::new(),
            tags: vec![String::new(); count],
            labels: vec![String::new(); count],
            main: HashMap::new(),
            cards: HashMap::new(),
            channels: HashMap::new(),
            symbols: HashMap::new(),
            cores: HashMap::new(),
            forms: HashMap::new(),
            title_blocks: Vec::new(),
            tables: HashMap::new(),
        }
    }

    fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        match self.report.iter_mut().find(|r| r.1 == text) {
            Some(r) => r.2.push(place),
            None => self.report.push((kind, text, vec![place])),
        }
    }

    /// Reports something of an element.
    fn at(&mut self, kind: LossKind, text: &'static str, element: usize) {
        let e = &self.file.elements[element];
        let name = [self.tags[element].as_str(), e.info("label"), e.definition.as_ref().map_or("", |d| &d.name)].into_iter().find(|n| !n.is_empty()).unwrap_or("?");
        let place = format!("{} {}", self.folio_names[e.page], name.split_whitespace().collect::<Vec<_>>().join(" "));
        self.find(kind, text, place);
    }

    fn definition(&mut self, mut d: Definition) -> String {
        let shown = serde_json::to_string(&d).unwrap_or_default();
        if let Some(key) = self.symbols.get(&shown) {
            return key.clone();
        }
        let name: String = d.name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(40).collect();
        let key = format!("qet_{name}_{}", self.symbols.len() + 1);
        d.key.clone_from(&key);
        self.symbols.insert(shown, key.clone());
        self.out.definitions.insert(key.clone(), d);
        key
    }

    /// The names of the folios: their own ones, else their numbers.
    fn name_folios(&mut self) {
        for (i, folio) in self.file.folios.iter().enumerate() {
            let own = folio.node.text("folio").trim();
            let mut name = if own.is_empty() || own.contains('%') { (i + 1).to_string() } else { own.to_owned() };
            while self.folio_names.contains(&name) {
                name.push('\'');
            }
            self.folio_names.push(name);
        }
    }

    fn join(&mut self) {
        let file = self.file;
        for (page, folio) in file.folios.iter().enumerate() {
            let mut ends = Vec::new();
            for c in &folio.conductors {
                let [a, b] = c.ends.map(|(element, point)| element.and_then(|e| Some((e, file.elements[e].point(point)?))));
                let both = a.zip(b).map(|(a, b)| [a, b]);
                match both {
                    Some([a, b]) => {
                        self.nets.join(a, b);
                        for (node, key) in [(a, "terminalname1"), (b, "terminalname2")] {
                            self.wired.insert(node.0);
                            if let Some(name) = c.node.attr(key) {
                                self.named_by_wire.entry(node).or_insert(name);
                            }
                        }
                    }
                    None => self.find(LossKind::Missing, c.problem.unwrap_or("conductor to a connection point its element does not have: not joined"), format!("{} {}", self.folio_names[page], c.node.text("num"))),
                }
                ends.push(both);
            }
            self.ends.push(ends);
        }
        for (i, e) in file.elements.iter().enumerate() {
            for (a, b) in inner_joints(e) {
                self.nets.join((i, a), (i, b));
            }
            if e.is(Link::Report) {
                for other in e.links.iter().filter_map(|l| file.linked(&l.0)).filter(|&o| file.elements[o].is(Link::Report)) {
                    for (a, b) in (0..e.points()).flat_map(|a| (0..file.elements[other].points()).map(move |b| (a, b))) {
                        self.nets.join((i, a), (other, b));
                    }
                }
            }
        }
        for [a, b] in self.ends.concat().into_iter().flatten() {
            for node in [a, b] {
                let net = self.nets.root(node);
                self.wired_nets.insert(net);
            }
        }
    }

    fn finish(mut self) -> Source {
        for (kind, text, places) in std::mem::take(&mut self.report) {
            let mut shown: Vec<String> = Vec::new();
            for p in &places {
                if shown.len() < PLACES && !shown.contains(p) {
                    shown.push(p.clone());
                }
            }
            self.out.losses.push(Loss { kind, text: text.into(), count: places.len(), place: shown.join(", ") });
        }
        self.out
    }
}

/// The connection points joined in an element: all of a junction or a terminal, of an isolating terminal those of one
/// potential.
fn inner_joints(e: &file::Element) -> Vec<(usize, usize)> {
    let Some(d) = &e.definition else { return Vec::new() };
    let isolating = || {
        let own = [e.info("potential_isolating"), d.infos.get("potential_isolating").map_or("", |v| v.trim())];
        own.into_iter().find(|v| !v.is_empty()).is_some_and(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes" | "on" | "ja"))
    };
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    match d.link {
        Link::Terminal if isolating() => {
            for (i, t) in d.terminals.iter().enumerate().filter(|(_, t)| !t.potential.is_empty()) {
                groups.entry(&t.potential).or_default().push(i);
            }
        }
        Link::Junction | Link::Terminal => {
            groups.insert("", (0..d.terminals.len()).collect());
        }
        _ => {}
    }
    groups.values().flat_map(|g| g.iter().skip(1).map(|&i| (g[0], i))).collect()
}

/// Reads a project (`.qet`, `.qetz`) or an element (`.elmt`).
pub fn read(bytes: &[u8], name: &str) -> Result<Source, String> {
    let root = container::document(bytes)?;
    if root.name == "definition" {
        return Ok(element::of(&[(String::new(), root)], name));
    }
    let file = File::read(&root)?;
    if file.folios.is_empty() {
        return Err(tr("the project holds no folio").into());
    }
    let mut r = Reader::new(&file);
    r.name_folios();
    r.join();
    r.assign_tags();
    r.cables();
    for page in 0..file.folios.len() {
        r.folio(page);
    }
    r.strips();
    r.devices();
    r.enclosure();
    r.project(name);
    for &i in &file.doubled {
        let text = if file.elements[i].uuid.is_empty() { "element without a uuid: nothing can refer to it" } else { "element whose uuid another one has: what names it means the first one" };
        r.at(LossKind::Ambiguous, text, i);
    }
    Ok(r.finish())
}
