//! DXF packages of the EPLAN Data Portal: a ZIP archive with the commercial data of the parts (`commercialdata.csv`, a line
//! for each part) and their macros as drawings, `dxf/<macro>/<representation>/<macro>_<variant><representation>.dxf`
//! (`…_A6.dxf`: variant A, panel layout). A multi-line drawing becomes a symbol with its connection points and the function
//! template of the part, the others become symbols without, the panel layout becomes the front view.

use crate::archive::{file_name, Edz, EdzFile};
use crate::drawing::{around, size, Area, Drawing, Pin};
use openecraft_core::dxf_geometry::{symbol_prim, Geo, Look};
use openecraft_core::geom::{p, P};
use openecraft_core::symbols::{Func, Prim};
use openecraft_core::symlib::{UserPin, UserSymbol};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::portal::AttachmentKind;
use openecraft_parts::{FnKind, FunctionTemplate, LinkKind, Part, PartLink, MAX_LINK_LEN};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

const DATA: &str = "commercialdata.csv";
/// Kinds of representation of EPLAN macros.
const MULTI_LINE: u32 = 1;
const SINGLE_LINE: u32 = 2;
const PANEL: u32 = 6;
const OVERVIEW: u32 = 4;
/// The grid of EPLAN macros, mm.
const GRID: f32 = 4.0;

/// The archive with these files is a DXF package.
pub(crate) fn is_package<'a>(mut names: impl Iterator<Item = &'a str> + Clone) -> bool {
    names.clone().any(|n| file_name(n).eq_ignore_ascii_case(DATA)) && names.any(|n| macro_of(n).is_some())
}

/// The macro a drawing of the package belongs to.
fn macro_of(path: &str) -> Option<&str> {
    let mut folders = path.split('/').filter(|f| !f.is_empty());
    folders.find(|f| f.eq_ignore_ascii_case("dxf"))?;
    folders.next().filter(|_| path.to_lowercase().ends_with(".dxf"))
}

/// The variant and the kind of representation in the name of a drawing (`…_A6.dxf`).
fn representation(path: &str) -> Option<(char, u32)> {
    let name = file_name(path);
    let (_, end) = name.get(..name.len().checked_sub(4)?)?.rsplit_once('_')?;
    let variant = end.chars().next().filter(char::is_ascii_alphabetic)?.to_ascii_uppercase();
    Some((variant, end[1..].parse().ok()?))
}

/// The lines of a file with fields between commas, those with a comma or a line break in quotes.
fn records(text: &str) -> Vec<Vec<String>> {
    let (mut out, mut line, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => line.push(std::mem::take(&mut field)),
            '\r' | '\n' if !quoted => {
                line.push(std::mem::take(&mut field));
                out.push(std::mem::take(&mut line));
            }
            c => field.push(c),
        }
    }
    line.push(field);
    out.push(line);
    out.retain(|l| l.iter().any(|f| !f.trim().is_empty()) && !l[0].starts_with('#'));
    out
}

/// A line of the commercial data: its fields by the names in the first line.
struct Row(Vec<(String, String)>);

impl Row {
    fn get(&self, name: &str) -> &str {
        self.0.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v)
    }

    fn number(&self) -> String {
        match self.get("Part number") {
            "" => format!("{}.{}", self.get("Manufacturer (abbreviation)"), self.get("Order number")).trim_matches('.').to_string(),
            number => number.to_string(),
        }
    }

    fn part(&self) -> Part {
        const TAKEN: [&str; 11] = ["Part number", "Manufacturer (abbreviation)", "Manufacturer (full name)", "Type number", "Order number", "Product group", "Description 1", "Description 2", "Description 3", "Long description", "Link to graphic file"];
        const DOCUMENT: &str = "Link to external document";
        let texts: Vec<&str> = ["Description 1", "Description 2", "Description 3", "Long description"].iter().map(|k| self.get(k)).filter(|t| !t.is_empty()).collect();
        let description = texts.first().copied().unwrap_or_default().to_string();
        // The long description often repeats another one.
        let mut note: Vec<&str> = Vec::new();
        for t in &texts {
            if *t != description && !note.contains(t) {
                note.push(t);
            }
        }
        let mut links = Vec::new();
        for (k, url) in &self.0 {
            let kind = match k.strip_prefix(DOCUMENT) {
                Some(n) if n.trim() == "1" => LinkKind::ProductPage,
                Some(_) => LinkKind::Other,
                None if k == "Link to graphic file" => LinkKind::Other,
                None => continue,
            };
            if is_address(url) && url.len() <= MAX_LINK_LEN {
                links.push(PartLink { kind, url: url.clone(), ..PartLink::default() });
            }
        }
        let short = self.get("Manufacturer (abbreviation)");
        let tech: Vec<String> = self.0.iter().filter(|(k, v)| !v.is_empty() && !TAKEN.contains(&k.as_str()) && !k.starts_with(DOCUMENT)).map(|(k, v)| tech_line(k, v)).collect();
        Part {
            number: self.number(),
            type_number: self.get("Type number").to_string(),
            order_number: self.get("Order number").to_string(),
            manufacturer: if short.is_empty() { self.get("Manufacturer (full name)") } else { short }.to_string(),
            description,
            note: note.join("\n"),
            group: self.get("Product group").to_string(),
            tech_data: tech.join("\n"),
            links,
            ..Part::default()
        }
    }
}

/// An address on the web.
pub(crate) fn is_address(url: &str) -> bool {
    let url = url.trim_start().to_ascii_lowercase();
    url.starts_with("http://") || url.starts_with("https://")
}

/// A line of the technical data: the name without what would end it too early.
pub(crate) fn tech_line(name: &str, value: &str) -> String {
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}: {}", words(name).trim_end_matches([' ', ':']).replace(':', " -"), words(value))
}

/// The part a macro belongs to: the one of its order or type number, else the one whose order number is in its name, else
/// the first; false: only guessed.
fn row_of(rows: &[Row], name: &str) -> (usize, bool) {
    let plain = |s: &str| s.replace(' ', "").to_uppercase();
    let name = plain(name);
    let same = |r: &Row| ["Order number", "Type number"].iter().any(|k| plain(r.get(k)) == name);
    let part_of = |r: &Row| Some(plain(r.get("Order number"))).is_some_and(|o| !o.is_empty() && name.contains(&o));
    match rows.iter().position(same).or_else(|| rows.iter().position(part_of)) {
        Some(at) => (at, true),
        None => (0, rows.len() == 1),
    }
}

/// The kind of the function of a connection point by its description (`DI1`, `AO 2`).
fn kind_of(text: &str) -> FnKind {
    let text = text.trim().to_uppercase();
    let numbered = |prefix: &str| {
        let rest = text.strip_prefix(prefix)?;
        rest.strip_prefix(' ').unwrap_or(rest).starts_with(|c: char| c.is_ascii_digit()).then_some(())
    };
    let any = |list: &[&str]| list.iter().any(|p| numbered(p).is_some());
    if any(&["AI"]) {
        FnKind::PlcAnalogInput
    } else if any(&["AO", "AQ"]) {
        FnKind::PlcAnalogOutput
    } else if any(&["DI", "I"]) {
        FnKind::PlcInput
    } else if any(&["DO", "DQ", "Q"]) {
        FnKind::PlcOutput
    } else {
        FnKind::Generic
    }
}

/// A piece of a drawing that becomes a symbol of its own.
struct Piece {
    geo: Vec<Geo>,
    pins: Vec<Pin>,
    area: Area,
}

fn frame((a, b): Area) -> Geo {
    Geo::Styled(Box::new(Geo::Poly(vec![a, p(b.x, a.y), b, p(a.x, b.y)], true, false)), Look::default())
}

/// The black boxes of a multi-line drawing, each with the connection points, graphics and texts in it. A box ends 8 mm
/// below its lowest connection point: below stand only the fields of the project. The whole drawing when a connection point
/// lies in no box or no box has one.
fn pieces(d: &Drawing) -> Vec<Piece> {
    const BELOW: f32 = 8.0;
    let inside = |(a, b): Area, q: P| q.x >= a.x - 0.5 && q.x <= b.x + 0.5 && q.y >= a.y - 0.5 && q.y <= b.y + 0.5;
    let area = |b: Area| size(b).0 * size(b).1;
    let mut boxes = d.boxes.clone();
    boxes.sort_by(|a, b| (a.0.x, a.0.y, a.1.x, a.1.y).partial_cmp(&(b.0.x, b.0.y, b.1.x, b.1.y)).unwrap_or(std::cmp::Ordering::Equal));
    // Every connection point belongs to the smallest box around it.
    let of: Vec<Option<usize>> = d.pins.iter().map(|q| (0..boxes.len()).filter(|&k| inside(boxes[k], q.at)).min_by(|a, b| area(boxes[*a]).total_cmp(&area(boxes[*b])))).collect();
    if of.is_empty() || of.contains(&None) {
        let geo: Vec<Geo> = d.geo.iter().cloned().chain(boxes.iter().map(|b| frame(*b))).collect();
        let area = around(d.bounds().into_iter().chain(boxes).flat_map(|(a, b)| [a, b])).unwrap_or_default();
        return vec![Piece { geo, pins: d.pins.clone(), area }];
    }
    let mut out = Vec::new();
    for (k, b) in boxes.iter().enumerate() {
        let pins: Vec<Pin> = d.pins.iter().zip(&of).filter(|(_, o)| **o == Some(k)).map(|(q, _)| q.clone()).collect();
        let Some(lowest) = pins.iter().map(|q| q.at.y).reduce(f32::min) else { continue };
        let area = (p(b.0.x, b.0.y.max(lowest - BELOW)), b.1);
        let mut geo = d.clip(|q| inside(area, q));
        geo.push(frame(area));
        out.push(Piece { geo, pins, area });
    }
    out
}

/// The name of a kind of representation.
fn title(kind: u32) -> String {
    match kind {
        MULTI_LINE => tr("Multi-line").into(),
        SINGLE_LINE => tr("Single-line").into(),
        OVERVIEW => tr("Overview").into(),
        PANEL => tr("Panel layout").into(),
        _ => tr_fmt!("Representation {}", kind),
    }
}

struct Named<'a> {
    of: &'a Row,
    drawn: &'a str,
    variant: char,
    kind: u32,
    /// Number of the piece, 0 for the only one.
    piece: usize,
}

/// A piece as a representation of the part, in the form of those of its EPLAN macros.
fn variant(piece: &Piece, name: &Named, letter: &str, notes: &[String]) -> serde_json::Value {
    // The connection points stay on the grid of the macros.
    let origin = p((piece.area.0.x / GRID).round() * GRID, (piece.area.1.y / GRID).round() * GRID);
    let round = |v: f32| (v * 1000.0).round() / 1000.0;
    let local = |q: P| p(round(q.x - origin.x), round(origin.y - q.y));
    let nth = if name.piece == 0 { String::new() } else { format!(":{}", name.piece) };
    let number = match name.of.get("Type number") {
        "" => name.of.number(),
        number => number.to_string(),
    };
    let prims: Vec<Prim> = piece.geo.iter().map(|g| symbol_prim(g.clone(), local, 1.0)).collect();
    let multi_line = name.kind == MULTI_LINE;
    let symbol = UserSymbol {
        key: format!("user:dxf:{}:{}:{}{nth}", name.drawn.to_lowercase(), name.kind, name.variant),
        name: format!("{number} ({}{})", name.variant, name.kind),
        library: [name.of.get("Manufacturer (full name)"), name.of.get("Manufacturer (abbreviation)")].into_iter().find(|m| !m.is_empty()).unwrap_or("EPLAN Data Portal").to_string(),
        letter: letter.to_string(),
        func: match name.kind {
            MULTI_LINE => Func::Main { mirror: false },
            SINGLE_LINE | OVERVIEW => Func::Overview,
            _ => Func::Graphic,
        },
        show_tag: true,
        show_pin_labels: true,
        prims,
        pins: piece.pins.iter().filter(|_| multi_line).map(|q| UserPin { pos: local(q.at), label: q.name.clone(), ..UserPin::default() }).collect(),
        ..UserSymbol::default()
    };
    let part = if name.piece == 0 { String::new() } else { format!(" ({})", name.piece) };
    json!({
        "function_type": name.kind,
        "variant_id": u32::from(name.variant) - u32::from('A'),
        "description": format!("{} {}{}{part}", title(name.kind), name.variant, name.kind),
        "symbol": symbol,
        "warnings": notes,
    })
}

/// The letters of a device tag (`-K1`: K), A when it has none.
fn letters(tag: &str) -> String {
    let letters: String = tag.trim_start_matches('-').chars().take_while(char::is_ascii_uppercase).collect();
    if letters.is_empty() { "A".into() } else { letters }
}

/// Reads a DXF package.
pub(crate) fn read(files: &[(String, Vec<u8>)]) -> Result<Edz, String> {
    let data = files.iter().find(|(n, _)| file_name(n).eq_ignore_ascii_case(DATA)).map(|(_, d)| crate::decode_text(d)).unwrap_or_default();
    let mut lines = records(&data).into_iter();
    let head: Vec<String> = lines.next().unwrap_or_default().iter().map(|h| h.trim().to_string()).collect();
    let rows: Vec<Row> = lines.map(|l| Row(head.iter().cloned().zip(l.into_iter().map(|f| f.trim().to_string())).collect())).filter(|r| !r.number().is_empty()).collect();
    if rows.is_empty() {
        return Err(tr("The commercial data of the DXF package list no parts").into());
    }
    // A number stands for one part: the first line with it.
    let mut parts: BTreeMap<usize, Part> = BTreeMap::new();
    let first = |at: usize| rows.iter().position(|r| r.number().eq_ignore_ascii_case(&rows[at].number())).unwrap_or(at);
    for (k, row) in rows.iter().enumerate().filter(|(k, _)| first(*k) == *k) {
        parts.insert(k, row.part());
    }
    let mut drawings: Vec<(&str, &str, &[u8])> = files.iter().filter_map(|(n, d)| Some((n.as_str(), macro_of(n)?, d.as_slice()))).collect();
    drawings.sort_by_key(|(n, ..)| *n);
    let (mut out, mut described) = (Vec::new(), HashSet::new());
    for (path, drawn, data) in drawings {
        let (row, sure) = row_of(&rows, drawn);
        let row = first(row);
        let Some(part) = parts.get_mut(&row) else { continue };
        let source = file_name(path);
        let failed = |part: &mut Part, error: String| part.eplan_variants.push(json!({"source": source, "error": error}).into());
        out.push(EdzFile { part: part.number.clone(), name: source.to_string(), kind: AttachmentKind::Drawing, data: data.to_vec() });
        if !sure {
            failed(part, tr("The drawing belongs to no part of the commercial data").into());
            continue;
        }
        let Some((letter, kind)) = representation(path) else {
            failed(part, tr("The name of the drawing does not say its representation").into());
            continue;
        };
        let d = match Drawing::read(data) {
            Ok(d) => d,
            Err(error) => {
                failed(part, error);
                continue;
            }
        };
        if kind == PANEL {
            match d.model().filter(|_| part.model_2d.is_none() || letter == 'A') {
                Some(model) => part.model_2d = Some(model.into()),
                None if part.model_2d.is_none() => failed(part, tr("The panel layout has no lines: it is only a picture").into()),
                None => {}
            }
            continue;
        }
        let mut notes = Vec::new();
        if d.fields > 0 {
            notes.push(tr_fmt!("{} empty fields for the project (address, function text) are left out", d.fields));
        }
        if kind == MULTI_LINE && d.placeholders > 0 {
            notes.push(tr_fmt!("{} connection points have only a placeholder as designation", d.placeholders));
        }
        if !d.skipped.is_empty() {
            notes.push(tr_fmt!("Objects of the drawing that are not read: {}", d.skipped.join(", ")));
        }
        let list = if kind == MULTI_LINE { pieces(&d) } else { pieces(&Drawing { pins: Vec::new(), ..d.clone() }) };
        for (k, piece) in list.iter().enumerate() {
            let name = Named { of: &rows[row], drawn, variant: letter, kind, piece: if list.len() == 1 { 0 } else { k + 1 } };
            part.eplan_variants.push(variant(piece, &name, &letters(&d.device), if k == 0 { &notes } else { &[] }).into());
            // Several variants show the same connection points.
            for pin in piece.pins.iter().filter(|q| kind == MULTI_LINE && !q.name.is_empty()) {
                if described.insert((row, pin.name.clone())) {
                    let mut function = FunctionTemplate::new(kind_of(&pin.text), &pin.name);
                    function.description.clone_from(&pin.text);
                    part.functions.push(function);
                }
            }
        }
    }
    for (k, part) in &mut parts {
        if let Some(model) = &part.model_2d {
            (part.width, part.height) = (model.width, model.height);
        }
        part.source_data = Some(json!({ "source": "EPLAN Data Portal DXF package", "commercial_data": rows[*k].0.iter().filter(|(_, v)| !v.is_empty()).cloned().collect::<BTreeMap<_, _>>() }).into());
    }
    Ok(Edz { parts: parts.into_values().collect(), files: out })
}


#[cfg(test)]
mod tests;
