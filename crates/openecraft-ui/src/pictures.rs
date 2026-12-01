//! Bitmaps (logos, photos, scans) as textures: shrunk to the largest texture the
//! graphics card takes, which old drivers keep small; a larger one ends the program.

use egui::ColorImage;

/// Longest side of a texture on this graphics card in pixels.
pub fn max_side(ctx: &egui::Context) -> usize {
    ctx.input(|i| i.max_texture_side).max(256)
}

/// A PNG, JPEG, GIF or WebP file as an image of at most `max_side` pixels each way;
/// `None` if it cannot be read.
pub fn decode(bytes: &[u8], max_side: usize) -> Option<ColorImage> {
    fitted(image::load_from_memory(bytes).ok()?.to_rgba8(), max_side)
}

/// The picture shrunk (keeping its aspect ratio) to at most `max_side` pixels each
/// way; `None` for one without pixels.
pub fn fitted(img: image::RgbaImage, max_side: usize) -> Option<ColorImage> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let side = u32::try_from(max_side.max(1)).unwrap_or(u32::MAX);
    let img = if w > side || h > side {
        let k = f64::from(side) / f64::from(w.max(h));
        let size = |n: u32| ((f64::from(n) * k).round() as u32).clamp(1, side);
        image::imageops::resize(&img, size(w), size(h), image::imageops::FilterType::Triangle)
    } else {
        img
    };
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

#[cfg(test)]
mod tests;
