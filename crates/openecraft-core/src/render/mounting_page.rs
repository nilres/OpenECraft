//! Mounting layout pages: the faces of an enclosure side by side at one scale with their
//! dimensions and the legend of the numbered tags, and where on the page each face lies, so
//! that the page editor finds the item under the pointer (roadmap 4.8).

use super::*;

/// How a mounting layout page is laid out.
struct Sheet<'a> {
    faces: Vec<Face>,
    /// The part of a face that shows, when the page shows one face alone.
    window: Option<R>,
    /// Sizes of the faces, mm of the enclosure.
    sizes: Vec<(f32, f32)>,
    /// Between two faces, mm of the enclosure.
    gap: f32,
    /// The scale: 1 : n.
    n: f32,
    numbers: BTreeMap<u64, TagNumber>,
    /// The labelling scheme of the page.
    scheme: Option<label_schemes::SchemeLabels<'a>>,
    /// Numbers and tags.
    legend: Vec<(usize, String)>,
    legend_rows: usize,
    columns: usize,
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
        None => std::iter::once(Face::Plate).chain(Face::ALL.into_iter().chain(panel::plane_faces(e)).filter(|f| *f != Face::Plate && e.items.iter().any(|i| i.face == *f))).collect(),
    };
    let scheme = label_schemes::SchemeLabels::of(prj, e, &faces, labels);
    let tags = PageTags { scheme: scheme.as_ref(), ..PageTags::page(None) };
    let gap = e.width * 0.25;
    // A face alone shows only the part its items take ([`face_window`]): the rest of a
    // tall door would make its devices and legend plates too small to read.
    let window = only.map(|f| face_window(prj, e, f));
    let sizes: Vec<(f32, f32)> = match window {
        Some(w) => vec![(w.width(), w.height())],
        None => faces.iter().map(|f| e.view_size(*f)).collect(),
    };
    let total_w = sizes.iter().map(|s| s.0).sum::<f32>() + gap * (faces.len() - 1) as f32;
    let total_h = sizes.iter().map(|s| s.1).fold(0.0, f32::max);
    // The tags that do not fit their devices are numbered and listed in a legend at the
    // right; the legend takes room from the views, which can make more tags too wide.
    // At most 8 columns, and the views keep 50 mm.
    let legend_rows = (((y1 - y0 - 8.0) / TAG_LEGEND_ROW) as usize).max(1);
    let most_columns = (((x1 - x0 - 50.0) / TAG_LEGEND_COLUMN).max(0.0) as usize).min(8);
    let mut columns = 0;
    let (n, numbers, legend) = loop {
        let width = (x1 - x0) - columns as f32 * TAG_LEGEND_COLUMN;
        let n = drawing_scale((total_w, total_h), (width, y1 - y0));
        let (numbers, legend) = numbered_tags(prj, e, &faces, 1.0 / n, &tags);
        let needed = legend.len().div_ceil(legend_rows).min(most_columns);
        if needed <= columns {
            break (n, numbers, legend);
        }
        columns = needed;
    };
    let views_x1 = x1 - columns as f32 * TAG_LEGEND_COLUMN;
    let k = 1.0 / n;
    let origin = p(x0 + ((views_x1 - x0) - total_w * k) / 2.0, y0 + ((y1 - y0) - total_h * k) / 2.0);
    Sheet { faces, window, sizes, gap, n, numbers, scheme, legend, legend_rows, columns, views_x1, origin }
}

impl Sheet<'_> {
    /// The faces with the place of their top left corner on the page.
    fn places(&self) -> impl Iterator<Item = (Face, P, (f32, f32))> + '_ {
        let k = 1.0 / self.n;
        let mut x = self.origin.x;
        self.faces.iter().zip(&self.sizes).map(move |(f, size)| {
            let o = p(x, self.origin.y);
            x += (size.0 + self.gap) * k;
            (*f, o, *size)
        })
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
    let views = s.places().map(|(face, o, (w, h))| {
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
        for it in prj.layout.enclosures[ei].items.iter().filter(|i| i.kind == ItemKind::Device && !i.tag.is_empty()) {
            let r = it.rect();
            let Some(v) = views.iter().find(|v| v.face == it.face) else { continue };
            let pos = v.at((r.min + r.max) * 0.5);
            if v.area.contains(pos) {
                out.entry(it.tag.clone()).or_default().push(crate::index::Loc { page, sym_id: it.id, pos });
            }
        }
    }
    out
}

/// Lets the cross references of main functions find these places.
pub fn install() {
    crate::references::set_panel_places(device_places);
}

pub(super) fn draw(d: &mut dyn Draw, prj: &Project, id: u64, only: Option<Face>, labels: &str, frame: &crate::frame::PlotFrame) {
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) else {
        let msg = tr("Enclosure not found - choose another one in the page properties");
        d.text(frame.area().min + p(15.0, 25.0), msg, 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
        return;
    };
    let P { x: x0, y: y0 } = drawing_area(frame).min;
    let s = lay_out(prj, e, only, labels, frame);
    let (n, window, origin) = (s.n, s.window, s.origin);
    let k = 1.0 / n;
    let (w, h) = window.map_or((e.width * k, e.height * k), |r| (r.width() * k, r.height() * k));
    let tags = PageTags { scheme: s.scheme.as_ref(), ..PageTags::page(Some(&s.numbers)) };
    if !s.legend.is_empty() && s.columns > 0 {
        draw_tag_legend(d, &s.legend, p(s.views_x1 + 4.0, y0), s.legend_rows, s.columns);
    }
    for (f, o, (fw, _)) in s.places() {
        if s.faces.len() > 1 || window.is_some() {
            let title = if f == Face::Door { tr("Door (front view)").to_string() } else { e.face_title(f) };
            d.text(p(o.x + fw * k / 2.0, o.y - 3.0), &title, 3.0, Anchor::Center, VAnchor::Bottom, Ink::Text);
        }
        let Some(r) = window else {
            draw_enclosure_tagged(d, e, f, false, o, k, &BTreeSet::new(), &BTreeSet::new(), prj, &tags);
            continue;
        };
        // Only what lies inside the window, which is drawn dashed.
        let (from, to) = (o, o + p(r.width() * k, r.height() * k));
        let shifted = o - p(r.min.x * k, r.min.y * k);
        let mut inside = Window { d, r: R::from_points(from, to) };
        draw_enclosure_tagged(&mut inside, e, f, false, shifted, k, &BTreeSet::new(), &BTreeSet::new(), prj, &tags);
        // The plates keep their text height, so at a small scale they may reach over the edge.
        draw_legend_plates(d, prj, e, f, shifted, k);
        for (a, b) in [(from, p(to.x, from.y)), (p(to.x, from.y), to), (to, p(from.x, to.y)), (p(from.x, to.y), from)] {
            d.line(a, b, 0.25, Ink::Frame, true);
        }
    }
    // Dimensions
    let bottom = origin.y + h + 6.0;
    d.line(p(origin.x, bottom), p(origin.x + w, bottom), 0.18, Ink::Frame, false);
    for x in [origin.x, origin.x + w] {
        d.line(p(x, bottom - 2.0), p(x, bottom + 2.0), 0.18, Ink::Frame, false);
    }
    d.text(p(origin.x + w / 2.0, bottom - 1.5), &format!("{:.0}", window.map_or(e.width, |r| r.width())), 2.5, Anchor::Center, VAnchor::Bottom, Ink::Text);
    let left = origin.x - 6.0;
    d.line(p(left, origin.y), p(left, origin.y + h), 0.18, Ink::Frame, false);
    for y in [origin.y, origin.y + h] {
        d.line(p(left - 2.0, y), p(left + 2.0, y), 0.18, Ink::Frame, false);
    }
    d.text(p(left - 1.5, origin.y + h / 2.0), &format!("{:.0}", window.map_or(e.height, |r| r.height())), 2.5, Anchor::Right, VAnchor::Middle, Ink::Text);
    let caption = format!("{}  {}  -  {:.0} x {:.0} x {:.0} mm  -  {}", e.name, e.part, e.width, e.height, e.depth, tr_fmt!("Scale 1:{}", n));
    d.text(p(x0, frame.area().max.y - 8.0), &caption, 3.0, Anchor::Left, VAnchor::Middle, Ink::Text);
}

#[cfg(test)]
mod tests;
