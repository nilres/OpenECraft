//! Reading a picture or the pages of a PDF file.

use openecraft_core::panel::floorplan::{paper_of_dpi, DEFAULT_DPI};
use openecraft_core::raster::{Gray, MAX_PIXELS};
use openecraft_i18n::tr_fmt;

/// A sheet of a floor plan: its picture and the size of a pixel on the paper, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub img: Gray,
    pub paper: f32,
}

/// Whether memory is reserved for a picture of `w` × `h` pixels: it has a size and at
/// most [`MAX_PIXELS`]. Asked before a page or a picture is made or decoded.
pub(crate) fn fits(w: usize, h: usize) -> bool {
    w > 0 && h > 0 && w.checked_mul(h).is_some_and(|n| n <= MAX_PIXELS)
}

/// The sheets of the file `name`: the pages of a PDF file, or the one picture of any
/// other (pixels taken at 150 dpi).
pub fn read(name: &str, bytes: &[u8]) -> Result<Vec<Sheet>, String> {
    if crate::pdf::is_pdf(bytes) {
        return crate::pdf::pages(bytes);
    }
    let bad = |e: &dyn std::fmt::Display| tr_fmt!("{} is not a picture or PDF file: {}", name, e);
    let format = image::guess_format(bytes).map_err(|e| bad(&e))?;
    // The size from the header, before the decoder reserves the pixels.
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(bytes), format).into_dimensions().map_err(|e| bad(&e))?;
    if w == 0 || h == 0 {
        return Err(bad(&format!("{w} × {h}")));
    }
    if !fits(w as usize, h as usize) {
        return Err(tr_fmt!("The image is too large ({} × {} pixels)", w, h));
    }
    let img = image::load_from_memory_with_format(bytes, format).map_err(|e| bad(&e))?;
    // Transparent parts on white.
    let rgba = img.to_rgba8();
    let px = rgba
        .pixels()
        .map(|p| {
            let v = u32::from(openecraft_core::raster::luma(p[0], p[1], p[2]));
            let a = u32::from(p[3]);
            ((v * a + 255 * (255 - a) + 127) / 255) as u8
        })
        .collect();
    Ok(vec![Sheet { img: Gray { w: rgba.width() as usize, h: rgba.height() as usize, px }, paper: paper_of_dpi(DEFAULT_DPI) }])
}

#[cfg(test)]
mod tests;
