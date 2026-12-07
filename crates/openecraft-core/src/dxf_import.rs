//! DXF import (ASCII DXF, R12 … 2018): an old drawing as graphics on a new schematic
//! page – lines, polylines (their bulges as arcs), circles, arcs, ellipses, splines,
//! texts and block references (also those of dimensions) on the layers of the drawing,
//! scaled to fit the drawing area of the page. Circles, arcs and ellipses stay such
//! shapes; splines and parts of ellipses become polylines along the curve.

use openecraft_i18n::tr;
use crate::geom::{p, P};
use crate::model::*;
use crate::symbols::Anchor;
use std::collections::{BTreeSet, HashMap};

pub mod title_block;

/// Drawing elements in DXF coordinates (y up).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Geo {
    Line(P, P, bool),
    /// Straight segments through the points, closed back to the first.
    Poly(Vec<P>, bool, bool),
    Circle(P, f32, bool),
    /// Centre, radius, start angle and sweep in degrees, counter-clockwise.
    Arc(P, f32, f32, f32, bool),
    /// Centre, end of the major axis from the centre and the ratio of the minor axis.
    Ellipse(P, P, f32, bool),
    Text { pos: P, text: String, height: f32, angle: f32, align: Anchor },
}

/// A layer of the drawing's layer table.
pub(crate) struct DxfLayer {
    pub(crate) name: String,
    pub(crate) visible: bool,
    locked: bool,
    pub(crate) print: bool,
    pub(crate) color: Option<[u8; 3]>,
    /// Line weight in mm (370 in 1/100 mm); `None`: the default.
    weight: Option<f32>,
}

type Entity = Vec<(i32, String)>;

#[derive(Default)]
struct Drawing {
    entities: Vec<Entity>,
    blocks: HashMap<String, (P, Vec<Entity>)>,
    layers: Vec<DxfLayer>,
    /// Drawing units in mm ($INSUNITS), 1 if unknown.
    unit: f32,
}

fn pairs(text: &str) -> Result<Vec<(i32, String)>, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 2 {
        return Err(tr("Not a DXF file").into());
    }
    let mut out = Vec::with_capacity(lines.len() / 2);
    for c in lines.chunks(2) {
        let Some(v) = c.get(1) else { break };
        let code = c[0].trim().parse::<i32>().map_err(|_| tr("Not a DXF file (binary DXF is not supported)").to_string())?;
        out.push((code, v.trim_end_matches('\r').to_string()));
    }
    Ok(out)
}

fn parse(text: &str) -> Result<Drawing, String> {
    let all = pairs(text.trim_start_matches('\u{feff}'))?;
    if !all.iter().any(|(c, v)| *c == 0 && v.trim() == "SECTION") {
        return Err(tr("Not a DXF file").into());
    }
    let mut d = Drawing { unit: 1.0, ..Default::default() };
    let mut section = String::new();
    let mut i = 0;
    // Entities of the current block (name, base point) or the ENTITIES section.
    let mut block: Option<(String, P, Vec<Entity>)> = None;
    while i < all.len() {
        let (code, value) = (&all[i].0, all[i].1.trim());
        if *code != 0 {
            i += 1;
            continue;
        }
        // An entity: up to the next code 0.
        let start = i;
        i += 1;
        while i < all.len() && all[i].0 != 0 {
            i += 1;
        }
        let ent: Entity = all[start..i].iter().map(|(c, v)| (*c, v.trim().to_string())).collect();
        match value {
            "SECTION" => {
                section = get(&ent, 2).unwrap_or_default().to_string();
                // The header variables follow the section name before the next code 0.
                if let Some(k) = ent.iter().position(|(c, v)| *c == 9 && v == "$INSUNITS") {
                    d.unit = match ent.get(k + 1).map(|x| x.1.as_str()) {
                        Some("1") => 25.4,
                        Some("2") => 304.8,
                        Some("5") => 10.0,
                        Some("6") => 1000.0,
                        _ => 1.0,
                    };
                }
            }
            "ENDSEC" => section.clear(),
            // Off (negative colour) or frozen layers are hidden, locked ones locked;
            // 290 = 0: not plotted.
            "LAYER" if section == "TABLES" => d.layers.push(DxfLayer {
                name: get(&ent, 2).unwrap_or_default().to_string(),
                visible: num(&ent, 62, 7.0) >= 0.0 && num(&ent, 70, 0.0) as i32 & 1 == 0,
                locked: num(&ent, 70, 0.0) as i32 & 4 != 0,
                print: get(&ent, 290) != Some("0"),
                color: layer_color(&ent),
                weight: Some(num(&ent, 370, -3.0)).filter(|w| *w > 0.0).map(|w| w / 100.0),
            }),
            "BLOCK" if section == "BLOCKS" => block = Some((get(&ent, 2).unwrap_or_default().to_string(), point(&ent, 10), Vec::new())),
            "ENDBLK" => {
                if let Some((name, base, ents)) = block.take() {
                    d.blocks.insert(name, (base, ents));
                }
            }
            _ if section == "ENTITIES" => d.entities.push(ent),
            _ if section == "BLOCKS" => {
                if let Some(b) = block.as_mut() {
                    b.2.push(ent);
                }
            }
            _ => {}
        }
    }
    Ok(d)
}

fn get(e: &Entity, code: i32) -> Option<&str> {
    e.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str())
}

fn num(e: &Entity, code: i32, default: f32) -> f32 {
    get(e, code).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn point(e: &Entity, code: i32) -> P {
    p(num(e, code, 0.0), num(e, code + 10, 0.0))
}

/// All values of a repeated coordinate pair (polyline vertices, spline points).
fn points(e: &Entity, code: i32) -> Vec<P> {
    let mut v = Vec::new();
    for (k, (c, x)) in e.iter().enumerate() {
        if *c == code {
            let y = e[k + 1..].iter().find(|(c2, _)| *c2 == code + 10).map(|(_, y)| y.parse().unwrap_or(0.0)).unwrap_or(0.0);
            v.push(p(x.parse().unwrap_or(0.0), y));
        }
    }
    v
}

fn dashed(e: &Entity) -> bool {
    get(e, 6).is_some_and(|l| {
        let l = l.to_ascii_uppercase();
        l.contains("DASH") || l.contains("HIDDEN") || l.contains("CENTER") || l.contains("DOT")
    })
}

/// DXF text codes: `\P` line breaks, `%%c` diameter, `%%d` degree, `%%p` plus/minus,
/// `\U+00B0` characters; MTEXT formatting (`{\fArial;…}`, `\H2.5;`) is dropped.
fn clean_text(s: &str) -> String {
    let s = s.replace("%%c", "Ø").replace("%%C", "Ø").replace("%%d", "°").replace("%%D", "°").replace("%%p", "±").replace("%%P", "±");
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' | '}' => i += 1,
            '\\' if i + 1 < chars.len() => {
                let c = chars[i + 1];
                match c {
                    'P' | 'p' => {
                        out.push('\n');
                        i += 2;
                    }
                    'U' | 'u' if chars.get(i + 2) == Some(&'+') => {
                        let hex: String = chars[i + 3..(i + 7).min(chars.len())].iter().collect();
                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            out.push(ch);
                        }
                        i += 7;
                    }
                    '\\' | '{' | '}' => {
                        out.push(c);
                        i += 2;
                    }
                    // Formatting codes up to the next ';' (font, height, colour, …),
                    // single-letter switches (\L \l \O \o \K \k) without one.
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => i += 2,
                    _ => {
                        while i < chars.len() && chars[i] != ';' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.trim().to_string()
}

/// The colour of a layer: its true colour (420), else the colours of the AutoCAD colour
/// index 1 to 6, 8 and 9 and the greys 250 to 254; 7 (black or white on the screen),
/// white (255 or a true colour of white, invisible on the page) and the other indices
/// keep the default colour.
fn layer_color(e: &Entity) -> Option<[u8; 3]> {
    if let Some(rgb) = get(e, 420).and_then(|v| v.trim().parse::<u32>().ok()) {
        let rgb = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
        return (rgb != [255, 255, 255]).then_some(rgb);
    }
    match (num(e, 62, 7.0) as i32).abs() {
        1 => Some([255, 0, 0]),
        2 => Some([255, 255, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 255, 255]),
        5 => Some([0, 0, 255]),
        6 => Some([255, 0, 255]),
        8 => Some([128, 128, 128]),
        9 => Some([192, 192, 192]),
        n @ 250..=254 => {
            let g = [51, 80, 105, 130, 190][(n - 250) as usize];
            Some([g, g, g])
        }
        _ => None,
    }
}

/// Polyline through points.
fn polyline(out: &mut Vec<Geo>, pts: &[P], closed: bool, dash: bool) {
    if pts.len() >= 2 {
        out.push(Geo::Poly(pts.to_vec(), closed && pts.len() > 2, dash));
    }
}

/// Vertices of a lightweight polyline with the bulge of the segment after each.
fn bulged(e: &Entity) -> Vec<(P, f32)> {
    let mut v: Vec<(P, f32)> = Vec::new();
    for (c, x) in e {
        let x: f32 = x.parse().unwrap_or(0.0);
        if *c == 10 {
            v.push((p(x, 0.0), 0.0));
            continue;
        }
        match (c, v.last_mut()) {
            (20, Some(last)) => last.0.y = x,
            (42, Some(last)) => last.1 = x,
            _ => {}
        }
    }
    v
}

/// A polyline through vertices with the bulges of their segments (the tangent of a
/// quarter of the arc's angle, counter-clockwise when positive): the straight runs
/// as polylines, the bulged segments as arcs.
fn bulge_polyline(out: &mut Vec<Geo>, v: &[(P, f32)], closed: bool, dash: bool) {
    let pts: Vec<P> = v.iter().map(|x| x.0).collect();
    if v.iter().all(|x| x.1 == 0.0) {
        polyline(out, &pts, closed, dash);
        return;
    }
    let segments = if closed { v.len() } else { v.len().saturating_sub(1) };
    let mut run: Vec<P> = Vec::new();
    for i in 0..segments {
        let ((a, bulge), b) = (v[i], pts[(i + 1) % v.len()]);
        if bulge == 0.0 {
            if run.is_empty() {
                run.push(a);
            }
            run.push(b);
            continue;
        }
        polyline(out, &std::mem::take(&mut run), false, dash);
        out.extend(bulge_arc(a, b, bulge, dash));
    }
    polyline(out, &run, false, dash);
}

/// The arc from `a` to `b` of a bulge.
fn bulge_arc(a: P, b: P, bulge: f32, dash: bool) -> Option<Geo> {
    let chord = a.dist(b);
    if chord < 1e-6 {
        return None;
    }
    let angle = 4.0 * bulge.atan();
    let r = chord / (2.0 * (angle / 2.0).sin().abs());
    // The centre lies left of a → b at this distance from the middle of the chord
    // (right of it for arcs beyond a half circle and for clockwise ones).
    let off = chord / 2.0 / (angle / 2.0).tan();
    let c = p((a.x + b.x) / 2.0 - (b.y - a.y) / chord * off, (a.y + b.y) / 2.0 + (b.x - a.x) / chord * off);
    // Clockwise arcs run counter-clockwise from their end.
    let from = if bulge > 0.0 { a } else { b };
    Some(Geo::Arc(c, r, (from.y - c.y).atan2(from.x - c.x).to_degrees(), angle.abs().to_degrees(), dash))
}

pub(crate) fn arc_points(c: P, r: f32, a0: f32, a1: f32) -> Vec<P> {
    let mut sweep = a1 - a0;
    while sweep <= 0.0 {
        sweep += 360.0;
    }
    let n = ((sweep / 5.0).ceil() as usize).max(2);
    (0..=n).map(|k| (a0 + sweep * k as f32 / n as f32).to_radians()).map(|a| p(c.x + r * a.cos(), c.y + r * a.sin())).collect()
}

/// Points of an ellipse (centre, end of the major axis, ratio) from the parameter `t0`
/// over `sweep` (radians), every 5°.
pub(crate) fn ellipse_points(c: P, m: P, ratio: f32, t0: f32, sweep: f32) -> Vec<P> {
    let minor = p(-m.y * ratio, m.x * ratio);
    let n = ((sweep.to_degrees() / 5.0).ceil() as usize).max(4);
    (0..=n)
        .map(|i| t0 + sweep * i as f32 / n as f32)
        .map(|t| p(c.x + m.x * t.cos() + minor.x * t.sin(), c.y + m.y * t.cos() + minor.y * t.sin()))
        .collect()
}

/// Points along a spline: the curve of its control points, knots and weights (16 per
/// knot span), else its fit points or its control points.
fn spline_points(e: &Entity) -> (Vec<P>, bool) {
    let ctrl = points(e, 10);
    let values = |code: i32| e.iter().filter(|(c, _)| *c == code).filter_map(|(_, v)| v.parse::<f32>().ok()).collect::<Vec<_>>();
    let (knots, weights) = (values(40), values(41));
    let degree = num(e, 71, 3.0) as usize;
    if degree >= 1 && ctrl.len() > degree && knots.len() == ctrl.len() + degree + 1 {
        let w = if weights.len() == ctrl.len() { weights } else { vec![1.0; ctrl.len()] };
        let (t0, t1) = (knots[degree], knots[ctrl.len()]);
        if t1 > t0 {
            let n = (ctrl.len() - degree) * 16;
            return ((0..=n).map(|i| de_boor(&ctrl, &w, &knots, degree, t0 + (t1 - t0) * i as f32 / n as f32)).collect(), true);
        }
    }
    let fit = points(e, 11);
    (if fit.len() >= 2 { fit } else { ctrl }, false)
}

/// Point of a rational B-spline of `degree` at `t` (de Boor, in homogeneous
/// coordinates).
fn de_boor(ctrl: &[P], w: &[f32], knots: &[f32], degree: usize, t: f32) -> P {
    let mut k = degree;
    while k + 1 < ctrl.len() && t >= knots[k + 1] {
        k += 1;
    }
    let mut d: Vec<[f32; 3]> = (k - degree..=k).map(|i| [ctrl[i].x * w[i], ctrl[i].y * w[i], w[i]]).collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = j + k - degree;
            let den = knots[i + degree + 1 - r] - knots[i];
            let a = if den > 0.0 { (t - knots[i]) / den } else { 0.0 };
            let v = [0, 1, 2].map(|c| d[j - 1][c] * (1.0 - a) + d[j][c] * a);
            d[j] = v;
        }
    }
    let [x, y, h] = d[degree];
    if h.abs() > 1e-9 { p(x / h, y / h) } else { p(x, y) }
}

/// Transformation of a block reference: a linear map (scale, mirror, rotate), then a
/// move. Kept as a matrix: a mirrored block turns the blocks inside it the other way.
#[derive(Clone, Copy)]
struct Tf {
    /// Columns: images of the x and y axes.
    x: P,
    y: P,
    at: P,
}

impl Tf {
    const ID: Tf = Tf { x: P { x: 1.0, y: 0.0 }, y: P { x: 0.0, y: 1.0 }, at: P { x: 0.0, y: 0.0 } };

    /// Scale by `sx`, `sy`, turn by `deg` counter-clockwise, move to `at`.
    fn new(sx: f32, sy: f32, deg: f32, at: P) -> Tf {
        let (sin, cos) = deg.to_radians().sin_cos();
        Tf { x: p(cos * sx, sin * sx), y: p(-sin * sy, cos * sy), at }
    }

    /// The linear part only.
    fn map(&self, v: P) -> P {
        p(self.x.x * v.x + self.y.x * v.y, self.x.y * v.x + self.y.y * v.y)
    }

    fn apply(&self, q: P) -> P {
        self.at + self.map(q)
    }

    /// The scale of a transformation that keeps the shape of circles (turned,
    /// mirrored, equally scaled in x and y); `None` for others.
    fn uniform(&self) -> Option<f32> {
        let (sx, sy) = (self.x.x.hypot(self.x.y), self.y.x.hypot(self.y.y));
        let dot = self.x.x * self.y.x + self.x.y * self.y.y;
        ((sx - sy).abs() <= 1e-4 * sx.max(sy) && dot.abs() <= 1e-4 * sx * sy).then_some(sx)
    }

    fn mirrors(&self) -> bool {
        self.x.x * self.y.y - self.x.y * self.y.x < 0.0
    }

    /// An element transformed: circles, arcs and ellipses stay such where the
    /// transformation keeps their shape, else they become polylines along them.
    fn geo(&self, g: Geo) -> Geo {
        let k = self.uniform();
        match g {
            Geo::Line(a, b, dash) => Geo::Line(self.apply(a), self.apply(b), dash),
            Geo::Poly(pts, closed, dash) => Geo::Poly(pts.into_iter().map(|q| self.apply(q)).collect(), closed, dash),
            Geo::Circle(c, r, dash) => match k {
                Some(k) => Geo::Circle(self.apply(c), r * k, dash),
                None => {
                    let mut pts = arc_points(c, r, 0.0, 360.0);
                    pts.pop();
                    self.geo(Geo::Poly(pts, true, dash))
                }
            },
            Geo::Arc(c, r, start, sweep, dash) => match k {
                Some(k) => {
                    // Mirrored, the arc runs from its end.
                    let from = (if self.mirrors() { start + sweep } else { start }).to_radians();
                    let v = self.map(p(from.cos(), from.sin()));
                    Geo::Arc(self.apply(c), r * k, v.y.atan2(v.x).to_degrees(), sweep, dash)
                }
                None => self.geo(Geo::Poly(arc_points(c, r, start, start + sweep), false, dash)),
            },
            Geo::Ellipse(c, m, ratio, dash) => match k {
                Some(_) => Geo::Ellipse(self.apply(c), self.map(m), ratio, dash),
                None => {
                    let mut pts = ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU);
                    pts.pop();
                    self.geo(Geo::Poly(pts, true, dash))
                }
            },
            Geo::Text { pos, text, height, angle, align } => {
                let (angle, height) = self.text(angle, height);
                Geo::Text { pos: self.apply(pos), text, height, angle, align }
            }
        }
    }

    fn then(&self, outer: &Tf) -> Tf {
        // Points go through self first, then outer.
        Tf { x: outer.map(self.x), y: outer.map(self.y), at: outer.apply(self.at) }
    }

    /// A text with the base line at `deg` and height `h`: its angle and height after
    /// the transformation.
    fn text(&self, deg: f32, h: f32) -> (f32, f32) {
        let (sin, cos) = deg.to_radians().sin_cos();
        let (along, up) = (self.map(p(cos, sin)), self.map(p(-sin, cos)));
        // The height counts across the new base line.
        let len = along.x.hypot(along.y).max(1e-9);
        let across = (along.x * up.y - along.y * up.x).abs() / len;
        (along.y.atan2(along.x).to_degrees(), h * across)
    }
}

/// The elements of `ents` with their layers; those on layer 0 take `layer0`, the layer
/// of the block reference around them (0 at the top).
fn entities(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>) {
    let mut k = 0;
    while k < ents.len() {
        let e = &ents[k];
        let kind = e[0].1.as_str();
        let layer = match get(e, 8).unwrap_or("0") {
            "0" => layer0,
            own => own,
        };
        let dash = dashed(e);
        let mut geo = Vec::new();
        match kind {
            "LINE" => geo.push(Geo::Line(point(e, 10), point(e, 11), dash)),
            "LWPOLYLINE" => bulge_polyline(&mut geo, &bulged(e), num(e, 70, 0.0) as i32 & 1 == 1, dash),
            "POLYLINE" => {
                let closed = num(e, 70, 0.0) as i32 & 1 == 1;
                let mut pts = Vec::new();
                while k + 1 < ents.len() && ents[k + 1][0].1 == "VERTEX" {
                    k += 1;
                    pts.push((point(&ents[k], 10), num(&ents[k], 42, 0.0)));
                }
                if k + 1 < ents.len() && ents[k + 1][0].1 == "SEQEND" {
                    k += 1;
                }
                bulge_polyline(&mut geo, &pts, closed, dash);
            }
            "CIRCLE" => geo.push(Geo::Circle(point(e, 10), num(e, 40, 0.0), dash)),
            "ARC" => {
                let (a0, a1) = (num(e, 50, 0.0), num(e, 51, 360.0));
                let sweep = (a1 - a0).rem_euclid(360.0);
                geo.push(Geo::Arc(point(e, 10), num(e, 40, 0.0), a0, if sweep == 0.0 { 360.0 } else { sweep }, dash));
            }
            "ELLIPSE" => {
                let (c, m) = (point(e, 10), point(e, 11));
                let ratio = num(e, 40, 1.0);
                let (t0, t1) = (num(e, 41, 0.0), num(e, 42, std::f32::consts::TAU));
                let mut sweep = t1 - t0;
                if sweep <= 0.0 {
                    sweep += std::f32::consts::TAU;
                }
                if sweep >= std::f32::consts::TAU - 1e-4 {
                    geo.push(Geo::Ellipse(c, m, ratio, dash));
                } else {
                    polyline(&mut geo, &ellipse_points(c, m, ratio, t0, sweep), false, dash);
                }
            }
            "SPLINE" => {
                let (pts, curve) = spline_points(e);
                polyline(&mut geo, &pts, !curve && num(e, 70, 0.0) as i32 & 1 == 1, dash);
            }
            "SOLID" | "TRACE" | "3DFACE" => {
                let pts = [point(e, 10), point(e, 11), point(e, 13), point(e, 12)];
                polyline(&mut geo, &pts, true, dash);
            }
            // Invisible attributes are data, not drawing.
            "ATTRIB" if num(e, 70, 0.0) as i32 & 1 != 0 => {}
            "TEXT" | "ATTRIB" => {
                let h = num(e, 40, 2.5);
                let aligned = num(e, 72, 0.0) != 0.0 || num(e, 73, 0.0) != 0.0;
                let base = if aligned && get(e, 11).is_some() { point(e, 11) } else { point(e, 10) };
                let text = clean_text(get(e, 1).unwrap_or(""));
                if !text.is_empty() {
                    let align = match num(e, 72, 0.0) as i32 {
                        1 | 4 => Anchor::Center,
                        2 => Anchor::Right,
                        _ => Anchor::Left,
                    };
                    geo.push(Geo::Text { pos: p(base.x, base.y + h / 2.0), text, height: h, angle: num(e, 50, 0.0), align });
                }
            }
            "MTEXT" => {
                let h = num(e, 40, 2.5);
                let raw: String = e.iter().filter(|(c, _)| *c == 3).map(|(_, v)| v.as_str()).chain(get(e, 1)).collect();
                let text = clean_text(&raw);
                if !text.is_empty() {
                    // Attachment 1-3: top, 4-6: middle, 7-9: bottom (of the first line here).
                    let at = point(e, 10);
                    let y = match num(e, 71, 1.0) as i32 {
                        4..=6 => at.y,
                        7..=9 => at.y + h / 2.0 + (text.lines().count().max(1) - 1) as f32 * h * 1.4,
                        _ => at.y - h / 2.0,
                    };
                    geo.push(Geo::Text { pos: p(at.x, y), text, height: h, angle: num(e, 50, 0.0), align: Anchor::Left });
                }
            }
            "INSERT" | "DIMENSION" => {
                let name = get(e, 2).unwrap_or_default();
                if let (Some((base, block)), true) = (d.blocks.get(name), depth < 8) {
                    let (sx, sy, rot) = if kind == "INSERT" { (num(e, 41, 1.0), num(e, 42, 1.0), num(e, 50, 0.0)) } else { (1.0, 1.0, 0.0) };
                    let at = if kind == "INSERT" { point(e, 10) } else { p(0.0, 0.0) };
                    let local = Tf::new(sx, sy, rot, at);
                    // The block's base point lies at the insertion point.
                    let shift = Tf { at: p(-base.x, -base.y), ..Tf::ID };
                    let inner = shift.then(&local).then(&tf);
                    entities(d, block, inner, depth + 1, layer, out, skipped);
                }
            }
            "VERTEX" | "SEQEND" | "ATTDEF" | "POINT" | "VIEWPORT" => {}
            other => {
                skipped.insert(other.to_string());
            }
        }
        for g in geo {
            out.push((layer.to_string(), tf.geo(g)));
        }
        k += 1;
    }
}

/// How the drawing is put on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfOptions {
    /// Scale down drawings that do not fit into the drawing area (keeps 1:1 otherwise).
    pub fit: bool,
    /// Blocks become symbols, their references placed symbols and the attributes the
    /// mapping names their tag and properties (`None`: everything is graphics).
    pub symbols: Option<AttMap>,
}

impl Default for DxfOptions {
    fn default() -> Self {
        DxfOptions { fit: true, symbols: None }
    }
}

/// What an import brought in.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfImport {
    pub page: usize,
    /// Straight lines.
    pub lines: usize,
    /// Graphic elements of every kind: lines, polylines, circles, arcs, ellipses.
    pub shapes: usize,
    pub texts: usize,
    /// Placed symbols (with `DxfOptions::symbols`).
    pub symbols: usize,
    /// Layers of the drawing the page uses (added to the project's layers).
    pub layers: Vec<String>,
    /// Scale from drawing millimetres to the page.
    pub scale: f32,
    /// Bounds of the decoded geometry in drawing millimetres (y up).
    pub source_min: P,
    pub source_max: P,
    /// Page position corresponding to the drawing's top-left bound.
    pub page_origin: P,
    /// Entity types that are not imported (hatches, images, …).
    pub skipped: Vec<String>,
}


/// The elements of a drawing with their layer, its layers and what is not read.
pub(crate) type Decoded = (Vec<(String, Geo)>, Vec<DxfLayer>, Vec<String>);

/// The drawing of a reference (`crate::ref_drawing`): its elements in drawing millimetres (y
/// up) with their layers, block references resolved, its layer table and the entity
/// types it leaves out.
pub(crate) fn geometry(text: &str) -> Result<Decoded, String> {
    let d = parse(text)?;
    let (mut geo, mut skipped) = (Vec::new(), BTreeSet::new());
    let unit = Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0));
    entities(&d, &d.entities, unit, 0, "0", &mut geo, &mut skipped);
    Ok((geo, d.layers, skipped.into_iter().collect()))
}

/// Inserts a DXF drawing as a new schematic page after `after`.
pub fn import_page(prj: &mut Project, text: &str, description: &str, after: usize, opts: DxfOptions) -> Result<DxfImport, String> {
    let d = parse(text)?;
    let mut geo = Vec::new();
    let mut skipped = BTreeSet::new();
    let unit = Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0));
    let (rest, inserts) = match &opts.symbols {
        Some(map) => symbols::split(&d, map),
        None => (d.entities.clone(), Vec::new()),
    };
    entities(&d, &rest, unit, 0, "0", &mut geo, &mut skipped);
    // The references count for the bounds and the scale, though they are no graphics.
    let flat = geo.len();
    for ins in &inserts {
        entities(&d, std::slice::from_ref(&ins.ent), unit, 0, "0", &mut geo, &mut skipped);
    }
    if geo.is_empty() {
        return Err(tr("The DXF file contains nothing that can be imported").into());
    }
    let (mut min, mut max) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
    let mut extend = |q: P| {
        min = p(min.x.min(q.x), min.y.min(q.y));
        max = p(max.x.max(q.x), max.y.max(q.y));
    };
    for (_, g) in &geo {
        match g {
            Geo::Line(a, b, _) => {
                extend(*a);
                extend(*b);
            }
            Geo::Poly(pts, ..) => pts.iter().for_each(|q| extend(*q)),
            Geo::Circle(c, r, _) => arc_points(*c, *r, 0.0, 360.0).into_iter().for_each(&mut extend),
            Geo::Arc(c, r, start, sweep, _) => arc_points(*c, *r, *start, start + sweep).into_iter().for_each(&mut extend),
            Geo::Ellipse(c, m, ratio, _) => ellipse_points(*c, *m, *ratio, 0.0, std::f32::consts::TAU).into_iter().for_each(&mut extend),
            Geo::Text { pos, .. } => extend(*pos),
        }
    }
    let (w, h) = ((max.x - min.x).max(1e-3), (max.y - min.y).max(1e-3));
    // Drawing area of the new page above the title block.
    let area = crate::frame::project_default(prj).area();
    let area = (area.min.x, area.min.y, area.max.x - 5.0, area.max.y - 5.0);
    let (aw, ah) = (area.2 - area.0, area.3 - area.1);
    let scale = if opts.fit { (aw / w).min(ah / h).min(1.0) } else { 1.0 };
    // DXF y up → page y down; the drawing's top left corner at the area's.
    let to_page = |q: P| p(area.0 + (q.x - min.x) * scale, area.1 + (max.y - q.y) * scale);
    // The layers of the drawing, with the state the drawing gives them; layer 0 is the
    // page's default layer. Layer names are the same in any case, as in CAD programs:
    // a layer the project has already takes the elements. The layers of an export of
    // OpenECraft go back to the layers they were written from.
    let exported = crate::dxf::exported_layers(prj);
    let mut names: HashMap<String, String> = HashMap::new();
    for (name, _) in &geo {
        let key = name.to_lowercase();
        if name.is_empty() || name == "0" || names.contains_key(&key) {
            continue;
        }
        let known = exported.get(&key).or_else(|| prj.layers.iter().find(|l| l.name.to_lowercase() == key).map(|l| &l.name)).cloned();
        let name = known.unwrap_or_else(|| {
            let own = d.layers.iter().find(|l| l.name.to_lowercase() == key);
            let (visible, locked, print, color) = own.map_or((true, false, true, None), |l| (l.visible, l.locked, l.print, l.color));
            prj.layers.push(crate::model::graphics::Layer { name: name.clone(), visible, locked, print, color, ..Default::default() });
            name.clone()
        });
        names.insert(key, name);
    }
    let used: BTreeSet<String> = names.values().filter(|n| !n.is_empty()).cloned().collect();
    let at = crate::ops::add_page(prj, PageKind::Schematic, after + 1);
    prj.pages[at].description = description.to_string();
    let (mut lines, mut shapes, mut texts) = (0, 0, 0);
    for (layer, g) in geo.into_iter().take(flat) {
        let id = prj.new_id();
        let layer = if layer == "0" { String::new() } else { names.get(&layer.to_lowercase()).cloned().unwrap_or(layer) };
        let shape = |kind, a, b, dashed| Shape { id, kind, a, b, dashed, layer: layer.clone(), ..Default::default() };
        let s = match g {
            Geo::Line(a, b, dashed) => {
                let (a, b) = (to_page(a), to_page(b));
                if (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4 {
                    continue;
                }
                lines += 1;
                shape(ShapeKind::Line, a, b, dashed)
            }
            Geo::Poly(pts, closed, dashed) => {
                let mut pts: Vec<P> = pts.into_iter().map(to_page).collect();
                pts.dedup_by(|a, b| (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4);
                match (pts.len(), closed) {
                    (0 | 1, _) => continue,
                    (2, _) => {
                        lines += 1;
                        shape(ShapeKind::Line, pts[0], pts[1], dashed)
                    }
                    (_, true) => Shape { pts, ..shape(ShapeKind::Polygon, P::default(), P::default(), dashed) },
                    (_, false) => Shape { pts, ..shape(ShapeKind::Polyline, P::default(), P::default(), dashed) },
                }
            }
            Geo::Circle(c, r, dashed) => {
                let a = to_page(c);
                shape(ShapeKind::Circle, a, a + p(r * scale, 0.0), dashed)
            }
            Geo::Arc(c, r, start, sweep, dashed) => {
                let s = start.to_radians();
                Shape { sweep, ..shape(ShapeKind::Arc, to_page(c), to_page(p(c.x + r * s.cos(), c.y + r * s.sin())), dashed) }
            }
            Geo::Ellipse(c, m, ratio, dashed) => {
                let (major, centre) = (m.x.hypot(m.y) * scale, to_page(c));
                let half = p(major, major * ratio);
                Shape { angle: m.y.atan2(m.x).to_degrees().rem_euclid(360.0), ..shape(ShapeKind::Ellipse, centre - half, centre + half, dashed) }
            }
            Geo::Text { pos, text, height, angle, align } => {
                prj.pages[at].texts.push(TextItem { id, pos: to_page(pos), text, size: (height * scale).max(1.0), angle: angle.rem_euclid(360.0), align, layer, ..Default::default() });
                texts += 1;
                continue;
            }
        };
        prj.pages[at].shapes.push(s);
        shapes += 1;
    }
    let symbols = symbols::place(prj, at, &d, &inserts, scale, to_page);
    Ok(DxfImport { page: at, lines, shapes, texts, symbols, layers: used.into_iter().collect(), scale, source_min: min, source_max: max,
        page_origin: p(area.0, area.1), skipped: skipped.into_iter().collect() })
}

mod symbols;
pub use symbols::{AttMap, AttTarget};

#[cfg(test)]
mod tests;
