//! Name of potential arrows: clear of the arrow head at every turn.

use super::*;

/// Height of capitals in sizes of the text, as the SVG and PDF exports draw them.
const CAP: f32 = 0.9;
/// Offset of the baseline below the anchor of a text centred on it, in sizes of the text.
const MIDDLE: f32 = 0.35;

/// Where the name of a turned potential arrow goes, centred on the arrow head: below it
/// when the arrow points up, above it when the arrow runs sideways (beyond the base it
/// would run into the page frame at the edge of the page), as far from it as the
/// baseline is when the arrow points down. None where the label field draws it: an
/// arrow pointing down, a label field not centred above the connection point, a
/// symbol without an arrow head.
pub(super) fn label_at(def: &SymbolDef, s: &SymbolInst) -> Option<(P, f32)> {
    if def.func != Func::Potential {
        return None;
    }
    let (pos, size) = def.prims.iter().find_map(|q| match q {
        Prim::Field { kind: FieldKind::Label, pos, size, anchor: Anchor::Center, angle: None } if pos.x == 0.0 && pos.y < 0.0 => Some((*pos, *size)),
        _ => None,
    })?;
    let out = p(0.0, -1.0).transform(s.rot, s.mirror);
    if out.y < -0.5 {
        return None;
    }
    let pts = def.prims.iter().find_map(|q| match q {
        Prim::Poly { pts, closed: true, .. } => Some(pts),
        _ => None,
    })?;
    let mut head = R::nothing();
    let mut turned = R::nothing();
    for q in pts {
        head.extend(*q);
        turned.extend(s.pos + q.transform(s.rot, s.mirror));
    }
    let gap = head.min.y - pos.y - MIDDLE * size;
    let y = if out.y > 0.5 { turned.max.y + gap + (CAP - MIDDLE) * size } else { turned.min.y - gap - MIDDLE * size };
    Some((p(turned.center().x, y), size))
}

/// The name, drawn with the symbol graphics in place of its label field.
pub(super) fn draw_label(d: &mut dyn Draw, (at, size): (P, f32), s: &SymbolInst, ink: Ink) {
    if s.label.is_empty() {
        return;
    }
    let ink = if ink == Ink::Line { Ink::Text } else { ink };
    with_field(d, &field_name(FieldKind::Label), |d| d.text(at, &s.label, size, Anchor::Center, VAnchor::Middle, ink));
}

#[cfg(test)]
mod tests;
