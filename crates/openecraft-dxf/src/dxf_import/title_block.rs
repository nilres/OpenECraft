//! A title block from a drawing: the lines, polylines and texts of a block (or of the
//! drawing) inside a rectangle as the elements of a title block, in mm from the top
//! left corner of the title block area; a rectangle smaller than the area sits in its
//! bottom right corner. Attributes become placeholders by their tag
//! (`DRAWINGTITLE1` → `{page.description}`), nested blocks are exploded, and layers
//! that are not plotted (off, frozen or not to plot) are left out. Lines running over
//! the rectangle are cut at its edges; arcs and circles become lines along them.

use super::{arc_points, bulge_arc, bulged, clean_text, dashed, get, num, pairs, parse, point, Drawing, Entity, Geo, Tf};
use crate::frame::{TITLE_H, TITLE_W};
use crate::geom::{p, P, R};
use crate::model::forms::{FormItem, Show};
use crate::symbols::Anchor;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashMap};

/// What [`read`] made of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleBlock {
    pub items: Vec<FormItem>,
    /// Size of the area in mm; a title block higher than the title block area of a
    /// plot frame needs a frame `title_height` of its height.
    pub width: f32,
    pub height: f32,
    /// Attribute tags without a placeholder (left out).
    pub unmapped: Vec<String>,
    /// Entity types that are not taken (hatches, images, dimensions …).
    pub skipped: Vec<String>,
}

/// Placeholders by attribute tag or text from `TAG={placeholder};…`.
pub fn mapping(text: &str) -> HashMap<String, String> {
    text.split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// A rectangle `x1,y1,x2,y2`.
pub fn area(text: &str) -> Result<[f32; 4], String> {
    let v: Vec<f32> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    match v[..] {
        [x1, y1, x2, y2] if x1 != x2 && y1 != y2 => Ok([x1, y1, x2, y2]),
        _ => Err(tr("The area needs two corners: x1,y1,x2,y2").into()),
    }
}

/// The width factors of the text styles, by upper case name.
fn styles(text: &str) -> HashMap<String, f32> {
    let all = pairs(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let mut widths = HashMap::new();
    let mut i = 0;
    while i < all.len() {
        let start = i;
        i += 1;
        while i < all.len() && all[i].0 != 0 {
            i += 1;
        }
        let ent: Entity = all[start..i].iter().map(|(c, v)| (*c, v.trim().to_string())).collect();
        if ent[0] == (0, "STYLE".to_string()) {
            widths.insert(get(&ent, 2).unwrap_or_default().to_uppercase(), num(&ent, 41, 1.0));
        }
    }
    widths
}

/// Drawing elements in drawing millimetres (y up).
enum Piece {
    Line(P, P, f32, bool),
    /// `fit`: the length the text is fitted into (aligned and fitted texts), else 0.
    Text { pos: P, text: String, height: f32, angle: f32, anchor: Anchor, width: f32, fit: f32 },
}

struct Walk<'a> {
    d: &'a Drawing,
    map: &'a HashMap<String, String>,
    widths: HashMap<String, f32>,
    out: Vec<Piece>,
    unmapped: BTreeSet<String>,
    skipped: BTreeSet<String>,
}

impl Walk<'_> {
    fn lines(&mut self, pts: &[P], tf: &Tf, weight: f32, dash: bool) {
        for w in pts.windows(2) {
            self.out.push(Piece::Line(tf.apply(w[0]), tf.apply(w[1]), weight, dash));
        }
    }

    /// A polyline through vertices with the bulges of their segments: the bulged ones
    /// as lines along their arcs.
    fn polyline(&mut self, v: &[(P, f32)], closed: bool, tf: &Tf, weight: f32, dash: bool) {
        let n = if closed { v.len() } else { v.len().saturating_sub(1) };
        for i in 0..n {
            let ((a, bulge), b) = (v[i], v[(i + 1) % v.len()].0);
            match (bulge != 0.0).then(|| bulge_arc(a, b, bulge, dash)).flatten() {
                Some(Geo::Arc(c, r, start, sweep, _)) => self.lines(&arc_points(c, r, start, start + sweep), tf, weight, dash),
                _ => self.lines(&[a, b], tf, weight, dash),
            }
        }
    }

    /// A layer that is not plotted: off, frozen or not to plot, and Defpoints.
    fn hidden(&self, layer: &str) -> bool {
        layer.eq_ignore_ascii_case("DEFPOINTS") || self.d.layers.iter().any(|l| l.name.eq_ignore_ascii_case(layer) && !(l.visible && l.print))
    }

    /// Line weight in mm: the entity's own (370 in 1/100 mm), by layer (-1 or none)
    /// that of `layer`, by block (-2) `block`, that of the block reference; else 0.25.
    fn weight(&self, e: &Entity, layer: &str, block: f32) -> f32 {
        match num(e, 370, -1.0) as i32 {
            w if w > 0 => w as f32 / 100.0,
            -2 => block,
            -1 => self.d.layers.iter().find(|l| l.name.eq_ignore_ascii_case(layer)).and_then(|l| l.weight).unwrap_or(0.25),
            _ => 0.25,
        }
    }

    /// A text with its placeholder: attributes by their tag (left out without one),
    /// other texts by their content.
    fn text(&mut self, e: &Entity, tf: &Tf, kind: &str) {
        let raw = if kind == "MTEXT" {
            e.iter().filter(|(c, _)| *c == 3).map(|(_, v)| v.as_str()).chain(get(e, 1)).collect::<String>()
        } else {
            get(e, 1).unwrap_or_default().to_string()
        };
        let text = clean_text(&raw);
        let field = matches!(kind, "ATTRIB" | "ATTDEF");
        // Invisible attributes are not drawn.
        if field && num(e, 70, 0.0) as i32 & 1 == 1 {
            return;
        }
        let shown = if field {
            let tag = get(e, 2).unwrap_or_default();
            match self.map.get(tag).or_else(|| self.map.iter().find(|(k, _)| k.eq_ignore_ascii_case(tag)).map(|(_, v)| v)) {
                Some(placeholder) => placeholder.clone(),
                None => {
                    self.unmapped.insert(tag.to_string());
                    return;
                }
            }
        } else {
            self.map.get(&text).cloned().unwrap_or(text)
        };
        if shown.trim().is_empty() {
            return;
        }
        let h = num(e, 40, 2.5);
        let style = get(e, 7).unwrap_or("STANDARD").to_uppercase();
        // 41 of a multiline text is the width of its frame, not a width factor.
        let own = get(e, 41).filter(|_| kind != "MTEXT").and_then(|w| w.parse().ok());
        let width = own.or_else(|| self.widths.get(&style).copied()).unwrap_or(1.0);
        let mut fit = 0.0;
        let (pos, anchor, up) = if kind == "MTEXT" {
            // Attachment 1-3: top, 4-6: middle, 7-9: bottom; left, centre, right. The
            // further lines follow below the first one at the line pitch of the forms.
            let at = num(e, 71, 1.0) as i32;
            let anchor = [Anchor::Left, Anchor::Center, Anchor::Right][((at - 1).rem_euclid(3)) as usize];
            let below = (shown.lines().count().max(1) - 1) as f32 * h * openecraft_core::text::LINE;
            (point(e, 10), anchor, [-h / 2.0, below / 2.0, h / 2.0 + below][((at - 1) / 3).clamp(0, 2) as usize])
        } else {
            // Attributes keep their vertical alignment in 74 (73 is their field length).
            let (h_align, v_align) = (num(e, 72, 0.0) as i32, num(e, if kind == "TEXT" { 73 } else { 74 }, 0.0) as i32);
            // Aligned and fitted texts run from the first point to the second.
            let between = matches!(h_align, 3 | 5) && get(e, 11).is_some();
            if between {
                fit = tf.apply(point(e, 11)).dist(tf.apply(point(e, 10)));
            }
            let base = if !between && (h_align != 0 || v_align != 0) && get(e, 11).is_some() { point(e, 11) } else { point(e, 10) };
            let anchor = match h_align {
                1 | 4 => Anchor::Center,
                2 => Anchor::Right,
                _ => Anchor::Left,
            };
            // From the base line, bottom, middle or top to the middle of the line.
            let up = match (h_align, v_align) {
                (4, _) | (_, 2) => 0.0,
                (_, 3) => -h / 2.0,
                _ => h / 2.0,
            };
            (base, anchor, up)
        };
        let angle = num(e, 50, 0.0);
        let (sin, cos) = angle.to_radians().sin_cos();
        let (angle, height) = tf.text(angle, h);
        self.out.push(Piece::Text { pos: tf.apply(pos + p(-sin * up, cos * up)), text: shown, height, angle, anchor, width, fit });
    }

    /// The elements of `ents`; those on layer 0 are on `layer0`, the layer of the block
    /// reference around them (0 at the top), those drawn by block in `block_weight`.
    fn entities(&mut self, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, block_weight: f32) {
        let mut k = 0;
        while k < ents.len() {
            let e = &ents[k];
            let kind = e[0].1.as_str();
            let layer = match get(e, 8).unwrap_or("0") {
                "0" => layer0,
                own => own,
            };
            let off = self.hidden(layer);
            let weight = self.weight(e, layer, block_weight);
            let dash = dashed(e);
            match kind {
                _ if off => {}
                "LINE" => self.lines(&[point(e, 10), point(e, 11)], &tf, weight, dash),
                "LWPOLYLINE" => {
                    // A constant width (in drawing units) is the width of its lines.
                    let width = num(e, 43, 0.0);
                    let weight = if width > 0.0 { tf.text(0.0, width).1 } else { weight };
                    self.polyline(&bulged(e), num(e, 70, 0.0) as i32 & 1 == 1, &tf, weight, dash);
                }
                "POLYLINE" => {
                    let closed = num(e, 70, 0.0) as i32 & 1 == 1;
                    let mut v = Vec::new();
                    while k + 1 < ents.len() && ents[k + 1][0].1 == "VERTEX" {
                        k += 1;
                        v.push((point(&ents[k], 10), num(&ents[k], 42, 0.0)));
                    }
                    self.polyline(&v, closed, &tf, weight, dash);
                }
                "CIRCLE" => self.lines(&arc_points(point(e, 10), num(e, 40, 0.0), 0.0, 360.0), &tf, weight, dash),
                "ARC" => self.lines(&arc_points(point(e, 10), num(e, 40, 0.0), num(e, 50, 0.0), num(e, 51, 360.0)), &tf, weight, dash),
                "TEXT" | "MTEXT" | "ATTRIB" => self.text(e, &tf, kind),
                // The fields of the block or drawing read; those of the blocks in it come
                // as attributes.
                "ATTDEF" if depth == 0 => self.text(e, &tf, kind),
                "INSERT" => {
                    let name = get(e, 2).unwrap_or_default();
                    if let (Some((base, block)), true) = (self.d.blocks.get(name), depth < 8) {
                        let local = Tf::new(num(e, 41, 1.0), num(e, 42, 1.0), num(e, 50, 0.0), point(e, 10));
                        let shift = Tf { at: p(-base.x, -base.y), ..Tf::ID };
                        self.entities(block, shift.then(&local).then(&tf), depth + 1, layer, weight);
                    }
                }
                "ATTDEF" | "VERTEX" | "SEQEND" | "POINT" | "VIEWPORT" => {}
                other => {
                    self.skipped.insert(other.to_string());
                }
            }
            k += 1;
        }
    }
}

/// A title block from the DXF drawing `text`: what the block `block` (else the drawing
/// itself) draws inside `area` (`x1,y1,x2,y2` in drawing units; else everything) with
/// the placeholders of `map` for attribute tags and texts. An area lower or narrower
/// than the title block area of the frames sits at its bottom and right edges. A text height
/// becomes a size times `per_height` (1 / the scale of the project's `text_basis`).
pub fn read(text: &str, block: Option<&str>, map: &HashMap<String, String>, area: Option<[f32; 4]>, per_height: f32) -> Result<TitleBlock, String> {
    let d = parse(text)?;
    let widths = styles(text);
    let ents = match block {
        Some(name) => &d.blocks.get(name).or_else(|| d.blocks.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, b)| b)).ok_or_else(|| tr_fmt!("The drawing has no block named {}", name))?.1,
        None => &d.entities,
    };
    let mut w = Walk { d: &d, map, widths, out: Vec::new(), unmapped: BTreeSet::new(), skipped: BTreeSet::new() };
    w.entities(ents, Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0)), 0, "0", 0.25);
    let r = match area {
        Some([x1, y1, x2, y2]) => R::from_points(p(x1, y1) * d.unit, p(x2, y2) * d.unit),
        None => {
            let mut r = R::nothing();
            for piece in &w.out {
                match piece {
                    Piece::Line(a, b, ..) => {
                        r.extend(*a);
                        r.extend(*b);
                    }
                    Piece::Text { pos, .. } => r.extend(*pos),
                }
            }
            r
        }
    };
    let inside = |q: P| r.expand(0.01).contains(q);
    // Title block coordinates: from the top left corner of the title block area, y
    // down, the rectangle in its bottom right corner.
    let shift = p((TITLE_W - r.width()).max(0.0), (TITLE_H - r.height()).max(0.0));
    let at = |q: P| p(q.x - r.min.x, r.max.y - q.y) + shift;
    // A line running over the rectangle is cut at its edges.
    let onto = |q: P| p(q.x.clamp(r.min.x, r.max.x), q.y.clamp(r.min.y, r.max.y));
    let clip = |a: P, b: P| r.expand(0.01).clip(a, b).map(|(a, b)| (onto(a), onto(b)));
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    for piece in w.out {
        match piece {
            Piece::Line(a, b, width, dashed) => {
                let Some((a, b)) = clip(a, b).filter(|(a, b)| a.dist(*b) > 1e-4) else { continue };
                let (a, b) = (at(a), at(b));
                // The same line drawn twice (overlapping blocks) is taken once.
                let key = |q: P| ((q.x * 100.0).round() as i64, (q.y * 100.0).round() as i64);
                if !seen.insert((key(a).min(key(b)), key(a).max(key(b)))) {
                    continue;
                }
                items.push(FormItem::Line { a, b, width, color: None, dashed, show: Show::default() });
            }
            // The height of a CAD text is that of its capitals, the size of a text (ISO 3098).
            Piece::Text { pos, text, height, angle, anchor, width, fit } if inside(pos) => items.push(FormItem::Text {
                pos: at(pos),
                text,
                size: height * per_height,
                anchor,
                label: false,
                max_width: fit,
                width_factor: crate::model::width_factor(width),
                bold: false,
                italic: false,
                angle: if angle.abs() < 1e-3 { 0.0 } else { angle.rem_euclid(360.0) },
                color: None,
                show: Show::default(),
            }),
            _ => {}
        }
    }
    if items.is_empty() {
        return Err(tr("The drawing has nothing in the area of the title block").into());
    }
    Ok(TitleBlock { items, width: r.width(), height: r.height(), unmapped: w.unmapped.into_iter().collect(), skipped: w.skipped.into_iter().collect() })
}

#[cfg(test)]
mod tests;
