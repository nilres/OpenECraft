//! Part pictures of symbols: a placeholder of the symbol filled with the product
//! picture of a part of its device, fitted into its area keeping the aspect ratio of
//! the picture and drawn upright, so that one symbol shows any part.

use openecraft_i18n::tr;
use super::{Anchor, Draw, Ink, VAnchor, SYMBOL_W};
use crate::document::Document;
use crate::geom::{p, P, R};
use crate::model::{ImageItem, Project, SymbolInst};
use crate::symbols::PictureSource;

/// Number of the part whose picture the placeholder of `s` shows.
pub fn part_number<'a>(prj: &'a Project, s: &SymbolInst, source: PictureSource) -> Option<&'a str> {
    match source {
        PictureSource::Part(n) => s.assigned_part_number(prj, n),
        PictureSource::Function => s.selected_part_number(prj),
    }
}

/// The product picture of the part `source` of the symbol `s`; none if it has no part
/// or the part no picture.
pub fn of(prj: &Project, s: &SymbolInst, source: PictureSource) -> Option<Document> {
    let number = part_number(prj, s, source)?;
    let part = crate::parts::lookup(prj, None, number).map(|p| crate::parts::variant::resolve(p, &|n| crate::parts::stored_part(prj, None, n)))?;
    if part.picture.is_empty() {
        return None;
    }
    let ext = if part.picture.starts_with("iVBOR") { "png" } else { "jpg" };
    Some(Document { name: format!("{}.{ext}", part.number), data: part.picture.clone().into() })
}

/// Pixel size of a bitmap in base64, read from the start of the file where it can.
pub fn pixels(data: &str) -> Option<[u32; 2]> {
    let head = data.get(..4096).and_then(openecraft_parts::base64::decode).and_then(|b| crate::graphics::image_pixels(&b));
    head.or_else(|| openecraft_parts::base64::decode(data).and_then(|b| crate::graphics::image_pixels(&b)))
}

/// The part of `area` a picture of `px` pixels fills: as large as fits keeping its
/// aspect ratio, in the middle.
pub fn fit(area: R, px: Option<[u32; 2]>) -> R {
    let Some([w, h]) = px.filter(|[w, h]| *w > 0 && *h > 0) else { return area };
    let (aw, ah) = (area.width(), area.height());
    if aw <= 0.0 || ah <= 0.0 {
        return area;
    }
    let ratio = w as f32 / h as f32;
    let size = if aw / ah > ratio { p(ah * ratio, ah) } else { p(aw, aw / ratio) };
    let c = area.center();
    R { min: c - size * 0.5, max: c + size * 0.5 }
}

/// Draws `picture` into the area of the placed corners `corners`; without one the
/// placeholder's frame when `frame` (no project at hand: previews, symbol editor).
pub(super) fn draw(d: &mut dyn Draw, corners: [P; 4], picture: Option<Document>, frame: bool) {
    let mut area = R::nothing();
    corners.iter().for_each(|q| area.extend(*q));
    match picture {
        Some(file) => {
            let px = pixels(&file.data);
            let r = fit(area, px);
            let image = ImageItem { a: r.min, b: r.max, file, px: px.unwrap_or_default(), ..Default::default() };
            d.image_quad(&image, &[r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)]);
        }
        None if frame => {
            d.rect(area.min, area.max, SYMBOL_W * 0.5, Ink::Frame, false);
            d.line(area.min, area.max, SYMBOL_W * 0.3, Ink::Frame, true);
            d.line(p(area.min.x, area.max.y), p(area.max.x, area.min.y), SYMBOL_W * 0.3, Ink::Frame, true);
            let size = (area.height() * 0.2).clamp(0.8, 2.0);
            d.text(area.center(), tr("Part picture"), size, Anchor::Center, VAnchor::Middle, Ink::FrameText);
        }
        None => {}
    }
}
