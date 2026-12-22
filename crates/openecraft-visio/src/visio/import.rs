//! Import of Microsoft Visio drawings (`.vsdx` OPC ZIP archives and `.vdx` XML drawings)
//! into an OpenECraft [`Project`].

use openecraft_core::frame;
use openecraft_core::geom::{p, P};
use openecraft_core::model::{PageKind, Project, Shape, ShapeKind, TextItem, VAnchor};
use openecraft_core::ops;
use openecraft_core::symbols::Anchor;
use openecraft_core::xml::{self, Element};
use openecraft_core::zip;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

const MM_PER_INCH: f64 = 25.4;
/// The largest number of inches read from a file (25 km); larger or not finite values are left out.
const MAX_INCHES: f64 = 1.0e6;
/// Maximum group/master nesting depth to guard against malformed cyclic files.
const MAX_SHAPE_DEPTH: usize = 32;

/// Options controlling how Visio pages are placed onto OpenECraft schematic sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Scale down drawings larger than the page's drawing area so everything stays visible.
    pub fit: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { fit: true }
    }
}

/// Result of importing a Visio document.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub project: Project,
    /// Notes about parts of the file that were skipped or approximated.
    pub left_out: Vec<String>,
}

/// Imports a `.vsdx` or `.vdx` file with default options (`fit = true`).
pub fn import(bytes: &[u8]) -> Result<Import, String> {
    import_with(bytes, Options::default())
}

/// Imports a `.vsdx` (ZIP) or `.vdx` (XML) Visio document into a new OpenECraft [`Project`].
pub fn import_with(bytes: &[u8], options: Options) -> Result<Import, String> {
    let raw_doc = if bytes.starts_with(b"PK\x03\x04") {
        read_vsdx(bytes)?
    } else {
        read_vdx(bytes)?
    };

    if raw_doc.pages.is_empty() {
        return Err(tr("The Visio file contains no pages").to_string());
    }

    let mut prj = Project::default();
    prj.pages.clear();
    let mut left_out = Vec::new();
    let mut skipped = Skipped::default();

    let area = frame::project_default(&prj).area();
    let draw_area = (area.min.x + 2.0, area.min.y + 2.0, area.max.x - 2.0, area.max.y - 2.0);
    let (aw, ah) = ((draw_area.2 - draw_area.0).max(10.0), (draw_area.3 - draw_area.1).max(10.0));

    for (idx, vp) in raw_doc.pages.into_iter().enumerate() {
        let mut prims = Vec::new();
        for shape in &vp.elements {
            collect_shape(
                shape,
                Transform::identity(),
                (1.0, 1.0),
                &raw_doc.masters,
                None,
                0,
                &mut prims,
                &mut skipped,
            );
        }

        let at = ops::add_page(&mut prj, PageKind::Schematic, idx);
        prj.pages[at].description = vp.name.clone();
        if !vp.name.is_empty() && prj.pages[at].name.is_empty() {
            prj.pages[at].name = format!("{}", idx + 1);
        }

        if prims.is_empty() {
            continue;
        }

        // Compute bounds in mm (y down: y_mm = (page_h - y_in) * 25.4).
        let page_h_in = vp.height_in.max(1.0);
        let to_mm = |x_in: f64, y_in: f64| p((x_in * MM_PER_INCH) as f32, ((page_h_in - y_in) * MM_PER_INCH) as f32);

        let (mut min, mut max) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
        let mut extend = |q: P| {
            min = p(min.x.min(q.x), min.y.min(q.y));
            max = p(max.x.max(q.x), max.y.max(q.y));
        };
        for pr in &prims {
            match pr {
                ParsedPrim::Poly { pts, .. } => {
                    for &(x, y) in pts {
                        extend(to_mm(x, y));
                    }
                }
                ParsedPrim::Ellipse { cx, cy, rx, ry, .. } => {
                    extend(to_mm(cx - rx, cy - ry));
                    extend(to_mm(cx + rx, cy + ry));
                }
                ParsedPrim::Text { x, y, .. } => extend(to_mm(*x, *y)),
            }
        }

        let (w, h) = ((max.x - min.x).max(1e-3), (max.y - min.y).max(1e-3));
        let fits_directly = min.x >= draw_area.0 && min.y >= draw_area.1 && max.x <= draw_area.2 && max.y <= draw_area.3;
        let (scale, ox, oy) = if fits_directly {
            (1.0f32, 0.0f32, 0.0f32)
        } else {
            let s = if options.fit { (aw / w).min(ah / h).min(1.0) } else { 1.0 };
            (s, draw_area.0 - min.x * s, draw_area.1 - min.y * s)
        };
        let map_pt = |x_in: f64, y_in: f64| {
            let q = to_mm(x_in, y_in);
            p(ox + q.x * scale, oy + q.y * scale)
        };

        for pr in prims {
            let id = prj.new_id();
            match pr {
                ParsedPrim::Poly { pts, closed, width_mm, color, dashed, fill } => {
                    let mut mpts: Vec<P> = pts.into_iter().map(|(x, y)| map_pt(x, y)).collect();
                    mpts.dedup_by(|a, b| (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4);
                    if mpts.len() < 2 {
                        continue;
                    }
                    let shape = if mpts.len() == 2 && !closed {
                        Shape {
                            id,
                            kind: ShapeKind::Line,
                            a: mpts[0],
                            b: mpts[1],
                            dashed,
                            width: (width_mm * scale).max(0.0),
                            color,
                            ..Default::default()
                        }
                    } else if closed {
                        Shape {
                            id,
                            kind: ShapeKind::Polygon,
                            pts: mpts,
                            dashed,
                            width: (width_mm * scale).max(0.0),
                            color,
                            fill,
                            ..Default::default()
                        }
                    } else {
                        Shape {
                            id,
                            kind: ShapeKind::Polyline,
                            pts: mpts,
                            dashed,
                            width: (width_mm * scale).max(0.0),
                            color,
                            ..Default::default()
                        }
                    };
                    prj.pages[at].graphics_mut().shapes_mut().push(shape);
                }
                ParsedPrim::Ellipse { cx, cy, rx, ry, width_mm, color, dashed, fill } => {
                    let center = map_pt(cx, cy);
                    let rx_mm = (rx * MM_PER_INCH) as f32 * scale;
                    let ry_mm = (ry * MM_PER_INCH) as f32 * scale;
                    let shape = if (rx_mm - ry_mm).abs() < 0.05 {
                        Shape {
                            id,
                            kind: ShapeKind::Circle,
                            a: center,
                            b: center + p(rx_mm, 0.0),
                            dashed,
                            width: (width_mm * scale).max(0.0),
                            color,
                            fill,
                            ..Default::default()
                        }
                    } else {
                        Shape {
                            id,
                            kind: ShapeKind::Ellipse,
                            a: center - p(rx_mm, ry_mm),
                            b: center + p(rx_mm, ry_mm),
                            dashed,
                            width: (width_mm * scale).max(0.0),
                            color,
                            fill,
                            ..Default::default()
                        }
                    };
                    prj.pages[at].graphics_mut().shapes_mut().push(shape);
                }
                ParsedPrim::Text { x, y, text, size_mm, color, align, valign, angle_deg } => {
                    let size = (size_mm * scale).max(1.0);
                    prj.pages[at].texts.push(TextItem {
                        id,
                        pos: map_pt(x, y),
                        text,
                        size,
                        color,
                        angle: angle_deg.rem_euclid(360.0),
                        align,
                        valign,
                        ..Default::default()
                    });
                }
            }
        }
    }

    if skipped.rows > 0 {
        left_out.push(tr_fmt!("{} Visio geometry rows of an unknown kind were left out", skipped.rows));
    }
    if skipped.masters > 0 {
        left_out.push(tr_fmt!("{} shapes refer to a master (stencil) that was not found in the file: only their texts were imported", skipped.masters));
    }

    Ok(Import { project: prj, left_out })
}

struct RawVisioDoc {
    pages: Vec<RawVisioPage>,
    /// Master ID -> root `<Shape>` element of that master.
    masters: HashMap<String, Element>,
}

struct RawVisioPage {
    name: String,
    height_in: f64,
    elements: Vec<Element>,
}

fn read_vsdx(bytes: &[u8]) -> Result<RawVisioDoc, String> {
    let entries = zip::read_zip(bytes)?;
    let mut map: HashMap<String, Vec<u8>> = HashMap::with_capacity(entries.len());
    for (k, v) in entries {
        map.insert(k.replace('\\', "/"), v);
    }

    // Parse relationship target map from visio/pages/_rels/pages.xml.rels
    let rel_targets = parse_rels(&map, "visio/pages/_rels/pages.xml.rels", "visio/pages");

    // Order pages according to visio/pages/pages.xml when present
    let mut ordered: Vec<(String, f64, String)> = Vec::new();
    if let Some(pages_bytes) = map.get("visio/pages/pages.xml") {
        if let Ok(pages_root) = xml::parse(&String::from_utf8_lossy(pages_bytes)) {
            for (idx, pg) in pages_root.children("Page").enumerate() {
                let name = pg.attr("Name").or_else(|| pg.attr("NameU")).map(str::to_string).unwrap_or_else(|| format!("Page {}", idx + 1));
                let height_in = pg.child("PageSheet").and_then(|ps| cell_f64(ps, "PageHeight")).unwrap_or(11.6929);
                let target = pg
                    .child("Rel")
                    .and_then(|r| r.attr("id").or_else(|| r.attr("r:id")))
                    .and_then(|rid| rel_targets.get(rid))
                    .cloned()
                    .unwrap_or_else(|| format!("visio/pages/page{}.xml", idx + 1));
                ordered.push((name, height_in, target));
            }
        }
    }

    if ordered.is_empty() {
        let mut keys: Vec<String> = map
            .keys()
            .filter(|k| k.starts_with("visio/pages/page") && k.ends_with(".xml") && k.as_str() != "visio/pages/pages.xml")
            .cloned()
            .collect();
        keys.sort();
        for (idx, k) in keys.into_iter().enumerate() {
            ordered.push((format!("Page {}", idx + 1), 11.6929, k));
        }
    }

    let mut pages = Vec::new();
    for (name, height_in, path) in ordered {
        let Some(xml_bytes) = map.get(&path) else { continue };
        let root = xml::parse(&String::from_utf8_lossy(xml_bytes))?;
        let elements = root
            .child("Shapes")
            .map(|s| s.children("Shape").cloned().collect())
            .unwrap_or_default();
        pages.push(RawVisioPage { name, height_in, elements });
    }

    let masters = read_vsdx_masters(&map);
    Ok(RawVisioDoc { pages, masters })
}

fn read_vsdx_masters(map: &HashMap<String, Vec<u8>>) -> HashMap<String, Element> {
    let mut masters = HashMap::new();

    // Locate the masters index part via visio/_rels/document.xml.rels when present.
    let mut masters_index = "visio/masters/masters.xml".to_string();
    if let Some(doc_rels) = map.get("visio/_rels/document.xml.rels") {
        if let Ok(root) = xml::parse(&String::from_utf8_lossy(doc_rels)) {
            if let Some(target) = root
                .children("Relationship")
                .find(|r| r.attr("Type").is_some_and(|t| t.ends_with("/masters")))
                .and_then(|r| r.attr("Target"))
            {
                masters_index = part_path("visio", target);
            }
        }
    }

    let Some(masters_bytes) = map.get(&masters_index) else {
        return masters;
    };
    let Ok(masters_root) = xml::parse(&String::from_utf8_lossy(masters_bytes)) else {
        return masters;
    };

    let (base_dir, rels_path) = match masters_index.rsplit_once('/') {
        Some((dir, file)) => (dir.to_string(), format!("{dir}/_rels/{file}.rels")),
        None => (String::new(), format!("_rels/{masters_index}.rels")),
    };
    let rel_targets = parse_rels(map, &rels_path, &base_dir);

    for m in masters_root.children("Master") {
        let Some(id) = m.attr("ID") else { continue };
        if let Some(inline) = m.child("Shapes").and_then(|s| s.child("Shape")) {
            masters.insert(id.to_string(), inline.clone());
            continue;
        }
        let target = m
            .child("Rel")
            .and_then(|r| r.attr("id").or_else(|| r.attr("r:id")))
            .and_then(|rid| rel_targets.get(rid))
            .cloned()
            .unwrap_or_else(|| part_path(&base_dir, &format!("master{id}.xml")));
        let Some(part_bytes) = map.get(&target) else { continue };
        let Ok(part_root) = xml::parse(&String::from_utf8_lossy(part_bytes)) else { continue };
        if let Some(root_shape) = part_root.child("Shapes").and_then(|s| s.child("Shape")) {
            masters.insert(id.to_string(), root_shape.clone());
        }
    }
    masters
}

fn parse_rels(map: &HashMap<String, Vec<u8>>, rels_path: &str, base_dir: &str) -> HashMap<String, String> {
    let mut targets = HashMap::new();
    let Some(rels_bytes) = map.get(rels_path) else {
        return targets;
    };
    let Ok(rels_root) = xml::parse(&String::from_utf8_lossy(rels_bytes)) else {
        return targets;
    };
    for rel in rels_root.children("Relationship") {
        if let (Some(id), Some(target)) = (rel.attr("Id"), rel.attr("Target")) {
            targets.insert(id.to_string(), part_path(base_dir, target));
        }
    }
    targets
}

/// The part a relationship leads to: its target is relative to `base_dir` unless it starts with
/// `/` (OPC); `.` and `..` are resolved.
fn part_path(base_dir: &str, target: &str) -> String {
    let full = match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None if target.starts_with("visio/") => target.to_string(),
        None if base_dir.is_empty() => target.to_string(),
        None => format!("{base_dir}/{target}"),
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in full.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn read_vdx(bytes: &[u8]) -> Result<RawVisioDoc, String> {
    let text = String::from_utf8_lossy(bytes);
    let root = xml::parse(&text)?;
    let mut pages = Vec::new();
    for (idx, pg) in root.descendants("Page").into_iter().enumerate() {
        let name = pg.attr("Name").or_else(|| pg.attr("NameU")).map(str::to_string).unwrap_or_else(|| format!("Page {}", idx + 1));
        let height_in = pg
            .child("PageSheet")
            .and_then(|ps| cell_f64(ps, "PageHeight").or_else(|| vdx_tag_f64(ps, "PageHeight")))
            .unwrap_or(11.6929);
        let elements = pg
            .child("Shapes")
            .map(|s| s.children("Shape").cloned().collect())
            .unwrap_or_default();
        pages.push(RawVisioPage { name, height_in, elements });
    }

    let mut masters = HashMap::new();
    if let Some(masters_el) = root.child("Masters") {
        for m in masters_el.children("Master") {
            let Some(id) = m.attr("ID") else { continue };
            if let Some(root_shape) = m.child("Shapes").and_then(|s| s.child("Shape")) {
                masters.insert(id.to_string(), root_shape.clone());
            }
        }
    }
    Ok(RawVisioDoc { pages, masters })
}

#[derive(Clone, Copy, Debug)]
struct Transform {
    /// Affine 2D transform mapping local inches -> page inches:
    /// `px = tx + m00 * lx + m01 * ly`, `py = ty + m10 * lx + m11 * ly`.
    m00: f64,
    m01: f64,
    m10: f64,
    m11: f64,
    tx: f64,
    ty: f64,
    angle_rad: f64,
}

impl Transform {
    fn identity() -> Self {
        Self { m00: 1.0, m01: 0.0, m10: 0.0, m11: 1.0, tx: 0.0, ty: 0.0, angle_rad: 0.0 }
    }

    fn apply(&self, lx: f64, ly: f64) -> (f64, f64) {
        (self.tx + self.m00 * lx + self.m01 * ly, self.ty + self.m10 * lx + self.m11 * ly)
    }

    fn child(&self, pin_x: f64, pin_y: f64, loc_x: f64, loc_y: f64, angle: f64) -> Self {
        let (c, s) = (angle.cos(), angle.sin());
        // Local point -> parent: Pin + Rot(angle) * (p - LocPin)
        let ltx = pin_x - (c * loc_x - s * loc_y);
        let lty = pin_y - (s * loc_x + c * loc_y);
        Self {
            m00: self.m00 * c + self.m01 * s,
            m01: -self.m00 * s + self.m01 * c,
            m10: self.m10 * c + self.m11 * s,
            m11: -self.m10 * s + self.m11 * c,
            tx: self.tx + self.m00 * ltx + self.m01 * lty,
            ty: self.ty + self.m10 * ltx + self.m11 * lty,
            angle_rad: self.angle_rad + angle,
        }
    }

    fn scale(&self, sx: f64, sy: f64) -> Self {
        Self {
            m00: self.m00 * sx,
            m01: self.m01 * sy,
            m10: self.m10 * sx,
            m11: self.m11 * sy,
            tx: self.tx,
            ty: self.ty,
            angle_rad: self.angle_rad,
        }
    }
}

/// What the import leaves out, for the notes of the import.
#[derive(Default)]
struct Skipped {
    /// Geometry rows of an unknown kind.
    rows: usize,
    /// Shapes whose master could not be found in the file.
    masters: usize,
}

enum ParsedPrim {
    Poly {
        pts: Vec<(f64, f64)>,
        closed: bool,
        width_mm: f32,
        color: Option<[u8; 3]>,
        dashed: bool,
        fill: bool,
    },
    Ellipse {
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        width_mm: f32,
        color: Option<[u8; 3]>,
        dashed: bool,
        fill: bool,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        size_mm: f32,
        color: Option<[u8; 3]>,
        align: Anchor,
        valign: VAnchor,
        angle_deg: f32,
    },
}

#[allow(clippy::too_many_arguments)]
fn collect_shape(
    el: &Element,
    parent_tf: Transform,
    parent_scale: (f64, f64),
    masters: &HashMap<String, Element>,
    inherited: Option<&Element>,
    depth: usize,
    out: &mut Vec<ParsedPrim>,
    skipped: &mut Skipped,
) {
    if depth >= MAX_SHAPE_DEPTH {
        return;
    }

    let master = el
        .attr("Master")
        .and_then(|id| masters.get(id))
        .or(inherited)
        .filter(|m| !std::ptr::eq(*m, el));

    let el_begin_end = begin_end_of(el);
    let begin_end = el_begin_end.or_else(|| {
        master.and_then(begin_end_of).map(|(bx, by, ex, ey)| {
            (bx * parent_scale.0, by * parent_scale.1, ex * parent_scale.0, ey * parent_scale.1)
        })
    });

    let (w, h, pin_x, pin_y, angle) = if let Some((bx, by, ex, ey)) = el_begin_end {
        let dw = (ex - bx).hypot(ey - by);
        let da = (ey - by).atan2(ex - bx);
        (
            shape_f64(el, "Width").unwrap_or(dw),
            eff_scaled_f64(el, master, "Height", parent_scale.1).unwrap_or(0.0),
            shape_f64(el, "PinX").unwrap_or((bx + ex) * 0.5),
            shape_f64(el, "PinY").unwrap_or((by + ey) * 0.5),
            shape_f64(el, "Angle").unwrap_or(da),
        )
    } else {
        let (default_pin_x, default_pin_y, default_w, default_angle) = if let Some((bx, by, ex, ey)) = begin_end {
            ((bx + ex) * 0.5, (by + ey) * 0.5, (ex - bx).hypot(ey - by), (ey - by).atan2(ex - bx))
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        (
            eff_scaled_f64(el, master, "Width", parent_scale.0).unwrap_or(default_w),
            eff_scaled_f64(el, master, "Height", parent_scale.1).unwrap_or(0.0),
            eff_scaled_f64(el, master, "PinX", parent_scale.0).unwrap_or(default_pin_x),
            eff_scaled_f64(el, master, "PinY", parent_scale.1).unwrap_or(default_pin_y),
            eff_f64(el, master, "Angle").unwrap_or(default_angle),
        )
    };

    let (scale_x, scale_y) = master_scale(master, w, h);
    let loc_x = eff_scaled_f64(el, master, "LocPinX", scale_x).unwrap_or(w * 0.5);
    let loc_y = eff_scaled_f64(el, master, "LocPinY", scale_y).unwrap_or(h * 0.5);

    let tf = parent_tf.child(pin_x, pin_y, loc_x, loc_y, angle);

    let line_pat = eff_f64(el, master, "LinePattern").unwrap_or(1.0) as i32;
    let fill_pat = eff_f64(el, master, "FillPattern").unwrap_or(0.0) as i32;
    let width_mm = (eff_f64(el, master, "LineWeight").unwrap_or(0.01) * MM_PER_INCH) as f32;
    let line_color = eff_str(el, master, "LineColor").and_then(parse_visio_rgb);
    let fill_color = eff_str(el, master, "FillForegnd").and_then(parse_visio_rgb);
    let dashed = line_pat > 1;
    let has_line = line_pat != 0;
    let has_fill = fill_pat != 0;

    // 1. Parse geometry sections (VSDX <Section N="Geometry"> and VDX <Geom>), inheriting from master
    let mut parsed_any_geom = false;
    for (own_sec, master_sec) in merged_geom_sections(el, master) {
        let no_show = geom_flag(own_sec, master_sec, "NoShow", false);
        if no_show {
            continue;
        }
        let no_line = geom_flag(own_sec, master_sec, "NoLine", false);
        let no_fill = geom_flag(own_sec, master_sec, "NoFill", true);
        let draw_line = has_line && !no_line;
        let draw_fill = has_fill && !no_fill;
        if !draw_line && !draw_fill {
            continue;
        }

        let own_rows = own_sec.map(geom_rows).unwrap_or_default();
        let (rows, from_master) = if !own_rows.is_empty() {
            (own_rows, false)
        } else if let Some(ms) = master_sec {
            (geom_rows(ms), true)
        } else {
            (Vec::new(), false)
        };
        let (sx, sy) = if from_master { (scale_x, scale_y) } else { (1.0, 1.0) };

        let mut pts: Vec<(f64, f64)> = Vec::new();
        for row in rows {
            let kind = row.attr("T").unwrap_or(row.name.as_str());
            match kind {
                "MoveTo" => {
                    flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, out);
                    let lx = row_f64(row, "X").unwrap_or(0.0) * sx;
                    let ly = row_f64(row, "Y").unwrap_or(0.0) * sy;
                    pts.push(tf.apply(lx, ly));
                    parsed_any_geom = true;
                }
                "RelMoveTo" => {
                    flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, out);
                    let lx = row_f64(row, "X").unwrap_or(0.0) * w;
                    let ly = row_f64(row, "Y").unwrap_or(0.0) * h;
                    pts.push(tf.apply(lx, ly));
                    parsed_any_geom = true;
                }
                "LineTo" => {
                    let lx = row_f64(row, "X").unwrap_or(0.0) * sx;
                    let ly = row_f64(row, "Y").unwrap_or(0.0) * sy;
                    pts.push(tf.apply(lx, ly));
                    parsed_any_geom = true;
                }
                "RelLineTo" => {
                    let lx = row_f64(row, "X").unwrap_or(0.0) * w;
                    let ly = row_f64(row, "Y").unwrap_or(0.0) * h;
                    pts.push(tf.apply(lx, ly));
                    parsed_any_geom = true;
                }
                "Ellipse" => {
                    let ex = row_f64(row, "X").map(|v| v * sx).unwrap_or(w * 0.5);
                    let ey = row_f64(row, "Y").map(|v| v * sy).unwrap_or(h * 0.5);
                    let ax = row_f64(row, "A").map(|v| v * sx).unwrap_or(w);
                    let ay = row_f64(row, "B").map(|v| v * sy).unwrap_or(ey);
                    let cx_p = row_f64(row, "C").map(|v| v * sx).unwrap_or(ex);
                    let cy_p = row_f64(row, "D").map(|v| v * sy).unwrap_or(h);
                    let (pcx, pcy) = tf.apply(ex, ey);
                    let (pa_x, pa_y) = tf.apply(ax, ay);
                    let (pc_x, pc_y) = tf.apply(cx_p, cy_p);
                    let rx = (pa_x - pcx).hypot(pa_y - pcy);
                    let ry = (pc_x - pcx).hypot(pc_y - pcy);
                    if rx > 1e-5 && ry > 1e-5 {
                        out.push(ParsedPrim::Ellipse {
                            cx: pcx,
                            cy: pcy,
                            rx,
                            ry,
                            width_mm: if draw_line { width_mm } else { 0.0 },
                            color: if draw_fill && !draw_line { fill_color } else { line_color },
                            dashed,
                            fill: draw_fill,
                        });
                        parsed_any_geom = true;
                    }
                }
                "ArcTo" | "EllipticalArcTo" | "NURBSTo" | "SplineStart" | "SplineKnot" | "PolyLineTo" => {
                    if let (Some(lx), Some(ly)) = (row_f64(row, "X"), row_f64(row, "Y")) {
                        pts.push(tf.apply(lx * sx, ly * sy));
                        parsed_any_geom = true;
                    }
                }
                _ => {
                    skipped.rows += 1;
                }
            }
        }
        flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, out);
    }

    let is_group = el.attr("Type") == Some("Group") || master.is_some_and(|m| m.attr("Type") == Some("Group"));

    // 2. 1D Connector fallback (BeginX/BeginY -> EndX/EndY when no Geometry section was present)
    if !parsed_any_geom && !is_group {
        if let Some((bx, by, ex, ey)) = begin_end {
            let p0 = parent_tf.apply(bx, by);
            let p1 = parent_tf.apply(ex, ey);
            if (p0.0 - p1.0).abs() + (p0.1 - p1.1).abs() > 1e-6 && has_line {
                out.push(ParsedPrim::Poly {
                    pts: vec![p0, p1],
                    closed: false,
                    width_mm,
                    color: line_color,
                    dashed,
                    fill: false,
                });
            }
        }
    }

    if !parsed_any_geom && begin_end.is_none() && el.child("Shapes").is_none() && el.attr("Master").is_some() && master.is_none() {
        skipped.masters += 1;
    }

    // 3. Shape text (<Text>...</Text>) — honours TxtPinX/TxtPinY and 1D connector midpoints
    if let Some(txt_el) = el.child("Text").or_else(|| master.and_then(|m| m.child("Text"))) {
        let text = collect_all_text(txt_el).trim().to_string();
        if !text.is_empty() {
            let size_in = eff_section_row_f64(el, master, "Character", "Size").unwrap_or(0.11);
            let color = eff_section_row_str(el, master, "Character", "Color").and_then(parse_visio_rgb);
            let horz = eff_section_row_f64(el, master, "Paragraph", "HorzAlign").unwrap_or(1.0) as i32;
            let vert = eff_f64(el, master, "VerticalAlign").unwrap_or(1.0) as i32;
            let align = match horz {
                0 => Anchor::Left,
                2 => Anchor::Right,
                _ => Anchor::Center,
            };
            let valign = match vert {
                0 => VAnchor::Top,
                2 => VAnchor::Bottom,
                _ => VAnchor::Middle,
            };
            let (tx, ty, text_angle_deg) = if let (Some(tpx), Some(tpy)) = (
                eff_scaled_f64(el, master, "TxtPinX", scale_x),
                eff_scaled_f64(el, master, "TxtPinY", scale_y),
            ) {
                let (px, py) = tf.apply(tpx, tpy);
                let txt_ang = eff_f64(el, master, "TxtAngle").unwrap_or(0.0);
                (px, py, (tf.angle_rad + txt_ang).to_degrees() as f32)
            } else if let Some((bx, by, ex, ey)) = begin_end {
                // 1D connector label without TxtPinX/Y: keep horizontal at the connector midpoint
                let (px, py) = parent_tf.apply((bx + ex) * 0.5, (by + ey) * 0.5);
                (px, py, parent_tf.angle_rad.to_degrees() as f32)
            } else {
                let anchor_lx = match align {
                    Anchor::Left => 0.0,
                    Anchor::Center => w * 0.5,
                    Anchor::Right => w,
                };
                let anchor_ly = match valign {
                    VAnchor::Top => h,
                    VAnchor::Middle => h * 0.5,
                    VAnchor::Bottom => 0.0,
                };
                let (px, py) = tf.apply(anchor_lx, anchor_ly);
                (px, py, tf.angle_rad.to_degrees() as f32)
            };
            out.push(ParsedPrim::Text {
                x: tx,
                y: ty,
                text,
                size_mm: (size_in * MM_PER_INCH) as f32,
                color,
                align,
                valign,
                angle_deg: text_angle_deg,
            });
        }
    }

    // 4. Recursively descend into child shapes of a Group (merging instance overrides with master children)
    let master_children: Vec<&Element> = master
        .and_then(|m| m.child("Shapes"))
        .map(|s| s.children("Shape").collect())
        .unwrap_or_default();
    let master_by_id: HashMap<&str, &Element> = master_children
        .iter()
        .filter_map(|mc| mc.attr("ID").map(|id| (id, *mc)))
        .collect();
    let mut overridden: HashSet<&str> = HashSet::new();

    if let Some(children) = el.child("Shapes") {
        for sub in children.children("Shape") {
            let sub_master = sub.attr("MasterShape").and_then(|id| {
                overridden.insert(id);
                master_by_id.get(id).copied()
            });
            collect_shape(sub, tf, (scale_x, scale_y), masters, sub_master, depth + 1, out, skipped);
        }
    }

    if !master_children.is_empty() {
        let scaled_tf = tf.scale(scale_x, scale_y);
        for mc in master_children {
            if mc.attr("ID").is_some_and(|id| overridden.contains(id)) {
                continue;
            }
            collect_shape(mc, scaled_tf, (1.0, 1.0), masters, None, depth + 1, out, skipped);
        }
    }
}

fn begin_end_of(el: &Element) -> Option<(f64, f64, f64, f64)> {
    match (
        shape_f64(el, "BeginX"),
        shape_f64(el, "BeginY"),
        shape_f64(el, "EndX"),
        shape_f64(el, "EndY"),
    ) {
        (Some(bx), Some(by), Some(ex), Some(ey)) => Some((bx, by, ex, ey)),
        _ => None,
    }
}

fn master_scale(master: Option<&Element>, w: f64, h: f64) -> (f64, f64) {
    let Some(m) = master else {
        return (1.0, 1.0);
    };
    let ratio = |inst: f64, mval: Option<f64>| -> f64 {
        match mval {
            Some(mv) if mv.abs() > 1e-6 && inst.abs() > 1e-6 => {
                let r = inst / mv;
                if r.is_finite() && r.abs() <= MAX_INCHES { r } else { 1.0 }
            }
            _ => 1.0,
        }
    };
    (ratio(w, shape_f64(m, "Width")), ratio(h, shape_f64(m, "Height")))
}

fn eff_str<'a>(el: &'a Element, master: Option<&'a Element>, name: &str) -> Option<&'a str> {
    shape_str(el, name).or_else(|| master.and_then(|m| shape_str(m, name)))
}

fn eff_f64(el: &Element, master: Option<&Element>, name: &str) -> Option<f64> {
    shape_f64(el, name).or_else(|| master.and_then(|m| shape_f64(m, name)))
}

fn eff_scaled_f64(el: &Element, master: Option<&Element>, name: &str, scale: f64) -> Option<f64> {
    shape_f64(el, name).or_else(|| {
        master
            .and_then(|m| shape_f64(m, name))
            .map(|v| v * scale)
            .filter(|v| v.is_finite() && v.abs() <= MAX_INCHES)
    })
}

fn eff_section_row_str<'a>(el: &'a Element, master: Option<&'a Element>, section: &str, cell: &str) -> Option<&'a str> {
    section_row_str(el, section, cell).or_else(|| master.and_then(|m| section_row_str(m, section, cell)))
}

fn eff_section_row_f64(el: &Element, master: Option<&Element>, section: &str, cell: &str) -> Option<f64> {
    section_row_f64(el, section, cell).or_else(|| master.and_then(|m| section_row_f64(m, section, cell)))
}

fn geom_sections(el: &Element) -> Vec<&Element> {
    el.children
        .iter()
        .filter(|c| (c.name == "Section" && c.attr("N") == Some("Geometry")) || c.name == "Geom")
        .collect()
}

fn geom_rows(sec: &Element) -> Vec<&Element> {
    sec.children
        .iter()
        .filter(|c| c.name == "Row" || is_vdx_geom_row(&c.name))
        .collect()
}

fn geom_flag(own: Option<&Element>, master: Option<&Element>, name: &str, default: bool) -> bool {
    let read = |sec: &Element| cell_f64(sec, name).or_else(|| vdx_tag_f64(sec, name));
    own.and_then(read)
        .or_else(|| master.and_then(read))
        .map(|v| v != 0.0)
        .unwrap_or(default)
}

fn merged_geom_sections<'a>(el: &'a Element, master: Option<&'a Element>) -> Vec<(Option<&'a Element>, Option<&'a Element>)> {
    let own = geom_sections(el);
    let m_secs = master.map(geom_sections).unwrap_or_default();
    if m_secs.is_empty() {
        return own.into_iter().map(|s| (Some(s), None)).collect();
    }
    if own.is_empty() {
        return m_secs.into_iter().map(|s| (None, Some(s))).collect();
    }
    let key = |idx: usize, sec: &'a Element| -> String {
        sec.attr("IX").map(str::to_string).unwrap_or_else(|| idx.to_string())
    };
    let own_map: HashMap<String, &'a Element> = own
        .iter()
        .enumerate()
        .map(|(i, &s)| (key(i, s), s))
        .collect();
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for (i, m_sec) in m_secs.into_iter().enumerate() {
        let k = key(i, m_sec);
        let o_sec = own_map.get(&k).copied();
        if o_sec.is_some() {
            seen.insert(k);
        }
        merged.push((o_sec, Some(m_sec)));
    }
    for (i, o_sec) in own.into_iter().enumerate() {
        let k = key(i, o_sec);
        if !seen.contains(&k) {
            merged.push((Some(o_sec), None));
        }
    }
    merged
}

fn flush_poly(
    pts: &mut Vec<(f64, f64)>,
    draw_fill: bool,
    width_mm: f32,
    line_color: Option<[u8; 3]>,
    fill_color: Option<[u8; 3]>,
    dashed: bool,
    out: &mut Vec<ParsedPrim>,
) {
    if pts.len() < 2 {
        pts.clear();
        return;
    }
    let closed = pts.len() >= 3 && {
        let a = pts[0];
        let b = *pts.last().unwrap();
        (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-4
    };
    if closed {
        pts.pop();
    }
    out.push(ParsedPrim::Poly {
        pts: std::mem::take(pts),
        closed,
        width_mm,
        color: if draw_fill && width_mm <= 0.0 { fill_color } else { line_color },
        dashed,
        fill: draw_fill && closed,
    });
}

fn is_vdx_geom_row(name: &str) -> bool {
    matches!(name, "MoveTo" | "LineTo" | "RelMoveTo" | "RelLineTo" | "Ellipse" | "ArcTo" | "EllipticalArcTo" | "PolyLineTo" | "NURBSTo" | "SplineStart" | "SplineKnot")
}

fn collect_all_text(el: &Element) -> String {
    let mut s = el.text.clone();
    for c in &el.children {
        s.push_str(&collect_all_text(c));
    }
    s
}

fn cell_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    el.children("Cell").find(|c| c.attr("N") == Some(name)).and_then(|c| c.attr("V"))
}

fn cell_f64(el: &Element, name: &str) -> Option<f64> {
    number(cell_str(el, name)?)
}

/// A number of the file: none when it is not finite or larger than [`MAX_INCHES`].
fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() <= MAX_INCHES)
}

fn vdx_tag_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    if let Some(c) = el.child(name) {
        return Some(c.text.trim());
    }
    for container in ["XForm", "XForm1D", "TextXForm", "Line", "Fill", "TextBlock"] {
        if let Some(sub) = el.child(container).and_then(|s| s.child(name)) {
            return Some(sub.text.trim());
        }
    }
    None
}

fn vdx_tag_f64(el: &Element, name: &str) -> Option<f64> {
    number(vdx_tag_str(el, name)?)
}

fn shape_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    cell_str(el, name).or_else(|| vdx_tag_str(el, name))
}

fn shape_f64(el: &Element, name: &str) -> Option<f64> {
    number(shape_str(el, name)?)
}

fn row_f64(row: &Element, name: &str) -> Option<f64> {
    cell_f64(row, name).or_else(|| row.child(name).and_then(|c| number(&c.text)))
}

fn section_row_str<'a>(el: &'a Element, section: &str, cell: &str) -> Option<&'a str> {
    // VSDX: <Section N="Character"><Row IX="0"><Cell N="Size" V="..."/>
    if let Some(sec) = el.children("Section").find(|s| s.attr("N") == Some(section)) {
        if let Some(row) = sec.child("Row") {
            if let Some(v) = cell_str(row, cell) {
                return Some(v);
            }
        }
    }
    // VDX: <Char><Size>...</Size></Char> or <Para><HorzAlign>...</HorzAlign></Para>
    let vdx_sec = match section {
        "Character" => "Char",
        "Paragraph" => "Para",
        other => other,
    };
    el.child(vdx_sec).and_then(|s| s.child(cell)).map(|c| c.text.trim())
}

fn section_row_f64(el: &Element, section: &str, cell: &str) -> Option<f64> {
    number(section_row_str(el, section, cell)?)
}

/// Parses hex (`#RRGGBB`), `RGB(r,g,b)` or standard Visio palette indices `0..=23`.
fn parse_visio_rgb(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 && hex.is_ascii() {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some([r, g, b]);
        }
    }
    if let Some(inner) = s.strip_prefix("RGB(").or_else(|| s.strip_prefix("rgb(")).and_then(|t| t.strip_suffix(')')) {
        let nums: Vec<u8> = inner.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if nums.len() >= 3 {
            return Some([nums[0], nums[1], nums[2]]);
        }
    }
    match s.parse::<u8>().ok()? {
        0 => Some([0, 0, 0]),
        1 => Some([255, 255, 255]),
        2 => Some([255, 0, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 0, 255]),
        5 => Some([255, 255, 0]),
        6 => Some([255, 0, 255]),
        7 => Some([0, 255, 255]),
        8 => Some([128, 0, 0]),
        9 => Some([0, 128, 0]),
        10 => Some([0, 0, 128]),
        11 => Some([128, 128, 0]),
        12 => Some([128, 0, 128]),
        13 => Some([0, 128, 128]),
        14 => Some([192, 192, 192]),
        15 => Some([128, 128, 128]),
        _ => None,
    }
}
