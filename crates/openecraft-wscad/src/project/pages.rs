//! The pages with their frames and graphics.

use openecraft_i18n::tr;
use super::wiring::{right_angled, Wiring};
use super::{rows, Columns, Drawing, Files, Findings, Page, PageKind, Project, Reader, Revision, Row};
use crate::container;
use crate::graphics::{self, number, points, Counts, Point, Shape};
use openecraft_base::xml::{self, Element};
use std::collections::{BTreeMap, HashMap};

fn kind(file_type: &str) -> PageKind {
    match file_type {
        "wseld" | "wsfld" | "wspid" => PageKind::Diagram,
        "wscbd" => PageKind::Panel,
        "wscsd" | "wsgrd" | "wssmd" => PageKind::Graphic,
        _ => PageKind::Report,
    }
}

/// `=A1+ST_PLAN.0003.WSELD` is page 3 of `=A1+ST_PLAN`.
fn sequence(name: &str) -> (String, i64) {
    let stem = name.rsplit_once('.').map_or("", |s| s.0);
    let (base, n) = stem.rsplit_once('.').unwrap_or(("", stem));
    (base.to_uppercase(), super::digits(n).unwrap_or(0))
}

/// The `File` element of a page file.
fn content(data: &[u8]) -> Result<Element, String> {
    let root = xml::parse(&container::content(data)?)?;
    if root.name == "File" {
        return Ok(root);
    }
    root.descendants("File").first().map(|&f| f.clone()).ok_or_else(|| tr("the page has no content").into())
}

impl Reader<'_> {
    pub(super) fn pages(&mut self) -> Result<(), String> {
        let table = self.table("Page")?;
        let mut list: Vec<(Row, i64, (String, i64))> = rows(&table).map(|r| (r, r.int("PageID").unwrap_or(0), sequence(&r.text("FileName")))).collect();
        let mut first: HashMap<String, i64> = HashMap::new();
        for (_, id, (base, _)) in &list {
            first.entry(base.clone()).and_modify(|f| *f = (*f).min(*id)).or_insert(*id);
        }
        list.sort_by_key(|(_, _, (base, n))| (first[base], *n));
        let mut project_fields: BTreeMap<String, Vec<(String, usize)>> = BTreeMap::new();
        for (row, id, _) in list {
            let (name, file_type) = (row.text("FileName"), row.text("FileType").to_lowercase());
            let kind = kind(&file_type);
            if kind == PageKind::Report {
                // The program makes these from the data, and so does this one.
                self.p.reports.push((file_type, name));
                continue;
            }
            let Some((file, data)) = self.files.in_root(&name) else {
                self.find("page without a file", name);
                continue;
            };
            let page = match content(data) {
                Ok(page) => page,
                Err(e) => {
                    self.find("page not readable", format!("{file}: {e}"));
                    continue;
                }
            };
            let size = (row.real("Width").unwrap_or(0.0), row.real("Height").unwrap_or(0.0));
            let sheet = Sheet { id, file: file.clone(), kind, function: row.text("AspF"), location: row.text("AspL"), size };
            let page_read = sheet.read(&page, self.files, &mut self.p.findings);
            for (k, v) in &page_read.fields {
                let v = v.trim();
                if k.to_lowercase().starts_with("projekt") && !k.contains('.') && !v.is_empty() {
                    let counted = project_fields.entry(k.clone()).or_default();
                    match counted.iter_mut().find(|c| c.0 == v) {
                        Some(c) => c.1 += 1,
                        None => counted.push((v.to_owned(), 1)),
                    }
                }
            }
            self.p.pages.push(page_read);
            self.xml.insert(id, page);
        }
        // A field of the project stands on every page: the value most of them have, the first of these.
        for (k, counted) in project_fields {
            let best = counted.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a });
            self.p.info.extend(best.map(|(v, _)| (k, v)));
        }
        Ok(())
    }
}

/// What the database says about a page.
struct Sheet {
    id: i64,
    file: String,
    kind: PageKind,
    function: String,
    location: String,
    size: (f64, f64),
}

impl Sheet {
    fn read(self, page: &Element, files: &Files, findings: &mut Findings) -> Page {
        let Sheet { id, file, kind, function, location, size } = self;
        let header = page.child("Header");
        let (width, height) = header.and_then(|h| h.child("PaperSize")).and_then(|s| points(s.attr("val")).first().copied()).unwrap_or(size);
        let own = structure(&function, &location);
        let (mut frame, mut fields, mut left_out) = (Vec::new(), BTreeMap::new(), Counts::new());
        // A cover sheet has two templates, its content and its frame.
        for t in page.children("Template") {
            let (shapes, values) = graphics::template(Some(t), &own, &mut left_out);
            frame.extend(shapes);
            for (k, v) in values {
                fields.entry(k).or_insert(v);
            }
        }
        let field = |name: &str| fields.get(name).cloned().unwrap_or_default();
        let columns = header.and_then(|h| h.child("Pfad")).filter(|p| number(p.attr("widthX"), 0.0) > 0.0).map(|p| {
            let padding: Vec<f64> = p.attr("padding").unwrap_or("").split_whitespace().map(|v| number(Some(v), 0.0)).collect();
            let side = |i: usize| padding.get(i).copied().unwrap_or(0.0);
            Columns { first: p.attr("charX").unwrap_or("").trim().into(), width: number(p.attr("widthX"), 0.0), left: side(0), right: side(2) }
        });
        let revisions = (1..10).map(|n| {
            let of = |name: &str| field(&format!("{name}.{n}"));
            Revision { number: n, name: of("Name"), text: of("Kommentar"), date: of("Datum"), by: of("Bearbeiter") }
        }).filter(|r| [&r.name, &r.text, &r.date, &r.by].iter().any(|v| !v.trim().is_empty())).collect();
        let mut shapes = graphics::shapes(page, (0.0, 0.0), graphics::ON_PAGE, &mut left_out);
        let (more, pipes) = graphics::page_shapes(page, &mut left_out);
        shapes.extend(more);
        let mut images = Vec::new();
        for e in page.children("image") {
            let Some(link) = e.attr("link").filter(|l| !l.is_empty() && e.text.trim().is_empty()) else { continue };
            let image = files.linked(link).and_then(|data| graphics::image(e, (0.0, 0.0), data, &mut left_out));
            images.push((link.trim().to_owned(), image.is_some()));
            shapes.extend(image);
        }
        shapes.extend(page.children("Cableline").map(|l| {
            let of = |k: &str| number(l.attr(k), 0.0);
            Shape::Line { a: (of("x1"), of("y1")), b: (of("x2"), of("y2")), dashed: !matches!(l.attr("lt"), None | Some("0" | "1")), width: None }
        }));
        let number = Some(field("Blattnummer")).filter(|n| !n.is_empty()).unwrap_or_else(|| sequence(&file).1.to_string());
        let mut drawings = Vec::new();
        for e in page.descendants("dwg") {
            let Some(link) = e.attr("link").map(str::trim).filter(|l| !l.is_empty()) else { continue };
            match files.linked(link) {
                Some(data) => drawings.push(Drawing::new(e, link, data)),
                None => findings.entry("linked drawing").or_default().push(format!("{number}: {link}")),
            }
        }
        Page {
            id,
            file,
            kind,
            title: field("Dateiinhalt").replace('\n', " "),
            number,
            function,
            location,
            width: if width == 0.0 { 297.0 } else { width },
            height: if height == 0.0 { 210.0 } else { height },
            fields,
            frame,
            shapes,
            revisions,
            columns,
            left_out,
            pipes,
            images,
            drawings,
        }
    }
}

pub(super) fn structure(function: &str, location: &str) -> String {
    let part = |sign: char, t: &str| if t.is_empty() { String::new() } else { format!("{sign}{t}") };
    part('=', function) + &part('+', location)
}

impl Drawing {
    fn new(e: &Element, link: &str, data: &[u8]) -> Drawing {
        let of = |k: &str| e.attr(k).and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok());
        let center: Vec<f64> = e.attr("offset3D").unwrap_or("").split_whitespace().filter_map(|v| v.replace(',', ".").parse().ok()).collect();
        let place = || {
            let positive = |v: Option<f64>| v.filter(|&v| v > 0.0);
            Some(crate::project::Window {
                at: (of("x")?, of("y")?),
                size: (positive(of("wd"))?, positive(of("hg"))?),
                view: (positive(of("vfX"))?, positive(of("vfY"))?),
                center: (*center.first()?, *center.get(1)?),
            })
        };
        Drawing { link: link.to_owned(), data: data.to_vec(), millimetres: e.attr("unit") == Some("4"), window: place() }
    }
}

/// A page file by itself. The devices, the connections and all that leads to other pages stand in the database of the
/// project, so its symbols and lines are graphics only.
pub(super) fn single(data: &[u8], name: &str) -> Result<Project, String> {
    let page = content(data)?;
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned();
    let kind = kind(&file.rsplit_once('.').map_or("", |n| n.1).to_lowercase());
    let stem = file.rsplit_once('.').map_or(file.as_str(), |n| n.0).to_owned();
    let mut p = Project::default();
    let mut out = Sheet { id: 1, file, kind, function: String::new(), location: String::new(), size: (0.0, 0.0) }.read(&page, &Files::default(), &mut p.findings);
    if matches!(out.number.trim(), "" | "0") {
        out.number = stem.clone();
    }
    let symbols = page.descendants("SL");
    for s in &symbols {
        let mut shapes = graphics::symbol_shapes(s, &mut out.left_out);
        shapes.extend(graphics::symbol_texts(s, ""));
        let (x, y) = origin(s);
        out.shapes.extend(shapes.into_iter().map(|s| graphics::moved(s, x, y)));
    }
    let lines = lines(&page);
    let mut found = |what, n: usize| {
        if n > 0 {
            p.findings.insert(what, vec![out.file.clone(); n]);
        }
    };
    found("symbol of a page without its project", symbols.len());
    found("line of a page without its project", lines.len());
    out.shapes.extend(lines.into_iter().map(|points| Shape::Path { points, closed: false, filled: false, dashed: false, width: None }));
    let title = out.fields.get("ProjektName").and_then(|n| n.lines().next()).map(str::trim).filter(|n| !n.is_empty());
    p.info.insert("ProjektName".into(), title.map_or(stem, str::to_owned));
    p.pages.push(out);
    Ok(p)
}

fn origin(s: &Element) -> Point {
    (number(s.attr("x"), 0.0), number(s.attr("y"), 0.0))
}

/// The lines of a page: those drawn, those between points that face each other, and the arms of corners and tees.
pub(super) fn lines(page: &Element) -> Vec<Vec<Point>> {
    let drawn = page.children("CN").filter(|c| matches!(c.attr("type"), None | Some("" | "BrL")));
    let mut out: Vec<Vec<Point>> = drawn.flat_map(|c| c.children("polyline")).map(|l| points(l.attr("points"))).filter(|p| p.len() > 1).collect();
    let (mut wiring, mut connectors) = (Wiring::default(), Vec::new());
    for s in page.children("SL") {
        let (x, y) = origin(s);
        let pins: Vec<(Point, u8)> = graphics::pins(s).into_iter().map(|p| ((x + p.at.0, y + p.at.1), p.direction)).collect();
        pins.iter().for_each(|&(p, direction)| wiring.pin(p, direction));
        if graphics::kind(s).0 == 10 && number(s.attr("hid"), 0.0) as i64 == 0 {
            connectors.push(((x, y), pins));
        }
    }
    wiring.finish();
    let inside = |a: Point, b: Point| connectors.iter().any(|(_, pins)| [a, b].iter().all(|q| pins.iter().any(|p| p.0 == *q)));
    out.extend(wiring.edges().into_iter().filter(|&(a, b)| !inside(a, b)).map(|(a, b)| vec![a, b]));
    for ((x, y), pins) in &connectors {
        // The corner lies where the directions of its points meet.
        let x = pins.iter().find(|p| matches!(p.1, 1 | 4)).map_or(*x, |p| p.0 .0);
        let y = pins.iter().find(|p| matches!(p.1, 2 | 8)).map_or(*y, |p| p.0 .1);
        out.extend(pins.iter().map(|p| right_angled(&[p.0, (x, y)])).filter(|l| l.len() > 1));
    }
    out
}
