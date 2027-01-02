//! A drawing as a page: its symbols, wires, texts and graphics.

use crate::drawing::{Curve, Drawing, Insert, Label, Line, Pin, Shown};
use crate::geometry::{distance, inside, on, same, Grid, TOL};
use crate::wires::{self, Number, Segment, Target};
use crate::{names, Reader};
use openecraft_core::symbols::PlcChannelDef;
use openecraft_import::model::{Definition, Function, Graphic, LossKind, Page, Placement, Point, Shape, Text, Values, Wire};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Millimetres of an inch.
const INCH: f64 = 25.4;
/// Within this many inches a wire end belongs to a connection point or wire.
const TRAP: f64 = 0.025;
/// An A3 sheet: a drawing that lies on it keeps its place.
const SHEET: Point = (420.0, 297.0);
/// What stays free around any other drawing.
const MARGIN: f64 = 20.0;
/// Millimetres: a wire number lies on its wire.
const ON_WIRE: f64 = 0.5;
/// Millimetres: an end this near to a point it does not touch is told.
const NEAR: f64 = 1.0;
/// The largest sheet: a drawing without settings whose unit is said to be the inch is one up to this size only.
const LARGEST: f64 = 1500.0;
/// Attributes that make a block a device.
const DEVICE: [&str; 15] = ["TAG1", "TAG2", "TAG", "TAG1F", "TAG2F", "SIGCODE", "MFG", "CAT", "DESC1", "DESC2", "DESC3", "FAMILY", "INST", "LOC", "TAGSTRIP"];

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

/// From the units of a drawing to millimetres from the top left of its page.
#[derive(Clone, Copy)]
struct Sheet {
    left: f64,
    top: f64,
    unit: f64,
}

impl Sheet {
    fn of(d: &Drawing) -> Sheet {
        let points = d.lines.iter().flat_map(|l| [l.a, l.b]).chain(d.inserts.iter().map(|i| i.at));
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in points {
            low = (low.0.min(p.0), low.1.min(p.1));
            high = (high.0.max(p.0), high.1.max(p.1));
        }
        let number = |tag: &str| d.setting(tag).parse::<f64>().ok();
        // The drawing says itself: a unit of 1 is the inch, unless a flag says millimetres of full size.
        let inches = match number("UNIT_SCL") {
            Some(unit) => unit == 1.0 && !full_size(d),
            None => d.is_in_inches() && (high.0 - low.0).max(high.1 - low.1) * INCH <= LARGEST,
        };
        let unit = if inches { INCH } else { 1.0 };
        if low.0 > high.0 || (low.0 >= 0.0 && low.1 >= 0.0 && high.0 * unit <= SHEET.0 && high.1 * unit <= SHEET.1) {
            return Sheet { left: 0.0, top: SHEET.1 / unit, unit };
        }
        Sheet { left: low.0 - MARGIN / unit, top: high.1 + MARGIN / unit, unit }
    }

    fn at(&self, p: Point) -> Point {
        (round2((p.0 - self.left) * self.unit), round2((self.top - p.1) * self.unit))
    }

    fn size(&self, height: f64) -> f64 {
        if height > 0.0 { round2(height * self.unit).max(0.1) } else { 2.5 }
    }
}

fn full_size(d: &Drawing) -> bool {
    d.setting("MISC_FLAGS").parse::<i64>().is_ok_and(|f| f & 1 == 1)
}

/// The trap distance in the units of the drawing; 0 where its settings do not say it.
fn trap(d: &Drawing) -> f64 {
    let number = |tag: &str| d.setting(tag).parse::<f64>().ok().filter(|v| *v > 0.0);
    let (Some(unit), Some(scale)) = (number("UNIT_SCL"), number("FEATURE_SCL")) else { return 0.0 };
    TRAP * scale * if full_size(d) && unit == 1.0 { INCH } else { unit }
}

/// Where the wire at a connection point comes from, on the page.
fn way(i: &Insert, direction: u8) -> Option<Point> {
    let (x, y) = match direction {
        1 => (1.0, 0.0),
        2 => (0.0, 1.0),
        4 => (-1.0, 0.0),
        8 => (0.0, -1.0),
        _ => return None,
    };
    let (x, y) = (x * i.scale.0.signum(), y * i.scale.1.signum());
    let (s, c) = i.angle.sin_cos();
    Some((x * c - y * s, x * s + y * c))
}

enum Through {
    /// A tee, a mark or a crossing: all its points are one wire.
    Junction,
    /// The wire of this number runs through a shield.
    Shield(String),
}

/// A block without anything of a device whose points join wires only, by its attributes and not by its name.
fn through(i: &Insert, points: &[Pin]) -> Option<Through> {
    if i.has("TAGSTRIP") || DEVICE.iter().any(|t| !i.value(t).is_empty()) {
        return None;
    }
    let mut ways: BTreeMap<&str, BTreeSet<u8>> = BTreeMap::new();
    for p in points {
        ways.entry(&p.number).or_default().insert(p.direction);
    }
    let through: Vec<&str> = ways.iter().filter(|w| w.1.len() >= 2).map(|w| *w.0).collect();
    let rest: Vec<&str> = i.by_tag.keys().map(String::as_str).filter(|t| names::connection_point(t).is_none() && !(names::point_name(t) && i.value(t).is_empty())).collect();
    let helper = |t: &str| matches!(t, "WDWSEQ" | "COLOR") || (t.starts_with('X') && t.ends_with("_TINY_DOT_DONT_REMOVE"));
    let shield = |t: &str| t.starts_with('X') && (t.ends_with("LINKL") || t.ends_with("LINKR"));
    match through[..] {
        [_] if ways.len() == 1 && rest.iter().all(|t| helper(t)) => Some(Through::Junction),
        [n] if rest.iter().any(|t| shield(t)) && ways.iter().all(|(k, w)| *k == n || w.len() == 1) => Some(Through::Shield(n.to_owned())),
        _ => None,
    }
}

/// The tag of a block that has it in `TAG` (a PLC module) or `TAG_1` (its further parts), and whether it is a further part.
pub fn other_tag(i: &Insert) -> Option<(String, bool)> {
    if !i.value("TAG1").is_empty() || !i.value("TAG2").is_empty() {
        return None;
    }
    [("TAG", false), ("TAG_1", true)].into_iter().map(|(t, further)| (i.value(t).trim_start_matches('-').trim().to_owned(), further)).find(|t| !t.0.is_empty())
}

/// The installation, location and tag of a device.
pub type Identity = (String, String, String);

pub fn identity(i: &Insert, tag: &str) -> Identity {
    (i.value("INST").to_owned(), i.value("LOC").to_owned(), tag.to_owned())
}

/// The channels of a PLC module: each `TAGxnn` with a value is one at the connection point `nn`, or at `nnL` or
/// `nnR` of a module with points on both sides. Also the addresses without a point.
fn channels(i: &Insert, points: &[Pin]) -> (Vec<PlcChannelDef>, Values, Vec<String>) {
    let at = |n: &str| points.iter().rposition(|p| p.number == n);
    let mut tags: Vec<(&str, &str)> = i.by_tag.keys().filter(|t| !i.value(t).is_empty()).filter_map(|t| Some((names::channel(t)?, t.as_str()))).collect();
    tags.sort_unstable();
    let sides = |n: &str| ["L", "R"].map(|s| at(&format!("{n}{s}")));
    let (mut left, mut right) = (0, 0);
    for (n, _) in tags.iter().filter(|t| at(t.0).is_none()) {
        match sides(n) {
            [Some(_), None] => left += 1,
            [None, Some(_)] => right += 1,
            _ => {}
        }
    }
    let (mut out, mut values, mut without): (Vec<PlcChannelDef>, Values, Vec<String>) = Default::default();
    for (n, tag) in tags {
        let address = i.value(tag);
        let point = at(n).or(match sides(n) {
            [Some(l), Some(r)] if left != right => Some(if left > right { l } else { r }),
            [Some(_), Some(_)] => None,
            [l, r] => l.or(r),
        });
        let Some(point) = point else {
            without.push(format!("{n} = {address}"));
            continue;
        };
        let (input, analog) = names::direction(address);
        out.push(PlcChannelDef { key: n.to_owned(), index: out.len() as u16, input, analog, data_type: String::new(), designation: String::new(), pins: vec![point], signal_pin: Some(point) });
        let k = out.len();
        for (field, value) in [("function.plc_address", address), ("function.plc_symbol", i.value(&format!("DESCC{n}"))), ("function.plc_comment", i.value(&format!("DESCB{n}"))), ("import.acade.field_device", i.value(&format!("DESCA{n}")))] {
            if !value.is_empty() {
                values.insert(format!("{field}[{k}]"), json!(value));
            }
        }
    }
    (out, values, without)
}

struct Placed {
    node: (usize, usize),
    signal: String,
    number: String,
    junction: bool,
    target: Point,
    from: Option<Point>,
}

pub fn read(r: &mut Reader, title: &str, description: &[String], d: &Drawing) {
    let sheet = Sheet::of(d);
    let name = (r.out.pages.len() + 1).to_string();
    let spot = |p: Point| {
        let (x, y) = sheet.at(p);
        format!("page {name}, x {x:.1}, y {y:.1}")
    };
    let mut page = Page { name: name.clone(), title: description.iter().find(|l| !l.is_empty()).cloned().unwrap_or_else(|| title.to_owned()), kind: json!("Schematic"), ..Default::default() };
    page.source.insert("import.drawing".into(), json!(title));
    for (i, line) in description.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
        page.source.insert(format!("acade.description{}", i + 1), json!(line));
    }

    // The wires: the lines on their layers, and the arcs that lead one over another.
    let mut lines: Vec<&Line> = d.lines.iter().filter(|l| d.is_wire_layer(&l.layer)).collect();
    let mut segments: Vec<Segment> = lines.iter().map(|l| (l.a, l.b)).collect();
    let mut numbers = Vec::new();
    for i in &d.inserts {
        let text = i.value("WIRENO");
        // `???`: no number given yet.
        if !text.trim_matches('?').is_empty() {
            // A symbol keeps a copy of the number of its wires: it belongs where its connection points have it too.
            let mut at: Vec<Point> = i.points().iter().filter(|p| i.value(&format!("X{}TERM{}", p.direction, p.number)) == text).map(|p| p.at).collect();
            if at.is_empty() {
                at.push(i.at);
            }
            numbers.extend(at.into_iter().map(|at| Number { at, text: text.to_owned(), block: i.block.to_uppercase() }));
        }
    }
    let reach = ON_WIRE / sheet.unit;
    let arcs: Vec<_> = d.arcs.iter().filter(|a| d.is_wire_layer(&a.line.layer)).collect();
    if !arcs.is_empty() {
        let ends = arcs.iter().map(|a| {
            // The ends of an arc do not always lie on those of its wires.
            let end = |p: Point| d.lines.iter().filter(|l| l.layer == a.line.layer).flat_map(|l| [l.a, l.b]).min_by(|x, y| distance(*x, p).total_cmp(&distance(*y, p))).filter(|q| distance(*q, p) < a.radius).unwrap_or(p);
            (end(a.line.a), end(a.line.b))
        }).collect::<Vec<Segment>>();
        let (joined, apart, assumed) = wires::hops(ends.clone(), &segments, &wires::numbers(&numbers, &segments, reach).0);
        for k in joined {
            lines.push(&arcs[k].line);
            segments.push(ends[k]);
        }
        for (p, text) in apart {
            r.find(LossKind::Ambiguous, "arc between wires of different numbers: not joined, kept as a graphic", format!("{}: {text}", spot(p)));
        }
        for p in assumed {
            r.find(LossKind::Note, "arc over a wire with a wire number on one side at most: joined, as it is drawn", spot(p));
        }
    }
    wires::meet(&mut segments);
    let grid = Grid::new(segments.iter().copied(), TOL);

    let mut unread: BTreeMap<String, usize> = d.unread.clone();
    let mut shown = Vec::new();
    let mut placed: Vec<Placed> = Vec::new();
    let mut dots = Vec::new();
    for i in &d.inserts {
        let block = i.block.to_uppercase();
        if block.starts_with("WDDOT") {
            dots.push(i.at);
        }
        let mut points = i.points();
        let (mut tag1, mut tag2) = (i.value("TAG1").to_owned(), i.value("TAG2").to_owned());
        let (strip, signal) = (i.value("TAGSTRIP"), i.value("SIGCODE"));
        let mut values = Values::new();
        if let Some((tag, further)) = other_tag(i).filter(|_| strip.is_empty() && signal.is_empty()) {
            let (tag, main, renamed) = r.modules.tag(&identity(i, &tag), further, &points);
            if renamed {
                r.find(LossKind::Ambiguous, "further part of a PLC module whose connection points another part of the same tag has already: a device of its own, its tag was completed", format!("page {name}: {tag}"));
                values.insert("import.completed".into(), json!("tag"));
                values.insert("import.acade.tag".into(), json!(other_tag(i).unwrap_or_default().0));
            }
            if main { tag1 = tag } else { tag2 = tag }
        }
        let terminal = i.has("TAGSTRIP");
        if tag1.is_empty() && tag2.is_empty() && signal.is_empty() && !terminal && (names::is_drawing_aid(&block) || points.is_empty()) {
            shown.extend(d.of_insert(i, &mut unread).into_iter().filter(|s| !matches!(s, Shown::Label(l) if names::internal(&l.tag))));
            continue;
        }
        let through = if tag1.is_empty() && tag2.is_empty() && signal.is_empty() { through(i, &points) } else { None };
        if let Some(Through::Shield(number)) = &through {
            // The wire runs through; the source names no wire of the shield.
            let shield = points.iter().filter(|p| p.number != *number && segments.iter().any(|s| same(s.0, p.at) || same(s.1, p.at))).count();
            if shield > 0 {
                r.find(LossKind::Missing, "connection point of a shield with a wire: not joined, the shield is a graphic", format!("{}: {}", spot(i.at), i.block));
            }
            points.retain(|p| p.number == *number);
        }
        let (function, mut tag, label) = if !signal.is_empty() {
            (Function::Interruption, String::new(), signal.to_owned())
        } else if terminal {
            let number = i.by_tag.keys().filter(|t| names::point_name(t)).map(|t| i.value(t)).find(|v| !v.is_empty()).unwrap_or("");
            (Function::Terminal, strip.to_owned(), number.to_owned())
        } else if !tag1.is_empty() {
            (Function::Main, tag1, String::new())
        } else if !tag2.is_empty() {
            (Function::Auxiliary, tag2, String::new())
        } else if through.is_some() {
            (Function::Junction, String::new(), String::new())
        } else {
            r.find(LossKind::Ambiguous, "symbol with connection points but without a tag", format!("{}: {}", spot(i.at), i.block));
            (Function::Main, String::new(), String::new())
        };
        let device = matches!(function, Function::Main | Function::Auxiliary);
        if function == Function::Terminal {
            if strip.is_empty() {
                r.find(LossKind::Ambiguous, "terminal without a strip", spot(i.at));
            } else if label.is_empty() {
                r.find(LossKind::Note, "terminal without a number", format!("page {name}: {strip}"));
            }
        }
        let (inst, loc) = (i.value("INST"), i.value("LOC"));
        if !tag.is_empty() {
            let own = tag.starts_with(['=', '+']);
            if loc.is_empty() && !own && !d.setting("IEC_LOC").is_empty() {
                r.find(LossKind::Note, "device without a location on a page with a default location: the location was not added", format!("page {name}: {tag} ({})", d.setting("IEC_LOC")));
            }
            let part = |sign: char, s: &str| if s.is_empty() { String::new() } else { format!("{sign}{s}") };
            let before = part('=', inst) + &part('+', loc);
            if own && !before.is_empty() && !tag.starts_with(&format!("{before}-")) {
                r.find(LossKind::Different, "tag with a location of its own that is not the one beside it: taken as it is drawn", format!("{tag} ({before})"));
            } else if !own && !before.is_empty() {
                tag = format!("{before}-{}", tag.trim_start_matches('-'));
            }
            if device && i.value("FAMILY").eq_ignore_ascii_case("CBL") {
                r.find(LossKind::Different, "cable marker kept as a device with connection points, not as a core of a cable", tag.clone());
            }
        }
        let mut plc = Vec::new();
        if device {
            let (found, more, without) = channels(i, &points);
            for address in without {
                r.find(LossKind::Missing, "PLC address without a connection point at its module: no channel", format!("page {name}, {}: {address}", if tag.is_empty() { &i.block } else { &tag }));
            }
            if !found.is_empty() && tag.is_empty() {
                r.find(LossKind::Missing, "PLC channel of a module without a tag: a text only", spot(i.at));
            } else {
                // A point without a name is called by its address in the terminal plans of the program.
                for c in &found {
                    for p in points.iter_mut().filter(|p| p.name.is_empty() && p.number == c.key) {
                        p.name = more.get(&format!("function.plc_address[{}]", c.index + 1)).and_then(Value::as_str).unwrap_or("").to_owned();
                        values.insert("import.acade.point_named_after_address".into(), json!(true));
                    }
                }
                plc = found;
                values.extend(more);
            }
        }
        let at = sheet.at(i.at);
        let local = |p: Point| {
            let p = sheet.at(p);
            (round2(p.0 - at.0), round2(p.1 - at.1))
        };
        let tag_from = other_tag(i).is_some();
        let graphics: Vec<Graphic> = d.of_insert(i, &mut unread).into_iter().filter_map(|s| Some(match s {
            Shown::Label(l) if names::internal(&l.tag) || (tag_from && matches!(l.tag.as_str(), "TAG" | "TAG_1")) => return None,
            Shown::Label(l) => {
                let size = sheet.size(l.height);
                let lower = match l.vertical {
                    "Top" => size,
                    "Middle" => size / 2.0,
                    _ => 0.0,
                };
                let (s, c) = l.angle.sin_cos();
                let p = local(l.at);
                Graphic::Text { at: (round2(p.0 + lower * s), round2(p.1 + lower * c)), text: l.text, size, angle: round2(l.angle.to_degrees()), anchor: l.anchor, color: None }
            }
            Shown::Curve(kind, points) => Graphic::Path { points: points.into_iter().map(local).collect(), closed: matches!(kind, Curve::Closed | Curve::Area), filled: kind == Curve::Area, dashed: false, width: 0.25, color: None },
        })).collect();
        // A terminal has its number at the placement: one symbol for all of a strip.
        let pins: Vec<openecraft_import::model::Pin> = points.iter().map(|p| openecraft_import::model::Pin { name: if function == Function::Terminal { String::new() } else { p.name.clone() }, at: local(p.at), port: None }).collect();
        // Points of one number are one point the wire may come to from several sides, those of an interruption one wire.
        let mut bridges: Vec<(usize, usize)> = if function == Function::Terminal && pins.len() == 2 { vec![(0, 1)] } else { Vec::new() };
        for k in 1..points.len() {
            let first = if function == Function::Interruption { 0 } else { points.iter().position(|p| p.number == points[k].number).unwrap_or(k) };
            if first < k && !bridges.contains(&(first, k)) {
                bridges.push((first, k));
            }
        }
        let own = tag.rsplit('-').next().unwrap_or("");
        let letter: String = own.chars().take_while(char::is_ascii_alphabetic).collect();
        let key = r.definition(Definition { name: i.block.clone(), function, graphics, pins, bridges, letter, plc_channels: plc, source: Values::from([("acade.block".to_owned(), json!(i.block))]), ..Default::default() });
        let id = format!("acade:{name}:{}", i.id);
        for t in ["INST", "LOC", "ASSYCODE", "XREF", "WDWSEQ", "MFG", "CAT"] {
            if !i.value(t).is_empty() {
                values.insert(format!("acade.{t}"), json!(i.value(t)));
            }
        }
        let text = ["DESC1", "DESC2", "DESC3"].map(|t| i.value(t)).into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        if function == Function::Main && !tag.is_empty() && !text.is_empty() {
            r.out.devices.entry(tag.clone()).or_default().description.clone_from(&text);
        }
        let more: Vec<String> = i.by_tag.keys().filter(|t| names::further_part(t) && !i.value(t).is_empty()).map(|t| format!("{t}={}", i.value(t))).collect();
        if !more.is_empty() {
            r.find(LossKind::Missing, "further parts of a symbol (CATnn, MFGnn, QTYnn): not read, only the first one", format!("page {name}, {tag}: {}", more.join(", ")));
        }
        let part = if function == Function::Interruption { None } else { r.part(i, &tag, function, &label, &id) };
        if function == Function::Terminal && !tag.is_empty() {
            let strip = r.out.strips.entry(tag.clone()).or_default();
            if !label.is_empty() {
                if !strip.terminals.contains(&label) {
                    strip.terminals.push(label.clone());
                }
                r.terminals.entry((tag.clone(), label.clone())).or_default().push(name.clone());
            }
        }
        if device && !tag.is_empty() {
            for p in points.iter().filter(|p| p.name.is_empty()) {
                r.find(LossKind::Note, "connection point without a name", format!("page {name}, {tag}: {}", p.number));
            }
        }
        let symbol = page.placements.len();
        placed.extend(points.iter().enumerate().map(|(k, p)| Placed {
            node: (symbol, k),
            signal: if function == Function::Interruption { label.clone() } else { String::new() },
            number: i.value(&format!("X{}TERM{}", p.direction, p.number)).to_owned(),
            junction: function == Function::Junction,
            target: p.at,
            from: way(i, p.direction),
        }));
        page.placements.push(Placement {
            id,
            definition: key,
            at,
            tag,
            label,
            pin_names: points.into_iter().map(|p| p.name).collect(),
            function_text: text,
            main: device.then_some(function == Function::Main),
            parts: part.into_iter().map(|p| (p, json!(1))).collect(),
            values,
            ..Default::default()
        });
    }

    let (of, left) = wires::numbers(&numbers, &segments, reach);
    for (p, text, why) in left {
        r.find(LossKind::Ambiguous, why, format!("{}: {text}", spot(p)));
    }
    // The points of a tee lie on the wire that runs through it.
    let tees: Vec<Point> = placed.iter().filter(|p| p.junction && grid.near(p.target).iter().any(|&j| inside(p.target, segments[j].0, segments[j].1))).map(|p| p.target).collect();
    let targets: Vec<Target> = placed.iter().map(|p| Target { at: p.target, from: p.from, number: p.number.clone(), signal: p.signal.clone() }).collect();
    let all_dots: Vec<Point> = dots.iter().chain(&tees).copied().collect();
    let snapped = wires::snap(&segments, &targets, &of, &all_dots, trap(d));
    for (text, p, what) in &snapped.report {
        r.find(LossKind::Ambiguous, text, format!("{} {what}", spot(*p)));
    }
    let connected: BTreeSet<usize> = snapped.targets.values().copied().collect();
    let near = NEAR / sheet.unit;
    for (i, &(a, b)) in segments.iter().enumerate() {
        for (end, p) in [a, b].into_iter().enumerate() {
            if snapped.taken.contains(&(i, end)) || snapped.ends.contains_key(&(i, end)) {
                continue;
            }
            r.find(LossKind::Note, "wire end that is on nothing", spot(p));
            for t in placed.iter().enumerate().filter(|(k, t)| !connected.contains(k) && (TOL..near).contains(&distance(t.target, p))).map(|t| t.1) {
                r.find(LossKind::Ambiguous, "wire end just beside a connection point: not joined, check it in the source", format!("{}: {} ({:.2} mm)", spot(p), page.placements[t.node.0].tag, distance(t.target, p) * sheet.unit));
            }
            if dots.iter().any(|&t| (TOL..near).contains(&distance(t, p)) && !on(t, a, b, TOL)) {
                r.find(LossKind::Ambiguous, "wire end just beside a junction: not joined, check it in the source", spot(p));
            }
        }
    }
    let mut at_place: BTreeMap<(i64, i64), BTreeSet<usize>> = BTreeMap::new();
    for t in placed.iter().filter(|t| !t.junction) {
        let (x, y) = sheet.at(t.target);
        at_place.entry(((x * 100.0).round() as i64, (y * 100.0).round() as i64)).or_default().insert(t.node.0);
    }
    for (_, symbols) in at_place.into_iter().filter(|(_, s)| s.len() > 1) {
        let names: Vec<&str> = symbols.iter().map(|&s| &page.placements[s]).map(|s| if s.tag.is_empty() { "?" } else { s.tag.as_str() }).collect();
        r.find(LossKind::Note, "connection points of several symbols at one place without a wire: joined", format!("page {name}: {}", names.join(", ")));
    }
    let place = |k: usize| {
        let (symbol, point) = placed[k].node;
        let s = &page.placements[symbol];
        let p = r.out.definitions[&s.definition].pins[point].at;
        (round2(s.at.0 + p.0), round2(s.at.1 + p.1))
    };
    let ends: Vec<Segment> = segments.iter().enumerate().map(|(i, &(a, b))| {
        let end = |e: usize, p: Point| snapped.targets.get(&(i, e)).map_or_else(|| sheet.at(snapped.ends.get(&(i, e)).copied().unwrap_or(p)), |&k| place(k));
        (end(0, a), end(1, b))
    }).collect();
    // Numbers the program keeps at the connection points only may be out of date: a value of its own.
    let mut trains = wires::trains(&ends, &Grid::new(ends.iter().copied(), TOL));
    let numbered: BTreeSet<usize> = of.keys().map(|&i| trains.root(i)).collect();
    let mut at_points: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for (&(i, _), &k) in &snapped.targets {
        if !placed[k].number.is_empty() {
            at_points.entry(trains.root(i)).or_default().insert(&placed[k].number);
        }
    }
    at_points.retain(|t, _| !numbered.contains(t));
    let mut report = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let (a, b) = ends[i];
        let mut points = vec![a, b];
        let moved = [(a, segments[i].0), (b, segments[i].1)].iter().any(|&(end, p)| end != sheet.at(p));
        if let Some(inner) = snapped.inside.get(&i).filter(|_| moved) {
            // An end was moved: the wire would no longer run through its junctions.
            let mut middle: Vec<Point> = inner.iter().map(|&p| sheet.at(p)).filter(|p| distance(*p, a) > 0.02 && distance(*p, b) > 0.02).collect();
            middle.sort_by(|p, q| distance(*p, a).total_cmp(&distance(*q, a)));
            middle.dedup_by(|p, q| distance(*p, *q) < 0.02);
            points.splice(1..1, middle);
        }
        let id = format!("acade:{name}:{}{}", line.id, if line.piece > 0 { format!(".{}", line.piece) } else { String::new() });
        let kind = names::wire_type(&line.layer);
        if kind.is_none() {
            report.push(line.layer.as_str());
        }
        let (color, cross_section) = kind.unwrap_or_default();
        let mut source = Values::from([("import.layer".to_owned(), json!(line.layer))]);
        if let Some(n) = at_points.get(&trains.root(i)).filter(|n| n.len() == 1).and_then(|n| n.first()) {
            source.insert("import.acade.wire_number_at_point".into(), json!(n));
        }
        let parts = points.len() - 1;
        page.wires.extend(points.windows(2).enumerate().map(|(k, w)| Wire {
            id: if parts > 1 { format!("{id}~{}", k + 1) } else { id.clone() },
            points: w.to_vec(),
            color: color.clone(),
            cross_section: cross_section.clone(),
            number: of.get(&i).cloned().unwrap_or_default(),
            source: source.clone(),
            ..Default::default()
        }));
    }
    for numbers in at_points.values() {
        let list = numbers.iter().copied().collect::<Vec<_>>().join(", ");
        if numbers.len() > 1 {
            r.find(LossKind::Ambiguous, "wire number at the connection points only, and these differ: not taken over", format!("page {name}: {list}"));
        } else {
            r.find(LossKind::Note, "wire number at the connection point only, it may be out of date: kept as a value of the wire", format!("page {name}: {list}"));
        }
    }
    for layer in report {
        r.find(LossKind::Missing, "wire on a layer that does not name a wire type: without colour and cross section", layer.to_owned());
    }
    page.junctions = snapped.junctions.iter().map(|&p| sheet.at(p)).collect();
    page.junctions.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    page.junctions.dedup();
    if d.sequences > 0 {
        r.find(LossKind::Missing, "order of the wires set by hand (wire sequence): not read, it follows the drawing", format!("page {name}"));
    }

    let drawn: HashMap<&str, ()> = lines.iter().map(|l| (l.id.as_str(), ())).collect();
    shown.extend(d.others(&|id| drawn.contains_key(id), &mut unread));
    for s in shown {
        match s {
            Shown::Label(Label { at, text, height, angle, anchor, vertical, .. }) => page.texts.push(Text { at: sheet.at(at), text, size: sheet.size(height), angle: round2(angle.to_degrees()), anchor, vertical: vertical.into(), ..Default::default() }),
            Shown::Curve(kind, points) => page.shapes.push(Shape { kind: if kind == Curve::Line { "Line" } else if kind == Curve::Area { "Polygon" } else { "Polyline" }.into(), points: points.into_iter().map(|p| sheet.at(p)).collect(), filled: kind == Curve::Area, ..Default::default() }),
        }
    }
    for (kind, n) in unread {
        for _ in 0..n {
            r.find(LossKind::Missing, "object of a drawing that cannot be shown", kind.clone());
        }
    }
    r.out.pages.push(page);
}

#[cfg(test)]
mod tests;
