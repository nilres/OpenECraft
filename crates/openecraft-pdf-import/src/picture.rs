//! The pictures of a PDF file as PNG or JPEG.

use crate::color::Space;
use crate::page::Rgb;
use openecraft_scan::pdf::{ccitt, Dict, File, Obj};

/// Larger pictures are left out.
const MAX_PIXELS: usize = 50_000_000;

pub struct Unpacked {
    pub format: &'static str,
    pub data: Vec<u8>,
    pub pixels: (usize, usize),
}

/// One value per component of the picture's pixels.
fn samples(data: &[u8], w: usize, h: usize, n: usize, bits: usize) -> Vec<u16> {
    let row = (w * n * bits).div_ceil(8);
    let at = |k: usize| u16::from(data.get(k).copied().unwrap_or(0));
    (0..h)
        .flat_map(|y| {
            (0..w * n).map(move |x| match bits {
                8 => at(y * row + x),
                16 => at(y * row + 2 * x) << 8 | at(y * row + 2 * x + 1),
                _ => at(y * row + x * bits / 8) >> (8 - bits - x * bits % 8) & ((1 << bits) - 1),
            })
        })
        .collect()
}

fn encoded(w: usize, h: usize, color: png::ColorType, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut e| e.write_image_data(data)).map_err(|e| e.to_string())?;
    Ok(out)
}

fn size(file: &File, d: &Dict) -> Option<(usize, usize)> {
    let side = |k: &str| file.num(d, k).filter(|v| *v >= 1.0).map(|v| v as usize);
    Some((side("Width")?, side("Height")?)).filter(|(w, h)| w.saturating_mul(*h) <= MAX_PIXELS)
}

/// The data of a picture without its filters and the filter of a picture format left over.
fn raw(file: &File, o: &Obj, w: usize, h: usize) -> Result<(Vec<u8>, String, bool), String> {
    let (data, rest) = file.filtered(o)?;
    match rest.first().map(|(f, p)| (f.as_str(), p)) {
        Some(("CCITTFaxDecode" | "CCF", p)) => Ok((ccitt(&data, p, file, w, h)?, String::new(), true)),
        Some((f, _)) => Ok((data, f.to_string(), false)),
        None => Ok((data, String::new(), false)),
    }
}

/// How much each pixel covers, from the mask of a picture.
fn cover(file: &File, d: &Dict, w: usize, h: usize, values: &[u16], n: usize) -> Option<Vec<u8>> {
    let soft = matches!(file.key(d, "SMask"), Obj::Stream(..));
    let mask = file.key(d, if soft { "SMask" } else { "Mask" });
    if let Obj::Array(keys) = mask {
        let keys: Vec<f64> = keys.iter().filter_map(|k| file.get(k).num()).collect();
        if keys.len() < 2 * n {
            return None;
        }
        return Some(values.chunks(n).map(|p| if p.iter().zip(keys.chunks(2)).all(|(v, k)| (k[0]..=k[1]).contains(&f64::from(*v))) { 0 } else { 255 }).collect());
    }
    let m = mask.dict().filter(|_| matches!(mask, Obj::Stream(..)))?;
    let (mw, mh) = size(file, m)?;
    let (data, rest, fax) = raw(file, mask, mw, mh).ok()?;
    if !rest.is_empty() {
        return None;
    }
    let bits = match (fax, soft) {
        (true, _) => 8,
        (_, true) => file.num(m, "BitsPerComponent").unwrap_or(8.0) as usize,
        _ => 1,
    };
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let full = (1u32 << bits) - 1;
    let turned = matches!(file.key(m, "Decode"), Obj::Array(v) if v.first().and_then(|v| file.get(v).num()) == Some(1.0));
    // A soft mask says how much shows, a stencil which pixels do not.
    let cover: Vec<u8> = samples(&data, mw, mh, 1, bits).iter().map(|v| (u32::from(*v) * 255 / full) as u8).map(|v| if soft == turned { 255 - v } else { v }).collect();
    if (mw, mh) == (w, h) {
        return Some(cover);
    }
    Some((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| cover[y * mh / h * mw + x * mw / w]).collect())
}

/// Unpacks a picture; stencils are painted in `fill`.
pub fn unpack(file: &File, o: &Obj, spaces: Option<&Dict>, fill: Rgb) -> Result<Unpacked, String> {
    let d = o.dict().ok_or("no picture")?;
    let (w, h) = size(file, d).ok_or("no size or too large")?;
    let (data, rest, fax) = raw(file, o, w, h)?;
    let out = |format, data| Ok(Unpacked { format, data, pixels: (w, h) });
    match rest.as_str() {
        "" => {}
        "DCTDecode" | "DCT" => return out("jpg", data),
        f => return Err(format!("filter {f}")),
    }
    let turned = matches!(file.key(d, "Decode"), Obj::Array(v) if v.first().and_then(|v| file.get(v).num()) == Some(1.0));
    let stencil = matches!(file.key(d, "ImageMask"), Obj::Bool(true));
    let bits = match (fax, stencil) {
        (true, _) => 8,
        (_, true) => 1,
        _ => file.num(d, "BitsPerComponent").unwrap_or(8.0) as usize,
    };
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Err(format!("{bits} bits per component"));
    }
    if stencil {
        let painted: Vec<u8> = samples(&data, w, h, 1, bits).iter().flat_map(|v| [fill[0], fill[1], fill[2], if (*v == 0) == turned { 0 } else { 255 }]).collect();
        return out("png", encoded(w, h, png::ColorType::Rgba, &painted)?);
    }
    let space = Space::read(file, d.get("ColorSpace").unwrap_or(&Obj::Null), spaces);
    let n = space.components();
    if n == 0 {
        return Err("no colour space".to_string());
    }
    let values = samples(&data, w, h, n, bits);
    let full = f64::from((1u32 << bits) - 1);
    let scale = |v: u16| if turned { 1.0 - f64::from(v) / full } else { f64::from(v) / full };
    let cover = cover(file, d, w, h, &values, n);
    if matches!(space, Space::Gray) && cover.is_none() {
        let gray: Vec<u8> = values.iter().map(|v| (scale(*v) * 255.0).round() as u8).collect();
        return out("png", encoded(w, h, png::ColorType::Grayscale, &gray)?);
    }
    let palette: Option<Vec<Rgb>> = if let Space::Indexed { last, .. } = &space { Some((0..=(*last).min(255)).map(|k| space.rgb(&[k as f64])).collect()) } else { None };
    let mut pixels = Vec::with_capacity(w * h * 4);
    let mut color = vec![0.0; n];
    for (k, p) in values.chunks(n).enumerate() {
        let c = match &palette {
            Some(list) => list[usize::from(p[0]).min(list.len() - 1)],
            None => {
                color.iter_mut().zip(p).for_each(|(c, v)| *c = scale(*v));
                space.rgb(&color)
            }
        };
        pixels.extend_from_slice(&c);
        if let Some(cover) = &cover {
            pixels.push(cover[k]);
        }
    }
    out("png", encoded(w, h, if cover.is_some() { png::ColorType::Rgba } else { png::ColorType::Rgb }, &pixels)?)
}

/// A PNG picture mirrored as asked.
pub fn mirrored(data: &[u8], upside_down: bool, left_right: bool) -> Option<Vec<u8>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    pixels.truncate(info.buffer_size());
    let mut rows: Vec<Vec<u8>> = pixels.chunks_exact(info.line_size).map(<[u8]>::to_vec).collect();
    if upside_down {
        rows.reverse();
    }
    if left_right {
        for r in &mut rows {
            *r = r.chunks_exact(info.color_type.samples()).rev().flatten().copied().collect();
        }
    }
    encoded(info.width as usize, info.height as usize, info.color_type, &rows.concat()).ok()
}
