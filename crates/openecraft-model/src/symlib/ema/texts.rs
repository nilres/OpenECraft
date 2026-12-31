//! The texts of a function on a page of a project, where EPLAN puts them: at places of its own (`S53x5` of the function),
//! else at those of its symbol. Found by comparing a project with its PDF:
//!
//! | Attribute | Meaning |
//! | --- | --- |
//! | `A771`, `A772` | the property and its index |
//! | `A501` | the place, from the insertion point; of a property of a connection point (bit 16 of `A503`) from that point |
//! | `A4`, `A502` | the number of the place, and the object and number of the one it hangs on |
//! | `A503` | bits: 2 it hangs on another one, 4 others hang on it, 8 below it |
//! | `A952` | another arrangement than the usual one, by its number |
//! | `A953` | 2: the place for the other direction of the text, not shown |
//!
//! A text without content takes no room: the next one moves up. The tag (20010) stands only at a function it was entered
//! at, not at the further poles beside it.
use super::{fields, justification, number, plug, xy, Frame, Reader};
use crate::geom::{p, P};
use crate::symbols::{FieldKind, Func, Prim};
use openecraft_parts::xml::Element;
use std::collections::BTreeMap;
use std::ops::Range;

/// The place a text was given, and the one others hang on: the last text above that shows something, with its size.
#[derive(Clone, Copy)]
struct Placed {
    pos: P,
    size: Option<f32>,
}

/// Whether the text belongs to the usual arrangement and is shown.
fn shown(field: &Element) -> bool {
    field.attribute("A952").is_none_or(|n| n == "0") && field.attribute("A953") != Some("2") && field.attribute("A406") != Some("1")
}

impl Reader<'_> {
    /// The height of a text: its own, else that of its layer.
    pub(super) fn text_size(&self, field: &Element) -> f32 {
        let of = |el: Option<&Element>| el.and_then(|s| s.attribute("A961")).and_then(number).filter(|v| *v > 0.);
        let layer = || field.attribute("A411").and_then(|key| self.layers.get(key)).and_then(|l| of(l.child("S54x1432")));
        of(field.child("S54x505")).or_else(|| if self.per_function { layer() } else { None }).unwrap_or(2.)
    }

    /// Draws the texts of a function whose connection points are the pins from `first` on.
    pub(super) fn arranged_texts(&mut self, el: &Element, f: Frame, first: usize) {
        let own: Vec<&Element> = el.all("S53x5").collect();
        let of_symbol = || {
            let library = self.libraries.get(el.attribute("A1261")?)?;
            let key = format!("user:eplan-lib:{library}:{}:{}", el.attribute("A1262")?, el.attribute("A1263").unwrap_or("0"));
            Some(self.texts?.get(&key)?.iter().collect())
        };
        let list: Vec<&Element> = if own.is_empty() { of_symbol().unwrap_or_default() } else { own };
        let pins = first..self.result.symbol.pins.len();
        // The designations of the points stand at their places; without places the symbol shows them itself.
        let places_points = list.iter().any(|t| t.attribute("A771") == Some("20028"));
        if places_points && !pins.is_empty() {
            self.result.symbol.show_pin_labels = false;
        }
        let mut placed: BTreeMap<&str, Placed> = BTreeMap::new();
        for field in list.into_iter().filter(|t| shown(t)) {
            let bits = field.attribute("A503").and_then(|b| b.parse::<u32>().ok()).unwrap_or(0);
            let size = self.text_size(field);
            let above = field.attribute("A502").filter(|_| bits & 10 == 10).and_then(|o| placed.get(o.rsplit('/').next()?)).copied();
            let own = field.attribute("A501").and_then(xy).unwrap_or_default();
            let pos = match above {
                Some(Placed { pos, size: Some(over) }) => {
                    let turn = field.child("S54x505").and_then(|s| s.attribute("A962")).and_then(number).unwrap_or_default();
                    pos + p(turn.sin(), -turn.cos()) * (crate::text::LINE * (over + size) * 0.5)
                }
                Some(head) => head.pos,
                None => own,
            };
            let before = self.result.symbol.prims.len();
            self.arranged_text(el, field, pos, f, pins.clone(), bits & 16 != 0);
            let drawn = self.result.symbol.prims.len() > before;
            if let Some(id) = field.attribute("A4") {
                placed.insert(id, if drawn { Placed { pos, size: Some(size) } } else { above.unwrap_or(Placed { pos, size: None }) });
            }
        }
    }

    /// One text. The tag, the number of a terminal and the designations of the points are fields, which follow the device
    /// when it is edited; the others are drawn as the property reads.
    fn arranged_text(&mut self, el: &Element, field: &Element, pos: P, f: Frame, pins: Range<usize>, of_point: bool) {
        let id = field.attribute("A771").unwrap_or("");
        let index = field.attribute("A772").and_then(|i| i.parse::<usize>().ok()).unwrap_or(0);
        let point = index.checked_sub(1).map(|i| pins.start + i).filter(|i| pins.contains(i));
        // A place at a connection point counts from there.
        let f = match point.filter(|_| of_point) {
            Some(i) => Frame { origin: self.result.symbol.pins[i].pos, ..f },
            None => f,
        };
        let terminal = self.result.symbol.func == Func::Terminal || el.attribute("A1381").is_some_and(|c| c.trim() == "100");
        let kind = match id {
            // EPLAN writes the tag where it was entered (`P144`), not at a function that has it from the one before.
            "20010" => {
                self.result.symbol.show_tag = false;
                let entered = el.child("P144").is_some_and(|d| ["P20013", "P20014"].iter().any(|n| d.attribute(n).is_some_and(|t| !t.trim().is_empty())));
                if !entered {
                    return;
                }
                Some(FieldKind::Tag)
            }
            "20030" if terminal => Some(FieldKind::Label),
            "20028" => {
                let named = point.filter(|_| fields(el, "A185").get(index.wrapping_sub(1)).is_some_and(|n| !n.is_empty()));
                let Some(i) = named else { return };
                Some(FieldKind::Pin(i))
            }
            // The plug stands before the designation of its point.
            "20406" if !pins.is_empty() && !plug(el).is_empty() => return,
            _ => None,
        };
        let Some(kind) = kind else {
            // The property of a connection point is read as one of the function here: its place is known already.
            self.property(el, field, Some(pos), f, 0..0);
            return;
        };
        let style = field.child("S54x505");
        let turn = style.and_then(|s| s.attribute("A962")).and_then(number).unwrap_or_default();
        let axis = f.x * turn.cos() + f.y * turn.sin();
        let size = self.text_size(field);
        let (anchor, below) = justification(style);
        let pos = f.at(pos) + p(-axis.y, axis.x) * (below * size / axis.len().max(f32::EPSILON));
        let degrees = (-axis.y).atan2(axis.x).to_degrees();
        self.result.symbol.prims.push(Prim::Field { kind, pos, size, anchor, angle: (degrees.abs() > 0.01).then_some(degrees) });
    }
}
