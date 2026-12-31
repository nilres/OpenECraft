//! A contact image turned by quarter turns, whatever its form: what is drawn turns around its origin, the texts stay
//! readable from below or from the right (roadmap F07.6).

use super::*;
use crate::text::TextStyle;

/// `q` turned counter-clockwise around `pivot`.
fn turn(q: P, pivot: P, quarters: u8) -> P {
    let d = q - pivot;
    pivot + match quarters % 4 {
        0 => d,
        1 => p(d.y, -d.x),
        2 => p(-d.x, -d.y),
        _ => p(-d.y, d.x),
    }
}

/// The area `r` turned around `pivot`.
pub(super) fn turned(r: R, pivot: P, quarters: u8) -> R {
    let (a, b) = (turn(r.min, pivot, quarters), turn(r.max, pivot, quarters));
    R::from_points(p(a.x.min(b.x), a.y.min(b.y)), p(a.x.max(b.x), a.y.max(b.y)))
}

/// Draws on `d`, turned.
pub(super) struct Turned<'a> {
    pub(super) d: &'a mut dyn Draw,
    pub(super) pivot: P,
    pub(super) quarters: u8,
}

impl Turned<'_> {
    fn at(&self, q: P) -> P {
        turn(q, self.pivot, self.quarters)
    }
}

impl Draw for Turned<'_> {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, dashed: bool) {
        let (a, b) = (self.at(a), self.at(b));
        self.d.line(a, b, width, ink, dashed);
    }
    fn poly(&mut self, pts: &[P], closed: bool, width: f32, ink: Ink, fill: bool) {
        let pts: Vec<P> = pts.iter().map(|q| self.at(*q)).collect();
        self.d.poly(&pts, closed, width, ink, fill);
    }
    fn circle(&mut self, c: P, r: f32, width: f32, ink: Ink, fill: bool) {
        let c = self.at(c);
        self.d.circle(c, r, width, ink, fill);
    }
    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.styled_text(pos, text, &TextStyle::plain(size, h, v), ink);
    }
    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, ink: Ink) {
        let mut style = *style;
        // Upside down a text would be read from above or from the left: it turns half round in its place.
        if self.quarters >= 2 {
            style.h = match style.h {
                Anchor::Left => Anchor::Right,
                Anchor::Center => Anchor::Center,
                Anchor::Right => Anchor::Left,
            };
            style.v = match style.v {
                VAnchor::Top => VAnchor::Bottom,
                VAnchor::Middle => VAnchor::Middle,
                VAnchor::Bottom => VAnchor::Top,
            };
        }
        style.angle += f32::from(self.quarters % 2) * 90.0;
        let pos = self.at(pos);
        self.d.styled_text(pos, text, &style, ink);
    }
    fn link(&mut self, min: P, max: P, page: usize) {
        let r = turned(R::from_points(min, max), self.pivot, self.quarters);
        self.d.link(r.min, r.max, page);
    }
    fn link_symbol(&mut self, id: u64) {
        self.d.link_symbol(id);
    }
    fn links(&self) -> bool {
        self.d.links()
    }
    fn measure(&self, part: &str, text: &str, size: f32) -> f32 {
        self.d.measure(part, text, size)
    }
    fn group(&mut self, ink: Ink) {
        self.d.group(ink);
    }
    fn layer(&mut self, name: Option<&str>) {
        self.d.layer(name);
    }
    fn item(&mut self, id: Option<u64>) {
        self.d.item(id);
    }
    fn detail(&mut self, size: Option<f32>) {
        self.d.detail(size);
    }
}
