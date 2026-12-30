//! Title block templates as title blocks of the project: a grid of cells with texts and logos.

use crate::file::{font_size, number, translated, Attributes};
use base64::Engine;
use openecraft_core::frame::{TITLE_H, TITLE_W};
use openecraft_core::xml::{parse, Element as Node};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Between the edge of a cell and its text, in units of the source.
const MARGIN: f64 = 2.0;
/// The height of a line to that of its letters.
const LINE: f64 = 1.15;

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn at(x: f64, y: f64) -> Value {
    json!({ "x": r2(x), "y": r2(y) })
}

/// `111;74;r100%;t10%`: a length, a share of what is left or a share of all.
fn lengths(text: &str, all: f64) -> Vec<f64> {
    let parts: Vec<&str> = text.split(';').map(str::trim).filter(|t| !t.is_empty()).collect();
    let share = |t: &str| number(t.trim_end_matches('%')).unwrap_or(0.0) / 100.0;
    let known = |t: &&str| match t.strip_prefix('t') {
        Some(part) => all * share(part),
        None => number(t).unwrap_or(0.0),
    };
    let left = (all - parts.iter().filter(|t| !t.starts_with('r')).map(known).sum::<f64>()).max(0.0);
    parts.iter().map(|t| t.strip_prefix('r').map_or_else(|| known(t), |part| left * share(part))).collect()
}

/// The size of a PNG or JPEG image.
pub(crate) fn pixels(data: &[u8]) -> Option<(u32, u32)> {
    let be = |at: usize, n: usize| Some(data.get(at..at + n)?.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)));
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be(16, 4)?, be(20, 4)?)).filter(|s| s.0 > 0 && s.1 > 0);
    }
    if !data.starts_with(b"\xff\xd8") {
        return None;
    }
    let mut i = 2;
    while data.get(i) == Some(&0xff) {
        let kind = *data.get(i + 1)?;
        if (0xc0..=0xcf).contains(&kind) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
            return Some((be(i + 7, 2)?, be(i + 5, 2)?)).filter(|s| s.0 > 0 && s.1 > 0);
        }
        i += 2 + be(i + 2, 2)? as usize;
    }
    None
}

pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let text: String = text.split_whitespace().collect();
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

/// The variables of the source as those of the project.
fn variables(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let (name, after) = if let Some((name, after)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            (name, after)
        } else if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            rest.split_at(rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))).unwrap_or(rest.len()))
        } else {
            out.push('%');
            continue;
        };
        rest = after;
        out.push_str(&match name {
            "title" => "{page.description}".into(),
            "folio" => "{page.name}".into(),
            "plant" => "{page.function}".into(),
            "locmach" => "{page.location}".into(),
            "author" => "{prop:page.created_by}".into(),
            "date" => "{prop:page.created}".into(),
            "previous-folio-num" => "{page.previous}".into(),
            "next-folio-num" => "{page.next}".into(),
            "folio-id" => "{sheet}".into(),
            "folio-total" => "{sheets}".into(),
            "projecttitle" | "projectname" => "{project}".into(),
            name => format!("{{prop:import.{name}}}"),
        });
    }
    out + rest
}

pub(crate) struct TitleBlock {
    pub name: String,
    /// On a sheet 400 mm wide.
    pub height: f64,
    pub items: Vec<Value>,
    /// Logos that were not taken over.
    pub lost: usize,
}

/// The title block of a template on a sheet of `width` units; `None` without a grid.
pub(crate) fn read(template: &Node, width: f64) -> Option<TitleBlock> {
    let grid = template.child("grid")?;
    let (title_width, title_height) = (f64::from(TITLE_W), f64::from(TITLE_H));
    let (columns, rows) = (lengths(grid.text("cols"), width), lengths(grid.text("rows"), width));
    let mut scale = title_width / width.max(1.0);
    let height = rows.iter().sum::<f64>() * scale;
    if height > title_height {
        scale *= title_height / height;
    }
    let edges = |sizes: &[f64]| sizes.iter().fold(vec![0.0], |mut out, s| {
        out.push(out[out.len() - 1] + s * scale);
        out
    });
    let (xs, ys) = (edges(&columns), edges(&rows));
    let logos: HashMap<&str, &Node> = template.children("logos").flat_map(|l| l.children("logo")).map(|l| (l.text("name"), l)).collect();
    let cells: Vec<(&Node, [usize; 4])> = grid.children.iter().filter(|c| c.attr("row").is_some() && c.attr("col").is_some())
        .map(|c| (c, ["row", "col", "rowspan", "colspan"].map(|k| c.number(k).clamp(0.0, 1000.0) as usize))).collect();
    let mut covered = HashSet::new();
    for (_, [r, c, more_rows, more_columns]) in &cells {
        covered.extend((*r..=r + more_rows).flat_map(|i| (*c..=c + more_columns).map(move |j| (i, j))).filter(|q| q != &(*r, *c)));
    }
    let mut out = TitleBlock { name: template.text("name").to_owned(), height: r2(height.min(title_height)), items: Vec::new(), lost: 0 };
    for (cell, [r, c, more_rows, more_columns]) in cells {
        if covered.contains(&(r, c)) || r >= rows.len() || c >= columns.len() {
            continue;
        }
        let area = [xs[c], ys[r], xs[(c + more_columns + 1).min(columns.len())], ys[(r + more_rows + 1).min(rows.len())]];
        out.items.push(json!({ "type": "Rect", "a": at(area[0], area[1]), "b": at(area[2], area[3]), "width": 0.18, "fill": false }));
        match cell.name.as_str() {
            "field" => field(&mut out.items, cell, area, scale),
            "logo" => {
                let name = cell.attr("resource").filter(|n| !n.is_empty()).unwrap_or(cell.text("name"));
                let drawn = logos.get(name).and_then(|l| logo(l, area));
                out.lost += usize::from(drawn.is_none());
                out.items.extend(drawn.unwrap_or_default());
            }
            _ => {}
        }
    }
    Some(out)
}

fn field(items: &mut Vec<Value>, cell: &Node, [x0, y0, x1, y1]: [f64; 4], scale: f64) {
    let text = |name: &str| cell.child(name).map_or("", |n| translated(&n.children("translation").collect::<Vec<_>>()).unwrap_or(&n.text));
    let size = |font: &str, default: f64| font_size(cell.text(font)).or(cell.attr("fontsize").and_then(number).filter(|s| *s > 0.0)).unwrap_or(default) * scale;
    let mut lines = Vec::new();
    if cell.text("displaylabel") == "true" && !text("label").trim().is_empty() {
        lines.push((text("label").trim().to_owned(), size("label-font", 5.6), true));
    }
    lines.extend(variables(text("value")).lines().filter(|l| !l.trim().is_empty()).map(|l| (l.trim().to_owned(), size("value-font", 9.0), false)));
    let margin = MARGIN * scale;
    let (anchor, x) = match cell.text("align") {
        "center" => ("Center", (x0 + x1) / 2.0),
        "right" => ("Right", x1 - margin),
        _ => ("Left", x0 + margin),
    };
    let all: f64 = lines.iter().map(|l| l.1 * LINE).sum();
    let mut y = match cell.text("valign") {
        "top" => y0 + margin,
        "bottom" => y1 - margin - all,
        _ => (y0 + y1 - all) / 2.0,
    };
    for (text, size, label) in lines {
        y += size * LINE;
        let mut item = json!({ "type": "Text", "pos": at(x, y - size * (LINE - 1.0)), "text": text, "size": r2(size), "anchor": anchor, "label": label });
        if cell.text("hadjust") == "true" {
            item["max_width"] = r2((x1 - x0 - 2.0 * margin).max(1.0)).into();
        }
        items.push(item);
    }
}

fn picture(name: &str, data: &[u8], a: Value, b: Value) -> Option<Value> {
    let (width, height) = pixels(data)?;
    let data = base64::engine::general_purpose::STANDARD.encode(data);
    Some(json!({ "type": "Image", "a": a, "b": b, "picture": { "file": { "name": name, "data": data }, "px": [width, height] } }))
}

/// The items of a logo; `None` for one that cannot be drawn.
fn logo(logo: &Node, area: [f64; 4]) -> Option<Vec<Value>> {
    let name = logo.attr("name").filter(|n| !n.is_empty()).unwrap_or("logo");
    let [x0, y0, x1, y1] = area;
    if logo.text("type").eq_ignore_ascii_case("svg") {
        let svg = match logo.children.iter().find(|c| c.name == "svg") {
            Some(svg) => svg.clone(),
            None => parse(&String::from_utf8_lossy(&decode(&logo.text)?)).ok()?,
        };
        return drawing(&svg, name, area).filter(|items| !items.is_empty());
    }
    Some(vec![picture(name, &decode(&logo.text)?, at(x0, y0), at(x1, y1))?])
}

/// The pictures and texts of an SVG drawing, fitted into the cell; `None` where it draws more than that.
fn drawing(svg: &Node, name: &str, [x0, y0, x1, y1]: [f64; 4]) -> Option<Vec<Value>> {
    let view: Vec<f64> = svg.text("viewBox").split([' ', ',']).filter_map(number).collect();
    let (left, top, width, height) = match view[..] {
        [x, y, w, h] => (x, y, w, h),
        _ => (0.0, 0.0, svg.number_or("width", 1.0), svg.number_or("height", 1.0)),
    };
    let scale = ((x1 - x0) / width.max(1e-6)).min((y1 - y0) / height.max(1e-6));
    let corner = (x0 + (x1 - x0 - width * scale) / 2.0, y0 + (y1 - y0 - height * scale) / 2.0);
    let place = |x: f64, y: f64| at(corner.0 + (x - left) * scale, corner.1 + (y - top) * scale);
    let mut out = Vec::new();
    let mut open: Vec<&Node> = svg.children.iter().rev().collect();
    while let Some(node) = open.pop() {
        match node.name.as_str() {
            "g" => open.extend(node.children.iter().rev()),
            "image" => {
                let (_, data) = node.text("href").trim().split_once(";base64,")?;
                let ((x, y), w, h) = (node.at(), node.number("width"), node.number("height"));
                out.push(picture(name, &decode(data)?, place(x, y), place(x + w, y + h))?);
            }
            "text" => {
                let text = node.text.clone() + &node.children.iter().map(|c| c.text.as_str()).collect::<String>();
                if !text.trim().is_empty() {
                    let anchor = match node.text("text-anchor") {
                        "end" => "Right",
                        "middle" => "Center",
                        _ => "Left",
                    };
                    let (x, y) = node.at();
                    let bold = matches!(node.text("font-weight"), "bold" | "700" | "800" | "900");
                    out.push(json!({ "type": "Text", "pos": place(x, y), "text": text.trim(), "size": r2(node.number_or("font-size", 4.0) * scale), "anchor": anchor, "bold": bold }));
                }
            }
            "defs" | "title" | "desc" | "metadata" | "style" => {}
            _ => return None,
        }
    }
    Some(out)
}

/// The settings for cross references: the text the program writes for a coil and where it lists its contacts.
pub(crate) fn references(settings: &[&Node]) -> Option<Value> {
    let coil = settings.iter().find(|s| s.text("type") == "coil").or(settings.first())?;
    let mut out: BTreeMap<&str, Value> = BTreeMap::new();
    format(coil.text("master_label"), &mut out);
    match coil.text("displayhas") {
        "contacts" => out.insert("contact_image_form", "mirror".into()),
        "cross" => out.insert("contact_image_form", "cross".into()),
        _ => None,
    };
    if coil.text("snapto") == "bottom" {
        out.insert("contact_image_place", "page_bottom".into());
    }
    (!out.is_empty()).then(|| json!(out))
}

/// `/%F.%c`, `=%M/%F/%c` or `/%F.%c.%l`: folio, column, line, plant and location.
fn format(text: &str, out: &mut BTreeMap<&str, Value>) {
    let mut variables: Vec<(usize, usize, &str)> = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find('%').map(|i| from + i) {
        let name = &text[i + 1..];
        let len = if name.starts_with("LM") || name.starts_with("=M") { 2 } else { name.chars().next().map_or(0, char::len_utf8) };
        variables.push((i, i + 1 + len, &name[..len]));
        from = i + 1 + len;
    }
    if variables.iter().any(|v| !matches!(v.2, "LM" | "M" | "=M" | "F" | "f" | "l" | "c")) {
        return;
    }
    let Some(folio) = variables.iter().position(|v| matches!(v.2, "F" | "f")) else { return };
    let before = if folio > 0 { variables[folio - 1].1 } else { 0 };
    out.insert("prefix", text[before..variables[folio].0].into());
    if let Some(column) = variables.get(folio + 1).filter(|v| v.2 == "c") {
        let separator = &text[variables[folio].1..column.0];
        out.insert("separator", separator.into());
        if let Some(line) = variables.get(folio + 2).filter(|v| v.2 == "l") {
            out.insert("row", true.into());
            let between = &text[column.1..line.0];
            if between != separator {
                out.insert("row_separator", between.into());
            }
        }
    }
    let has = |names: &[&str]| variables.iter().any(|v| names.contains(&v.2));
    out.insert("structure", if has(&["M", "LM"]) { "Always" } else if has(&["=M"]) { "Different" } else { "Never" }.into());
}
