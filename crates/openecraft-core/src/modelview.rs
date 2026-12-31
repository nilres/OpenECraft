//! The geometry of 3D model view pages ([`crate::model::ModelView`]): the solids of an
//! enclosure cut open at a section plane, moved apart for an exploded view and projected
//! in parallel onto the page. Pure functions on triangles; the drawing is
//! `render::model_view`.

use crate::export3d::{Solid, Source, COPPER_BAR};
use crate::geom::{p, P, R};
use crate::model::document::Document;
use crate::model::{HandDim, ModelView, Page, PageKind, Project, SectionPlane, ViewContent, ViewDir, ViewPlace};
use crate::panel::{self, ItemKind};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

pub type Tri = [[f32; 3]; 3];

/// One solid of the view after cutting and exploding.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub color: [u8; 3],
    pub triangles: Vec<Tri>,
    /// Where the section plane cuts the solid.
    pub cuts: Vec<[[f32; 3]; 2]>,
}

/// The part of `tris` on the kept side of the plane, and the segments where the plane
/// cuts them.
pub fn cut(tris: &[Tri], s: &SectionPlane) -> (Vec<Tri>, Vec<[[f32; 3]; 2]>) {
    let k = s.axis.index();
    let side = if s.flip { -1.0 } else { 1.0 };
    let dist = |q: [f32; 3]| side * (s.at - q[k]);
    let (mut kept, mut cuts) = (Vec::new(), Vec::new());
    for t in tris {
        let (mut poly, mut on) = (Vec::with_capacity(4), Vec::with_capacity(2));
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (da, db) = (dist(a), dist(b));
            if da >= 0.0 {
                poly.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let f = da / (da - db);
                let q = [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * f);
                poly.push(q);
                on.push(q);
            }
        }
        for i in 1..poly.len().saturating_sub(1) {
            kept.push([poly[0], poly[i], poly[i + 1]]);
        }
        if let [a, b] = on[..] {
            cuts.push([a, b]);
        }
    }
    (kept, cuts)
}

/// How far each solid moves for an exploded view: away from the middle of the model
/// along the explosion axis, in proportion to its distance from it.
pub fn explode_offsets(solids: &[Solid], v: &ModelView) -> Vec<[f32; 3]> {
    let k = v.explode_axis.index();
    let centre = |s: &Solid| {
        let (lo, hi) = s.triangles.iter().flatten().fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q[k]), m.1.max(q[k])));
        (lo, hi)
    };
    let spans: Vec<(f32, f32)> = solids.iter().map(centre).collect();
    let lo = spans.iter().map(|s| s.0).fold(f32::MAX, f32::min);
    let hi = spans.iter().map(|s| s.1).fold(f32::MIN, f32::max);
    let mid = (lo + hi) / 2.0;
    spans
        .iter()
        .map(|s| {
            let mut o = [0.0; 3];
            if v.explode != 0.0 && s.0 <= s.1 {
                o[k] = ((s.0 + s.1) / 2.0 - mid) * v.explode;
            }
            o
        })
        .collect()
}

/// The solids of the view: cut at the section plane, then moved apart. See-through
/// solids (doors, walls of a room) are left out unless `doors`.
pub fn shown(solids: &[Solid], v: &ModelView, doors: bool) -> Vec<Shown> {
    let offsets = explode_offsets(solids, v);
    let mut out = Vec::new();
    for (s, o) in solids.iter().zip(offsets).filter(|(s, _)| doors || !s.transparent) {
        let (tris, cuts) = match &v.section {
            Some(p) => cut(&s.triangles, p),
            None => (s.triangles.clone(), Vec::new()),
        };
        let at = |q: [f32; 3]| [q[0] + o[0], q[1] + o[1], q[2] + o[2]];
        out.push(Shown { color: s.color, triangles: tris.into_iter().map(|t| t.map(at)).collect(), cuts: cuts.into_iter().map(|c| c.map(at)).collect() });
    }
    out
}

/// A point of the model in the view: to the right, up and towards the viewer.
pub fn project(dir: ViewDir, q: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = q;
    match dir {
        ViewDir::Front => [x, y, z],
        ViewDir::Back => [-x, y, -z],
        ViewDir::Left => [z, y, -x],
        ViewDir::Right => [-z, y, x],
        ViewDir::Top => [x, -z, y],
        ViewDir::Iso => [(x - z) / 2f32.sqrt(), (2.0 * y - x - z) / 6f32.sqrt(), (x + y + z) / 3f32.sqrt()],
    }
}

/// A point of the model in a view, flat (mm, y down).
pub fn flat(dir: ViewDir, q: [f32; 3]) -> P {
    let v = project(dir, q);
    p(v[0], -v[1])
}

/// The solids of an enclosure (or its line-up) with what they show.
pub type Scene = Vec<(Source, Solid)>;

/// The solids of `scene` a view with this content shows; all of them where nothing is chosen.
pub fn chosen(prj: &Project, scene: &Scene, c: &ViewContent) -> Vec<Solid> {
    if c.is_all() {
        return scene.iter().map(|(_, s)| s.clone()).collect();
    }
    let items: HashMap<u64, &panel::PanelItem> = prj.layout.enclosures.iter().flat_map(|e| &e.items).map(|i| (i.id, i)).collect();
    let named: HashSet<u64> = if c.items.is_empty() { HashSet::new() } else { prj.layout.enclosures.iter().flat_map(|e| panel::mounting::mounted_items(e, &c.items)).collect() };
    let kind = |k: ItemKind| c.kinds.is_empty() || c.kinds.contains(&k);
    let shows = |from: &Source| {
        if from.role == COPPER_BAR {
            let face = prj.layout.manufacturing.bars.iter().find(|b| b.id == from.object).and_then(|b| b.place.as_ref()).map(|x| x.face);
            return c.items.is_empty() && kind(ItemKind::Busbar) && (c.face.is_none() || c.face == face);
        }
        // A drive goes with its machine.
        match items.get(&from.item.unwrap_or(from.object)) {
            Some(i) => c.face.is_none_or(|f| f == i.face) && kind(i.kind) && (c.items.is_empty() || named.contains(&i.id)),
            None => c.enclosure,
        }
    };
    scene.iter().filter(|(from, _)| shows(from)).map(|(_, s)| s.clone()).collect()
}

/// A view as it is drawn, flat in its own coordinates (mm of the model, y down).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// The faces with their lit colours, furthest first.
    pub faces: Vec<([P; 3], [u8; 3])>,
    /// Where the section plane cuts the solids.
    pub cuts: Vec<[P; 2]>,
}

impl Picture {
    /// The area the faces cover.
    pub fn bounds(&self) -> R {
        let mut b = R::nothing();
        self.faces.iter().flat_map(|(t, _)| t).for_each(|q| b.extend(*q));
        b
    }
}

/// View `i` of a page (0: the first one, which alone is cut open and exploded) of `scene` as it is now.
pub fn picture(prj: &Project, scene: &Scene, m: &ModelView, i: usize, place: &ViewPlace) -> Picture {
    let plain = ModelView::default();
    let parts = shown(&chosen(prj, scene, &place.content), if i == 0 { m } else { &plain }, place.doors);
    let dir = place.dir;
    // Painter's algorithm, furthest first; a face is lit the more it faces the viewer.
    let mut faces: Vec<(f32, [P; 3], [u8; 3])> = Vec::new();
    for s in &parts {
        for t in &s.triangles {
            let q = t.map(|q| project(dir, q));
            let u = [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]];
            let w = [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]];
            let nz = (u[0] * w[1] - u[1] * w[0]).abs();
            let len = ((u[1] * w[2] - u[2] * w[1]).powi(2) + (u[2] * w[0] - u[0] * w[2]).powi(2) + nz * nz).sqrt();
            let light = if len > 0.0 { 0.55 + 0.45 * nz / len } else { 1.0 };
            faces.push(((q[0][2] + q[1][2] + q[2][2]) / 3.0, t.map(|q| flat(dir, q)), s.color.map(|c| (c as f32 * light) as u8)));
        }
    }
    faces.sort_by(|x, y| x.0.total_cmp(&y.0));
    let cuts = parts.iter().flat_map(|s| &s.cuts).map(|c| c.map(|q| flat(dir, q))).collect();
    Picture { faces: faces.into_iter().map(|(_, t, c)| (t, c)).collect(), cuts }
}

/// The version of the bytes of a frozen picture.
const PICTURE_VERSION: u8 = 1;
/// Steps of a coordinate in a frozen picture per mm of the model.
const STEPS: f32 = 100.0;
/// The name of the picture in its archive.
const PICTURE: &str = "picture";

/// Writes numbers as the steps from the ones before, small ones in few bytes.
struct Steps {
    out: Vec<u8>,
    last: (i64, i64),
}

impl Steps {
    fn number(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.out.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.out.push(n as u8);
    }

    fn point(&mut self, q: P) {
        let at = ((q.x * STEPS).round() as i64, (q.y * STEPS).round() as i64);
        for d in [at.0 - self.last.0, at.1 - self.last.1] {
            self.number(((d << 1) ^ (d >> 63)) as u64);
        }
        self.last = at;
    }
}

/// The bytes of a picture, to a hundredth of a millimetre of the model.
fn bytes_of(x: &Picture) -> Vec<u8> {
    let mut w = Steps { out: vec![PICTURE_VERSION], last: (0, 0) };
    w.number(x.faces.len() as u64);
    for (t, color) in &x.faces {
        w.out.extend(color);
        t.iter().for_each(|q| w.point(*q));
    }
    w.number(x.cuts.len() as u64);
    x.cuts.iter().flatten().for_each(|q| w.point(*q));
    w.out
}

/// Reads what [`Steps`] wrote; `None`: the bytes end early.
struct Reading<'a> {
    bytes: std::slice::Iter<'a, u8>,
    last: (i64, i64),
}

impl Reading<'_> {
    fn number(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *self.bytes.next()?;
            n |= u64::from(b & 0x7f) << shift;
            if b < 0x80 {
                return Some(n);
            }
        }
        None
    }

    fn point(&mut self) -> Option<P> {
        let mut d = || self.number().map(|n| (n >> 1) as i64 ^ -((n & 1) as i64));
        let (x, y) = (d()?, d()?);
        self.last = (self.last.0.checked_add(x)?, self.last.1.checked_add(y)?);
        Some(p(self.last.0 as f32 / STEPS, self.last.1 as f32 / STEPS))
    }
}

fn picture_of(bytes: &[u8]) -> Option<Picture> {
    let (version, rest) = bytes.split_first()?;
    let mut r = Reading { bytes: rest.iter(), last: (0, 0) };
    if *version != PICTURE_VERSION {
        return None;
    }
    let mut out = Picture::default();
    for _ in 0..r.number()? {
        let color = [*r.bytes.next()?, *r.bytes.next()?, *r.bytes.next()?];
        out.faces.push(([r.point()?, r.point()?, r.point()?], color));
    }
    for _ in 0..r.number()? {
        out.cuts.push([r.point()?, r.point()?]);
    }
    r.bytes.next().is_none().then_some(out)
}

fn stored_bytes(frozen: &Document) -> Option<Vec<u8>> {
    crate::zip::read_entry(&frozen.bytes().ok()?, PICTURE).ok()?
}

/// The picture a frozen view keeps; `None`: its data is damaged or of a later version.
pub fn thawed(frozen: &Document) -> Option<Picture> {
    picture_of(&stored_bytes(frozen)?)
}

/// The picture of view `i` as the layout is now, to be kept in [`ViewPlace::frozen`].
pub fn freeze(prj: &Project, page: &Page, i: usize) -> Result<Document, String> {
    let now = live(prj, page, i).ok_or_else(|| tr("Enclosure not found - choose another one in the page properties").to_string())?;
    if now.faces.is_empty() {
        return Err(tr("Nothing to show in this model view").to_string());
    }
    let mut zip = crate::zip::ZipWriter::new("");
    zip.add(PICTURE, &bytes_of(&now));
    Ok(Document::new(&format!("view-{}-{}.zip", page.id, i + 1), &zip.finish()))
}

fn live(prj: &Project, page: &Page, i: usize) -> Option<Picture> {
    let PageKind::Model(id) = page.kind else { return None };
    let e = prj.layout.enclosures.iter().find(|e| e.id == id)?;
    let place = page.model.places().into_iter().nth(i)?;
    Some(picture(prj, &crate::export3d::lineup_sources(prj, e, page.model.lineup), &page.model, i, &place))
}

/// The enclosures a model view page shows: its own, or the line-up it is bayed in.
pub fn enclosures<'a>(prj: &'a Project, page: &Page) -> Vec<&'a panel::Enclosure> {
    let all = &prj.layout.enclosures;
    let Some(own) = page.kind.enclosure().and_then(|id| all.iter().position(|e| e.id == id)) else { return Vec::new() };
    if page.model.lineup { panel::lineup_of(&prj.layout, own).into_iter().map(|i| &all[i]).collect() } else { vec![&all[own]] }
}

/// The frozen views of a page (0: the first one) that show another state than the layout has now.
pub fn outdated(prj: &Project, page: &Page) -> Vec<usize> {
    let places = page.model.places();
    let differs = |i: &usize| places[*i].frozen.as_ref().is_some_and(|f| live(prj, page, *i).is_some_and(|now| stored_bytes(f).as_deref() != Some(&bytes_of(&now)[..])));
    (0..places.len()).filter(differs).collect()
}

/// What a frozen view shows cannot change with its settings: refuses a change of them while the view keeps its picture.
/// Its place, the overall dimensions and the hand dimensions stay free.
pub fn check_frozen(before: &ModelView, after: &ModelView) -> Result<(), String> {
    let refused = |i: usize| Err(tr_fmt!("View {} is frozen: release it before you change what it shows", i + 1));
    let (old, new) = (before.places(), after.places());
    for (i, v) in new.iter().enumerate().filter(|(_, v)| v.frozen.is_some()) {
        let same: Vec<&ViewPlace> = old.iter().filter(|o| o.frozen == v.frozen).collect();
        if same.is_empty() {
            continue;
        }
        if !same.iter().any(|o| (o.dir, o.doors, &o.content) == (v.dir, v.doors, &v.content)) || before.lineup != after.lineup {
            return refused(i);
        }
        if i == 0 && old[0].frozen == v.frozen && (before.section, before.explode, before.explode_axis) != (after.section, after.explode, after.explode_axis) {
            return refused(i);
        }
    }
    Ok(())
}

/// The length a hand dimension measures (mm).
pub fn length(d: &HandDim) -> f32 {
    (0..3).map(|c| (d.b[c] - d.a[c]).powi(2)).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests;
