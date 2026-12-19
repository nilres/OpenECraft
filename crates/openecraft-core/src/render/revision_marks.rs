//! The revision marks of a page drawn by the rules of the project's revision style (roadmap
//! 3.19): the items changed since the last revision in the colour, line type and line weight of
//! their mark ([`Restyled`]), and the revision marker beside them in the colour and on the layer
//! of their mark ([`draw_markers`]). The built-in style only puts the marker, so a project that
//! chooses no style draws what it drew before styles.

use super::{patterned, Anchor, Draw, Ink, TextStyle, VAnchor};
use crate::analysis::Analysis;
use crate::geom::{cubic_points, p, Cubic, P};
use crate::model::graphics::LineTypeDef;
use crate::model::revision_style::{Change, Mark, Object, RevisionStyle};
use crate::model::{ImageItem, Project, SymbolInst};
use crate::symbols::SymbolDef;
use crate::revision::{self, ChangeKind};
use std::collections::HashMap;

/// The kind of change and the kind of object of a change of the comparison.
pub fn classify(c: &revision::Change) -> (Change, Object) {
    let object = match c.what {
        "Page" => return (Change::Page, Object::Page),
        "Symbol" | "Cable definition" => Object::Symbol,
        // The number of a wire has the ID of its wire and is drawn with it.
        "Wire" | "Wire number" | "Connection definition point" | "T-junction" => Object::Wire,
        "Text" => Object::Text,
        _ => Object::Graphic,
    };
    let change = match c.kind {
        ChangeKind::Added => Change::Added,
        ChangeKind::Removed => Change::Deleted,
        // Only the position changed: a move.
        ChangeKind::Modified if !c.details.is_empty() && c.details.iter().all(|d| d.field == "Position") => Change::Moved,
        ChangeKind::Modified => Change::Changed,
    };
    (change, object)
}

/// The style draws changes in a colour of their own.
pub fn colours(style: &RevisionStyle) -> bool {
    style.rules.values().any(|r| r.mark.color.is_some() || r.objects.values().any(|m| m.color.is_some()))
}

/// What a changed item is drawn with: the mark of its kind of object, and for a symbol that of
/// its property texts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemMark {
    pub item: Mark,
    pub texts: Mark,
}

impl ItemMark {
    fn changes_drawing(&self) -> bool {
        [&self.item, &self.texts].iter().any(|m| m.color.is_some() || m.line_type.is_some() || m.line_weight.is_some() || m.layer.is_some())
    }
}

/// The marks of the items of page `page_i` changed since the last revision that change how they
/// are drawn, by item id; none when there is no such item (the built-in style marks none).
pub fn item_marks(style: &RevisionStyle, an: &Analysis, page_i: usize) -> HashMap<u64, ItemMark> {
    let mut out = HashMap::new();
    let Some(pc) = an.changes.iter().find(|c| c.page == Some(page_i)) else { return out };
    for c in pc.changes.iter().filter(|c| c.kind != ChangeKind::Removed) {
        let (change, object) = classify(c);
        if object == Object::Page {
            continue;
        }
        let mark = ItemMark { item: style.mark(change, object), texts: if object == Object::Symbol { style.mark(change, Object::PropertyText) } else { Mark::default() } };
        if mark.changes_drawing() {
            out.insert(c.id, mark);
        }
    }
    out
}

/// Triangle with the upcoming revision index beside every item changed since the last revision
/// (at the title block for changed page properties and new pages) whose mark has the marker, in
/// the colour of the mark (none: the highlight) and on its layer.
pub fn draw_markers(d: &mut dyn Draw, prj: &Project, an: &Analysis, page_i: usize) {
    let Some(pc) = an.changes.iter().find(|c| c.page == Some(page_i)) else { return };
    let style = prj.revision_style();
    let name = crate::revision::next_name(prj);
    let mut done: Vec<(i64, i64)> = Vec::new();
    for c in &pc.changes {
        let (change, object) = classify(c);
        let mark = style.mark(change, object);
        if mark.marker != Some(true) {
            continue;
        }
        let at = if object == Object::Page { p(203.0, 262.0) } else { c.pos + p(3.5, -3.5) };
        // One mark per spot (e.g. a moved wire split into several).
        if done.contains(&at.key()) {
            continue;
        }
        done.push(at.key());
        let ink = mark.color.map_or(Ink::Highlight, Ink::Color);
        if let Some(layer) = &mark.layer {
            d.layer(Some(layer));
        }
        d.poly(&[at + p(0.0, -2.4), at + p(2.2, 1.4), at + p(-2.2, 1.4)], true, 0.2, ink, false);
        d.text(at + p(0.0, 0.3), &name, 1.5, Anchor::Center, VAnchor::Middle, ink);
        if mark.layer.is_some() {
            d.layer(None);
        }
    }
}

/// Draws through `inner` and draws the items of `marks` (announced by [`Draw::item`] and
/// [`Draw::begin_symbol`]) by their mark: colour, line type, line weight and layer; the property
/// texts of a symbol by its text mark. Selected items keep the ink of the selection, fills and
/// backgrounds theirs.
pub struct Restyled<'a> {
    inner: &'a mut dyn Draw,
    marks: &'a HashMap<u64, ItemMark>,
    line_types: &'a [LineTypeDef],
    item: Option<u64>,
    symbol: Option<u64>,
    field: bool,
    /// The layer the drawing asked for, and the one `inner` draws on.
    asked: Option<String>,
    drawn: Option<String>,
}

impl<'a> Restyled<'a> {
    pub fn new(inner: &'a mut dyn Draw, marks: &'a HashMap<u64, ItemMark>, prj: &'a Project) -> Restyled<'a> {
        Restyled { inner, marks, line_types: &prj.line_types, item: None, symbol: None, field: false, asked: None, drawn: None }
    }

    /// Puts `inner` on the layer of the mark of what is drawn now, otherwise on the one the
    /// drawing asked for.
    fn follow_layer(&mut self) {
        let want = self.mark().and_then(|m| m.layer.clone()).or_else(|| self.asked.clone());
        if want != self.drawn {
            self.inner.layer(want.as_deref());
            self.drawn = want;
        }
    }

    /// The mark of what is drawn now, none for an item without one.
    fn mark(&self) -> Option<&'a Mark> {
        let marks = self.marks;
        let m = marks.get(&self.symbol.or(self.item)?)?;
        Some(if self.field { &m.texts } else { &m.item })
    }

    fn ink(&self, ink: Ink) -> Ink {
        match (self.mark().and_then(|m| m.color), ink) {
            (_, Ink::Selected | Ink::Paper | Ink::Plate | Ink::Fill | Ink::Ghost) => ink,
            (Some(c), _) => Ink::Color(c),
            (None, _) => ink,
        }
    }

    fn width(&self, width: f32) -> f32 {
        match self.mark().and_then(|m| m.line_weight) {
            Some(w) if width > 0.0 && w > 0.0 => w,
            _ => width,
        }
    }

    /// The strokes of the line type of the mark on a line `width` wide; none: drawn as it is.
    fn dashes(&self, width: f32) -> Option<crate::graphics::Dashes> {
        let name = self.mark()?.line_type.as_deref()?;
        crate::graphics::find_line_type(self.line_types, name)?.dashes(0.0, width)
    }
}

impl Draw for Restyled<'_> {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, dashed: bool) {
        let (ink, width) = (self.ink(ink), self.width(width));
        match self.dashes(width) {
            Some(dashes) => patterned(self.inner, &[a, b], false, width, ink, dashes.period, &dashes.marks),
            None => self.inner.line(a, b, width, ink, dashed),
        }
    }
    fn poly(&mut self, pts: &[P], closed: bool, width: f32, ink: Ink, fill: bool) {
        let (ink, width) = (self.ink(ink), self.width(width));
        match self.dashes(width).filter(|_| !fill && pts.len() > 1) {
            Some(dashes) => patterned(self.inner, pts, closed, width, ink, dashes.period, &dashes.marks),
            None => self.inner.poly(pts, closed, width, ink, fill),
        }
    }
    fn circle(&mut self, c: P, r: f32, width: f32, ink: Ink, fill: bool) {
        let (ink, width) = (self.ink(ink), self.width(width));
        self.inner.circle(c, r, width, ink, fill);
    }
    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        let ink = self.ink(ink);
        self.inner.text(pos, text, size, h, v, ink);
    }
    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, ink: Ink) {
        let ink = self.ink(ink);
        self.inner.styled_text(pos, text, style, ink);
    }
    fn fan(&mut self, c: P, pts: &[P], ink: Ink) {
        let ink = self.ink(ink);
        self.inner.fan(c, pts, ink);
    }
    fn curve(&mut self, pieces: &[Cubic], closed: bool, width: f32, ink: Ink, fill: bool) {
        let (ink, width) = (self.ink(ink), self.width(width));
        match self.dashes(width).filter(|_| !fill) {
            Some(dashes) => {
                let mut pts = cubic_points(pieces);
                if closed && pts.len() > 1 {
                    pts.pop();
                }
                patterned(self.inner, &pts, closed, width, ink, dashes.period, &dashes.marks);
            }
            None => self.inner.curve(pieces, closed, width, ink, fill),
        }
    }
    fn rect(&mut self, a: P, b: P, width: f32, ink: Ink, fill: bool) {
        if !fill && self.dashes(self.width(width)).is_some() {
            return self.poly(&[a, p(b.x, a.y), b, p(a.x, b.y)], true, width, ink, fill);
        }
        let (ink, width) = (self.ink(ink), self.width(width));
        self.inner.rect(a, b, width, ink, fill);
    }
    fn view(&self) -> Option<(crate::geom::R, f32)> {
        self.inner.view()
    }
    fn link(&mut self, min: P, max: P, page: usize) {
        self.inner.link(min, max, page);
    }
    fn link_at(&mut self, min: P, max: P, page: usize, at: P) {
        self.inner.link_at(min, max, page, at);
    }
    fn link_symbol(&mut self, id: u64) {
        self.inner.link_symbol(id);
    }
    fn measure(&self, part: &str, text: &str, size: f32) -> f32 {
        self.inner.measure(part, text, size)
    }
    fn link_url(&mut self, min: P, max: P, url: &str) {
        self.inner.link_url(min, max, url);
    }
    fn image(&mut self, img: &ImageItem) {
        self.inner.image(img);
    }
    fn image_quad(&mut self, img: &ImageItem, corners: &[P; 4]) {
        self.inner.image_quad(img, corners);
    }
    fn group(&mut self, ink: Ink) {
        self.inner.group(ink);
    }
    fn layer(&mut self, name: Option<&str>) {
        self.asked = name.map(String::from);
        if self.mark().is_some_and(|m| m.layer.is_some()) {
            self.follow_layer();
        } else {
            self.inner.layer(name);
            self.drawn = self.asked.clone();
        }
    }
    fn begin_symbol(&mut self, def: &SymbolDef, s: &SymbolInst) {
        self.symbol = Some(s.id);
        self.follow_layer();
        self.inner.begin_symbol(def, s);
    }
    fn end_symbol(&mut self) {
        self.symbol = None;
        self.inner.end_symbol();
        self.follow_layer();
    }
    fn item(&mut self, id: Option<u64>) {
        self.item = id;
        self.follow_layer();
        self.inner.item(id);
    }
    fn field(&mut self, name: Option<&str>) {
        self.field = name.is_some();
        self.follow_layer();
        self.inner.field(name);
    }
    fn graphic(&mut self, on: bool) {
        self.inner.graphic(on);
    }
}

#[cfg(test)]
mod tests;
