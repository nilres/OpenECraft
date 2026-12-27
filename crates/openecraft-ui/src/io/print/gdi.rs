//! Draws a page on a device context of Windows (a printer, a metafile, a bitmap) as
//! vectors: walks the tree `usvg` makes of the page's SVG and sends lines and fills as
//! GDI paths, texts in installed fonts as texts and the other texts as their outlines.
//! What GDI cannot draw (pictures, transparency, gradients, clipping, masks) is sent as
//! a picture of its place on the page, at most [`super::MAX_DPI`].

use super::Placed;
use resvg::tiny_skia::{self, PathSegment, Point, Transform};
use resvg::usvg::{self, fontdb, Node, Paint};
use std::cell::OnceCell;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::{COLORREF, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPath, CloseFigure, CreateFontW, CreateSolidBrush, DeleteObject, EndPath, ExtCreatePen, ExtTextOutW, FillPath, GetFontData, GetGlyphIndicesW,
    IntersectClipRect, LineTo, MoveToEx, PolyBezierTo, RestoreDC, SaveDC, SelectObject, SetBkMode, SetGraphicsMode, SetMiterLimit, SetPolyFillMode,
    SetStretchBltMode, SetTextAlign, SetTextColor, SetWorldTransform, StretchDIBits, StrokePath, ALTERNATE, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BS_SOLID,
    DEFAULT_CHARSET, DIB_RGB_COLORS, ETO_NUMERICSLATIN, GGI_MARK_NONEXISTING_GLYPHS, GM_ADVANCED, HALFTONE, HDC, HFONT, HGDIOBJ, LOGBRUSH, OUT_TT_ONLY_PRECIS,
    PS_ENDCAP_FLAT, PS_ENDCAP_ROUND, PS_ENDCAP_SQUARE, PS_GEOMETRIC, PS_JOIN_BEVEL, PS_JOIN_MITER, PS_JOIN_ROUND, SRCCOPY, TA_BASELINE, TRANSPARENT, WINDING,
    XFORM,
};

/// Steps of a device pixel the points and widths of paths are given in: GDI takes
/// whole numbers, which alone would bend the outlines of small texts.
const FINE: f32 = 16.0;

/// Draws `tree` at its place on the device.
pub fn draw(hdc: HDC, tree: &usvg::Tree, placed: &Placed) -> Result<(), String> {
    let page = page_transform((tree.size().width(), tree.size().height()), placed);
    // SAFETY: a valid device context, its state is restored below.
    unsafe {
        done(SaveDC(hdc), "SaveDC")?;
        done(SetGraphicsMode(hdc, GM_ADVANCED), "SetGraphicsMode")?;
        // What reaches beyond the page is not printed, as in the SVG.
        done(IntersectClipRect(hdc, placed.x, placed.y, placed.x + placed.width, placed.y + placed.height), "IntersectClipRect")?;
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextAlign(hdc, TA_BASELINE);
        SetStretchBltMode(hdc, HALFTONE);
    }
    let mut canvas = Canvas { hdc, tree, page, placed, fonts: HashMap::new(), whole: OnceCell::new() };
    let result = canvas.nodes(tree.root(), page);
    // SAFETY: the state saved above; the fonts are deselected with it.
    unsafe { RestoreDC(hdc, -1) };
    for font in canvas.fonts.into_values().flatten() {
        // SAFETY: made by `Canvas::font`, selected nowhere.
        unsafe { DeleteObject(font) };
    }
    result
}

/// The way from a page of `size` to its place, turned a quarter to the left where the
/// place says so.
fn page_transform(size: (f32, f32), placed: &Placed) -> Transform {
    let (x, y, w, h) = (placed.x as f32, placed.y as f32, placed.width as f32, placed.height as f32);
    if placed.turned {
        Transform::from_row(0.0, -h / size.0, w / size.1, 0.0, x, y + h)
    } else {
        Transform::from_row(w / size.0, 0.0, 0.0, h / size.1, x, y)
    }
}

/// An error naming the function of GDI that returned 0.
fn done(result: i32, name: &str) -> Result<(), String> {
    if result == 0 {
        Err(name.to_string())
    } else {
        Ok(())
    }
}

/// The colour a paint is drawn in; none where it is fully transparent.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Clear,
    Solid(COLORREF),
    /// Partly transparent, a gradient or a pattern: beyond GDI.
    Beyond,
}

fn tone(paint: &Paint, opacity: usvg::Opacity) -> Tone {
    match (paint, opacity.to_u8()) {
        (_, 0) => Tone::Clear,
        (Paint::Color(c), 255) => Tone::Solid(u32::from(c.red) | u32::from(c.green) << 8 | u32::from(c.blue) << 16),
        _ => Tone::Beyond,
    }
}

fn fill_tone(fill: Option<&usvg::Fill>) -> Tone {
    fill.map_or(Tone::Clear, |f| tone(f.paint(), f.opacity()))
}

fn stroke_tone(stroke: Option<&usvg::Stroke>) -> Tone {
    stroke.map_or(Tone::Clear, |s| tone(s.paint(), s.opacity()))
}

/// Whether GDI can draw the whole node as vectors.
fn plain(node: &Node) -> bool {
    match node {
        Node::Group(g) => !g.should_isolate() && g.children().iter().all(plain),
        Node::Path(p) => !p.is_visible() || (fill_tone(p.fill()) != Tone::Beyond && stroke_tone(p.stroke()) != Tone::Beyond),
        Node::Text(t) => t.flattened().children().iter().all(plain),
        Node::Image(_) => false,
    }
}

/// Glyphs of one font on one line, sent as one text.
struct Run {
    font: HFONT,
    color: COLORREF,
    /// From the units of the font (from the first glyph on) to the device.
    at: Transform,
    chars: Vec<u16>,
    glyphs: Vec<u16>,
    /// The start of each glyph after the first one's, in units of the font.
    starts: Vec<i32>,
}

struct Canvas<'a> {
    hdc: HDC,
    tree: &'a usvg::Tree,
    page: Transform,
    placed: &'a Placed,
    /// The fonts of the texts as fonts of GDI, none where Windows has not the same.
    fonts: HashMap<fontdb::ID, Option<HFONT>>,
    /// The page as a picture, drawn once when the first picture needs what lies under it.
    whole: OnceCell<tiny_skia::Pixmap>,
}

impl Canvas<'_> {
    fn nodes(&mut self, group: &usvg::Group, ts: Transform) -> Result<(), String> {
        for node in group.children() {
            match node {
                Node::Group(g) if !g.should_isolate() => self.nodes(g, ts.pre_concat(g.transform()))?,
                Node::Path(p) if plain(node) => self.path(p, ts)?,
                Node::Text(t) if plain(node) => match self.runs(t, ts) {
                    Some(runs) => self.text(t, &runs, ts)?,
                    // The outlines of the glyphs.
                    None => self.nodes(t.flattened(), ts)?,
                },
                _ => self.picture(node, ts)?,
            }
        }
        Ok(())
    }

    fn world(&self, t: Transform) -> Result<(), String> {
        let form = XFORM { eM11: t.sx, eM12: t.ky, eM21: t.kx, eM22: t.sy, eDx: t.tx, eDy: t.ty };
        // SAFETY: `form` lives for the call.
        done(unsafe { SetWorldTransform(self.hdc, &form) }, "SetWorldTransform")
    }

    fn path(&self, p: &usvg::Path, ts: Transform) -> Result<(), String> {
        if !p.is_visible() {
            return Ok(());
        }
        if p.paint_order() == usvg::PaintOrder::FillAndStroke {
            self.fill(p, ts)?;
            self.stroke(p, ts)
        } else {
            self.stroke(p, ts)?;
            self.fill(p, ts)
        }
    }

    fn fill(&self, p: &usvg::Path, ts: Transform) -> Result<(), String> {
        let (Some(fill), Tone::Solid(color)) = (p.fill(), fill_tone(p.fill())) else { return Ok(()) };
        // A line encloses nothing.
        if p.data().bounds().width() == 0.0 || p.data().bounds().height() == 0.0 {
            return Ok(());
        }
        // SAFETY: a valid device context.
        unsafe { SetPolyFillMode(self.hdc, if fill.rule() == usvg::FillRule::EvenOdd { ALTERNATE } else { WINDING }) };
        self.filled(p.data(), color, ts)
    }

    fn filled(&self, path: &tiny_skia::Path, color: COLORREF, ts: Transform) -> Result<(), String> {
        self.trace(path, ts)?;
        // SAFETY: plain call; the brush is deleted by `with`.
        self.with(unsafe { CreateSolidBrush(color) }, || done(unsafe { FillPath(self.hdc) }, "FillPath"))
    }

    fn stroke(&self, p: &usvg::Path, ts: Transform) -> Result<(), String> {
        let (Some(stroke), Tone::Solid(color)) = (p.stroke(), stroke_tone(p.stroke())) else { return Ok(()) };
        let stroke = stroke.to_tiny_skia();
        let fineness = tiny_skia::PathStroker::compute_resolution_scale(&ts);
        // The dashes as lines of their own, as `resvg` draws them.
        let dashed = match &stroke.dash {
            Some(d) => match p.data().dash(d, fineness) {
                Some(dashes) => Some(dashes),
                // No dash at all: a line without length.
                None => return Ok(()),
            },
            None => None,
        };
        let path = dashed.as_ref().unwrap_or(p.data());
        // A pen is round: a stroke that is stretched one way is filled instead.
        let (a, b) = (ts.sx.hypot(ts.ky), ts.kx.hypot(ts.sy));
        if (a - b).abs() > 0.01 * a.max(b) || (ts.sx * ts.kx + ts.ky * ts.sy).abs() > 0.01 * a * b {
            let Some(outline) = path.stroke(&stroke, fineness) else { return Ok(()) };
            // SAFETY: a valid device context.
            unsafe { SetPolyFillMode(self.hdc, WINDING) };
            return self.filled(&outline, color, ts);
        }
        let cap = match stroke.line_cap {
            tiny_skia::LineCap::Butt => PS_ENDCAP_FLAT,
            tiny_skia::LineCap::Round => PS_ENDCAP_ROUND,
            tiny_skia::LineCap::Square => PS_ENDCAP_SQUARE,
        };
        let join = match stroke.line_join {
            tiny_skia::LineJoin::Round => PS_JOIN_ROUND,
            tiny_skia::LineJoin::Bevel => PS_JOIN_BEVEL,
            _ => PS_JOIN_MITER,
        };
        // At least a pixel wide, so that no line is lost on a coarse device.
        let width = (stroke.width * a * FINE).round().max(FINE) as u32;
        let brush = LOGBRUSH { lbStyle: BS_SOLID, lbColor: color, lbHatch: 0 };
        self.trace(path, ts)?;
        // SAFETY: `brush` lives for the call; the pen is deleted by `with`.
        self.with(unsafe { ExtCreatePen((PS_GEOMETRIC | cap | join) as u32, width, &brush, 0, std::ptr::null()) }, || unsafe {
            SetMiterLimit(self.hdc, stroke.miter_limit.max(1.0), std::ptr::null_mut());
            done(StrokePath(self.hdc), "StrokePath")
        })
    }

    /// Makes `path` the path of the device context.
    fn trace(&self, path: &tiny_skia::Path, ts: Transform) -> Result<(), String> {
        self.world(Transform::from_scale(1.0 / FINE, 1.0 / FINE))?;
        let ts = ts.post_scale(FINE, FINE);
        let on = |mut p: Point| {
            ts.map_point(&mut p);
            POINT { x: p.x.round() as i32, y: p.y.round() as i32 }
        };
        let hdc = self.hdc;
        let cubic = |c: [POINT; 3]| unsafe { done(PolyBezierTo(hdc, c.as_ptr(), 3), "PolyBezierTo") };
        let mut last = Point::zero();
        // SAFETY: a valid device context; the points live for the calls.
        unsafe {
            done(BeginPath(hdc), "BeginPath")?;
            for segment in path.segments() {
                match segment {
                    PathSegment::MoveTo(p) => {
                        let at = on(p);
                        done(MoveToEx(hdc, at.x, at.y, std::ptr::null_mut()), "MoveToEx")?;
                        last = p;
                    }
                    PathSegment::LineTo(p) => {
                        let at = on(p);
                        done(LineTo(hdc, at.x, at.y), "LineTo")?;
                        last = p;
                    }
                    PathSegment::QuadTo(c, p) => {
                        let third = |end: Point| Point::from_xy(end.x + (c.x - end.x) * 2.0 / 3.0, end.y + (c.y - end.y) * 2.0 / 3.0);
                        cubic([on(third(last)), on(third(p)), on(p)])?;
                        last = p;
                    }
                    PathSegment::CubicTo(c, d, p) => {
                        cubic([on(c), on(d), on(p)])?;
                        last = p;
                    }
                    PathSegment::Close => done(CloseFigure(hdc), "CloseFigure")?,
                }
            }
            done(EndPath(hdc), "EndPath")
        }
    }

    /// Runs `f` with `object` (a pen, a brush, a font) selected, then deletes it.
    fn with(&self, object: HGDIOBJ, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        if object.is_null() {
            return Err("CreateObject".into());
        }
        // SAFETY: `object` is ours; it is deselected before it is deleted.
        unsafe {
            let before = SelectObject(self.hdc, object);
            let result = f();
            SelectObject(self.hdc, before);
            DeleteObject(object);
            result
        }
    }

    /// The glyphs of a text as texts of GDI; none where one of them would not look the
    /// same: its font is not installed, or it is not the plain glyph of its character.
    fn runs(&mut self, text: &usvg::Text, ts: Transform) -> Option<Vec<Run>> {
        let mut runs: Vec<Run> = Vec::new();
        for span in text.layouted().iter().filter(|s| s.visible) {
            let color = match (fill_tone(span.fill.as_ref()), stroke_tone(span.stroke.as_ref())) {
                (Tone::Solid(color), Tone::Clear) => color,
                (Tone::Clear, Tone::Clear) => continue,
                _ => return None,
            };
            let first = runs.len();
            for glyph in &span.positioned_glyphs {
                let mut chars = glyph.text.encode_utf16();
                let (Some(char), None) = (chars.next(), chars.next()) else { return None };
                // Scripts GDI would shape or reorder itself.
                if !matches!(char, 0x20..=0x58f | 0x1e00..=0x1fff | 0x2010..=0x2027 | 0x2030..=0x205e | 0x2070..=0x2bff) {
                    return None;
                }
                let font = self.font(glyph.font)?;
                let at = ts.pre_concat(glyph.transform());
                // The place of the glyph on the line of the run before, in units of the font.
                let start = runs[first..].last().and_then(|run| {
                    let mut p = Point::from_xy(at.tx, at.ty);
                    run.at.invert()?.map_point(&mut p);
                    let same = run.font == font && (run.at.sx, run.at.kx, run.at.ky, run.at.sy) == (at.sx, at.kx, at.ky, at.sy);
                    (same && p.y.abs() < 1.0 && p.x.round() as i32 >= *run.starts.last()?).then_some(p.x.round() as i32)
                });
                if start.is_none() {
                    runs.push(Run { font, color, at, chars: Vec::new(), glyphs: Vec::new(), starts: Vec::new() });
                }
                let run = runs.last_mut()?;
                run.chars.push(char);
                run.glyphs.push(u16::try_from(glyph.id.0).ok()?);
                run.starts.push(start.unwrap_or(0));
            }
        }
        let same = runs.iter().all(|run| {
            let mut glyphs = vec![0u16; run.chars.len()];
            // SAFETY: `glyphs` has room for a glyph per character.
            unsafe {
                let before = SelectObject(self.hdc, run.font);
                GetGlyphIndicesW(self.hdc, run.chars.as_ptr(), run.chars.len() as i32, glyphs.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
                SelectObject(self.hdc, before);
            }
            glyphs == run.glyphs
        });
        same.then_some(runs)
    }

    fn text(&self, text: &usvg::Text, runs: &[Run], ts: Transform) -> Result<(), String> {
        let spans = || text.layouted().iter();
        for line in spans().flat_map(|s| [&s.overline, &s.underline]).flatten() {
            self.path(line, ts)?;
        }
        for run in runs {
            self.world(run.at)?;
            let steps: Vec<i32> = run.starts.iter().zip(run.starts.iter().skip(1).chain(run.starts.last())).map(|(a, b)| b - a).collect();
            // SAFETY: `chars` and `steps` have `chars.len()` entries.
            unsafe {
                let before = SelectObject(self.hdc, run.font);
                SetTextColor(self.hdc, run.color);
                // European digits, whatever digits the user's region has.
                let sent = ExtTextOutW(self.hdc, 0, 0, ETO_NUMERICSLATIN, std::ptr::null(), run.chars.as_ptr(), run.chars.len() as u32, steps.as_ptr());
                SelectObject(self.hdc, before);
                done(sent, "ExtTextOut")?;
            }
        }
        for line in spans().filter_map(|s| s.line_through.as_ref()) {
            self.path(line, ts)?;
        }
        Ok(())
    }

    /// The font of GDI for a font of the texts, one logical unit per unit of the font;
    /// none where Windows has not the very same file.
    fn font(&mut self, id: fontdb::ID) -> Option<HFONT> {
        if let Some(font) = self.fonts.get(&id) {
            return *font;
        }
        let font = self.make_font(id);
        self.fonts.insert(id, font);
        font
    }

    fn make_font(&self, id: fontdb::ID) -> Option<HFONT> {
        let db = self.tree.fontdb();
        let face = db.face(id)?;
        let name: Vec<u16> = face.families.first()?.0.encode_utf16().chain(Some(0)).collect();
        let italic = u32::from(face.style != fontdb::Style::Normal);
        let make = |height: i32| {
            // SAFETY: `name` lives for the call and ends with 0.
            unsafe {
                let (set, precision, quality) = (u32::from(DEFAULT_CHARSET), u32::from(OUT_TT_ONLY_PRECIS), u32::from(ANTIALIASED_QUALITY));
                CreateFontW(height, 0, 0, 0, i32::from(face.weight.0), italic, 0, 0, set, precision, 0, quality, 0, name.as_ptr())
            }
        };
        // The table `head` holds the checksum of the whole file.
        let mut head = [0u8; 54];
        let probe = make(-1000);
        // SAFETY: `head` has room for the bytes asked for; `probe` is ours.
        let read = unsafe {
            let before = SelectObject(self.hdc, probe);
            let read = GetFontData(self.hdc, u32::from_le_bytes(*b"head"), 0, head.as_mut_ptr().cast(), head.len() as u32);
            SelectObject(self.hdc, before);
            DeleteObject(probe);
            read
        };
        let same = read as usize == head.len() && db.with_face_data(id, |data, _| data.windows(head.len()).any(|w| w == head))?;
        let font = same.then(|| make(-i32::from(u16::from_be_bytes([head[18], head[19]]))))?;
        (!font.is_null()).then_some(font)
    }

    /// The whole page as a picture, `scale` of its pixels for one of the device.
    fn whole(&self, scale: f32) -> Result<&tiny_skia::Pixmap, String> {
        if let Some(page) = self.whole.get() {
            return Ok(page);
        }
        let p = self.placed;
        let (w, h) = ((p.width as f32 * scale).ceil().max(1.0), (p.height as f32 * scale).ceil().max(1.0));
        let mut page = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("page too large")?;
        page.fill(tiny_skia::Color::WHITE);
        let ts = self.page.post_translate(-p.x as f32, -p.y as f32).post_scale(w / p.width as f32, h / p.height as f32);
        resvg::render(self.tree, ts, &mut page.as_mut());
        Ok(self.whole.get_or_init(|| page))
    }

    /// Sends the place of `node` on the page as a picture: the node alone where it is
    /// opaque, all the page shows where it is not (what lies under a transparent
    /// picture). What follows is drawn over it.
    fn picture(&self, node: &Node, ts: Transform) -> Result<(), String> {
        // Not the absolute bounds: `usvg` places those of pictures wrongly.
        let bounds = match node {
            Node::Group(g) => g.layer_bounding_box().and_then(|b| b.to_rect().transform(ts.pre_concat(g.transform()))),
            _ => node.stroke_bounding_box().and_then(|b| b.transform(ts)),
        };
        let Some(b) = bounds else { return Ok(()) };
        let p = self.placed;
        let (left, top) = ((b.left().floor() as i32).max(p.x), (b.top().floor() as i32).max(p.y));
        let (right, bottom) = ((b.right().ceil() as i32).min(p.x + p.width), (b.bottom().ceil() as i32).min(p.y + p.height));
        if right <= left || bottom <= top {
            return Ok(());
        }
        let (width, height) = (right - left, bottom - top);
        // The tree has 96 units per inch.
        let scale = (super::MAX_DPI / 96.0 / self.page.sx.hypot(self.page.ky)).min(1.0);
        let (w, h) = ((width as f32 * scale).ceil().max(1.0), (height as f32 * scale).ceil().max(1.0));
        let on_picture = |t: Transform| t.post_translate(-left as f32, -top as f32).post_scale(w / width as f32, h / height as f32);
        let mut alone = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("page too large")?;
        if let Some(b) = node.abs_layer_bounding_box() {
            // `render_node` moves the node by these bounds.
            resvg::render_node(node, on_picture(ts).pre_translate(b.x(), b.y()), &mut alone.as_mut());
        }
        let mut bits = alone.take();
        if bits.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
            let page = self.whole(scale)?;
            // The pixel of the page under the middle of a pixel of the picture.
            let under = |i: u32, start: i32, step: f32, size: i32, pixels: u32| (((start as f32 + (i as f32 + 0.5) * step) * pixels as f32 / size as f32) as u32).min(pixels - 1);
            for (i, pixel) in bits.as_chunks_mut::<4>().0.iter_mut().enumerate().filter(|(_, pixel)| pixel[3] != 255) {
                let (x, y) = (i as u32 % w as u32, i as u32 / w as u32);
                let x = under(x, left - p.x, width as f32 / w, p.width, page.width());
                let y = under(y, top - p.y, height as f32 / h, p.height, page.height());
                *pixel = page.data().as_chunks::<4>().0[y as usize * page.width() as usize + x as usize];
            }
        }
        // Opaque: premultiplied equals straight; GDI wants blue, green, red.
        for pixel in bits.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let header = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            // Negative: the rows go from the top down.
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        self.world(Transform::identity())?;
        // SAFETY: `bits` holds `w * h` pixels of 32 bits as `info` says.
        let lines = unsafe { StretchDIBits(self.hdc, left, top, width, height, 0, 0, w as i32, h as i32, bits.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY) };
        done(lines, "StretchDIBits")
    }
}

#[cfg(test)]
mod tests;
