//! Pages with the data of a device each, for the PDF export (roadmap F21.8): its properties, its parts and every place
//! it is drawn at, each a link there. Drawn through [`Draw`], A4 upright; a long list goes on on a further page.

use super::*;
use crate::index::Loc;
use crate::properties::{self, Object, Origin};
use std::collections::HashMap;

/// Width and height of a page, mm.
pub const SHEET: (f32, f32) = (210.0, 297.0);
const MARGIN: f32 = 15.0;
const TITLE: f32 = 5.0;
const HEAD: f32 = 3.2;
const TEXT: f32 = 2.6;
/// Distance of the lines, mm.
const ROW: f32 = 4.3;
/// Height of a heading with the space before it, mm.
const HEADING: f32 = 9.0;
/// Where the values begin, mm from the names.
const VALUES: f32 = 62.0;
const THIN: f32 = 0.18;

/// The data of a part a page shows. No prices and suppliers: the document goes to others.
const PART_KEYS: [&str; 13] = [
    "part.type_number", "part.order_number", "part.manufacturer", "part.description", "part.voltage", "part.current", "part.power",
    "part.tech_data", "part.width", "part.height", "part.depth", "part.weight", "part.certificates",
];

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Heading(String),
    Row {
        name: String,
        value: String,
        /// The page and the point the row leads to.
        target: Option<(usize, P)>,
    },
}

impl Line {
    fn height(&self) -> f32 {
        if matches!(self, Line::Heading(_)) { HEADING } else { ROW }
    }
}

/// A page of a device.
#[derive(Clone, Debug, PartialEq)]
pub struct DevicePage {
    pub tag: String,
    /// Its place among the pages of the device, from 0.
    pub nth: usize,
    lines: Vec<Line>,
}

impl DevicePage {
    pub fn title(&self) -> String {
        if self.nth == 0 { self.tag.clone() } else { format!("{} ({})", self.tag, self.nth + 1) }
    }
}

/// A row with its value on as many lines as it needs, the name on the first.
fn row(out: &mut Vec<Line>, name: &str, value: &str, target: Option<(usize, P)>) {
    let width = SHEET.0 - 2.0 * MARGIN - VALUES;
    for (i, value) in crate::text::wrap(value, TEXT, width).into_iter().enumerate() {
        out.push(Line::Row { name: if i == 0 { name.to_string() } else { String::new() }, value, target });
    }
}

/// The properties of an object with a value; a number 0 says nothing about it.
fn property_rows(prj: &Project, obj: &Object, keys: impl Iterator<Item = String>, out: &mut Vec<Line>) {
    for key in keys {
        let Some(d) = properties::def(prj, &key) else { continue };
        let value = properties::display(prj, obj, &key);
        if !value.trim().is_empty() && properties::get(prj, obj, &key) != "0" {
            row(out, &d.title_of(&key), &value, None);
        }
    }
}

/// The places of a device by what stands there.
fn places(e: &crate::index::DeviceEntry) -> [(&'static str, &[Loc]); 5] {
    [
        (tr("Main function"), &e.mains),
        (tr("Auxiliary function"), &e.auxs),
        (tr("Terminals and connection points"), &e.others),
        (tr("Overview"), &e.overviews),
        (tr("Device box"), &e.boxes),
    ]
}

fn lines_of(prj: &Project, tag: &str, e: &crate::index::DeviceEntry, on: &HashSet<usize>) -> Vec<Line> {
    let mut out = vec![Line::Heading(tr("Properties").into())];
    let device = Object::Device(tag.to_string());
    // What follows from the parts and the places stands in their lists; the price is no matter of the document.
    let own = |key: &str, d: &crate::model::properties::PropDef| key.starts_with("device.") && (d.settable() || key == "device.definition") && !matches!(properties::origin(prj, &device, key), Origin::Part | Origin::Default);
    property_rows(prj, &device, properties::keys_of(prj, &device, true, true).into_iter().filter(|(k, d)| own(k, d)).map(|(k, _)| k), &mut out);
    if out.len() == 1 {
        out.clear();
    }
    for r in prj.devices.get(tag).iter().flat_map(|d| &d.parts) {
        out.push(Line::Heading(tr_fmt!("Part {}", r.number)));
        let part = crate::parts::find_part(prj, None, &r.number);
        for key in PART_KEYS {
            let value = part.as_deref().map(|p| properties::part_field(p, key)).unwrap_or_default();
            if let Some(d) = properties::def(prj, key).filter(|_| !value.trim().is_empty()) {
                row(&mut out, &d.title_of(key), &d.format(&value), None);
            }
        }
    }
    out.push(Line::Heading(tr("Placements").into()));
    for (role, locs) in places(e) {
        for (i, l) in locs.iter().enumerate() {
            let page = &prj.pages[l.page];
            // What tells it from the others there: the number of a terminal, the address of a channel, the connection points.
            let own = |key| properties::get(prj, &Object::Function(l.sym_id), key);
            let value = [l.reference(prj), own("function.label"), own("function.pins"), page.description.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("   ");
            row(&mut out, if i == 0 { role } else { "" }, &value, on.contains(&l.page).then_some((l.page, l.pos)));
        }
    }
    out
}

/// The devices drawn on the pages `sel` whose tag matches `filter` ([`crate::report_blocks::matches`]; empty: all), in the order of their tags.
pub fn devices<'a>(an: &'a Analysis, sel: &'a [usize], filter: &'a str) -> impl Iterator<Item = &'a String> {
    let on: HashSet<usize> = sel.iter().copied().collect();
    let drawn = move |e: &crate::index::DeviceEntry| places(e).iter().any(|(_, locs)| locs.iter().any(|l| on.contains(&l.page)));
    an.index.sorted_tags().into_iter().filter(move |tag| !tag.is_empty() && crate::report_blocks::matches(filter, tag) && drawn(&an.index.devices[*tag]))
}

/// The pages of the [`devices`] of `sel` and `filter`.
pub fn pages(prj: &Project, an: &Analysis, sel: &[usize], filter: &str) -> Vec<DevicePage> {
    // Every place names its column.
    crate::frame::with_column_offsets(prj, || pages_of(prj, an, sel, filter))
}

fn pages_of(prj: &Project, an: &Analysis, sel: &[usize], filter: &str) -> Vec<DevicePage> {
    let on: HashSet<usize> = sel.iter().copied().collect();
    let mut out = Vec::new();
    // Every device and function is asked for its properties.
    let _kept = properties::keep_device_symbols(prj);
    let room = SHEET.1 - 2.0 * MARGIN - TITLE * 1.4 - 3.0;
    for tag in devices(an, sel, filter) {
        let e = &an.index.devices[tag];
        let (mut nth, mut used, mut page) = (0, 0.0, Vec::new());
        let mut lines = lines_of(prj, tag, e, &on).into_iter().peekable();
        while let Some(line) = lines.next() {
            // A heading stays with its first row.
            let after = if matches!(line, Line::Heading(_)) { lines.peek().map_or(0.0, Line::height) } else { 0.0 };
            if used + line.height() + after > room && !page.is_empty() {
                out.push(DevicePage { tag: tag.clone(), nth, lines: std::mem::take(&mut page) });
                (nth, used) = (nth + 1, 0.0);
            }
            used += line.height();
            page.push(line);
        }
        out.push(DevicePage { tag: tag.clone(), nth, lines: page });
    }
    out
}

/// Draws a page with its corner at the origin.
pub fn draw(d: &mut dyn Draw, prj: &Project, page: &DevicePage) {
    let (left, right) = (MARGIN, SHEET.0 - MARGIN);
    let mut y = MARGIN;
    d.text(p(left, y), &page.title(), TITLE, Anchor::Left, VAnchor::Top, Ink::Text);
    d.text(p(right, y + TITLE - TEXT), &prj.info.name, TEXT, Anchor::Right, VAnchor::Top, Ink::Text);
    y += TITLE * 1.4;
    d.line(p(left, y), p(right, y), THIN * 2.0, Ink::Line, false);
    y += 3.0;
    for line in &page.lines {
        match line {
            Line::Heading(text) => {
                let at = y + HEADING - 1.4 - HEAD * 1.35;
                d.text(p(left, at), text, HEAD, Anchor::Left, VAnchor::Top, Ink::Text);
                d.line(p(left, at + HEAD * 1.35), p(right, at + HEAD * 1.35), THIN, Ink::Line, false);
            }
            Line::Row { name, value, target } => {
                d.text(p(left, y), name, TEXT, Anchor::Left, VAnchor::Top, Ink::Text);
                d.text(p(left + VALUES, y), value, TEXT, Anchor::Left, VAnchor::Top, if target.is_some() { Ink::CrossRef } else { Ink::Text });
                if let Some((page, at)) = target {
                    d.link_at(p(left + VALUES, y - 0.6), p(right, y + ROW - 0.6), *page, *at);
                }
            }
        }
        y += line.height();
    }
}

/// Where a click on a symbol leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// The page of a device, by its place among the [`pages`].
    Device(usize),
    /// A point of a page of the project.
    Place(usize, P),
}

/// The areas of the symbols that lead to another place of their device, by the page they are on; a large symbol comes
/// before those on it. Without `chain` the main functions lead to the page of their device in `pages`, of a device
/// without one all it is drawn with. With it every symbol of a device on the pages `sel` has up to three: the left third
/// leads to the next symbol of the device, the right one to the one before (in the order of the list of placements, the
/// ends joined), the middle to the page of the device or, from what is no main function, to the main function.
pub fn links(prj: &Project, an: &Analysis, sel: &[usize], pages: &[DevicePage], chain: bool) -> HashMap<usize, Vec<(R, Target)>> {
    let own: HashMap<&str, usize> = pages.iter().enumerate().filter(|(_, page)| page.nth == 0).map(|(k, page)| (page.tag.as_str(), k)).collect();
    if own.is_empty() && !chain {
        return HashMap::new();
    }
    // Once for all pages of the project: asked page by page, each would go through all devices.
    let on: std::collections::HashSet<usize> = sel.iter().copied().collect();
    let symbols = prj.symbol_table();
    let mut areas: HashMap<(usize, u64), R> = HashMap::new();
    for &pi in &on {
        areas.extend(prj.pages[pi].symbols.iter().filter_map(|s| symbols.get(&s.sym).map(|def| ((pi, s.id), s.bounds(&def)))));
    }
    let mut out: HashMap<usize, Vec<(R, Target)>> = HashMap::new();
    for (tag, e) in an.index.devices.iter().filter(|(tag, _)| !tag.is_empty()) {
        let page = own.get(tag.as_str()).map(|k| Target::Device(*k));
        if page.is_none() && !chain {
            continue;
        }
        // Only what has an area: a chain that led to something else would end there.
        let mut seen = std::collections::HashSet::new();
        let drawn: Vec<(&Loc, R, bool)> = places(e)
            .iter()
            .enumerate()
            .flat_map(|(role, (_, locs))| locs.iter().map(move |l| (l, role == 0)))
            .filter_map(|(l, main)| Some((l, *areas.get(&(l.page, l.sym_id))?, main)))
            .filter(|(l, ..)| seen.insert((l.page, l.sym_id)))
            .collect();
        let home = drawn.first().filter(|(.., main)| *main).map(|(l, ..)| Target::Place(l.page, l.pos));
        for (i, (l, r, main)) in drawn.iter().enumerate() {
            let middle = match (main, chain) {
                (true, _) => page,
                (false, true) => home.or(page),
                (false, false) => page.filter(|_| e.mains.is_empty()),
            };
            let at = out.entry(l.page).or_default();
            if !chain || drawn.len() == 1 {
                at.extend(middle.map(|to| (*r, to)));
                continue;
            }
            let place = |i: usize| Target::Place(drawn[i].0.page, drawn[i].0.pos);
            let third = r.width() / 3.0;
            let part = |k: f32| R { min: p(r.min.x + k * third, r.min.y), max: p(r.min.x + (k + 1.0) * third, r.max.y) };
            at.push((part(0.0), place((i + 1) % drawn.len())));
            at.extend(middle.map(|to| (part(1.0), to)));
            at.push((part(2.0), place((i + drawn.len() - 1) % drawn.len())));
        }
    }
    // The order of a file does not follow that of a hash map.
    for list in out.values_mut() {
        let size = |r: &R| r.width() * r.height();
        list.sort_by(|(a, _), (b, _)| size(b).total_cmp(&size(a)).then(a.min.y.total_cmp(&b.min.y)).then(a.min.x.total_cmp(&b.min.x)));
    }
    out
}

#[cfg(test)]
mod tests;
