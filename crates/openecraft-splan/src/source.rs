//! The sheets of a file as the shared model of the importers.
//!
//! Devices keep their drawing and their place. A sheet without a component is a drawing: it has no nets.

mod devices;
mod wires;

use crate::analysis::geometry::{Area, Groups};
use crate::analysis::{self, Content, Frame};
use crate::file::{File, Kind, Object, Point, Sheet};
use base64::Engine;
use openecraft_import::model::{Definition, Function, Graphic, Image, Loss, LossKind, Page, Pin, Shape, Source, Text};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Height of the capitals to that of a text box, measured on printed sheets.
const CAPITALS: f64 = 0.7 * 0.8975;
/// Width of all lines: the file has no unit for it.
const LINE: f64 = 0.25;
/// The definition of the named end of a wire.
const END: &str = "splan_end";
/// Places a report names.
const PLACES: usize = 30;

pub(crate) fn r2(v: f64) -> f64 {
    format!("{v:.2}").parse::<f64>().unwrap_or(v) + 0.0
}

/// From tenths of a millimetre on the sheet to millimetres on the page.
#[derive(Clone, Copy)]
struct Scale(f64);

impl Scale {
    fn at(self, p: Point) -> Point {
        (r2(p.0 * 0.1 * self.0), r2(p.1 * 0.1 * self.0))
    }

    fn text(self, o: &Object) -> f64 {
        r2((o.height * 0.1 * self.0).max(1.0 / 0.7) * CAPITALS)
    }
}

/// A text stands on the lower left corner of its box.
fn foot(o: &Object) -> Point {
    o.points.get(3).or(o.points.first()).copied().unwrap_or_default()
}

#[derive(Default)]
struct Writer {
    out: Source,
    /// Definitions by their content.
    keys: HashMap<String, String>,
    /// What to report, in the order it was found.
    report: Vec<(LossKind, &'static str, Vec<String>)>,
    /// Terminal numbers of each strip on all sheets.
    numbers: HashMap<String, BTreeSet<String>>,
    /// Devices by their designation, on all sheets.
    shared: HashMap<String, usize>,
    images: usize,
}

impl Writer {
    fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        match self.report.iter_mut().find(|r| r.0 == kind && r.1 == text) {
            Some(r) => r.2.push(place),
            None => self.report.push((kind, text, vec![place])),
        }
    }

    /// The key of definition `d`, one for all that draw the same.
    fn definition(&mut self, mut d: Definition) -> String {
        let content = serde_json::to_string(&Definition { name: String::new(), source: Default::default(), ..d.clone() }).unwrap_or_default();
        if let Some(key) = self.keys.get(&content) {
            return key.clone();
        }
        d.key = format!("splan_{}", self.keys.len() + 1);
        self.keys.insert(content, d.key.clone());
        let key = d.key.clone();
        self.out.definitions.insert(key.clone(), d);
        key
    }

    /// The bitmap as PNG in base64.
    fn png(&mut self, bitmap: &[u8], place: impl Fn() -> String) -> Option<String> {
        let image = image::load_from_memory_with_format(bitmap, image::ImageFormat::Bmp).ok().or_else(|| {
            let decoder = image::codecs::bmp::BmpDecoder::new_without_file_header(std::io::Cursor::new(bitmap)).ok()?;
            image::DynamicImage::from_decoder(decoder).ok()
        });
        let mut png = std::io::Cursor::new(Vec::new());
        if image.and_then(|i| image::DynamicImage::from(i.to_rgb8()).write_to(&mut png, image::ImageFormat::Png).ok()).is_none() {
            self.find(LossKind::Missing, "image that is not readable", place());
            return None;
        }
        Some(base64::engine::general_purpose::STANDARD.encode(png.into_inner()))
    }

    /// Draws an object and all in it on the page.
    fn draw(&mut self, page: &mut Page, o: &Object, scale: Scale) {
        for k in o.walk() {
            let shape = |kind: &str, points: Vec<Point>, filled| Shape { kind: kind.into(), points, filled, width: LINE, ..Default::default() };
            let points = || k.points.iter().map(|&p| scale.at(p)).collect::<Vec<_>>();
            match k.kind {
                Kind::Line | Kind::Bezier if k.points.len() >= 2 => page.shapes.push(shape("Polyline", points(), false)),
                Kind::Polygon | Kind::Rectangle | Kind::Ellipse if k.points.len() >= 2 => page.shapes.push(shape("Polygon", points(), false)),
                Kind::Text | Kind::TextBlock | Kind::Contact if !k.text.trim().is_empty() => {
                    page.texts.push(Text { at: scale.at(foot(k)), text: k.text.trim().into(), size: scale.text(k), angle: k.angle, ..Default::default() });
                }
                Kind::Dot => {
                    let (x, y) = scale.at(k.points[0]);
                    page.shapes.push(shape("Ellipse", vec![(x - 0.5, y - 0.5), (x + 0.5, y + 0.5)], true));
                }
                Kind::Image => {
                    if let Some(data) = self.png(&k.bitmap, || format!("{}, {}", page.name, analysis::place(k.points[0]))) {
                        self.images += 1;
                        let area = Area::of(&points());
                        page.images.push(Image { a: area.a, b: area.b, name: format!("splan_{}.png", self.images), data });
                    }
                }
                _ => {}
            }
        }
    }

    /// The page of a sheet with its frame, and the objects of that.
    fn page(&mut self, sheet: &Sheet, number: usize, frame: Option<&Frame>) -> (Page, Scale, HashSet<usize>) {
        let points: Vec<Point> = sheet.objects.iter().flat_map(|o| o.walk()).flat_map(|k| k.points.iter().copied()).collect();
        let area = Area::of(&points);
        // The file has the size of the sheet, not which way it lies.
        let landscape = area.width() >= area.height();
        let (short, long) = (sheet.width.min(sheet.height), sheet.width.max(sheet.height));
        let (w, h) = if landscape { (long, short) } else { (short, long) };
        let scale = (w / (area.b.0 * 0.1).max(1.0)).min(h / (area.b.1 * 0.1).max(1.0)).min(1.0);
        if scale < 0.995 {
            self.find(LossKind::Different, "drawing larger than its sheet, made smaller", format!("{number}: {scale:.2}"));
        }
        let part = |test: &dyn Fn(&Object) -> bool| sheet.objects.iter().enumerate().filter(|o| test(o.1)).map(|o| o.0).collect::<HashSet<_>>();
        let of_frame = frame.map_or_else(HashSet::new, |f| part(&|o| f.holds(o)));
        let drawn = match frame {
            Some(_) => !of_frame.is_empty(),
            None => (w, h) == (297.0, 210.0) && part(&analysis::in_margin).len() >= 4,
        };
        let name = format!("sPlan {w} × {h} mm{}", if drawn { ", drawn frame" } else { "" });
        if self.out.forms.is_null() {
            self.out.forms = json!({ "frames": [] });
        }
        if let Some(frames) = self.out.forms["frames"].as_array_mut().filter(|f| f.iter().all(|f| f["name"] != name.as_str())) {
            frames.push(json!({
                "name": name, "visible": !drawn, "paper": "Custom", "landscape": landscape, "custom": [w, h], "margin": 5.0, "margin_y": 5.0, "strip": 5.0,
                "columns": 1, "rows": 1, "column_labels": "Numbers", "row_labels": "Letters", "strips": false,
            }));
        }
        let mut page = Page { name: number.to_string(), title: sheet.name.clone(), kind: "Schematic".into(), frame: name, ..Default::default() };
        let scale = Scale(scale);
        for (_, o) in sheet.objects.iter().enumerate().filter(|o| of_frame.contains(&o.0)) {
            self.draw(&mut page, o, scale);
        }
        if !of_frame.is_empty() {
            self.find(LossKind::GraphicOnly, "drawn frame with its title block", page.name.clone());
        }
        (page, scale, of_frame)
    }

    fn losses(&mut self, file: &File) {
        if file.sheets_left > 0 || file.bytes_left > 0 {
            let place = format!("{} bytes behind the last sheet", file.bytes_left);
            self.out.losses.push(Loss { kind: LossKind::Missing, text: "sheet that was not read".into(), count: file.sheets_left.max(1), place });
        }
        if file.cut_off > 0 {
            self.out.losses.push(Loss { kind: LossKind::Missing, text: "object behind the end of the file, which was not saved whole".into(), count: file.cut_off, place: file.sheets.len().to_string() });
        }
        for (kind, text, places) in std::mem::take(&mut self.report) {
            let count = places.len();
            let mut place = places.into_iter().take(PLACES).collect::<Vec<_>>().join("; ");
            if count > PLACES {
                place.push_str("; …");
            }
            self.out.losses.push(Loss { kind, text: text.into(), count, place });
        }
    }
}

/// Nets of wires that lead to no device, not over their names either: they join nothing. A wire without a device but
/// with two names joins both, where one of them leads to a device.
fn unconnected(contents: &BTreeMap<usize, Content>) -> HashSet<(usize, usize)> {
    let nets: Vec<_> = contents.iter().flat_map(|(s, c)| c.nets.iter().enumerate().map(move |(n, net)| ((*s, n), net))).collect();
    let mut groups = Groups::new(nets.len());
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (i, (_, net)) in nets.iter().enumerate() {
        for end in &net.ends {
            groups.join(*first.entry(&end.name).or_insert(i), i);
        }
    }
    let connected: HashSet<usize> = nets.iter().enumerate().filter(|n| !n.1 .1.pins.is_empty()).map(|(i, _)| i).collect::<Vec<_>>().into_iter().map(|i| groups.root(i)).collect();
    (0..nets.len()).filter(|&i| !connected.contains(&groups.root(i))).map(|i| nets[i].0).collect()
}

/// The content of `file` for the project `name`.
pub fn source(file: &File, name: &str) -> Source {
    let mut w = Writer::default();
    w.out.name = name.into();
    w.out.format = "splan".into();
    // Each line is a pair of the drawing.
    w.out.drawn_targets = true;
    w.out.info.insert(openecraft_core::model::ISO_TEXT_HEIGHTS.into(), "true".into());
    let arrow = Graphic::Path { points: vec![(0.0, 0.0), (1.2, -0.8), (1.2, 0.8)], closed: true, filled: true, dashed: false, width: 0.18, color: None };
    let end = Definition { key: END.into(), name: "Arrow".into(), function: Function::Interruption, graphics: vec![arrow], pins: vec![Pin::default()], ..Default::default() };
    w.out.definitions.insert(END.into(), end);

    let frames: Vec<Option<Frame>> = file.sheets.iter().map(|s| Frame::of(&s.objects)).collect();
    let has_components = |s: &Sheet| s.objects.iter().any(|o| o.kind == Kind::Component);
    // All sheets first: names and numbers count for the whole project.
    let mut contents: BTreeMap<usize, Content> = BTreeMap::new();
    for (i, sheet) in file.sheets.iter().enumerate().filter(|s| has_components(s.1)) {
        contents.insert(i, analysis::analyze(sheet, i + 1, frames[i].as_ref()));
    }
    let loose = unconnected(&contents);
    let strips = w.strips(file, &contents);
    w.count_devices(&contents);
    let mut nets = wires::Nets::new(&contents);
    for (i, sheet) in file.sheets.iter().enumerate() {
        let (mut page, scale, of_frame) = w.page(sheet, i + 1, frames[i].as_ref());
        let objects = || sheet.objects.iter().enumerate().filter(|o| !of_frame.contains(&o.0));
        if let Some(content) = contents.get_mut(&i) {
            for f in std::mem::take(&mut content.findings) {
                w.find(f.kind, f.text, format!("{}: {}", i + 1, f.place));
            }
            w.devices(&mut page, content, i, scale, &strips, &mut nets);
            w.wires(&mut page, sheet, content, i, scale, &loose, &of_frame);
            let names: HashSet<usize> = content.nets.iter().enumerate().filter(|n| !loose.contains(&(i, n.0))).flat_map(|n| &n.1.ends).filter_map(|e| e.text).collect();
            for (_, o) in objects().filter(|(k, o)| o.is_text() && !names.contains(k)) {
                w.draw(&mut page, o, scale);
            }
            let unnamed = |polygon: usize, wire: usize| {
                let at = Area::of(&sheet.objects[polygon].points).middle();
                content.nets.iter().enumerate().filter(|n| n.1.wires.contains(&wire)).all(|(n, net)| loose.contains(&(i, n)) || !net.ends.iter().any(|e| analysis::geometry::length(e.at, at) <= 25.0))
            };
            let heads: Vec<usize> = content.arrow_heads.iter().filter(|a| unnamed(a.0, a.1)).map(|a| a.0).collect();
            let free = content.nets.iter().enumerate().filter(|n| loose.contains(&(i, n.0))).flat_map(|n| n.1.wires.iter().copied());
            for o in content.graphics.iter().copied().chain(free).chain(heads).chain(content.images.iter().copied()) {
                w.draw(&mut page, &sheet.objects[o], scale);
            }
        } else {
            page.kind = "Graphic".into();
            for (_, o) in objects() {
                w.draw(&mut page, o, scale);
            }
            if objects().next().is_some() {
                w.find(LossKind::GraphicOnly, "sheet without a component", page.name.clone());
            }
        }
        w.out.pages.push(page);
    }
    nets.touching(&contents, &loose, &mut w);
    w.losses(file);
    w.out
}

#[cfg(test)]
mod tests;
