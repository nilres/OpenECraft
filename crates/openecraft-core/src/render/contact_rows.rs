//! The contact image as a mirror of the contacts: each with its connection point
//! designations and its cross reference, in rows or upright side by side.

use super::*;

/// From the middle of a contact to its designations, and to a cross reference beside it.
const PIN: f32 = 3.6;
const REFERENCE: f32 = 7.5;
/// Between two neighbouring upright contacts at the least.
const MIN_COLUMN: f32 = 5.0;

/// Where a text of a contact stands and how it is aligned.
type Place = (P, Anchor);

/// Where the texts of one contact stand, measured from the middle of the contact.
struct Texts {
    left: Place,
    right: Place,
    reference: Place,
}

fn width(t: &str, size: f32) -> f32 {
    row_text_width(t) * size / SMALL_SIZE
}

fn reference_text(row: &ContactRow) -> &str {
    row.reference.as_ref().map_or("reserve", |(t, ..)| t.as_str())
}

/// The designations of a row its options show.
fn pins<'a>(row: &'a ContactRow, o: &ContactImageOptions) -> (&'a str, &'a str) {
    (if o.hide_first_pin { "" } else { &row.left }, if o.hide_second_pin { "" } else { &row.right })
}

fn texts(row: &ContactRow, o: &ContactImageOptions, size: f32) -> Texts {
    let (first, second) = pins(row, o);
    if o.upright {
        let line = |n: f32| (PIN - 0.3) + size * (0.6 + 1.3 * n);
        let after = |hidden: bool| if hidden { 0.0 } else { 1.0 };
        let reference = if o.references_left { -line(after(o.hide_first_pin)) } else { line(after(o.hide_second_pin)) };
        return Texts { left: (p(0.0, -line(0.0)), Anchor::Center), right: (p(0.0, line(0.0)), Anchor::Center), reference: (p(0.0, reference), Anchor::Center) };
    }
    let beside = |pin: &str, hidden: bool| if hidden { PIN + 0.6 } else { (PIN + 0.6 + width(pin, size)).max(REFERENCE) };
    let reference = if o.references_left {
        (p(-beside(first, o.hide_first_pin), 0.0), Anchor::Right)
    } else {
        (p(beside(second, o.hide_second_pin), 0.0), Anchor::Left)
    };
    Texts { left: (p(-PIN, 0.0), Anchor::Right), right: (p(PIN, 0.0), Anchor::Left), reference }
}

/// From one contact to the next: further apart for larger and, upright, for wider texts.
pub(super) fn step(image: &ContactImage) -> P {
    step_of(&image.rows, &image.style.options, image.size)
}

fn step_of(rows: &[ContactRow], o: &ContactImageOptions, size: f32) -> P {
    if !o.upright {
        return p(0.0, CONTACT_ROW * (size / SMALL_SIZE).max(1.0));
    }
    let widest = rows.iter().flat_map(|r| { let (a, b) = pins(r, o); [a, b, reference_text(r)] }).map(|t| width(t, size)).fold(0.0, f32::max);
    p((widest + 1.2).max(MIN_COLUMN), 0.0)
}

/// Area of the rows with the middle of the first contact at the origin.
fn area(rows: &[ContactRow], o: &ContactImageOptions, size: f32) -> R {
    let step = step_of(rows, o, size);
    // Half of what a contact takes across its direction.
    let half = if o.upright { p(step.x / 2.0, PIN) } else { p(PIN, step.y / 2.0) };
    let mut r = R::nothing();
    for (i, row) in rows.iter().enumerate() {
        let c = step * i as f32;
        r.extend(c - half);
        r.extend(c + half);
        let t = texts(row, o, size);
        let (first, second) = pins(row, o);
        for (text, (at, anchor)) in [(first, t.left), (second, t.right), (reference_text(row), t.reference)] {
            if text.is_empty() {
                continue;
            }
            // Turned, a text runs towards the symbol: measured as it is drawn, not by the count of its letters.
            let w = if o.quarters() == 0 { width(text, size) } else { width(text, size).max(crate::text::drawn_width(text, size, false)) };
            let x = match anchor {
                Anchor::Left => 0.0,
                Anchor::Center => -w / 2.0,
                Anchor::Right => -w,
            };
            let h = if o.upright { size * 0.65 } else { step.y / 2.0 };
            r.extend(c + at + p(x, -h));
            r.extend(c + at + p(x + w, h));
        }
    }
    r
}

pub(super) fn bounds(image: &ContactImage) -> R {
    let (area, o) = (area(&image.rows, &image.style.options, image.size), image.origin + image.shift);
    R::from_points(area.min + o, area.max + o)
}

/// Where the first contact of the contact image of a symbol is drawn when it is not placed
/// by hand. Right of the connection points of an upright symbol, so that neither the
/// contacts nor the widest text left of them ("1 3 5") overlap its wires or the
/// conductors of the other poles; below a turned one, clear of its wires and connection
/// point designations on both sides.
pub fn contact_image_origin(prj: &Project, page_i: usize, def: &SymbolDef, s: &SymbolInst, rows: &[ContactRow], options: &ContactImageOptions) -> P {
    let bounds = s.bounds(def);
    let area = area(rows, options, SMALL_SIZE);
    let x = if s.rot.is_multiple_of(2) { pins_right(def, s) + 7.5_f32.max(0.6 - area.min.x) } else { bounds.center().x };
    match s.contact_image_place.unwrap_or(prj.xref.contact_image_place) {
        ContactImagePlace::Symbol | ContactImagePlace::None => p(x, bounds.max.y + 1.5 - area.min.y),
        ContactImagePlace::PageBottom => p(x, crate::frame::of_page(prj, page_i).area().max.y - 1.0 - area.max.y),
    }
}

/// The entry `at` with the cross reference underlined, for the contacts that open.
pub(super) fn underlined(at: Option<&ArrangedText>, row: &ContactRow, o: &ContactImageOptions) -> Option<ArrangedText> {
    let opens = row.symbol.is_none() && matches!(row.kind.base(), ContactKind::Nc | ContactKind::Changeover);
    if !o.underline_nc || !opens {
        return at.cloned();
    }
    let mut at = at.cloned().unwrap_or_default();
    at.text.underline = true;
    Some(at)
}

/// The cross reference of a row at `q` with its link.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_reference(d: &mut dyn Draw, prj: &Project, export: bool, at: Option<&ArrangedText>, q: P, reference: &(String, usize, u64), size: f32, anchor: Anchor) {
    let (text, page, id) = reference;
    arranged_text(d, prj, export, at, q, text, size, anchor, VAnchor::Middle, Ink::CrossRef);
    if *id == 0 {
        return;
    }
    d.layer(at.map(|a| a.text.layer.as_str()).filter(|l| !l.is_empty()));
    d.link_symbol(*id);
    link_text(d, q, text, size, anchor, *page);
    d.layer(None);
}

/// The contact image in the settings of its arrangement entry (`at`: layer, height and
/// shift of the texts; the rows are further apart for larger texts).
pub(super) fn draw_contact_image(d: &mut dyn Draw, prj: &Project, export: bool, at: Option<&ArrangedText>, image: &ContactImage, ink: Ink) {
    if at.is_some_and(|a| a.text.hidden || !graphics::shown(prj, &a.text.layer, export)) {
        return;
    }
    // The size of the image has the height of the entry already. The rows, glyphs and links keep
    // their upright place: the angle of the entry is no setting of the image.
    let upright = at.map(|a| ArrangedText { angle: 0.0, size: if a.size > 0.0 { a.size * image.style.options.text_factor() } else { 0.0 }, ..a.clone() });
    let at = upright.as_ref();
    let mut turned = contact_turn::Turned { d, pivot: image.origin + image.shift, quarters: image.style.options.quarters() };
    let d: &mut dyn Draw = if turned.quarters == 0 { &mut *turned.d } else { &mut turned };
    image.lines.draw(d, prj, export, at, image, ink);
    match image.style.form {
        ContactImageForm::Mirror => draw_rows(d, prj, export, at, image, ink),
        ContactImageForm::Cross => contact_cross::draw(d, prj, export, at, image, ink),
        ContactImageForm::Table => contact_table::draw(d, prj, export, at, image, ink),
    }
}

fn draw_rows(d: &mut dyn Draw, prj: &Project, export: bool, at: Option<&ArrangedText>, image: &ContactImage, ink: Ink) {
    let layer = at.map(|a| a.text.layer.as_str()).filter(|l| !l.is_empty());
    let (size, o) = (image.size, &image.style.options);
    for (i, row) in image.rows.iter().enumerate() {
        let c = image.row_at(i);
        let (text_ink, line_ink) = match (&row.reference, ink) {
            (None, Ink::Text) => (Ink::FrameText, Ink::Frame),
            (_, Ink::Text) => (Ink::Text, Ink::Line),
            _ => (ink, ink),
        };
        d.layer(layer);
        match (&row.drawn, &row.symbol) {
            (Some(key), _) => drawn_glyph(d, prj, c, key, o.upright, line_ink),
            (None, Some(key)) => own_glyph(d, prj, c, key, o.upright, line_ink),
            (None, None) => mirror_glyph(d, c, row.kind, o.upright, line_ink),
        }
        d.layer(None);
        let t = texts(row, o, size);
        let (first, second) = pins(row, o);
        for (text, (offset, anchor)) in [(first, t.left), (second, t.right)] {
            if !text.is_empty() {
                arranged_text(d, prj, export, at, c + offset, text, size, anchor, VAnchor::Middle, text_ink);
            }
        }
        let (offset, anchor) = t.reference;
        match &row.reference {
            Some(reference) => draw_reference(d, prj, export, underlined(at, row, o).as_ref(), c + offset, reference, size, anchor),
            None => arranged_text(d, prj, export, at, c + offset, "reserve", size, anchor, VAnchor::Middle, Ink::FrameText),
        }
    }
}

/// The area a symbol has in the place of a contact, lying.
const GLYPH: P = P { x: 6.0, y: 2.6 };

/// What a contact image shows of a symbol: its graphics without texts and pictures.
fn bare(def: &SymbolDef) -> SymbolDef {
    let prims = def.prims.iter().filter(|prim| !matches!(prim, Prim::Text { .. } | Prim::Field { .. } | Prim::PropertyBlock(_) | Prim::Image { .. } | Prim::PartPicture { .. })).cloned().collect();
    SymbolDef { prims, ..SymbolDef::clone(def) }
}

/// The graphics of `def` in the place `c` of a contact: `middle` there, made smaller by `factor` and turned.
fn glyph(d: &mut dyn Draw, c: P, def: &SymbolDef, middle: P, factor: f32, rot: u8, ink: Ink) {
    let prims = crate::symlib::scale_def(def, factor, def.key).prims;
    let at = SymbolInst { pos: c - (middle * factor).transform(rot, false), rot, ..Default::default() };
    draw_prims(d, &prims, &at, ink);
}

/// The contact image variant `key` as it was drawn, a quarter turn to the right `upright`: the middle between its connection
/// points in the place of the contact, smaller where it is longer than that or higher than a row. A box for one without graphics.
fn drawn_glyph(d: &mut dyn Draw, prj: &Project, c: P, key: &str, upright: bool, ink: Ink) {
    let Some(def) = prj.symbol(key) else { return empty_glyph(d, c, upright, ink) };
    let def = bare(&def);
    let mut b = crate::symbols::bounds_of(&def.prims, std::iter::empty());
    if def.prims.is_empty() || !b.is_valid() {
        return empty_glyph(d, c, upright, ink);
    }
    let mut points = R::nothing();
    def.pins.iter().for_each(|pin| points.extend(pin.pos));
    let middle = if def.pins.is_empty() { b.center() } else { points.center() };
    b.extend(middle);
    // Its half that reaches further decides, so that it stays in its place.
    let reach = |min: f32, middle: f32, max: f32| (2.0 * (middle - min).max(max - middle)).max(0.01);
    let factor = (GLYPH.x / reach(b.min.x, middle.x, b.max.x)).min((CONTACT_ROW - 0.2) / reach(b.min.y, middle.y, b.max.y)).min(1.0);
    glyph(d, c, &def, middle, factor, u8::from(upright), ink);
}

fn empty_glyph(d: &mut dyn Draw, c: P, upright: bool, ink: Ink) {
    let half = if upright { p(1.0, 3.0) } else { p(3.0, 1.0) };
    d.rect(c - half, c + half, 0.18, ink, false);
}

/// The graphics of the symbol `key` lying (or `upright`) in the place of a contact of the
/// contact image, without its texts and pictures; a box for a symbol without other graphics.
fn own_glyph(d: &mut dyn Draw, prj: &Project, c: P, key: &str, upright: bool, ink: Ink) {
    let Some(def) = prj.symbol(key) else { return empty_glyph(d, c, upright, ink) };
    let def = bare(&def);
    let b = crate::symbols::bounds_of(&def.prims, std::iter::empty());
    let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
    if def.prims.is_empty() || w.max(h) <= 0.0 {
        return empty_glyph(d, c, upright, ink);
    }
    let rot = u8::from((h > w) != upright);
    let factor = (GLYPH.x / w.max(h)).min(GLYPH.y / w.min(h).max(0.01)).min(1.0);
    glyph(d, c, &def, b.center(), factor, rot, ink);
}

/// Small contact symbol used in the contact image, lying or `upright` (its fixed end on top).
pub(super) fn mirror_glyph(d: &mut dyn Draw, c: P, kind: ContactKind, upright: bool, ink: Ink) {
    let w = 0.18;
    let mut line = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let q = |x: f32, y: f32| if upright { c + p(y, x) } else { c + p(x, y) };
        d.line(q(x0, y0), q(x1, y1), w, ink, false);
    };
    line(-3.0, 0.0, -1.2, 0.0);
    line(1.2, 0.0, 3.0, 0.0);
    match kind.base() {
        ContactKind::Nc => {
            line(-1.2, 0.0, -1.2, 0.9);
            line(1.2, 0.0, -1.6, 1.2);
        }
        ContactKind::Changeover => {
            line(-1.2, 0.0, -1.2, 0.9);
            line(1.2, 0.0, -1.6, 1.2);
            line(-1.2, 0.0, -1.2, -0.9);
        }
        _ => line(1.2, 0.0, -1.5, -1.1),
    }
    // Delayed contacts: a short stem from the blade with a bar, pointing up for on-delay.
    if let Some(on) = kind.delay() {
        let (y0, y1) = if on { (-0.4, -1.6) } else { (0.4, 1.6) };
        line(0.0, y0, 0.0, y1);
        line(-0.6, y1, 0.6, y1);
    }
}

#[cfg(test)]
mod tests;
