//! A drawing: its blocks with their attributes, and the lines, arcs and texts between them.

use crate::geometry::{distance, Place};
use crate::names;
use acadrust::entities::{AttachmentPoint, BoundaryEdge};
use acadrust::io::dwg::DwgReader;
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReadOptions, EntityType};
use openecraft_core::symbols::Anchor;
use openecraft_import::model::Point;
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::io::Cursor;

/// Copies of one block in rows and columns; more are damage.
const COPIES: usize = 10_000;
/// Blocks inside blocks.
const DEPTH: usize = 8;

pub struct Attribute {
    pub tag: String,
    pub value: String,
    pub at: Point,
    pub height: f64,
    pub angle: f64,
    pub invisible: bool,
}

pub struct Insert {
    pub id: String,
    pub block: String,
    pub at: Point,
    pub scale: Point,
    pub angle: f64,
    pub attributes: Vec<Attribute>,
    /// The last attribute of each tag.
    pub by_tag: BTreeMap<String, usize>,
    place: Place,
    record: String,
}

impl Insert {
    pub fn has(&self, tag: &str) -> bool {
        self.by_tag.contains_key(tag)
    }

    /// The value of an attribute. A fixed device tag is in `TAG1F`.
    pub fn value(&self, tag: &str) -> &str {
        let value = self.by_tag.get(tag).map_or("", |&i| &self.attributes[i].value);
        if value.is_empty() && tag == "TAG1" { self.value("TAG1F") } else { value }
    }

    /// Its connection points in their order.
    pub fn points(&self) -> Vec<Pin> {
        let mut out: Vec<Pin> = self.by_tag.iter().filter_map(|(tag, &i)| {
            let (direction, number) = names::connection_point(tag)?;
            Some(Pin { number: number.to_owned(), direction, at: self.attributes[i].at, name: self.value(&format!("TERM{number}")).to_owned() })
        }).collect();
        out.sort_by(|a, b| (&a.number, a.direction).cmp(&(&b.number, b.direction)));
        out
    }
}

#[derive(Clone)]
pub struct Pin {
    pub number: String,
    /// 1 right, 2 up, 4 left, 8 down; 0: any.
    pub direction: u8,
    pub at: Point,
    pub name: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Line,
    Open,
    Closed,
    Area,
}

pub struct Line {
    pub id: String,
    /// The piece of a polyline, from 1; 0: a line of its own.
    pub piece: usize,
    pub layer: String,
    pub a: Point,
    pub b: Point,
}

pub struct Arc {
    pub line: Line,
    pub radius: f64,
}

pub struct Label {
    pub at: Point,
    pub text: String,
    pub height: f64,
    pub angle: f64,
    pub anchor: Option<Anchor>,
    pub vertical: &'static str,
    /// The attribute it is the value of.
    pub tag: String,
}

/// What a page or a symbol shows.
pub enum Shown {
    Curve(Curve, Vec<Point>),
    Label(Label),
}

pub struct Drawing {
    doc: CadDocument,
    model: Vec<Handle>,
    pub inserts: Vec<Insert>,
    pub lines: Vec<Line>,
    pub arcs: Vec<Arc>,
    /// The layers of the wires; `None` without a `WD_M` block that names them.
    pub wire_layers: Option<Vec<String>>,
    /// The `WD_M` block with the settings of the drawing.
    pub settings: Option<usize>,
    /// Objects with an order of wires of their own (`VIA_WD_WSEQ`).
    pub sequences: usize,
    /// Kinds of objects nothing is read of.
    pub unread: BTreeMap<String, usize>,
}

fn flat(v: Vector3) -> Point {
    (v.x, v.y)
}

fn id(handle: Handle) -> String {
    format!("{:x}", handle.value())
}

/// `%%c`, `%%d` and `%%p` as their signs.
fn signs(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("%%") {
        out.push_str(&rest[..i]);
        let mut after = rest[i + 2..].chars();
        match after.next().map(|c| c.to_ascii_lowercase()) {
            Some('c') => out.push('Ø'),
            Some('d') => out.push('°'),
            Some('p') => out.push('±'),
            Some('%') => out.push('%'),
            _ => {
                out.push_str("%%");
                after = rest[i + 2..].chars();
            }
        }
        rest = after.as_str();
    }
    out + rest
}

/// A formatted text without its codes.
fn unformatted(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => {}
            '\\' => match chars.next() {
                Some('P' | 'N') => out.push('\n'),
                Some('~') => out.push('\u{a0}'),
                Some(c @ ('\\' | '{' | '}')) => out.push(c),
                Some('S') => out.extend(chars.by_ref().take_while(|&c| c != ';').map(|c| if matches!(c, '#' | '^') { '/' } else { c })),
                Some('A' | 'C' | 'c' | 'F' | 'f' | 'H' | 'Q' | 'T' | 'W' | 'p') => {
                    chars.by_ref().find(|&c| c == ';');
                }
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'X') | None => {}
                Some(c) => out.extend(['\\', c]),
            },
            c => out.push(c),
        }
    }
    out
}

/// Points of an ellipse with its half axes `u` and `v`, a circle too.
fn ellipse(center: Point, u: Point, v: Point, from: f64, to: f64) -> Vec<Point> {
    let to = if to < from { to + TAU } else { to };
    // A damaged drawing may state any angle: once around is all of it.
    let to = from + (to - from).clamp(0.0, TAU);
    let n = (((to - from) / (PI / 16.0)) as usize).max(8);
    (0..=n).map(|k| {
        let (s, c) = (from + (to - from) * k as f64 / n as f64).sin_cos();
        (center.0 + u.0 * c + v.0 * s, center.1 + u.1 * c + v.1 * s)
    }).collect()
}

fn circle(center: Point, r: f64, from: f64, to: f64) -> Vec<Point> {
    ellipse(center, (r, 0.0), (0.0, r), from, to)
}

/// The pieces of a polyline: straight, or bent by the tangent of a quarter of its angle.
fn polyline(points: &[(Point, f64)], closed: bool) -> Vec<(Curve, Vec<Point>)> {
    let ends = points.iter().skip(1).chain(points.first().filter(|_| closed));
    points.iter().zip(ends).map(|(&(a, bulge), &(b, _))| {
        let d = distance(a, b);
        if bulge.abs() <= 1e-9 || d <= 1e-9 {
            return (Curve::Line, vec![a, b]);
        }
        let angle = 4.0 * bulge.atan();
        let radius = d / (2.0 * (angle / 2.0).sin());
        let h = radius * (angle / 2.0).cos() / d;
        let center = ((a.0 + b.0) / 2.0 - (b.1 - a.1) * h, (a.1 + b.1) / 2.0 + (b.0 - a.0) * h);
        let start = (a.1 - center.1).atan2(a.0 - center.0);
        (Curve::Open, (0..=8).map(|k| {
            let (s, c) = (start + angle * f64::from(k) / 8.0).sin_cos();
            (center.0 + radius.abs() * c, center.1 + radius.abs() * s)
        }).collect())
    }).collect()
}

/// Points of a spline by its control points (de Boor).
fn spline(degree: usize, knots: &[f64], control: &[Point], weights: &[f64]) -> Option<Vec<Point>> {
    if degree == 0 || control.len() <= degree || knots.len() != control.len() + degree + 1 {
        return None;
    }
    let weight = |i: usize| if weights.len() == control.len() { weights[i] } else { 1.0 };
    let mut out = Vec::new();
    for span in (degree..control.len()).filter(|&i| knots[i + 1] > knots[i]) {
        for step in 0..=8 {
            if step == 0 && !out.is_empty() {
                continue;
            }
            let t = knots[span] + (knots[span + 1] - knots[span]) * f64::from(step) / 8.0;
            let mut d: Vec<[f64; 3]> = (0..=degree).map(|j| {
                let i = span - degree + j;
                [control[i].0 * weight(i), control[i].1 * weight(i), weight(i)]
            }).collect();
            for r in 1..=degree {
                for j in (r..=degree).rev() {
                    let i = span - degree + j;
                    let a = (t - knots[i]) / (knots[i + degree + 1 - r] - knots[i]);
                    d[j] = [0, 1, 2].map(|k| (1.0 - a) * d[j - 1][k] + a * d[j][k]);
                }
            }
            let [x, y, w] = d[degree];
            out.push((x / w, y / w));
        }
    }
    Some(out)
}

/// The curves of an object in its own coordinates; `None` for an object without any.
fn curves(e: &EntityType) -> Option<Vec<(Curve, Vec<Point>)>> {
    let of = |points: &[Vector3]| points.iter().map(|&p| flat(p)).collect::<Vec<_>>();
    Some(match e {
        EntityType::Line(l) => vec![(Curve::Line, vec![flat(l.start), flat(l.end)])],
        EntityType::LwPolyline(p) => polyline(&p.vertices.iter().map(|v| ((v.location.x, v.location.y), v.bulge)).collect::<Vec<_>>(), p.is_closed),
        EntityType::Polyline2D(p) => polyline(&p.vertices.iter().map(|v| (flat(v.location), v.bulge)).collect::<Vec<_>>(), p.is_closed()),
        EntityType::Polyline(p) => polyline(&p.vertices.iter().map(|v| (flat(v.location), 0.0)).collect::<Vec<_>>(), p.is_closed()),
        EntityType::Leader(l) => polyline(&l.vertices.iter().map(|&v| (flat(v), 0.0)).collect::<Vec<_>>(), false),
        EntityType::Arc(a) => vec![(Curve::Open, circle(flat(a.center), a.radius, a.start_angle, a.end_angle))],
        EntityType::Circle(c) => vec![(Curve::Closed, circle(flat(c.center), c.radius, 0.0, TAU))],
        EntityType::Ellipse(l) => {
            let u = flat(l.major_axis);
            let v = (-u.1 * l.minor_axis_ratio, u.0 * l.minor_axis_ratio);
            vec![(if l.is_full() { Curve::Closed } else { Curve::Open }, ellipse(flat(l.center), u, v, l.start_parameter, l.end_parameter))]
        }
        EntityType::Spline(s) => {
            let points = spline(usize::try_from(s.degree).unwrap_or(0), &s.knots, &of(&s.control_points), &s.weights).unwrap_or_else(|| of(&s.fit_points));
            if points.len() < 2 {
                return None;
            }
            vec![(Curve::Open, points)]
        }
        EntityType::Solid(s) => vec![(Curve::Area, [s.first_corner, s.second_corner, s.fourth_corner, s.third_corner, s.first_corner].map(flat).to_vec())],
        EntityType::Hatch(h) if h.is_solid => {
            let areas: Vec<_> = h.paths.iter().filter_map(|path| {
                let mut points: Vec<Point> = Vec::new();
                for edge in &path.edges {
                    match edge {
                        BoundaryEdge::Line(l) => points.extend([(l.start.x, l.start.y), (l.end.x, l.end.y)]),
                        BoundaryEdge::Polyline(p) => points.extend(polyline(&p.vertices.iter().map(|v| ((v.x, v.y), v.z)).collect::<Vec<_>>(), true).into_iter().flat_map(|c| c.1)),
                        BoundaryEdge::CircularArc(a) if path.edges.len() == 1 => points.extend(circle((a.center.x, a.center.y), a.radius, 0.0, TAU)),
                        _ => return None,
                    }
                }
                points.dedup();
                (points.len() > 2).then(|| {
                    points.push(points[0]);
                    (Curve::Area, points)
                })
            }).collect();
            if areas.len() < h.paths.len() || areas.is_empty() {
                return None;
            }
            areas
        }
        _ => return None,
    })
}

fn label(e: &EntityType) -> Option<Label> {
    let new = |at, text: String, height, angle, anchor, vertical| Label { at, text: signs(&text).trim().to_owned(), height, angle, anchor, vertical, tag: String::new() };
    Some(match e {
        EntityType::Text(t) => new(flat(t.insertion_point), t.value.clone(), t.height, t.rotation, None, ""),
        EntityType::MText(t) => {
            use AttachmentPoint::*;
            let anchor = match t.attachment_point {
                TopCenter | MiddleCenter | BottomCenter => Some(Anchor::Center),
                TopRight | MiddleRight | BottomRight => Some(Anchor::Right),
                _ => None,
            };
            let vertical = match t.attachment_point {
                TopLeft | TopCenter | TopRight => "Top",
                MiddleLeft | MiddleCenter | MiddleRight => "Middle",
                _ => "Bottom",
            };
            new(flat(t.insertion_point), unformatted(&t.value), t.height, t.rotation, anchor, vertical)
        }
        _ => return None,
    })
}

fn invisible(e: &EntityType) -> bool {
    e.common().invisible
}

/// The name of a block for people: characters are masked in some (`_x002d_`).
fn unmasked(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some(i) = rest.find("_x") {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 2..i + 6).filter(|_| rest.get(i + 6..i + 7) == Some("_")).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match code {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[i + 2..];
            }
        }
    }
    (out + rest).trim().to_owned()
}

impl Drawing {
    pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
        let read = DwgReader::from_stream(Cursor::new(bytes.to_vec())).read();
        let doc = read.or_else(|e| match DwgReader::from_stream_with_options(Cursor::new(bytes.to_vec()), DwgReadOptions::failsafe()).read() {
            Ok(doc) if doc.entities().next().is_some() => Ok(doc),
            _ => Err(e.to_string()),
        })?;
        let model = doc.block_records.iter().filter(|b| b.name.to_lowercase().starts_with("*model_space")).flat_map(|b| b.entity_handles.iter().copied()).collect();
        let mut out = Drawing { doc, model, inserts: Vec::new(), lines: Vec::new(), arcs: Vec::new(), wire_layers: None, settings: None, sequences: 0, unread: BTreeMap::new() };
        let sequence = out.doc.app_ids.get("VIA_WD_WSEQ").map(|a| a.handle.value());
        for &h in &out.model {
            let Some(e) = out.doc.get_entity(h) else { continue };
            let layer = e.common().layer.to_uppercase();
            match e {
                EntityType::Insert(i) => {
                    let has = |x: &acadrust::xdata::ExtendedData| x.get_record("VIA_WD_WSEQ").is_some() || sequence.is_some_and(|s| x.raw_dwg_eed.iter().any(|(app, _)| *app == s));
                    out.sequences += usize::from(has(&i.common.extended_data)) + i.attributes.iter().filter(|a| has(&a.common.extended_data)).count();
                    let (columns, rows) = (usize::from(i.column_count).max(1), usize::from(i.row_count).max(1));
                    let copies = if columns * rows > COPIES { 1 } else { columns * rows };
                    for copy in 0..copies {
                        let (s, c) = i.rotation.sin_cos();
                        let (dx, dy) = ((copy % columns) as f64 * i.column_spacing, (copy / columns) as f64 * i.row_spacing);
                        let at = (i.insert_point.x + c * dx - s * dy, i.insert_point.y + s * dx + c * dy);
                        let scale = (i.x_scale(), i.y_scale());
                        // The attributes of copies stand at the first of them.
                        let attributes: Vec<Attribute> = i.attributes.iter().filter(|_| copy == 0).map(|a| Attribute { tag: a.tag.to_uppercase(), value: a.value.trim().to_owned(), at: flat(a.insertion_point), height: a.height, angle: a.rotation, invisible: a.flags.invisible || a.common.invisible }).collect();
                        let by_tag = attributes.iter().enumerate().map(|(i, a)| (a.tag.clone(), i)).collect();
                        let id = if copy == 0 { id(h) } else { format!("{}#{}", id(h), copy + 1) };
                        out.inserts.push(Insert { id, block: unmasked(&i.block_name), at, scale, angle: i.rotation, attributes, by_tag, place: Place::new(at, scale, i.rotation, out.base(&i.block_name)), record: i.block_name.clone() });
                    }
                }
                EntityType::Arc(a) => {
                    let end = |angle: f64| (a.center.x + a.radius * angle.cos(), a.center.y + a.radius * angle.sin());
                    out.arcs.push(Arc { line: Line { id: id(h), piece: 0, layer, a: end(a.start_angle), b: end(a.end_angle) }, radius: a.radius });
                }
                EntityType::Line(_) | EntityType::LwPolyline(_) | EntityType::Polyline2D(_) | EntityType::Polyline(_) => {
                    let straight: Vec<Vec<Point>> = curves(e).into_iter().flatten().filter(|c| c.0 == Curve::Line).map(|c| c.1).collect();
                    let one = straight.len() == 1;
                    out.lines.extend(straight.into_iter().enumerate().map(|(k, p)| Line { id: id(h), piece: if one { 0 } else { k + 1 }, layer: layer.clone(), a: p[0], b: p[1] }));
                }
                _ => {}
            }
        }
        out.settings = out.inserts.iter().position(|i| i.block.eq_ignore_ascii_case("WD_M"));
        let layers = out.setting("WIRELAYS").split([';', ',']).map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        out.wire_layers = Some(layers).filter(|l| !l.is_empty());
        Ok(out)
    }

    /// Whether its header names the inch as its unit.
    pub fn is_in_inches(&self) -> bool {
        self.doc.header.insertion_units == 1
    }

    /// A value of the settings of the drawing.
    pub fn setting(&self, tag: &str) -> &str {
        self.settings.map_or("", |i| self.inserts[i].value(tag))
    }

    pub fn is_wire_layer(&self, layer: &str) -> bool {
        self.wire_layers.iter().flatten().any(|pattern| names::fits(pattern, layer))
    }

    fn base(&self, block: &str) -> Point {
        let record = self.doc.block_records.get(block);
        match record.and_then(|r| self.doc.get_entity(r.block_entity_handle)) {
            Some(EntityType::Block(b)) => flat(b.base_point),
            _ => (0.0, 0.0),
        }
    }

    fn table_block<'a>(&'a self, t: &'a acadrust::entities::Table) -> Option<&'a str> {
        let known = Some(t.block_name.as_str()).filter(|n| self.doc.block_records.get(n).is_some());
        known.or_else(|| self.doc.block_records.iter().find(|b| Some(b.handle) == t.block_record_handle).map(|b| b.name.as_str()))
    }

    /// What a block shows at `place`, with the blocks inside it.
    fn block(&self, name: &str, place: Place, depth: usize, out: &mut Vec<Shown>, unread: &mut BTreeMap<String, usize>) {
        let Some(record) = self.doc.block_records.get(name) else { return };
        for e in record.entity_handles.iter().filter_map(|&h| self.doc.get_entity(h)).filter(|e| !invisible(e)) {
            self.shown(e, place, depth, out, unread);
        }
    }

    fn shown(&self, e: &EntityType, place: Place, depth: usize, out: &mut Vec<Shown>, unread: &mut BTreeMap<String, usize>) {
        match e {
            EntityType::Insert(i) if depth < DEPTH => {
                let (columns, rows) = (usize::from(i.column_count).max(1), usize::from(i.row_count).max(1));
                for copy in 0..if columns * rows > COPIES { 1 } else { columns * rows } {
                    let (s, c) = i.rotation.sin_cos();
                    let (dx, dy) = ((copy % columns) as f64 * i.column_spacing, (copy / columns) as f64 * i.row_spacing);
                    let at = (i.insert_point.x + c * dx - s * dy, i.insert_point.y + s * dx + c * dy);
                    self.block(&i.block_name, place.of(&Place::new(at, (i.x_scale(), i.y_scale()), i.rotation, self.base(&i.block_name))), depth + 1, out, unread);
                }
            }
            // Its block is drawn in the coordinates of the page.
            EntityType::Dimension(d) if depth < DEPTH => self.block(&d.base().block_name, place, depth + 1, out, unread),
            EntityType::Table(t) if depth < DEPTH && self.table_block(t).is_some() => {
                let angle = t.horizontal_direction.y.atan2(t.horizontal_direction.x);
                self.block(self.table_block(t).unwrap_or(""), place.of(&Place::new(flat(t.insertion_point), (1.0, 1.0), angle, (0.0, 0.0))), depth + 1, out, unread);
            }
            EntityType::AttributeDefinition(_) | EntityType::AttributeEntity(_) | EntityType::Viewport(_) | EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Point(_) => {}
            // It only hides what is behind it.
            EntityType::Wipeout(_) => {}
            e => {
                if let Some(mut l) = label(e) {
                    l.at = place.at(l.at);
                    l.angle += place.angle;
                    if !l.text.is_empty() {
                        out.push(Shown::Label(l));
                    }
                } else if let Some(c) = curves(e) {
                    out.extend(c.into_iter().map(|(kind, points)| Shown::Curve(kind, points.into_iter().map(|p| place.at(p)).collect())));
                } else {
                    let name = format!("{e:?}");
                    *unread.entry(name.split(['(', ' ', '{']).next().unwrap_or("").to_owned()).or_default() += 1;
                }
            }
        }
    }

    /// What a block shows in the coordinates of the drawing, its attributes last.
    pub fn of_insert(&self, insert: &Insert, unread: &mut BTreeMap<String, usize>) -> Vec<Shown> {
        let mut out = Vec::new();
        self.block(&insert.record, insert.place, 0, &mut out, unread);
        out.extend(insert.attributes.iter().filter(|a| !a.invisible && !a.value.is_empty()).map(|a| Shown::Label(Label { at: a.at, text: signs(&a.value), height: a.height, angle: a.angle, anchor: None, vertical: "", tag: a.tag.clone() })));
        out
    }

    /// What the drawing shows besides its blocks and the objects `wires` draw.
    pub fn others(&self, wires: &dyn Fn(&str) -> bool, unread: &mut BTreeMap<String, usize>) -> Vec<Shown> {
        let mut out = Vec::new();
        for &h in &self.model {
            if let Some(e) = self.doc.get_entity(h).filter(|e| !matches!(e, EntityType::Insert(_)) && !invisible(e)) {
                if !wires(&id(h)) {
                    self.shown(e, Place::HERE, 0, &mut out, unread);
                }
            }
        }
        out
    }

    /// All its texts, for finding the encoding of a file beside it.
    pub fn texts(&self) -> impl Iterator<Item = String> + '_ {
        let values = self.inserts.iter().flat_map(|i| i.attributes.iter().map(|a| a.value.clone()));
        values.chain(self.model.iter().filter_map(|&h| label(self.doc.get_entity(h)?)).map(|l| l.text))
    }
}
