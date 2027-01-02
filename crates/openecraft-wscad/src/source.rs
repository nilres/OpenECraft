//! A WSCAD project as the common content of an import.

use openecraft_import::union::Union;
use crate::graphics::{self, Height, Role, Shape, Side};
use crate::project::{pin_names, Duty, Function, Node, Page, Project};
use openecraft_core::symbols::{Anchor, ContactKind, FieldKind, PinKind, PlcChannelDef};
use openecraft_import::model::{self, Definition, Graphic, Placement, Point, Source, Text, Values};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod data;
mod drawing;
mod panel;
mod routes;

const SCOPE: &str = "function.connection_scope";
const SHOW_REFERENCES: &str = "function.xref_display";
/// Height of the capitals to the size of a text where the font is not said: that of Roboto Mono.
pub(crate) const USUAL_CAPITALS: f64 = 0.933 * 1456.0 / 2048.0;
/// An interruption without a graphic: a point the source shows at several symbols.
const SAME_POINT: &str = "wscad_same_point";

/// The content of `p`; `name` where the project has none.
pub fn source(p: Project, name: &str) -> Source {
    let mut w = Writer::new(p);
    w.pages();
    w.functions();
    w.same_points();
    w.wires();
    w.arrow_scopes();
    w.records(name);
    w.enclosures();
    w.report_pages();
    w.losses();
    w.text_heights();
    w.drawings();
    w.out
}

/// To hundredths of a millimetre.
pub(crate) fn r2(v: f64) -> f64 {
    format!("{v:.2}").parse::<f64>().unwrap_or(v) + 0.0
}

pub(crate) fn at(p: Point) -> Point {
    (r2(p.0), r2(p.1))
}

pub(crate) fn arc(center: Point, radius: f64, from: f64, to: f64) -> Vec<Point> {
    let span = match (to - from).rem_euclid(360.0) {
        0.0 => 360.0,
        s => s,
    };
    let n = ((span / 10.0) as usize + 1).max(2);
    (0..=n).map(|i| {
        let (sin, cos) = (from + span * i as f64 / n as f64).to_radians().sin_cos();
        (center.0 + radius * cos, center.1 - radius * sin)
    }).collect()
}

/// The point on the baseline of a text, by what the exported PDF shows; the lower edge is that of letters like `g`.
fn baseline(t: &graphics::Text) -> Point {
    let below = match t.height {
        Height::Top => 1.06,
        Height::Middle => 0.43,
        Height::Bottom => -0.25,
        Height::Baseline => 0.0,
    } * t.size;
    let (sin, cos) = t.angle.to_radians().sin_cos();
    (t.at.0 + below * sin, t.at.1 + below * cos)
}

fn anchor(side: Side) -> Anchor {
    match side {
        Side::Left => Anchor::Left,
        Side::Middle => Anchor::Center,
        Side::Right => Anchor::Right,
    }
}

fn width(w: Option<f64>) -> f64 {
    r2(w.unwrap_or(0.25))
}

/// A name for an image by its content.
fn image_name(data: &str, extension: &str) -> String {
    let hash = data.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("wscad_{hash:016x}.{extension}")
}

pub(crate) fn graphic(s: &Shape) -> Graphic {
    let path = |points: &[Point], closed, filled, dashed, w| Graphic::Path { points: points.iter().map(|&p| at(p)).collect(), closed, filled, dashed, width: width(w), color: None };
    match s {
        Shape::Line { a, b, dashed, width } => path(&[*a, *b], false, false, *dashed, *width),
        Shape::Path { points, closed, filled, dashed, width } => path(points, *closed, *filled, *dashed, *width),
        Shape::Arc { center, radius, from, to } => path(&arc(*center, *radius, *from, *to), false, false, false, None),
        Shape::Circle { center, radius, filled } => Graphic::Circle { center: at(*center), radius: r2(*radius), filled: *filled, color: None },
        Shape::Text(t) => Graphic::Text { at: at(baseline(t)), text: t.text.clone(), size: r2(t.size), angle: r2(t.angle), anchor: Some(anchor(t.side)), color: None },
        Shape::Image { a, b, data, extension } => {
            let (a, b) = (at(*a), at(*b));
            Graphic::Image { name: image_name(data, extension), data: data.clone(), corners: [a, (b.0, a.1), b, (a.0, b.1)] }
        }
    }
}

pub(crate) fn field(kind: FieldKind, t: &graphics::Text) -> Graphic {
    Graphic::Field { kind, at: at(baseline(t)), size: r2(t.size), angle: r2(t.angle), anchor: Some(anchor(t.side)) }
}

fn label(p: Point, size: f64) -> Graphic {
    Graphic::Field { kind: FieldKind::Label, at: at(p), size, angle: 0.0, anchor: Some(Anchor::Left) }
}

struct Writer {
    p: Project,
    out: Source,
    /// Page of the source by its number.
    page_at: HashMap<i64, usize>,
    /// The key of a definition by its content.
    known: HashMap<String, String>,
    /// Page and place of each connection point in their order.
    points: BTreeMap<Node, (usize, Point)>,
    names: HashMap<usize, String>,
    given: HashMap<String, usize>,
    /// Connections no wire draws, with the name of their net.
    undrawn: Vec<(i64, String)>,
    /// Connections whose way lies on wires of another one.
    shared: HashMap<i64, i64>,
    /// Those no wire is drawn for, as others join their points already.
    joined: BTreeSet<i64>,
    connected: HashSet<Node>,
}

/// The function of a symbol, with the point or channels of a PLC.
struct Kind {
    function: model::Function,
    channel: Option<Channel>,
}

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Point,
    /// A channel of several points.
    Points,
}

impl Kind {
    fn of(f: &Function, connected: bool) -> Kind {
        use model::Function as F;
        let plain = |function| Kind { function, channel: None };
        let device = matches!(f.duty, Duty::Terminal | Duty::Reference) || !f.tag.is_empty();
        // A symbol without a tag is a graphic, except where a connection ends at it.
        if !device && !connected {
            return plain(F::Graphic);
        }
        if let Some((male, _)) = f.plug {
            return plain(F::Plug(if male { PinKind::Male } else { PinKind::Female }));
        }
        match f.duty {
            Duty::Main | Duty::PlcCard | Duty::Connector | Duty::Shield => plain(F::Main),
            Duty::PlcChannel if f.plc_point.is_some() && !f.pins.is_empty() && !f.plc_address.is_empty() => {
                Kind { function: F::Plc, channel: Some(if f.pins.len() == 1 { Channel::Point } else { Channel::Points }) }
            }
            Duty::Auxiliary | Duty::PlcChannel => plain(f.contact.map_or(F::Auxiliary, |c| F::Contact(match c {
                crate::project::Contact::Make => ContactKind::No,
                crate::project::Contact::Break => ContactKind::Nc,
                crate::project::Contact::Changeover => ContactKind::Changeover,
            }))),
            Duty::Terminal => plain(F::Terminal),
            Duty::Reference => plain(F::Interruption),
            _ => plain(F::Graphic),
        }
    }
}

impl Writer {
    fn new(p: Project) -> Writer {
        Writer {
            out: Source::default(),
            page_at: p.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect(),
            known: HashMap::new(),
            points: BTreeMap::new(),
            names: HashMap::new(),
            given: HashMap::new(),
            undrawn: Vec::new(),
            shared: HashMap::new(),
            joined: BTreeSet::new(),
            connected: p.connections.iter().flat_map(|c| [c.a, c.b]).collect(),
            p,
        }
    }

    /// The name of a net at its interruptions: that of its line where no other net has it, else with a number.
    fn net_name(&mut self, node: Node, wanted: &str) -> String {
        let net = self.p.nets.root(node);
        if let Some(name) = self.names.get(&net) {
            return name.clone();
        }
        let wanted = if wanted.is_empty() { format!("WSCAD-N{}", self.names.len() + 1) } else { wanted.to_owned() };
        let name = if self.given.contains_key(&wanted) { (2..).map(|k| format!("{wanted}#{k}")).find(|n| !self.given.contains_key(n)).unwrap() } else { wanted };
        self.given.insert(name.clone(), net);
        self.names.insert(net, name.clone());
        name
    }

    fn pages(&mut self) {
        let mut names = HashSet::new();
        for q in &self.p.pages {
            let mut name = if q.number.is_empty() { "1".to_owned() } else { q.number.clone() };
            while !names.insert((q.function.clone(), q.location.clone(), name.clone())) {
                name.push('\'');
            }
            let mut block = BTreeMap::from([("wscad.file".to_owned(), q.file.clone())]);
            block.extend(q.fields.iter().filter(|(k, v)| !k.is_empty() && !v.is_empty()).map(|(k, v)| (format!("wscad.{k}"), v.clone())));
            for r in &q.revisions {
                for (k, v) in [("name", &r.name), ("text", &r.text), ("date", &r.date), ("by", &r.by)] {
                    if !v.is_empty() {
                        block.insert(format!("revision.{}.{k}", r.number), v.clone());
                    }
                }
            }
            let mut page = model::Page { name, title: q.title.clone(), kind: "Schematic".into(), function: q.function.clone(), location: q.location.clone(), title_block: block, ..Default::default() };
            let frame = frame(q);
            page.frame = frame["name"].as_str().unwrap_or("").into();
            if self.out.forms.is_null() {
                self.out.forms = json!({ "frames": [] });
            }
            if let Some(frames) = self.out.forms["frames"].as_array_mut().filter(|f| f.iter().all(|f| f["name"] != frame["name"])) {
                frames.push(frame);
            }
            q.frame.iter().chain(&q.shapes).for_each(|s| draw(&mut page, s));
            self.out.pages.push(page);
        }
    }

    /// The size of a text is the height of its capitals.
    fn text_heights(&mut self) {
        let scale = self.p.capitals.unwrap_or(USUAL_CAPITALS);
        let sizes = self.out.definitions.values_mut().flat_map(|d| &mut d.graphics).filter_map(|g| match g {
            Graphic::Text { size, .. } | Graphic::Field { size, .. } => Some(size),
            _ => None,
        });
        for size in sizes.chain(self.out.pages.iter_mut().flat_map(|p| &mut p.texts).map(|t| &mut t.size)) {
            *size = r2(*size * scale).max(0.1);
        }
    }

    /// The linked drawings, whose texts are heights of capitals already.
    fn drawings(&mut self) {
        for (page, q) in self.out.pages.iter_mut().zip(&self.p.pages) {
            for d in &q.drawings {
                self.out.losses.extend(drawing::draw(page, d));
            }
        }
    }

    fn functions(&mut self) {
        let mut ids: Vec<i64> = self.p.functions.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        for id in ids {
            let f = self.p.functions.get(id).unwrap().clone();
            let Some(&page) = self.page_at.get(&f.page) else { continue };
            // The cores of cables are data of the wires; symbols of the panel and plain graphics stay graphics.
            if matches!(f.duty, Duty::CableCore | Duty::Graphic | Duty::Panel) {
                for s in f.shapes.iter().chain(&f.texts).filter(|s| !is_role(s, &Role::CrossReference)) {
                    draw(&mut self.out.pages[page], &graphics::moved(s.clone(), f.at.0, f.at.1));
                }
                continue;
            }
            let placement = self.placement(&f);
            for (i, p) in f.pins.iter().enumerate() {
                self.points.insert((id, i), (page, at((f.at.0 + p.at.0, f.at.1 + p.at.1))));
            }
            self.out.pages[page].placements.push(placement);
        }
    }

    fn placement(&mut self, f: &Function) -> Placement {
        let connected = (0..f.pins.len()).any(|i| self.connected.contains(&(f.id, i)));
        let kind = Kind::of(f, connected);
        let mut q = Placement { id: format!("F{}", f.id), at: at(f.at), movable: !connected, ..Default::default() };
        if f.duty == Duty::Reference {
            q.label = self.net_name((f.id, 0), &f.wire_name);
        }
        // The text of an arrow that is the name of its net is the label, else the program shows the name twice.
        let mut names = f.texts.iter().filter_map(|s| match s {
            Shape::Text(t) if f.duty == Duty::Reference && t.role == Role::Field("Leitungsname".into()) => Some(t),
            _ => None,
        });
        let name = names.next().filter(|t| names.next().is_none() && t.text.trim() == q.label);
        let mut graphics: Vec<Graphic> = f.shapes.iter().map(graphic).collect();
        for s in f.texts.iter().filter(|s| !is_role(s, &Role::CrossReference)) {
            graphics.push(match s {
                Shape::Text(t) if name.is_some_and(|n| std::ptr::eq(n, t)) => field(FieldKind::Label, t),
                Shape::Text(t) if t.role == Role::Tag => field(FieldKind::Tag, t),
                Shape::Text(t) if t.role == Role::Field("Funktionstext".into()) => field(FieldKind::FunctionText, t),
                s => graphic(s),
            });
        }
        if let Some(t) = name {
            let (x, y) = at(baseline(t));
            q.text_places.insert("label".into(), (x, y, Some(anchor(t.side)), r2(t.angle)));
        }
        if kind.function == model::Function::Interruption && name.is_none() {
            graphics.push(label((2.0, -1.0), 2.0));
        }
        if let (Some((dx, dy)), Some(Channel::Point)) = (f.origin_moved, kind.channel) {
            graphics.push(label((1.0 - dx, -1.0 - dy), 1.8));
        }
        let pins = pin_names(&f.pins, &f.unnamed);
        let terminal = f.duty == Duty::Terminal;
        match f.duty {
            Duty::Terminal => {
                (q.tag, q.label) = (f.tag.clone(), f.terminal.clone());
                q.level = f.level_in_name.and_then(|l| l.try_into().ok());
                q.terminal_pin_names = true;
                q.pin_names = f.pins.iter().zip(&pins).map(|(p, n)| if p.number.trim().is_empty() && p.name.trim().is_empty() { String::new() } else { n.clone() }).collect();
                if f.level.parse::<u32>().is_ok_and(|l| l > 0) {
                    q.values.insert("wscad.level".into(), f.level.clone().into());
                }
                let name = f.designation.trim();
                if !name.is_empty() && !f.parts.iter().any(|n| self.p.parts.get(n).is_some_and(|p| p.description.trim() == name)) {
                    q.values.insert("wscad.designation".into(), name.into());
                }
                if let Some(&(level, base)) = self.p.strips.get(&f.tag).and_then(|s| s.blocks.get(&f.id)) {
                    q.block = level.try_into().ok().map(|l| (l, format!("F{base}")));
                }
            }
            Duty::Reference => {}
            _ => {
                (q.tag, q.pin_names, q.function_text) = (f.tag.clone(), pins.clone(), f.text.clone());
                if let Some((_, contact)) = &f.plug {
                    q.label = contact.clone();
                } else if !f.plc_address.is_empty() {
                    let (address, comment) = match kind.channel {
                        Some(Channel::Points) => ("function.plc_address[1]", "function.plc_comment[1]"),
                        _ => ("plc.address", "plc.comment"),
                    };
                    match kind.channel {
                        Some(Channel::Point) => q.label = f.plc_address.clone(),
                        _ => _ = q.values.insert(address.into(), f.plc_address.clone().into()),
                    }
                    if !f.plc_comment.is_empty() {
                        q.values.insert(comment.into(), f.plc_comment.clone().into());
                    }
                }
            }
        }
        q.main = match kind.function {
            model::Function::Main => Some(true),
            model::Function::Auxiliary | model::Function::Contact(_) => Some(false),
            _ => None,
        };
        if kind.function == model::Function::Interruption && graphics.iter().any(|g| matches!(g, Graphic::Text { .. })) {
            // The graphic shows where it leads to.
            q.values.insert(SHOW_REFERENCES.into(), "Never".into());
        }
        let point = f.plc_point.and_then(|p| serde_json::from_value(p.into()).ok());
        let channels = match (kind.channel, f.plc_point) {
            (Some(Channel::Points), Some(p)) => vec![PlcChannelDef { key: "1".into(), input: Some(p.ends_with("input")), analog: p.starts_with("analog"), pins: (0..f.pins.len()).collect(), ..Default::default() }],
            _ => Vec::new(),
        };
        q.definition = self.definition(Definition {
            name: format!("WSCAD {}", if f.name.is_empty() { "Symbol" } else { &f.name }),
            function: kind.function,
            graphics,
            pins: f.pins.iter().zip(pins).map(|(p, name)| model::Pin { name, at: at(p.at), port: None }).collect(),
            bridges: if terminal { (1..f.pins.len()).map(|i| (0, i)).collect() } else { f.bridges.clone() },
            show_tag: Some(!matches!(f.duty, Duty::Terminal | Duty::Reference | Duty::Standard)),
            plc_point: point.filter(|_| kind.channel == Some(Channel::Point)),
            plc_channels: channels,
            source: Values::from([("wscad".into(), json!({ "kind": f.kind, "name": f.name }))]),
            ..Default::default()
        });
        q
    }

    /// The key of a definition; symbols that look and work the same have one, whatever their name.
    fn definition(&mut self, mut d: Definition) -> String {
        // The program prints a tag only where the symbol has a place for it, and the name of a terminal as its text. A
        // field in two places shows its text twice here.
        let mut fields = Vec::new();
        d.graphics.retain(|g| !matches!(g, Graphic::Field { kind, .. } if fields.contains(kind) || { fields.push(*kind); false }));
        d.show_tag = d.show_tag.map(|show| show && fields.contains(&FieldKind::Tag));
        d.shows_label = d.function == model::Function::Terminal && d.graphics.iter().any(|g| matches!(g, Graphic::Text { .. }));
        let content = serde_json::to_string(&Definition { name: String::new(), source: Values::new(), ..d.clone() }).unwrap_or_default();
        if let Some(key) = self.known.get(&content) {
            return key.clone();
        }
        d.key = format!("wscad_{}", self.known.len() + 1);
        self.known.insert(content, d.key.clone());
        let key = d.key.clone();
        self.out.definitions.insert(key.clone(), d);
        key
    }

    /// The program joins points of one name at symbols of one function without a connection; this one does not. So an
    /// interruption stands at one point of each net of them, joined by the device tag and the name of the point.
    fn same_points(&mut self) {
        let mut potentials: HashMap<usize, BTreeSet<String>> = HashMap::new();
        for c in &self.p.connections {
            for node in [c.a, c.b] {
                potentials.entry(self.p.nets.root(node)).or_default().extend(Some(c.potential.clone()).filter(|p| !p.is_empty()));
            }
        }
        let mut crowded: HashMap<(usize, i64, i64), usize> = HashMap::new();
        let place = |(page, q): (usize, Point)| (page, (q.0 * 100.0).round() as i64, (q.1 * 100.0).round() as i64);
        for &q in self.points.values() {
            *crowded.entry(place(q)).or_default() += 1;
        }
        let mut same_name: HashMap<(&str, &str), usize> = HashMap::new();
        for f in &self.p.families {
            *same_name.entry((&f.tag, &f.name)).or_default() += 1;
        }
        let mut missing = Vec::new();
        let mut number = 0;
        for f in &self.p.families {
            // One point of each connected net, the one with the fewest others at its place.
            let mut nets: Vec<(usize, usize, Node)> = Vec::new();
            for &node in f.nodes.iter().filter(|n| self.points.contains_key(n)) {
                let net = self.p.nets.root(node);
                if !potentials.contains_key(&net) {
                    continue;
                }
                let others = crowded[&place(self.points[&node])];
                match nets.iter_mut().find(|n| n.0 == net) {
                    Some(n) => if others < n.1 { *n = (net, others, node) },
                    None => nets.push((net, others, node)),
                }
            }
            if nets.len() < 2 {
                continue;
            }
            // Different functions, such as the channels of a PLC card: only at one and the same potential.
            let all: BTreeSet<&String> = nets.iter().flat_map(|n| &potentials[&n.0]).collect();
            if !f.direct && (all.len() != 1 || nets.iter().any(|n| potentials[&n.0].is_empty())) {
                missing.push(format!("{}:{}", f.tag, f.name));
                continue;
            }
            let scope = if same_name[&(f.tag.as_str(), f.name.as_str())] == 1 { f.tag.clone() } else { format!("{}/{}", f.tag, f.center) };
            for (.., node) in nets {
                let (page, at) = self.points[&node];
                number += 1;
                self.out.pages[page].placements.push(Placement {
                    id: format!("S{number}"),
                    definition: SAME_POINT.into(),
                    at,
                    label: f.name.clone(),
                    values: [(SCOPE, scope.as_str()), (SHOW_REFERENCES, "Never")].map(|(k, v)| (k.to_owned(), v.into())).into(),
                    ..Default::default()
                });
            }
        }
        if number > 0 {
            self.out.definitions.insert(SAME_POINT.into(), Definition {
                key: SAME_POINT.into(),
                name: "WSCAD: same connection point".into(),
                function: model::Function::Interruption,
                graphics: vec![label((0.6, 1.8), 1.5)],
                pins: vec![model::Pin { name: "1".into(), ..Default::default() }],
                show_tag: Some(false),
                ..Default::default()
            });
        }
        for place in missing {
            self.p.findings.entry("point at several symbols whose potentials differ or are not said").or_default().push(place);
        }
    }

    /// Interruptions join by name. So a pair of arrows gets a scope of its own; arrows of one name that are no pair and
    /// in several nets get one each.
    fn arrow_scopes(&mut self) {
        let mut scopes: HashMap<i64, String> = HashMap::new();
        for &(a, b) in &self.p.references {
            if [a, b].iter().all(|&f| self.points.contains_key(&(f, 0))) {
                for f in [a, b] {
                    scopes.insert(f, format!("wscad-pair-{}", a.min(b)));
                }
            }
        }
        let mut alone: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        for f in self.p.functions.iter().filter(|f| f.duty == Duty::Reference && !scopes.contains_key(&f.id)) {
            let net = self.p.nets.find(&(f.id, 0));
            if let Some(name) = net.and_then(|n| self.names.get(&n)) {
                alone.entry(name.clone()).or_default().push(f.id);
            }
        }
        for ids in alone.into_values().filter(|ids| ids.len() > 1) {
            if ids.iter().map(|&f| self.p.nets.find(&(f, 0))).collect::<HashSet<_>>().len() > 1 {
                scopes.extend(ids.iter().map(|f| (*f, format!("wscad-arrow-{f}"))));
            }
        }
        for q in self.out.pages.iter_mut().flat_map(|p| &mut p.placements) {
            if let Some(scope) = q.id.strip_prefix('F').and_then(|id| scopes.get(&id.parse().ok()?)) {
                q.values.insert(SCOPE.into(), scope.clone().into());
            }
        }
    }
}

fn is_role(s: &Shape, role: &Role) -> bool {
    matches!(s, Shape::Text(t) if t.role == *role)
}

/// The frame of a sheet: not drawn, as the pages hold its lines, but with the columns the cross references count.
fn frame(q: &Page) -> Value {
    let (mut columns, mut margin, mut names) = (1, 0.0, "Numbers");
    if let Some(c) = &q.columns {
        let n = ((q.width - c.left - c.right) / c.width + 1e-6) as u32;
        if n >= 1 {
            columns = n;
            margin = ((c.left + (q.width - c.left - f64::from(n) * c.width)) / 2.0).max(0.0);
            names = match c.first.as_str() {
                "0" => "ZeroBasedNumbers",
                f if !f.is_empty() && f.chars().all(char::is_alphabetic) => "Letters",
                _ => "Numbers",
            };
        }
    }
    let first = match names {
        "ZeroBasedNumbers" => "0",
        "Letters" => "A",
        _ => "1",
    };
    let (w, h, margin) = (r2(q.width), r2(q.height), r2(margin));
    json!({
        "name": format!("WSCAD {w} × {h} mm, {columns} columns from {first}, margin {margin}"), "visible": false, "paper": "Custom", "landscape": w >= h, "custom": [w, h],
        "margin": margin, "margin_y": 0.0, "strip": 0.0, "columns": columns, "rows": 1, "column_labels": names, "row_labels": "Letters", "strips": false,
    })
}

/// The program prints no number, color or cross section at a line; what it prints is a text of the page.
fn not_printed() -> Values {
    Values::from([("hide_labels".into(), true.into())])
}

/// Puts a shape on a page.
fn draw(page: &mut model::Page, s: &Shape) {
    let shape = |kind: &str, points: Vec<Point>, filled, dashed, w| model::Shape { kind: kind.into(), points: points.into_iter().map(at).collect(), filled, dashed, width: width(w), ..Default::default() };
    page.shapes.push(match s {
        Shape::Line { a, b, dashed, width } => shape("Line", vec![*a, *b], false, *dashed, *width),
        Shape::Path { points, closed, filled, dashed, width } => shape(if *closed { "Polygon" } else { "Polyline" }, points.clone(), *filled, *dashed, *width),
        Shape::Arc { center, radius, from, to } => shape("Polyline", arc(*center, *radius, *from, *to), false, false, None),
        Shape::Circle { center: (x, y), radius: r, filled } => shape("Ellipse", vec![(x - r, y - r), (x + r, y + r)], *filled, false, None),
        Shape::Text(t) => {
            page.texts.push(Text { at: at(baseline(t)), text: t.text.clone(), size: r2(t.size), angle: r2(t.angle), anchor: Some(anchor(t.side)), ..Default::default() });
            return;
        }
        Shape::Image { a, b, data, extension } => {
            page.images.push(model::Image { a: at(*a), b: at(*b), name: image_name(data, extension), data: data.clone() });
            return;
        }
    });
}

#[cfg(test)]
mod tests;
