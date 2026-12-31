//! Enclosures as templates of each other (roadmap F16.4): how similar the cabinets of a project are to one, and
//! what a cabinet takes over from the one chosen: mounting planes, the area of its mounting plate, sides of items
//! that carry items, and how its items are fastened.

use super::surfaces::Misfit;
use super::{item_name, item_surfaces, part_by_number, planes, Enclosure, EnclosureExt, Face, Fastening, ItemKind, PanelItem};
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// As many cabinets are listed at most.
pub const LISTED: usize = 10;
/// Two items less alike than this are no pair.
const PAIR: f32 = 0.5;
/// What the size of the cabinet counts, the rest is that of the items.
const CABINET: f32 = 0.25;

/// How similar a cabinet is to the one asked about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similar {
    /// Its place in the layout.
    pub enclosure: usize,
    /// 100 where all that is compared is equal, rounded down.
    pub percent: u8,
    /// Items with a counterpart, and the items of the cabinet.
    pub pairs: usize,
    pub items: usize,
}

/// What a cabinet took over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    /// Names of the mounting planes added.
    pub planes: Vec<String>,
    /// The area of the mounting plate was set.
    pub plate: bool,
    /// Sides of items made mounting surfaces.
    pub surfaces: Vec<Face>,
    /// Items whose settings changed.
    pub items: Vec<u64>,
    /// What is left to do by hand: items without a counterpart in the template, and sides that cannot carry items.
    pub open: Vec<Misfit>,
}

impl Taken {
    pub fn is_empty(&self) -> bool {
        self.planes.is_empty() && !self.plate && self.surfaces.is_empty() && self.items.is_empty()
    }
}

/// What is compared of an item.
struct Traits {
    id: u64,
    kind: ItemKind,
    face: String,
    size: [f32; 3],
    /// The middle as a share of the face.
    at: [f32; 2],
    part: String,
    words: BTreeSet<String>,
}

fn is_cabinet(e: &Enclosure) -> bool {
    !e.is_room() && !e.is_assembly()
}

/// The name of a face that is the same in another cabinet: without the ID of an item.
fn face_name(e: &Enclosure, face: Face) -> String {
    let key = e.face_key(face);
    match key.strip_prefix("item").and_then(|k| k.split_once('_')) {
        Some((_, side)) if item_surfaces::get(e, face).is_some() => format!("item_{side}"),
        _ => key,
    }
}

fn traits(prj: &Project, e: &Enclosure) -> Vec<Traits> {
    let mut known: HashMap<&str, BTreeSet<String>> = HashMap::new();
    let mut words = |number| known.entry(number).or_insert_with(|| part_by_number(prj, number).map(|p| p.description.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()).unwrap_or_default()).clone();
    let share = |v: f32, of: f32| if of > 0.0 { v / of } else { 0.0 };
    e.items
        .iter()
        .map(|it: &PanelItem| {
            let (w, h) = e.face_size(it.face);
            Traits {
                id: it.id,
                kind: it.kind,
                face: face_name(e, it.face),
                size: [it.w, it.h, it.d],
                at: [share(it.x + it.w / 2.0, w), share(it.y + it.h / 2.0, h)],
                part: it.part.clone(),
                words: words(&it.part),
            }
        })
        .collect()
}

/// The smaller by the larger length, averaged: 1 for the same size.
fn same_size(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| if a[k].max(b[k]) > 0.0 { (a[k].min(b[k]) / a[k].max(b[k])).max(0.0) } else { 1.0 }).sum::<f32>() / 3.0
}

/// How alike two items are: a third each their size, their place on the face and their part (the words of the
/// description where it is another one).
fn alike(a: &Traits, b: &Traits) -> f32 {
    let away = (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]);
    let part = if a.part == b.part {
        1.0
    } else {
        a.words.intersection(&b.words).count() as f32 / a.words.union(&b.words).count().max(1) as f32
    };
    (same_size(a.size, b.size) + (1.0 - 2.0 * away).max(0.0) + part) / 3.0
}

/// The items of both that belong together with how alike they are, the most alike first. Each item is in one pair.
fn pair_up(a: &[Traits], b: &[Traits]) -> Vec<(u64, u64, f32)> {
    let mut there: BTreeMap<(&str, u8), Vec<&Traits>> = BTreeMap::new();
    for y in b {
        there.entry((&y.face, y.kind as u8)).or_default().push(y);
    }
    let mut all: Vec<(u64, u64, f32)> = Vec::new();
    for x in a {
        for y in there.get(&(x.face.as_str(), x.kind as u8)).into_iter().flatten() {
            all.push((x.id, y.id, alike(x, y)));
        }
    }
    all.retain(|p| p.2 >= PAIR);
    all.sort_by(|p, q| q.2.total_cmp(&p.2).then((p.0, p.1).cmp(&(q.0, q.1))));
    let (mut left, mut right) = (BTreeSet::new(), BTreeSet::new());
    all.retain(|p| !left.contains(&p.0) && !right.contains(&p.1) && left.insert(p.0) && right.insert(p.1));
    all
}

/// The other cabinets of the project, the most similar to `ei` first, [`LISTED`] at most: by the size of the
/// cabinet and by the number, size, place and part of the items.
pub fn rank(prj: &Project, ei: usize) -> Vec<Similar> {
    let Some(e) = prj.layout.enclosures.get(ei).filter(|e| is_cabinet(e)) else { return Vec::new() };
    let mine = traits(prj, e);
    let mut out: Vec<Similar> = Vec::new();
    for (k, other) in prj.layout.enclosures.iter().enumerate().filter(|(k, o)| *k != ei && is_cabinet(o)) {
        let pairs = pair_up(&mine, &traits(prj, other));
        let most = mine.len().max(other.items.len());
        let items = if most == 0 { 1.0 } else { pairs.iter().map(|p| p.2).sum::<f32>() / most as f32 };
        let cabinet = same_size([e.width, e.height, e.depth], [other.width, other.height, other.depth]);
        // Rounded down, but for the error of the sum.
        let percent = ((CABINET * cabinet + (1.0 - CABINET) * items) * 100.0 + 0.01).floor().clamp(0.0, 100.0) as u8;
        out.push(Similar { enclosure: k, percent, pairs: pairs.len(), items: other.items.len() });
    }
    out.sort_by_key(|s| (std::cmp::Reverse(s.percent), s.enclosure));
    out.truncate(LISTED);
    out
}

/// Gives the cabinet `ei` what the cabinet `from` has and it lacks. Nothing it states itself is changed, and no
/// item is added or moved.
pub fn take_over(prj: &mut Project, ei: usize, from: usize) -> Result<Taken, String> {
    let get = |k: usize| prj.layout.enclosures.get(k).ok_or_else(|| tr_fmt!("No enclosure {}", k));
    let (e, t) = (get(ei)?, get(from)?.clone());
    for x in [e, &t] {
        if !is_cabinet(x) {
            return Err(tr_fmt!("{} is no cabinet: only cabinets have mounting planes", x.name));
        }
    }
    if ei == from {
        return Err(tr("An enclosure is no template of itself").into());
    }
    let mut out = Taken::default();
    let e = &mut prj.layout.enclosures[ei];
    if e.mounting_origin.is_none() && e.mounting_size.is_none() && !e.no_implicit_plate && (t.mounting_origin.is_some() || t.mounting_size.is_some()) {
        // The distances to the walls stay.
        e.mounting_origin = t.mounting_origin;
        e.mounting_size = t.mounting_size.map(|[w, h]| [(w + e.width - t.width).max(10.0), (h + e.height - t.height).max(10.0)]);
        out.plate = true;
    }
    for pl in &t.planes {
        let e = &prj.layout.enclosures[ei];
        if e.planes.iter().any(|x| x.name == pl.name) {
            continue;
        }
        let ((w, h), (tw, th)) = (e.face_size(pl.base), t.face_size(pl.base));
        let mut new = pl.clone();
        (new.w, new.h) = (pl.w + w - tw, pl.h + h - th);
        planes::normalize_plane(&mut new);
        if (new.w - pl.w).abs() > 0.1 || (new.h - pl.h).abs() > 0.1 {
            // A sheet of another size is another part.
            new.part.clear();
        }
        out.planes.push(new.name.clone());
        planes::add_plane(prj, ei, new)?;
    }
    let pairs = pair_up(&traits(prj, &prj.layout.enclosures[ei]), &traits(prj, &t));
    for &(id, model, _) in &pairs {
        let Some(m) = t.item(model) else { continue };
        let Some(it) = prj.layout.enclosures[ei].items.iter_mut().find(|i| i.id == id) else { continue };
        let before = it.clone();
        if it.fastening == Fastening::Auto {
            it.fastening = m.fastening;
        }
        if it.pattern.is_empty() && it.part == m.part {
            it.pattern.clone_from(&m.pattern);
        }
        if it.class.is_empty() {
            it.class.clone_from(&m.class);
        }
        it.closed |= m.closed;
        it.preferred |= m.preferred;
        if *it != before {
            out.items.push(id);
        }
    }
    for s in &t.item_surfaces {
        let Some(&(id, ..)) = pairs.iter().find(|p| p.1 == s.item) else { continue };
        if item_surfaces::of(&prj.layout.enclosures[ei], id, s.side).is_some() {
            continue;
        }
        match item_surfaces::add_surface(prj, ei, id, s.side) {
            Ok(face) => out.surfaces.push(face),
            Err(reason) => out.open.push(Misfit { items: vec![id], reason }),
        }
    }
    let e = &prj.layout.enclosures[ei];
    for it in e.items.iter().filter(|i| pairs.iter().all(|p| p.0 != i.id)) {
        out.open.push(Misfit { items: vec![it.id], reason: tr_fmt!("{} has no counterpart in {}", item_name(e, it.id), t.name) });
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
