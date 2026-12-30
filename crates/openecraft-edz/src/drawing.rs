//! DXF drawings of the EPLAN Data Portal and of manufacturers, as the graphics of a part: the elements of the drawing and
//! what EPLAN says in the attributes of its block references: connection points with their designations and descriptions,
//! frames of black boxes and fields a project fills. Coordinates are millimetres, y up as in the file.

use openecraft_core::dxf_geometry::{self as dxf, get, num, point, Entity, Geo, Tf};
use openecraft_core::geom::{p, P};
use openecraft_core::symbols::Anchor;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::{Model2d, Prim2d};
use std::collections::{BTreeSet, HashMap};

/// Attributes with the designation of the connection point a block stands for, and with its description.
const PIN_NAMES: [&str; 3] = ["Connection_Name", "17_20036", "17_20183"];
const PIN_TEXTS: [&str; 2] = ["Connection_Description", "17_20039"];
/// Attributes with the device tag.
const DEVICE: [&str; 2] = ["DT_Name", "17_20010"];
/// Attributes that say something about the project the macro was drawn in.
const OF_PROJECT: [&str; 6] = ["DT_Name", "17_20010", "Overview_Xref", "Cross_Reference", "Legend_Item", "17_20450"];
/// Attributes a project fills.
const FIELDS: [&str; 3] = ["PLC_Address", "Symbolic_Address", "Function_Text"];
/// The block of the frame of a black box.
const BOX_BLOCK: &str = "Symbol14";
/// The layer of the circles that mark connection points.
const HIDDEN: &str = "EPLAN_HIDDEN";
/// The most objects of a drawing, those of its blocks counted at every reference.
const MAX_OBJECTS: u64 = 500_000;

/// A connection point: its designation, empty when the drawing leaves it to the project, and its description.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub at: P,
    pub name: String,
    pub text: String,
}

/// An axis-parallel rectangle: the smaller and the larger corner.
pub type Area = (P, P);

#[derive(Clone, Default)]
pub struct Drawing {
    pub geo: Vec<Geo>,
    pub pins: Vec<Pin>,
    pub boxes: Vec<Area>,
    /// Fields for the project (PLC address, function text) the drawing has places for.
    pub fields: usize,
    /// Connection points whose designation is a placeholder (`<...>`) nobody filled.
    pub placeholders: usize,
    /// The device tag.
    pub device: String,
    /// Types of objects that are not read.
    pub skipped: Vec<String>,
    /// Width and height the file states for its drawing.
    pub stated: Option<(f32, f32)>,
}

/// The number between `[` and `]` after `17_20028`, or after `Connection_Name`: the connection points of one block.
fn numbered(tag: &str) -> Option<(&'static str, &str)> {
    let digits = |s: &&str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = tag.strip_prefix("Connection_Name").filter(digits) {
        return Some(("Connection_Description", n));
    }
    tag.strip_prefix("17_20028[").and_then(|s| s.strip_suffix(']')).filter(digits).map(|n| ("17_20029", n))
}

/// Places a text that hangs from its middle or its top by its baseline: [`dxf`] reads every text as standing on it.
fn on_baseline(e: &mut Entity) {
    let code = match e.first().map(|x| x.1.as_str()) {
        Some("TEXT") => 73,
        Some("ATTRIB") => 74,
        _ => return,
    };
    let down = match (num(e, code, 0.0) as i32, num(e, 72, 0.0) as i32) {
        (3, _) => 1.0,
        (2, _) | (0, 4) => 0.5,
        _ => return,
    };
    if get(e, 11).is_none() {
        return;
    }
    let (sin, cos) = num(e, 50, 0.0).to_radians().sin_cos();
    let at = point(e, 11) + p(sin, -cos) * (down * num(e, 40, 2.5));
    for (code, value) in e.iter_mut() {
        match *code {
            11 => *value = at.x.to_string(),
            21 => *value = at.y.to_string(),
            _ => {}
        }
    }
}

/// How many objects `block` draws, its blocks included.
fn cost(d: &dxf::Drawing, block: &str, depth: usize, known: &mut HashMap<(String, usize), u64>) -> u64 {
    let Some((_, ents)) = d.blocks.get(block).filter(|_| depth < 8) else { return 0 };
    if let Some(n) = known.get(&(block.to_string(), depth)) {
        return *n;
    }
    let mut n = ents.len() as u64;
    for e in ents.iter().filter(|e| matches!(e[0].1.as_str(), "INSERT" | "DIMENSION")) {
        n = n.saturating_add(cost(d, get(e, 2).unwrap_or_default(), depth + 1, known));
    }
    known.insert((block.to_string(), depth), n);
    n
}

/// Width and height by the extents in the header.
fn stated(text: &str) -> Option<(f32, f32)> {
    let corner = |name: &str| {
        let mut lines = text[text.find(name)?..].lines().skip(1).map(str::trim);
        let mut value = |code: &str| lines.next().filter(|c| *c == code).and_then(|_| lines.next()).and_then(dxf::number);
        Some((value("10")?, value("20")?))
    };
    let (a, b) = (corner("$EXTMIN")?, corner("$EXTMAX")?);
    (b.0 >= a.0 && b.1 >= a.1).then_some((b.0 - a.0, b.1 - a.1))
}

/// The straight runs of an element as points, its curves included; none for a text.
fn runs(g: &Geo) -> Vec<P> {
    match g {
        Geo::Styled(g, _) => runs(g),
        Geo::Line(a, b, _) => vec![*a, *b],
        Geo::Poly(pts, closed, _) => pts.iter().copied().chain(pts.first().copied().filter(|_| *closed)).collect(),
        Geo::Circle(c, r, _) => dxf::arc_points(*c, *r, 0.0, 360.0),
        Geo::Arc(c, r, start, sweep, _) => dxf::arc_points(*c, *r, *start, start + sweep),
        Geo::Ellipse(c, m, ratio, _) => dxf::ellipse_points(*c, *m, *ratio, 0.0, std::f32::consts::TAU),
        Geo::Text { .. } => Vec::new(),
    }
}

/// The rectangle around points.
pub fn around(points: impl IntoIterator<Item = P>) -> Option<Area> {
    points.into_iter().filter(|q| q.x.is_finite() && q.y.is_finite()).fold(None, |b: Option<Area>, q| {
        let (a, c) = b.unwrap_or((q, q));
        Some((p(a.x.min(q.x), a.y.min(q.y)), p(c.x.max(q.x), c.y.max(q.y))))
    })
}

/// The rectangle an element covers: that of a circle exactly.
fn area(g: &Geo) -> Option<Area> {
    match g {
        Geo::Styled(g, _) => area(g),
        Geo::Circle(c, r, _) => Some((*c - p(*r, *r), *c + p(*r, *r))),
        g => around(runs(g)),
    }
}

/// Width and height of a rectangle.
pub fn size(a: Area) -> (f32, f32) {
    (a.1.x - a.0.x, a.1.y - a.0.y)
}

fn within(q: P, (a, b): Area, by: f32) -> bool {
    q.x >= a.x - by && q.x <= b.x + by && q.y >= a.y - by && q.y <= b.y + by
}

impl Drawing {
    pub fn read(bytes: &[u8]) -> Result<Drawing, String> {
        let text = crate::decode_text(bytes);
        let mut d = dxf::parse(&text)?;
        if d.entities.is_empty() {
            return Err(tr("The drawing is empty").into());
        }
        d.entities.iter_mut().chain(d.blocks.values_mut().flat_map(|b| &mut b.1)).for_each(on_baseline);
        let mut known = HashMap::new();
        let objects = d.entities.iter().fold(0u64, |n, e| n.saturating_add(1 + if e[0].1 == "INSERT" { cost(&d, get(e, 2).unwrap_or_default(), 0, &mut known) } else { 0 }));
        if objects > MAX_OBJECTS {
            return Err(tr_fmt!("The drawing has more than {} objects", MAX_OBJECTS));
        }
        let unit = Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0));
        let mut out = Drawing { stated: stated(&text).map(|(w, h)| (w * d.unit, h * d.unit)), ..Drawing::default() };
        let mut skipped = BTreeSet::new();
        let mut elements = |ents: &[Entity]| {
            let mut found = Vec::new();
            dxf::entities_looked(&d, ents, unit, 0, "0", &mut found, &mut skipped);
            found.retain(|(layer, g)| layer != HIDDEN || matches!(g, Geo::Text { .. }));
            found.into_iter().map(|(_, g)| g).filter(|g| match g {
                Geo::Text { pos, text, .. } => pos.x.is_finite() && pos.y.is_finite() && !text.trim().is_empty(),
                g => area(g).is_some(),
            }).collect::<Vec<Geo>>()
        };
        let mut k = 0;
        let (mut free, mut tagged) = (Vec::new(), Vec::new());
        while k < d.entities.len() {
            let from = k;
            k += 1;
            match d.entities[from][0].1.as_str() {
                "POLYLINE" => {
                    while k < d.entities.len() && matches!(d.entities[k][0].1.as_str(), "VERTEX" | "SEQEND") {
                        k += 1;
                    }
                    free.extend(elements(&d.entities[from..k]));
                }
                "INSERT" => {
                    let e = &d.entities[from];
                    while k < d.entities.len() && d.entities[k][0].1 == "ATTRIB" {
                        k += 1;
                    }
                    let mut own = elements(std::slice::from_ref(e));
                    if get(e, 2).unwrap_or_default().contains(BOX_BLOCK) {
                        out.boxes.extend(around(own.iter().flat_map(runs)).filter(|b| b.1.x > b.0.x));
                        own.clear();
                    }
                    for a in out.attributes(unit.apply(point(e, 10)), &d.entities[from + 1..k], &own, |a| elements(std::slice::from_ref(a))) {
                        tagged.push(a);
                    }
                    free.extend(own);
                }
                _ => free.extend(elements(&d.entities[from..k])),
            }
        }
        // Under a drawing stand its macro, the kind of representation, the variant and the date.
        let names: Vec<P> = free.iter().filter_map(|g| match g {
            Geo::Text { pos, text, .. } if text.trim().to_lowercase().ends_with(".ema") => Some(*pos),
            _ => None,
        }).collect();
        free.retain(|g| !matches!(g, Geo::Text { pos, .. } if names.iter().any(|n| (pos.x - n.x).abs() < 0.5 && pos.y <= n.y + 0.5 && pos.y >= n.y - 20.0)));
        free.extend(tagged);
        out.geo = free;
        out.skipped = skipped.into_iter().collect();
        Ok(out)
    }

    /// Reads the attributes of a block reference at `at` with the graphics `own`; gives the texts they show.
    fn attributes(&mut self, at: P, attributes: &[Entity], own: &[Geo], mut shown: impl FnMut(&Entity) -> Vec<Geo>) -> Vec<Geo> {
        let value = |tag: &str| attributes.iter().rev().find(|a| get(a, 2) == Some(tag)).and_then(|a| get(a, 1)).filter(|v| !v.is_empty());
        if let Some(tag) = DEVICE.iter().rev().find_map(|t| value(t)) {
            self.device = tag.to_string();
        }
        if let Some(name) = PIN_NAMES.iter().find_map(|t| value(t)) {
            let text = PIN_TEXTS.iter().find_map(|t| value(t)).unwrap_or_default().trim().to_string();
            self.pin(at, name.replace(" R:", "").trim(), text);
        }
        let ends: Vec<P> = own.iter().filter(|g| !matches!(g, Geo::Styled(g, _) if matches!(**g, Geo::Circle(..)))).flat_map(runs).collect();
        let mut out = Vec::new();
        for a in attributes {
            let (tag, text) = (get(a, 2).unwrap_or_default(), get(a, 1).unwrap_or_default());
            let texts = shown(a);
            if let Some((described, n)) = numbered(tag) {
                let description = value(&if described == "17_20029" { format!("{described}[{n}]") } else { format!("{described}{n}") });
                if text.is_empty() && description.is_none() {
                    continue;
                }
                // The point is the end of a line next to the designation.
                let aligned = num(a, 72, 0.0) != 0.0 || num(a, 74, 0.0) != 0.0;
                let label = if aligned && get(a, 11).is_some() { point(a, 11) } else { point(a, 10) };
                let end = ends.iter().copied().min_by(|p, q| p.dist(label).total_cmp(&q.dist(label))).unwrap_or(label);
                let name = if text.is_empty() { description.unwrap_or_default() } else { text };
                self.pin(end, name.trim(), description.or_else(|| value("Connection_Description")).unwrap_or_default().to_string());
                continue;
            }
            let hidden = num(a, 70, 0.0) as i32 & 1 != 0;
            if !hidden && text.is_empty() && FIELDS.iter().any(|f| tag.starts_with(f)) {
                self.fields += 1;
            }
            let of_pin = PIN_NAMES.iter().chain(&PIN_TEXTS).chain(&["17_20028[", "17_20029["]).any(|t| tag.starts_with(t));
            if !hidden && !text.is_empty() && !of_pin && !OF_PROJECT.contains(&tag) {
                out.extend(texts);
            }
        }
        out
    }

    fn pin(&mut self, at: P, name: &str, text: String) {
        if !at.x.is_finite() || !at.y.is_finite() {
            return;
        }
        let placeholder = name.len() > 2 && name.starts_with('<') && name.ends_with('>') && !name[1..name.len() - 1].contains(['<', '>']);
        self.placeholders += usize::from(placeholder);
        self.pins.push(Pin { at, name: if placeholder { String::new() } else { name.to_string() }, text });
    }

    /// The rectangle the graphics cover, without the texts.
    pub fn bounds(&self) -> Option<Area> {
        around(self.geo.iter().filter_map(area).flat_map(|(a, b)| [a, b]))
    }

    /// The elements in `inside`; a line or an outline that leaves it keeps the runs that lie in it.
    pub fn clip(&self, inside: impl Fn(P) -> bool) -> Vec<Geo> {
        let mut out = Vec::new();
        for g in &self.geo {
            let whole = match g {
                Geo::Text { pos, .. } => inside(*pos),
                g => runs(g).into_iter().all(&inside),
            };
            if whole {
                out.push(g.clone());
                continue;
            }
            let (plain, look) = (g.clone().plain(), g.look());
            if !matches!(plain, Geo::Line(..) | Geo::Poly(..) | Geo::Arc(..)) {
                continue;
            }
            let points = runs(&plain);
            for run in points.split(|q| !inside(*q)).filter(|r| r.len() > 1) {
                out.push(Geo::Styled(Box::new(Geo::Poly(run.to_vec(), false, false)), dxf::Look { fill: false, ..look }));
            }
        }
        out
    }

    /// The front view of the device in the drawing. A drawing on a sheet (a frame of a standard size around it) shows more
    /// than that: the front view is then the largest connected part that is no sheet, of the size `wanted` if it is known.
    /// None when no part has that size.
    pub fn front(&self, wanted: Option<(f32, f32)>) -> Option<Drawing> {
        let mut pieces: Vec<Area> = Vec::new();
        for g in &self.geo {
            match g.clone().plain() {
                g @ Geo::Circle(..) => pieces.extend(area(&g)),
                g => pieces.extend(runs(&g).windows(2).filter_map(|w| around(w.iter().copied()))),
            }
        }
        let parts = connected(pieces);
        if !parts.iter().any(|b| is_sheet(*b)) {
            return Some(self.clone());
        }
        let fits = |b: &Area| {
            let (w, h) = size(*b);
            wanted.is_none_or(|(a, c)| (w - a).abs() <= (0.03 * a).max(2.0) && (h - c).abs() <= (0.03 * c).max(2.0))
        };
        let best = parts.into_iter().filter(|b| !is_sheet(*b) && fits(b)).max_by(|a, b| (size(*a).0 * size(*a).1).total_cmp(&(size(*b).0 * size(*b).1)))?;
        let geo = self.clip(|q| within(q, best, 0.5)).into_iter().filter(|g| !matches!(g, Geo::Text { .. })).collect();
        Some(Drawing { geo, ..Drawing::default() })
    }

    /// The drawing as the front view of a part.
    pub fn model(&self) -> Option<Model2d> {
        let (a, b) = self.bounds()?;
        let round = |v: f32| (v * 1000.0).round() / 1000.0;
        let at = |q: P| [round(q.x - a.x), round(b.y - q.y)];
        let prims = self.geo.iter().map(|g| {
            let fill = g.look().fill;
            match g.clone().plain() {
                Geo::Line(p, q, _) => Prim2d::Line { a: at(p), b: at(q) },
                Geo::Circle(c, r, _) => Prim2d::Circle { c: at(c), r: round(r), fill },
                Geo::Text { pos, text, height, align, .. } => {
                    // A front view writes to the right of its point only.
                    let width = openecraft_core::text::drawn_width(&text, height, false);
                    let left = match align {
                        Anchor::Left => 0.0,
                        Anchor::Center => width / 2.0,
                        Anchor::Right => width,
                    };
                    Prim2d::Text { pos: at(p(pos.x - left, pos.y)), text, size: round(height) }
                }
                Geo::Poly(pts, closed, _) => Prim2d::Polyline { pts: pts.into_iter().map(at).collect(), closed, fill },
                g => Prim2d::Polyline { pts: runs(&g).into_iter().map(at).collect(), closed: false, fill },
            }
        }).collect();
        let (w, h) = size((a, b));
        Some(Model2d { width: round(w), height: round(h), prims })
    }

    /// The drawing is a sheet: as large as one, or with the texts of a title block.
    pub fn is_sheet(&self) -> bool {
        const SHEETS: [(f32, f32); 5] = [(420.0, 297.0), (297.0, 210.0), (594.0, 420.0), (841.0, 594.0), (1189.0, 841.0)];
        let Some((w, h)) = self.bounds().map(size) else { return false };
        let (w, h) = (w.max(h), w.min(h));
        let near = |v: f32, of: f32| (v - of).abs() <= of * 0.03;
        SHEETS.iter().any(|s| near(w, s.0) && near(h, s.1))
            || self.geo.iter().any(|g| matches!(g, Geo::Text { text, .. } if is_title(&text.to_lowercase())))
    }
}

/// A text of a title block: the scale or the paper size.
fn is_title(text: &str) -> bool {
    let word = |w: &str| text.split(|c: char| !c.is_alphanumeric()).any(|t| t == w);
    let paper = |k: usize| text.get(k..).and_then(|t| t.strip_prefix("din a")).is_some_and(|t| t.starts_with(|c: char| ('0'..='4').contains(&c)) && !t[1..].starts_with(char::is_alphanumeric));
    word("scale") || word("maßstab") || word("massstab") || text.contains("ident.-no") || text.match_indices("din a").any(|(k, _)| paper(k))
}

/// A frame of an ISO sheet.
fn is_sheet(b: Area) -> bool {
    const SHEETS: [(f32, f32); 5] = [(210.0, 148.0), (297.0, 210.0), (420.0, 297.0), (594.0, 420.0), (841.0, 594.0)];
    let (w, h) = size(b);
    let near = |v: f32, of: f32| (v - of).abs() < 3.0;
    SHEETS.iter().any(|s| (near(w, s.0) && near(h, s.1)) || (near(w, s.1) && near(h, s.0)))
}

/// The rectangles around the groups of rectangles that touch.
fn connected(mut pieces: Vec<Area>) -> Vec<Area> {
    const NEAR: f32 = 0.3;
    pieces.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut parent: Vec<usize> = (0..pieces.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..pieces.len() {
        let a = pieces[i];
        for (j, b) in pieces.iter().enumerate().skip(i + 1) {
            if b.0.x > a.1.x + NEAR {
                break;
            }
            if b.0.y <= a.1.y + NEAR && b.1.y >= a.0.y - NEAR {
                let (r, s) = (root(&mut parent, i), root(&mut parent, j));
                parent[r] = s;
            }
        }
    }
    let mut out: HashMap<usize, Area> = HashMap::new();
    for (i, b) in pieces.iter().enumerate() {
        let a = out.entry(root(&mut parent, i)).or_insert(*b);
        *a = (p(a.0.x.min(b.0.x), a.0.y.min(b.0.y)), p(a.1.x.max(b.1.x), a.1.y.max(b.1.y)));
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{PIN_BLOCK, attribute, dxf, line, pin, rectangle};
