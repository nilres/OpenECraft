//! Mounting layout pages: the faces of an enclosure side by side at one scale with their
//! dimensions and the legend of the numbered tags, and where on the page each face lies, so
//! that the page editor finds the item under the pointer (roadmap 4.8).

use super::*;
use crate::references::Reference;

/// Width of a column of the legend, without and with cross references, and the height of a row, mm.
const COLUMN: f32 = 32.0;
const REFERENCE_COLUMN: f32 = 56.0;
const ROW: f32 = 3.4;
/// Text height of the legend, and the least one of its cross references.
const LEGEND_SIZE: f32 = 2.2;
const REFERENCE_MIN: f32 = 1.4;

/// A row of the legend: what it says and the tags of its devices, where it names their cross references.
struct LegendRow {
    text: String,
    tags: Vec<String>,
}

/// The rows of the numbered tags; where the page names cross references (roadmap F07.5) with the tags of their devices,
/// and the devices without a number after them.
fn legend(prj: &Project, e: &Enclosure, faces: &[Face], numbers: &BTreeMap<u64, TagNumber>, list: Vec<(usize, String)>, tags: &PageTags) -> Vec<LegendRow> {
    let mut rows: Vec<LegendRow> = list.into_iter().map(|(n, text)| LegendRow { text: format!("{n}  {text}"), tags: Vec::new() }).collect();
    if !prj.xref.panel_mains {
        return rows;
    }
    for it in faces.iter().flat_map(|f| tagged_devices(e, *f)) {
        let text = match numbers.get(&it.id) {
            Some(n) => format!("{}  {}", n.number, tags.label(prj, e, it).lines().collect::<Vec<_>>().join(" ")),
            None => tags.text(prj, e, it),
        };
        let row = rows.iter().position(|r| r.text == text).unwrap_or_else(|| {
            rows.push(LegendRow { text, tags: Vec::new() });
            rows.len() - 1
        });
        if !rows[row].tags.contains(&it.tag) {
            rows[row].tags.push(it.tag.clone());
        }
    }
    rows
}

/// How a mounting layout page is laid out.
struct Sheet<'a> {
    faces: Vec<Face>,
    /// The part of a face that shows, when the page shows one face alone.
    window: Option<R>,
    /// What each view takes, mm of the enclosure from the corner of its face: the dimensions beside it as well.
    extents: Vec<R>,
    /// How far the dimensions reach above the faces (negative), mm of the enclosure.
    above: f32,
    /// Between two faces, mm of the enclosure.
    gap: f32,
    /// The scale: 1 : n.
    n: f32,
    numbers: BTreeMap<u64, TagNumber>,
    /// The labelling scheme of the page.
    scheme: Option<label_schemes::SchemeLabels<'a>>,
    legend: Vec<LegendRow>,
    legend_rows: usize,
    columns: usize,
    /// Width of a column of the legend.
    column: f32,
    /// The right end of the views on the page; the legend stands beyond it.
    views_x1: f32,
    /// Top left corner of the first face on the page.
    origin: P,
}

/// The area of the page the views and the legend take.
fn drawing_area(frame: &crate::frame::PlotFrame) -> R {
    let a = frame.area();
    R { min: p(a.min.x + 25.0, a.min.y + 12.0), max: p(a.max.x - 15.0, a.max.y - 22.0) }
}

fn lay_out<'a>(prj: &'a Project, e: &Enclosure, only: Option<Face>, labels: &str, frame: &crate::frame::PlotFrame) -> Sheet<'a> {
    let R { min: P { x: x0, y: y0 }, max: P { x: x1, y: y1 } } = drawing_area(frame);
    // The mounting plate, then every other face that carries items (door, walls, roof,
    // bottom) side by side at one scale.
    // The face the page is set to shows alone.
    let faces: Vec<Face> = match only {
        Some(f) => vec![f],
        None => std::iter::once(Face::Plate).chain(Face::ALL.into_iter().chain(panel::plane_faces(e)).filter(|f| *f != Face::Plate && (e.items.iter().any(|i| i.face == *f) || e.face_dimensions.iter().any(|d| d.face == *f)))).collect(),
    };
    let scheme = label_schemes::SchemeLabels::of(prj, e, &faces, labels);
    let tags = PageTags { scheme: scheme.as_ref(), ..PageTags::page(None) };
    let gap = e.width * 0.25;
    // A face alone shows only the part its items take ([`face_window`]): the rest of a
    // tall door would make its devices and legend plates too small to read.
    let window = only.map(|f| face_window(prj, e, f));
    let extents: Vec<R> = match window {
        Some(w) => vec![R::from_points(p(0.0, 0.0), p(w.width(), w.height()))],
        None => faces.iter().map(|f| view_extent(prj, e, *f)).collect(),
    };
    let above = extents.iter().map(|r| r.min.y).fold(0.0, f32::min);
    let total_w = extents.iter().map(R::width).sum::<f32>() + gap * (faces.len() - 1) as f32;
    let total_h = extents.iter().map(|r| r.max.y).fold(0.0, f32::max) - above;
    // The tags that do not fit their devices are numbered and listed in a legend at the
    // right; the legend takes room from the views, which can make more tags too wide.
    // Its width does not depend on the cross references, which need the device index.
    let column = if prj.xref.panel_mains { REFERENCE_COLUMN } else { COLUMN };
    // At most 8 columns, and the views keep 50 mm.
    let legend_rows = (((y1 - y0 - 8.0) / ROW) as usize).max(1);
    let most_columns = (((x1 - x0 - 50.0) / column).max(0.0) as usize).min(8);
    let mut columns = 0;
    let (n, numbers, legend) = loop {
        let width = (x1 - x0) - columns as f32 * column;
        let n = drawing_scale((total_w, total_h), (width, y1 - y0));
        let (numbers, list) = numbered_tags(prj, e, &faces, 1.0 / n, &tags);
        let legend = legend(prj, e, &faces, &numbers, list, &tags);
        let needed = legend.len().div_ceil(legend_rows).min(most_columns);
        if needed <= columns {
            break (n, numbers, legend);
        }
        columns = needed;
    };
    let views_x1 = x1 - columns as f32 * column;
    let k = 1.0 / n;
    let origin = p(x0 + ((views_x1 - x0) - total_w * k) / 2.0, y0 + ((y1 - y0) - total_h * k) / 2.0);
    Sheet { faces, window, extents, above, gap, n, numbers, scheme, legend, legend_rows, columns, column, views_x1, origin }
}

impl Sheet<'_> {
    /// The faces with the place of their top left corner on the page and what their views take.
    fn places(&self) -> impl Iterator<Item = (Face, P, R)> + '_ {
        let k = 1.0 / self.n;
        let mut x = self.origin.x;
        self.faces.iter().zip(&self.extents).map(move |(f, extent)| {
            let o = p(x - extent.min.x * k, self.origin.y - self.above * k);
            x += (extent.width() + self.gap) * k;
            (*f, o, *extent)
        })
    }

    /// The rows of the legend there is room for, each with its place; `top`: the upper edge of the drawing area.
    fn legend_places(&self, top: f32) -> impl Iterator<Item = (P, &LegendRow)> {
        self.legend.iter().take(self.legend_rows * self.columns).enumerate().map(move |(i, r)| {
            let (col, row) = (i / self.legend_rows, i % self.legend_rows);
            (p(self.views_x1 + 4.0 + col as f32 * self.column, top + 2.0 + (row as f32 + 1.0) * ROW), r)
        })
    }

    fn draw_legend(&self, d: &mut dyn Draw, top: f32) {
        if self.legend.is_empty() || self.columns == 0 {
            return;
        }
        let at = p(self.views_x1 + 4.0, top);
        d.text(at, tr("Tag"), 2.5, Anchor::Left, VAnchor::Middle, Ink::Text);
        d.line(at + p(0.0, 2.0), at + p(self.column - 4.0, 2.0), 0.15, Ink::Frame, false);
        for (c, r) in self.legend_places(top) {
            d.text(c, &r.text, LEGEND_SIZE, Anchor::Left, VAnchor::Middle, Ink::Text);
        }
    }

    /// The cross references of the legend with their places and text heights: behind the text of their row, smaller where
    /// they would not fit the column.
    fn references(&self, prj: &Project, idx: &Index, page_i: usize, top: f32) -> Vec<(P, f32, Reference)> {
        let mut out = Vec::new();
        for (c, r) in self.legend_places(top) {
            let refs: Vec<Reference> = r.tags.iter().flat_map(|t| crate::references::of_mounted(prj, idx, page_i, t)).collect();
            let from = text_width(&r.text, LEGEND_SIZE) + 2.0;
            let wide: f32 = refs.iter().map(|r| text_width(&r.text, LEGEND_SIZE) + 1.5).sum();
            let size = (LEGEND_SIZE * (self.column - 2.5 - from) / wide.max(0.1)).clamp(REFERENCE_MIN, LEGEND_SIZE);
            let mut x = c.x + from;
            for r in refs {
                let next = x + text_width(&r.text, size) + 1.5;
                out.push((p(x, c.y), size, r));
                x = next;
            }
        }
        out
    }
}

/// Where a mounting layout page shows a face of its enclosure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceView {
    pub face: Face,
    /// The part of the page the face takes.
    pub area: R,
    /// The place of the origin of the face, which the items are measured from.
    origin: P,
    n: f32,
}

impl FaceView {
    /// Where a point of the face lies on the page.
    pub fn at(&self, q: P) -> P {
        self.origin + q * (1.0 / self.n)
    }

    /// The point of the face a point of the page shows.
    pub fn on_face(&self, q: P) -> P {
        (q - self.origin) * self.n
    }

    /// The scale of the page: 1 : n.
    pub fn scale(&self) -> f32 {
        self.n
    }
}

/// The row of the enclosure a mounting layout page shows and the places of its faces; nothing
/// for another page and for one whose enclosure is gone.
pub fn views(prj: &Project, page_i: usize) -> Option<(usize, Vec<FaceView>)> {
    let page = prj.pages.get(page_i)?;
    let PageKind::Mounting(id) = page.kind else { return None };
    let ei = prj.layout.enclosures.iter().position(|e| e.id == id)?;
    let e = &prj.layout.enclosures[ei];
    let s = lay_out(prj, e, page.mounting_face, &page.label_scheme, &crate::frame::of_page(prj, page_i));
    let k = 1.0 / s.n;
    let views = s.places().map(|(face, o, _)| {
        let (w, h) = s.window.map_or_else(|| e.view_size(face), |r| (r.width(), r.height()));
        let from = s.window.map_or(p(0.0, 0.0), |r| r.min);
        FaceView { face, area: R { min: o, max: o + p(w * k, h * k) }, origin: o + (e.face_offset(face) - from) * k, n: s.n }
    });
    Some((ei, views.collect()))
}

/// Where the mounting layout pages show the devices, by their tags: the middle of each item inside the part of its face
/// the page draws ([`crate::references::panel_places`]).
fn device_places(prj: &Project) -> std::collections::HashMap<String, Vec<crate::index::Loc>> {
    let mut out: std::collections::HashMap<String, Vec<crate::index::Loc>> = Default::default();
    for page in 0..prj.pages.len() {
        let Some((ei, views)) = views(prj, page) else { continue };
        for (it, pos) in devices_shown(&prj.layout.enclosures[ei], &views) {
            out.entry(it.tag.clone()).or_default().push(crate::index::Loc { page, sym_id: it.id, pos });
        }
    }
    out
}

/// The devices with a tag whose middle a page shows, and where.
fn devices_shown<'a>(e: &'a Enclosure, views: &'a [FaceView]) -> impl Iterator<Item = (&'a PanelItem, P)> {
    e.items.iter().filter(|i| i.kind == ItemKind::Device && !i.tag.is_empty()).filter_map(|it| {
        let r = it.rect();
        let v = views.iter().find(|v| v.face == it.face)?;
        let pos = v.at((r.min + r.max) * 0.5);
        v.area.contains(pos).then_some((it, pos))
    })
}

/// The devices a mounting layout page shows with their cross references to the main functions; nothing where the project
/// does not want them ([`crate::model::CrossRefs::panel_mains`]).
pub fn references(prj: &Project, idx: &Index, page_i: usize) -> Vec<(u64, String, Vec<Reference>)> {
    let Some((ei, views)) = views(prj, page_i).filter(|_| prj.xref.panel_mains) else { return Vec::new() };
    let whole = devices_shown(&prj.layout.enclosures[ei], &views).filter(|(it, _)| it.terminal.is_empty());
    whole.map(|(it, _)| (it.id, it.tag.clone(), crate::references::of_mounted(prj, idx, page_i, &it.tag))).collect()
}

/// The cross references in the legend of a mounting layout page: where each is drawn, the page and the function it leads to.
pub fn reference_targets(prj: &Project, idx: &Index, page_i: usize) -> Vec<(R, usize, u64)> {
    let page = &prj.pages[page_i];
    let PageKind::Mounting(id) = page.kind else { return Vec::new() };
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id).filter(|_| prj.xref.panel_mains) else { return Vec::new() };
    let frame = crate::frame::of_page(prj, page_i);
    let refs = lay_out(prj, e, page.mounting_face, &page.label_scheme, &frame).references(prj, idx, page_i, drawing_area(&frame).min.y);
    refs.into_iter().filter_map(|(q, size, r)| Some((R { min: q - p(0.0, size * 0.7), max: q + p(text_width(&r.text, size), size * 0.7) }, r.page?, r.sym_id))).collect()
}

/// Lets the cross references of main functions find these places.
pub fn install() {
    crate::references::set_panel_places(device_places);
}

pub(super) fn draw(d: &mut dyn Draw, prj: &Project, idx: &Index, page_i: usize, id: u64, frame: &crate::frame::PlotFrame) {
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) else {
        let msg = tr("Enclosure not found - choose another one in the page properties");
        d.text(frame.area().min + p(15.0, 25.0), msg, 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
        return;
    };
    let P { x: x0, y: y0 } = drawing_area(frame).min;
    let page = &prj.pages[page_i];
    let s = lay_out(prj, e, page.mounting_face, &page.label_scheme, frame);
    let (n, window, origin) = (s.n, s.window, s.origin);
    let k = 1.0 / n;
    let (w, h) = window.map_or((e.width * k, e.height * k), |r| (r.width() * k, r.height() * k));
    let tags = PageTags { scheme: s.scheme.as_ref(), ..PageTags::page(Some(&s.numbers)) };
    s.draw_legend(d, y0);
    for (q, size, r) in s.references(prj, idx, page_i, y0) {
        d.text(q, &r.text, size, Anchor::Left, VAnchor::Middle, Ink::CrossRef);
        if let Some(to) = r.page {
            d.link_symbol(r.sym_id);
            link_text(d, q, &r.text, size, Anchor::Left, to);
        }
    }
    for (f, o, extent) in s.places() {
        if s.faces.len() > 1 || window.is_some() {
            let title = if f == Face::Door { tr("Door (front view)").to_string() } else { e.face_title(f) };
            d.text(o + p((extent.min.x + extent.max.x) * k / 2.0, extent.min.y * k - 3.0), &title, 3.0, Anchor::Center, VAnchor::Bottom, Ink::Text);
        }
        let Some(r) = window else {
            draw_enclosure_tagged(d, e, f, false, o, k, &BTreeSet::new(), &BTreeSet::new(), prj, &tags);
            draw_dimensions_of(d, prj, e, f, o, k);
            continue;
        };
        // Only what lies inside the window, which is drawn dashed.
        let (from, to) = (o, o + p(r.width() * k, r.height() * k));
        let shifted = o - p(r.min.x * k, r.min.y * k);
        let mut inside = Window { d, r: R::from_points(from, to) };
        draw_enclosure_tagged(&mut inside, e, f, false, shifted, k, &BTreeSet::new(), &BTreeSet::new(), prj, &tags);
        // The plates keep their text height, so at a small scale they may reach over the edge.
        draw_legend_plates(d, prj, e, f, shifted, k);
        draw_dimensions_of(d, prj, e, f, shifted, k);
        for (a, b) in [(from, p(to.x, from.y)), (p(to.x, from.y), to), (to, p(from.x, to.y)), (p(from.x, to.y), from)] {
            d.line(a, b, 0.25, Ink::Frame, true);
        }
    }
    // The overall dimensions of the first view, outside the dimensions beside it.
    let beside = s.extents.first().copied().unwrap_or(R::from_points(p(0.0, 0.0), p(0.0, 0.0)));
    let origin = origin - p(beside.min.x * k, s.above * k);
    let units = prj.layout.units;
    let bottom = origin.y + h.max(beside.max.y * k) + 6.0;
    d.line(p(origin.x, bottom), p(origin.x + w, bottom), 0.18, Ink::Frame, false);
    for x in [origin.x, origin.x + w] {
        d.line(p(x, bottom - 2.0), p(x, bottom + 2.0), 0.18, Ink::Frame, false);
    }
    d.text(p(origin.x + w / 2.0, bottom - 1.5), &units.drawn(window.map_or(e.width, |r| r.width())), 2.5, Anchor::Center, VAnchor::Bottom, Ink::Text);
    let left = origin.x + beside.min.x * k - 6.0;
    d.line(p(left, origin.y), p(left, origin.y + h), 0.18, Ink::Frame, false);
    for y in [origin.y, origin.y + h] {
        d.line(p(left - 2.0, y), p(left + 2.0, y), 0.18, Ink::Frame, false);
    }
    d.text(p(left - 1.5, origin.y + h / 2.0), &units.drawn(window.map_or(e.height, |r| r.height())), 2.5, Anchor::Right, VAnchor::Middle, Ink::Text);
    let size = units.size(&[e.width, e.height, e.depth]).replace('×', "x");
    let caption = format!("{}  {}  -  {size}  -  {}", e.name, e.part, tr_fmt!("Scale 1:{}", n));
    d.text(p(x0, frame.area().max.y - 8.0), &caption, 3.0, Anchor::Left, VAnchor::Middle, Ink::Text);
}

#[cfg(test)]
mod tests;
