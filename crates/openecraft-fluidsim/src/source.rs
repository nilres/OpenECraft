//! A circuit as the shared model of the importers.

mod lines;
mod parts;
mod sheets;

use crate::drawing::{self, End, Stroke};
use crate::file::{self, center, far, fine, r2, round, value, value_at, Circuit, Key, Object, Point, Symbol};
use crate::ratings::Ratings;
use crate::ways::{positions, rest};
use openecraft_core::symbols::{Anchor, ContactKind};
use openecraft_import::model::{Definition, Domain, Function, Graphic, Loss, LossKind, Pin, Placement, Source, Text};
use serde_json::json;
use sheets::Sheets;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Width of the lines: the file has no unit for it.
const LINE: f64 = 0.25;
/// Places a report names.
const PLACES: usize = 12;

/// Reads a circuit, or a ZIP file of several into one project.
pub fn source(bytes: &[u8], name: &str) -> Result<Source, String> {
    if bytes.starts_with(b"PK") {
        return crate::merge::archive(bytes, name);
    }
    circuit(&file::read(bytes)?, name, &mut Shared::default())
}

/// What the circuits of one project have in common.
#[derive(Default)]
pub(crate) struct Shared {
    /// Device tags and terminals in use: a name added here is none of them.
    pub tags: HashSet<String>,
    pub terminals: HashMap<String, HashSet<String>>,
    /// Coils in other circuits that contacts of this one belong to.
    pub coils: HashSet<String>,
    /// The keys of definitions by their content.
    keys: HashMap<String, String>,
}

/// A point of a part.
struct At<'a> {
    key: Key<'a>,
    name: &'a str,
    kind: &'a str,
    /// On its sheet.
    at: Point,
}

impl At<'_> {
    fn is_fluid(&self) -> bool {
        matches!(self.kind, "pneumatic" | "hydraulic")
    }
}

struct Part<'a> {
    o: Object<'a>,
    symbol: Symbol<'a>,
    class: &'a str,
    tag: String,
    /// The file has no tag for it.
    added: bool,
    /// The name of the net of a potential.
    potential: String,
    pins: Vec<At<'a>>,
    /// Number of its sheet.
    page: usize,
}

impl Part<'_> {
    fn is_junction(&self) -> bool {
        self.o.reference().ends_with(".MultiPin")
    }

    fn is_potential(&self) -> bool {
        ["Pot", "Ground", "L1", "L2", "L3", "N", "PE"].iter().any(|n| self.o.reference().strip_prefix("ET.Source.").is_some_and(|r| r.starts_with(n)))
    }

    fn is_terminal(&self) -> bool {
        self.o.e.name == "terminal"
    }

    /// A device with a tag.
    fn is_device(&self) -> bool {
        !self.is_junction() && !self.is_potential() && !self.is_terminal()
    }

    fn is_coil(&self) -> bool {
        matches!(self.class, "solenoid-coil" | "solenoid-coil-clpc")
    }

    fn contact(&self) -> Option<ContactKind> {
        match self.class {
            "make-contact" => Some(ContactKind::No),
            "break-contact" => Some(ContactKind::Nc),
            "changeover-contact" => Some(ContactKind::Changeover),
            _ => None,
        }
    }

    fn name(&self, pin: usize) -> String {
        let of = if self.tag.is_empty() { self.o.reference().rsplit('.').next().unwrap_or("") } else { &self.tag };
        format!("{of}:{}", self.pins[pin].name)
    }
}

/// Scale and mirror of an object, then its turn around the centre in steps of 90 degrees counterclockwise.
struct Turn {
    scale: Point,
    steps: i64,
}

impl Turn {
    fn new(o: Object) -> Turn {
        let scale = |name: &str| Some(value(o.e, name)).filter(|v| *v != 0.0).unwrap_or(1.0);
        Turn { scale: (scale("scale-x"), scale("scale-y")), steps: ((value(o.e, "rotation") / 90.0).round_ties_even() as i64).rem_euclid(4) }
    }

    fn point(&self, p: Point) -> Point {
        let (x, y) = (p.0 * self.scale.0, p.1 * self.scale.1);
        match self.steps {
            1 => (y, -x),
            2 => (-x, -y),
            3 => (-y, x),
            _ => (x, y),
        }
    }
}

#[derive(Default)]
struct Report(Vec<(LossKind, String, usize, Vec<String>)>);

impl Report {
    fn add(&mut self, kind: LossKind, text: &str, count: usize, place: String) {
        let i = self.0.iter().position(|r| r.0 == kind && r.1 == text).unwrap_or_else(|| {
            self.0.push((kind, text.into(), 0, Vec::new()));
            self.0.len() - 1
        });
        self.0[i].2 += count;
        self.0[i].3.extend(Some(place).filter(|p| !p.is_empty()));
    }

    fn find(&mut self, kind: LossKind, text: &str, place: String) {
        self.add(kind, text, 1, place);
    }

    fn count(&mut self, kind: LossKind, text: &str, count: usize) {
        if count > 0 {
            self.add(kind, text, count, String::new());
        }
    }

    fn losses(self) -> impl Iterator<Item = Loss> {
        self.0.into_iter().map(|(kind, text, count, places)| {
            let more = if places.len() > PLACES { "; …" } else { "" };
            Loss { kind, text, count, place: places.into_iter().take(PLACES).collect::<Vec<_>>().join("; ") + more }
        })
    }
}

struct Reader<'a, 'b> {
    circuit: Circuit<'a>,
    boxes: HashMap<&'a str, Object<'a>>,
    sheets: Sheets<'a>,
    parts: Vec<Part<'a>>,
    shared: &'b mut Shared,
    report: Report,
    out: Source,
    /// The names drawn at potentials, with sheet and place.
    potentials: Vec<(usize, Point, String)>,
    /// Text boxes that show something of a part.
    of_parts: HashSet<&'a str>,
}

pub(crate) fn circuit(root: &openecraft_base::xml::Element, name: &str, shared: &mut Shared) -> Result<Source, String> {
    let circuit = Circuit::new(root)?;
    let mut report = Report::default();
    let mut out = Source { name: name.into(), format: "fluidsim".into(), fluid: json!({}), ..Default::default() };
    for key in ["creator", "version"] {
        out.info.insert(format!("fluidsim.{key}"), root.attr(key).unwrap_or("").into());
    }
    let sheets = Sheets::new(&circuit, name, &mut out, &mut report);
    let boxes = drawing::text_boxes(&circuit);
    let mut r = Reader { circuit, boxes, sheets, parts: Vec::new(), shared, report, out, potentials: Vec::new(), of_parts: HashSet::new() };
    r.read_parts();
    r.name_potentials();
    r.name_devices();
    r.place_parts();
    r.fluid_links();
    r.lines();
    r.grafcet();
    r.texts();
    r.left_out();
    r.out.losses.extend(r.report.losses());
    Ok(r.out)
}

impl<'a> Reader<'a, '_> {
    /// The strokes of a drawing in millimetres around the centre of the part.
    fn graphics(&self, strokes: Vec<Stroke>, turn: &Turn, scale: f64) -> Vec<Graphic> {
        let at = |p: Point| { let q = turn.point(p); round((q.0 * scale, q.1 * scale)) };
        let path = |points, closed, filled, dashed, width| Graphic::Path { points, closed, filled, dashed, width, color: None };
        let mut out = Vec::new();
        for s in strokes {
            match s {
                Stroke::Line { a, b, end, dashed } => {
                    let (a, b) = (at(a), at(b));
                    out.push(path(vec![a, b], false, false, dashed, LINE));
                    let length = Some((b.0 - a.0).hypot(b.1 - a.1)).filter(|l| *l > 0.0).unwrap_or(1.0);
                    let (x, y) = ((b.0 - a.0) / length * scale, (b.1 - a.1) / length * scale);
                    let off = |back: f64, side: f64| round((b.0 - x * back - y * side, b.1 - y * back + x * side));
                    match end {
                        End::None => {}
                        End::Arrow => out.push(path(vec![b, off(4.5, 2.0), off(4.5, -2.0)], true, true, false, 0.18)),
                        End::Bar => out.push(path(vec![off(0.0, 3.0), off(0.0, -3.0)], false, false, false, 0.35)),
                    }
                }
                Stroke::Path { points, filled } => out.push(path(points.into_iter().map(at).collect(), filled, filled, false, LINE)),
                Stroke::Rect { a, b } => out.push(path([a, (b.0, a.1), b, (a.0, b.1)].map(at).to_vec(), true, false, false, LINE)),
                Stroke::Circle { center, radius, filled } => out.push(Graphic::Circle { center: at(center), radius: r2(radius * scale), filled, color: None }),
                Stroke::Text { at: start, text, height, anchor } => {
                    // Texts stay upright: what turns is the side they lead to.
                    let side = match anchor {
                        Anchor::Left => 1.0,
                        Anchor::Center => 0.0,
                        Anchor::Right => -1.0,
                    };
                    let (q, to) = (turn.point((start.0, start.1 - height / 2.0)), turn.point((side, 0.0)));
                    let anchor = if to.0 > 0.0 { Anchor::Left } else if to.0 < 0.0 { Anchor::Right } else { Anchor::Center };
                    let y = q.1 + (1.0 + to.1.clamp(-1.0, 1.0)) * height / 2.0;
                    out.push(Graphic::Text { at: round((q.0 * scale, y * scale)), text, size: r2(height * scale), angle: 0.0, anchor: Some(anchor), color: None });
                }
            }
        }
        out
    }

    fn definition(&mut self, mut d: Definition) -> String {
        let content = serde_json::to_string(&Definition { name: String::new(), ..d.clone() }).unwrap_or_default();
        let next = format!("fluidsim_{}", self.shared.keys.len() + 1);
        d.key = self.shared.keys.entry(content).or_insert(next).clone();
        self.out.definitions.entry(d.key.clone()).or_insert(d).key.clone()
    }

    /// The value of the text box named `id` as the sheet shows it, with its place and size.
    fn shown(&self, id: Option<&str>) -> Option<(Object<'a>, &'a str, Point, f64)> {
        let t = *self.boxes.get(id?).filter(|t| t.e.attr("is-link") == Some("true"))?;
        let text = t.e.attr("value").unwrap_or("").trim();
        if text.is_empty() || text.starts_with(['?', '~']) {
            return None;
        }
        let sheet = self.sheets.of(t);
        Some((t, text, sheet.at((value(t.e, "x1"), far(t.e).1)), sheet.text(value(t.e, "height"))))
    }

    /// Texts on the sheet that show no value of a part taken over.
    fn texts(&mut self) {
        let by_id: HashMap<&str, Object> = self.circuit.objects.iter().map(|o| (o.id(), *o)).collect();
        let boxes: Vec<Object> = self.circuit.named("text-box").filter(|t| !self.of_parts.contains(t.id())).collect();
        for t in boxes {
            let text = t.e.attr("value").unwrap_or("").trim();
            if text.is_empty() || text.starts_with(['?', '~']) || t.e.attr("visible") == Some("false") {
                continue;
            }
            if self.circuit.frame_layer.is_some_and(|l| t.e.attr("layer-ref") == Some(l)) {
                self.report.find(LossKind::Missing, "text in the frame or the title block of the file", text.into());
                continue;
            }
            let link = t.e.attr("is-link") == Some("true");
            let targets: Vec<Option<&Object>> = t.e.attr("link-refs").unwrap_or("").split_whitespace().map(|r| by_id.get(format!("O{r}").as_str()).or(by_id.get(r))).collect();
            // The target is missing or is a branch, which has no tag here.
            let shows_nothing = targets.is_empty() || targets.iter().any(Option::is_none) || targets.iter().flatten().all(|o| o.reference().ends_with(".MultiPin"));
            if link && !shows_nothing {
                continue;
            }
            let sheet = self.sheets.of(t);
            let at = sheet.at((value(t.e, "x1"), far(t.e).1));
            // The symbol of a potential near by has its name already.
            if link && self.potentials.iter().any(|p| p.0 == sheet.page && p.2 == text && (p.1 .0 - at.0).hypot(p.1 .1 - at.1) <= 15.0) {
                continue;
            }
            let text = Text { at: round(at), text: text.into(), size: sheet.text(value(t.e, "height")), ..Default::default() };
            self.out.pages[sheet.page].texts.push(text);
        }
    }
}

fn main_function(p: &Part, coils: &HashSet<&str>) -> Function {
    if p.is_terminal() {
        Function::Terminal
    } else if p.is_junction() {
        Function::Junction
    } else if p.is_potential() {
        Function::Potential
    } else if p.is_coil() {
        Function::Coil
    } else {
        p.contact().filter(|_| coils.contains(p.tag.as_str())).map_or(Function::Main, Function::Contact)
    }
}

#[cfg(test)]
mod tests;
