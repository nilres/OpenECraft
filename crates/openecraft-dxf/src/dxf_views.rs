//! The views of a DXF drawing as 2D front views of a part: its model space, its layouts and its blocks.

use crate::dxf_geometry::{arc_points, decoded, ellipse_points, entities_limited, get, parse, Drawing, Entity, Geo, MAX_OBJECTS};
use crate::geom::{p, P};
use crate::parts::{text_width, Model2d, Prim2d, Shared};
use crate::symbols::Anchor;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashSet};

/// The largest file read.
const MAX_BYTES: usize = 20 << 20;
/// The most points of a view: it is kept in the part and in every project with it.
const MAX_POINTS: usize = 200_000;
/// The most views offered.
const MAX_VIEWS: usize = 50;

/// What a view shows of the drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewName {
    /// The model space.
    Drawing,
    /// A layout, by its number.
    Layout(usize),
    /// A block, by its name.
    Block(String),
}

impl ViewName {
    /// Its name in the language shown.
    pub fn title(&self) -> String {
        match self {
            ViewName::Drawing => tr("Whole drawing").into(),
            ViewName::Layout(n) => tr_fmt!("Layout {}", n),
            ViewName::Block(name) => name.clone(),
        }
    }
}

/// What a drawing offers as a front view.
pub struct DxfViews {
    /// The views in mm, the whole drawing first; at least one.
    pub views: Vec<(ViewName, Shared<Model2d>)>,
    /// Entity types the first view lacks (images, solids, …).
    pub skipped: Vec<String>,
}

fn kind(e: &Entity) -> &str {
    get(e, 0).unwrap_or_default()
}

/// Reads the views of the DXF drawing `text`.
pub fn read(text: &str) -> Result<DxfViews, String> {
    if text.len() > MAX_BYTES {
        return Err(tr_fmt!("The drawing has more than {} MB", MAX_BYTES >> 20));
    }
    let mut d = parse(text)?;
    if !text.lines().rev().take(5).any(|l| l.trim() == "EOF") {
        return Err(tr("The DXF file is incomplete: its end is missing").into());
    }
    let inserted = |ents: &[Entity]| -> Vec<String> { ents.iter().filter(|e| kind(e) == "INSERT").filter_map(|e| get(e, 2)).map(String::from).collect() };
    let nested: HashSet<String> = d.blocks.values().flat_map(|(_, b)| inserted(b)).collect();
    if let Some(name) = inserted(&d.entities).iter().chain(&nested).find(|name| !d.blocks.contains_key(*name)) {
        return Err(tr_fmt!("The drawing refers to the block {}, which it does not define", name));
    }
    // Invisible objects (60), such as the other states of a dynamic block.
    let visible = |e: &Entity| get(e, 60) != Some("1");
    d.entities.retain(visible);
    d.blocks.values_mut().for_each(|(_, b)| b.retain(visible));
    // The objects of the layout shown last lie beside those of the model space (67); what belongs to an object follows it.
    let (mut model, mut sheet, mut paper) = (Vec::new(), Vec::new(), false);
    for e in std::mem::take(&mut d.entities) {
        if !matches!(kind(&e), "VERTEX" | "SEQEND" | "ATTRIB") {
            paper = get(&e, 67) == Some("1");
        }
        if paper { sheet.push(e) } else { model.push(e) }
    }
    let mut blocks: Vec<(&String, &[Entity])> = d.blocks.iter().map(|(name, (_, ents))| (name, ents.as_slice())).collect();
    blocks.sort_by_key(|(name, _)| *name);
    let sheets = blocks.iter().filter(|(name, _)| name.to_ascii_uppercase().starts_with("*PAPER_SPACE")).map(|(_, ents)| *ents);
    let layouts = std::iter::once(sheet.as_slice()).chain(sheets).filter(|ents| !ents.is_empty()).enumerate().map(|(i, ents)| (ViewName::Layout(i + 1), ents));
    let own = blocks.iter().filter(|(name, _)| !name.starts_with('*') && !nested.contains(*name)).map(|(name, ents)| (ViewName::Block(decoded(name)), *ents));
    let hidden: HashSet<String> = d.layers.iter().filter(|l| !l.visible).map(|l| l.name.to_lowercase()).chain(["defpoints".into()]).collect();

    let mut out = DxfViews { views: Vec::new(), skipped: Vec::new() };
    let mut failure = None;
    for (name, ents) in std::iter::once((ViewName::Drawing, model.as_slice())).chain(layouts).chain(own).take(MAX_VIEWS) {
        let mut skipped = BTreeSet::new();
        match view(&d, ents, &hidden, &mut skipped) {
            // A block that is all of the drawing is no view of its own.
            Ok(Some(m)) if out.views.iter().all(|(_, v)| **v != m) => {
                if out.views.is_empty() {
                    out.skipped = skipped.into_iter().collect();
                }
                out.views.push((name, m.into()));
            }
            Ok(_) => {}
            Err(e) => failure = failure.or(Some(e)),
        }
    }
    if out.views.is_empty() {
        return Err(failure.unwrap_or_else(|| tr("The DXF file contains nothing that can be imported").into()));
    }
    Ok(out)
}

/// The objects `ents` as a front view; `None` where they draw nothing with an extent.
fn view(d: &Drawing, ents: &[Entity], hidden: &HashSet<String>, skipped: &mut BTreeSet<String>) -> Result<Option<Model2d>, String> {
    let geo = entities_limited(d, ents, skipped).ok_or_else(|| tr_fmt!("The drawing has more than {} objects", MAX_OBJECTS))?;
    let mut prims = Vec::new();
    for (_, g) in geo.into_iter().filter(|(layer, _)| !hidden.contains(&layer.to_lowercase())) {
        add(g, &mut prims);
    }
    let points: usize = prims.iter().map(|q| if let Prim2d::Polyline { pts, .. } = q { pts.len() } else { 1 }).sum();
    if points > MAX_POINTS {
        return Err(tr_fmt!("The drawing has more than {} points", MAX_POINTS));
    }
    Ok(Model2d::around(prims))
}

/// Elements of a drawing (y up) as a front view; `None` where they draw nothing with an extent.
pub fn front_view(geo: impl IntoIterator<Item = Geo>) -> Option<Model2d> {
    let mut prims = Vec::new();
    geo.into_iter().for_each(|g| add(g, &mut prims));
    Model2d::around(prims)
}

/// Adds an element of the drawing (y up) to a front view (y down).
fn add(g: Geo, out: &mut Vec<Prim2d>) {
    let filled = g.look().fill;
    let at = |q: P| [q.x, -q.y];
    let line = |pts: Vec<P>, closed: bool| Prim2d::Polyline { pts: pts.into_iter().map(at).collect(), closed, fill: filled && closed };
    out.push(match g.plain() {
        Geo::Styled(..) => return,
        Geo::Line(a, b, _) => Prim2d::Line { a: at(a), b: at(b) },
        Geo::Poly(pts, closed, _) => line(pts, closed),
        Geo::Circle(c, r, _) => Prim2d::Circle { c: at(c), r: r.abs(), fill: filled },
        Geo::Arc(c, r, start, sweep, _) => line(arc_points(c, r, start, start + sweep), false),
        Geo::Ellipse(c, m, ratio, _) => {
            let mut pts = ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU);
            pts.pop();
            line(pts, true)
        }
        Geo::Text { pos, text, height, angle, align, .. } => {
            // Texts of a front view are upright and start at their left end: the middle of the text stays in its place.
            let (sin, cos) = angle.to_radians().sin_cos();
            for (i, row) in text.lines().enumerate().filter(|(_, row)| !row.trim().is_empty()) {
                let width = text_width(row, height);
                let along = match align {
                    Anchor::Left => width / 2.0,
                    Anchor::Center => 0.0,
                    Anchor::Right => -width / 2.0,
                };
                let down = i as f32 * height * 1.4;
                let middle = pos + p(cos * along + sin * down, sin * along - cos * down);
                out.push(Prim2d::Text { pos: at(middle - p(width / 2.0, 0.0)), text: row.to_string(), size: height });
            }
            return;
        }
    });
}

#[cfg(test)]
mod tests;
