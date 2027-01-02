//! Devices, terminal strips and parts.

use openecraft_import::sort::natural;
use crate::cables::{in_millimetres, length_of, types_of};
use crate::drawing::{self, Kind, Object};
use crate::pages::{page_name, Pages, DESCRIPTION, LAYOUT};
use crate::tables::{number, text, Tables};
use crate::wiring::{kinds_of_pages, SPACE, TERMINAL};
use openecraft_import::model::{Device, Function, LossKind, Strip};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[cfg(test)]
mod tests;

/// Kinds of pages that are bills of materials, and how the heads of their columns with quantities begin.
const BILLS: [i64; 12] = [3011, 3100, 3101, 3102, 3103, 3110, 3112, 3230, 3502, 3503, 3504, 3505];
const QUANTITY: [&str; 9] = ["ilo", "qty", "quant", "cant", "anzahl", "menge", "aantal", "stk", "pcs"];
/// Widest distance of a quantity from the head of its column.
const COLUMN: f64 = 15.0;
/// A shorter name of a type may be in a bill by chance.
const SHORTEST: usize = 3;

pub fn devices(t: &Tables, p: &mut Pages) {
    let placed: BTreeSet<i64> = p.out.pages.iter().flat_map(|s| &s.placements).filter_map(|q| q.source.get("see.component")?.as_i64()).collect();
    strips(t, p);
    for &c in &placed {
        let tag = t.tag(c);
        if !tag.is_empty() {
            p.out.devices.entry(tag).or_insert_with(|| device(t, c));
        }
    }
    main_functions(p);
    parts(t, p, &placed);
}

fn device(t: &Tables, component: i64) -> Device {
    Device { description: t.component_text(component, DESCRIPTION.into()).to_owned(), ..Default::default() }
}

/// Tag of the strip and name of a terminal, of the devices that are one.
fn terminal(t: &Tables, component: i64) -> Option<(String, String)> {
    let strip = t.tag_by(component, "HigherName");
    (!strip.is_empty()).then(|| (strip, text(&t.components[&component], "LowerName").trim().to_owned()))
}

fn terminals(t: &Tables) -> BTreeSet<i64> {
    t.connections.values().filter(|r| number(r, "ObjectType") == TERMINAL).map(|r| number(r, "CompCounter")).filter(|c| t.components.contains_key(c)).collect()
}

/// The strips with their terminals in the order of the source.
fn strips(t: &Tables, p: &mut Pages) {
    let mut rank: HashMap<(String, String), i64> = HashMap::new();
    let mut count: HashMap<(String, String), usize> = HashMap::new();
    let all = terminals(t);
    for &c in &all {
        let Some(key) = terminal(t, c) else { continue };
        *count.entry(key.clone()).or_default() += 1;
        let order = number(&t.components[&c], "SortOrder");
        if order > 0 {
            rank.entry(key).and_modify(|r| *r = order.min(*r)).or_insert(order);
        }
    }
    let place = |strip: &str, name: &str| {
        let r = rank.get(&(strip.to_owned(), name.to_owned()));
        (r.is_none(), r.copied(), natural(name))
    };
    let mut strips: BTreeMap<String, Strip> = BTreeMap::new();
    for q in p.out.pages.iter().flat_map(|s| &s.placements).filter(|q| !q.tag.is_empty() && p.out.definitions[&q.definition].function == Function::Terminal) {
        let strip = strips.entry(q.tag.clone()).or_default();
        if !q.label.is_empty() && !strip.terminals.contains(&q.label) {
            strip.terminals.push(q.label.clone());
        }
    }
    let mut spare: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (tag, name) in all.iter().filter_map(|&c| terminal(t, c)) {
        if strips.get(&tag).is_some_and(|s| !name.is_empty() && !s.terminals.contains(&name)) {
            spare.entry(tag).or_default().insert(name);
        }
    }
    for (tag, strip) in &mut strips {
        strip.terminals.sort_by_cached_key(|n| place(tag, n));
        strip.ambiguous_names = strip.terminals.iter().filter(|n| count.get(&(tag.clone(), (*n).clone())).is_some_and(|c| *c > 1)).cloned().collect();
        strip.ambiguous_names.sort_by_key(|n| natural(n));
        for name in &strip.ambiguous_names {
            let n = count[&(tag.clone(), name.clone())];
            for _ in 1..n {
                p.find(LossKind::Ambiguous, "several terminals of one name in a strip: listed once", format!("{tag}:{name} ({n})"));
            }
        }
        // Terminals without a symbol: the project knows how many are at the end of a strip, not their names.
        let Some(names) = spare.get(tag) else { continue };
        let mut names: Vec<&String> = names.iter().collect();
        names.sort_by_cached_key(|n| place(tag, n));
        let last = strip.terminals.last().map(|n| place(tag, n));
        for name in &names {
            let at_end = last.as_ref().is_none_or(|l| place(tag, name) > *l);
            strip.spares += u32::from(at_end);
            let what = if at_end { "spare terminal without a symbol: counted at the end of its strip, its name is not kept there" } else { "spare terminal between others of its strip: not in the strip" };
            p.find(if at_end { LossKind::Note } else { LossKind::Missing }, what, format!("{tag}:{name}"));
        }
        if let Value::Object(kept) = p.out.raw.entry("see:spare_terminals".into()).or_insert_with(|| json!({})) {
            kept.insert(tag.clone(), json!(names));
        }
    }
    p.out.strips.extend(strips);
}

/// A device drawn with several symbols of a main function has one: its coil, else the first.
fn main_functions(p: &mut Pages) {
    let mut found: HashMap<String, Vec<(usize, usize, bool)>> = HashMap::new();
    for (i, s) in p.out.pages.iter().enumerate().filter(|(i, _)| p.drawn[*i].kind != LAYOUT) {
        for (j, q) in s.placements.iter().enumerate().filter(|(_, q)| !q.tag.is_empty()) {
            let f = p.out.definitions[&q.definition].function;
            if matches!(f, Function::Main | Function::Coil | Function::BlackBox) {
                found.entry(q.tag.clone()).or_default().push((i, j, f == Function::Coil));
            }
        }
    }
    for of in found.into_values() {
        let main = of.iter().position(|q| q.2).unwrap_or(0);
        for (_, (i, j, _)) in of.into_iter().enumerate().filter(|(n, _)| *n != main) {
            p.out.pages[i].placements[j].auxiliary = true;
        }
    }
}

/// A row of a table that is a piece of a device drawn elsewhere, or of none.
struct Left {
    component: i64,
    tag: String,
    types: Vec<String>,
    why: Why,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    NoTag,
    /// Another row of a device that is drawn.
    Again,
    TableOnly,
    NoSymbol,
    NotInBill,
    BillWithoutTypes,
    NoBill,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Why::NoTag => "device with a type, but without a tag: not in the bill of materials",
            Why::TableOnly | Why::Again => "device with a type in the tables only, without a symbol or connection point: not in the bill of materials",
            Why::NoSymbol => "device with a type and connection points on pages without symbols only: not in the bill of materials",
            Why::NotInBill => "second row of a device with a type the bill of the source does not have at it: not in the bill of materials",
            Why::BillWithoutTypes => "second row of a device with a type: the bill of the source has no tags with types, not in the bill of materials",
            Why::NoBill => "second row of a device with a type: the source has no bill, not in the bill of materials",
        }
    }
}

/// The types with the devices they are at. A type is a type number: the source knows no manufacturer.
fn parts(t: &Tables, p: &mut Pages, placed: &BTreeSet<i64>) {
    let mut properties: HashMap<i64, BTreeMap<String, String>> = HashMap::new();
    for r in &t.type_properties {
        let v = text(r, "TypeProperty");
        if !v.trim().is_empty() {
            properties.entry(number(r, "TypeCounter")).or_default().insert(number(r, "TypePropertyID").to_string(), v);
        }
    }
    for r in &t.types {
        let name = text(r, "Type").trim().to_owned();
        if name.is_empty() {
            continue;
        }
        let of = |names: &HashMap<i64, String>, column: &str| names.get(&number(r, column)).cloned().unwrap_or_default();
        let mut part = json!({ "number": name, "type_number": name, "order_number": name, "manufacturer": "", "supplier": of(&t.suppliers, "Supplier"), "description": text(r, "Description").trim(), "group": of(&t.goods_groups, "GoodsGroup") });
        if let Some(found) = properties.remove(&number(r, "Counter")) {
            part["source_data"] = json!({ "see.type_properties": found });
        }
        match p.out.parts.get(&name) {
            Some(there) if *there != part => p.find(LossKind::Ambiguous, "type twice with different data: the first is taken", name),
            Some(_) => {}
            None => {
                p.out.parts.insert(name, part);
            }
        }
    }
    let (kinds, terminals, millimetres) = (kinds_of_pages(t), terminals(t), in_millimetres(t));
    let mut on: HashMap<i64, HashSet<i64>> = HashMap::new();
    for r in t.connections.values() {
        on.entry(number(r, "CompCounter")).or_default().insert(kinds.get(&number(r, "PageCounter")).copied().unwrap_or(0));
    }
    let drawn: HashSet<String> = placed.iter().map(|&c| t.tag(c)).collect();
    let mut pieces: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut lengths: BTreeMap<String, Vec<(String, String, Option<f64>)>> = BTreeMap::new();
    let mut left: Vec<Left> = Vec::new();
    for (&c, row) in &t.components {
        let types = types_of(t, c);
        if types.is_empty() {
            continue;
        }
        let (tag, pages) = (t.tag(c), on.get(&c));
        // Devices of the layout only and spare terminals have no symbol, but are pieces.
        let in_layout = pages.is_some_and(|k| k.iter().all(|k| *k == LAYOUT || *k == SPACE));
        let spare = terminals.contains(&c) && ["HigherName", "LowerName"].iter().all(|n| !text(row, n).trim().is_empty());
        if tag.is_empty() || !(placed.contains(&c) || in_layout || spare) {
            let why = match pages {
                _ if tag.is_empty() => Why::NoTag,
                None if drawn.contains(&tag) => Why::Again,
                None => Why::TableOnly,
                Some(_) => Why::NoSymbol,
            };
            left.push(Left { component: c, tag, types, why });
            continue;
        }
        let device = p.out.devices.entry(tag.clone()).or_insert_with(|| device(t, c));
        for (i, kind) in types.iter().enumerate().filter(|(i, k)| !types[..*i].contains(k)) {
            if terminals.contains(&c) {
                *pieces.entry((tag.clone(), kind.clone())).or_default() += 1;
            }
            if let Some((raw, metres)) = length_of(t, c, millimetres) {
                lengths.entry(kind.clone()).or_default().push((tag.clone(), raw, metres));
            }
            if !device.parts.iter().any(|(n, _)| n == kind) {
                let n = types[i..].iter().filter(|k| *k == kind).count();
                device.parts.push((kind.clone(), n.into()));
            }
            without_record(&mut p.out.parts, kind);
        }
    }
    // Terminals of one name in a strip are one device: the quantity is that of all of them.
    for ((tag, kind), n) in pieces {
        if let Some(d) = p.out.devices.get_mut(&tag) {
            d.parts.iter_mut().filter(|q| q.0 == kind).for_each(|q| q.1 = n.into());
            d.totals.push(kind);
        }
    }
    if !lengths.is_empty() {
        let of: BTreeMap<String, Value> = lengths.into_iter().map(|(kind, of)| {
            let sum: Option<f64> = of.iter().map(|q| q.2).sum();
            let mut v = json!({ "devices": of.iter().map(|q| json!({ "tag": q.0, "length": q.1 })).collect::<Vec<_>>() });
            if let Some(sum) = sum {
                v["metres"] = json!((sum * 1000.0).round() / 1000.0);
                p.find(LossKind::Note, "part with a length: the bill of materials counts its pieces", format!("{kind}: {}, {sum:.2} m", of.len()));
            } else {
                p.find(LossKind::Note, "part with a length whose unit the source does not say: the bill of materials counts its pieces", format!("{kind}: {}", of.len()));
            }
            (kind, v)
        }).collect();
        p.out.raw.insert("see:part_lengths".into(), json!(of));
    }
    assemblies(t, p);
    let lines = bill_lines(t, p);
    let left = from_bill(p, t, left, &lines);
    let mut kept = Vec::new();
    for l in &left {
        let tag = if l.tag.is_empty() { text(&t.components[&l.component], "Name") } else { l.tag.clone() };
        kept.push(json!({ "component": l.component, "tag": tag, "types": l.types, "description": t.component_text(l.component, DESCRIPTION.into()) }));
        p.find(LossKind::Missing, l.why.text(), format!("{tag} ({})", l.types.join("; ")));
    }
    if !kept.is_empty() {
        p.out.raw.insert("see:devices_without_placement".into(), json!(kept));
    }
    in_bill_only(t, p, &lines);
}

fn without_record(parts: &mut BTreeMap<String, Value>, kind: &str) {
    parts.entry(kind.to_owned()).or_insert_with(|| json!({ "number": kind, "type_number": kind, "order_number": "", "manufacturer": "", "description": "" }));
}

/// What the source says assemblies consist of: the bill of materials has the assembly, the project keeps its parts.
fn assemblies(t: &Tables, p: &mut Pages) {
    let mut found: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for r in &t.assemblies {
        let [main, part] = ["MasterType", "Type"].map(|c| text(r, c).trim().to_owned());
        if !main.is_empty() && !part.is_empty() && main != part {
            found.entry(main).or_default().push(json!({ "type": part, "quantity": r.get("Count"), "tag": text(r, "Location").trim().to_owned() + text(r, "Device").trim() }));
        }
    }
    for (main, parts) in &found {
        let names: BTreeSet<&str> = parts.iter().filter_map(|q| q["type"].as_str()).collect();
        p.find(LossKind::Note, "assembly: the bill of materials has it as one, its parts are kept with the project", format!("{main}: {}", names.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if !found.is_empty() {
        p.out.raw.insert("see:assemblies".into(), json!(found));
    }
}

/// A line of a bill of materials of the source.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Line {
    kind: i64,
    page: String,
    cells: BTreeSet<String>,
    /// In thousandths, 0 where there is none.
    quantity: u64,
}

/// The lines of the bills, from their drawings: a line is what stands at one height, its quantity what stands under the
/// head of the column of quantities. One that is on a page twice counts once.
fn bill_lines(t: &Tables, p: &mut Pages) -> Vec<Line> {
    fn collect(o: &Object, out: &mut BTreeMap<i64, Vec<(f64, String)>>) {
        if let Kind::Text(t) = &o.kind {
            out.entry((t.at[1] * 10.0).round() as i64).or_default().push((t.at[0], t.text.trim().to_owned()));
        }
        o.children.iter().for_each(|c| collect(c, out));
    }
    let is_head = |s: &str| { let s = s.to_lowercase(); QUANTITY.iter().any(|q| s.starts_with(q)) };
    let mut out = BTreeSet::new();
    for (row, data) in t.contents.iter().filter(|(r, _)| BILLS.contains(&number(r, "DrawingType"))) {
        let page = page_name(row);
        let Ok(drawing) = drawing::read(data) else {
            p.find(LossKind::Note, "page with a bill of materials that could not be read: parts not compared with it", page);
            continue;
        };
        let mut lines = BTreeMap::new();
        drawing.objects.iter().for_each(|o| collect(o, &mut lines));
        let mut column = None;
        for (_, mut cells) in lines.into_iter().rev() {
            cells.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            column = cells.iter().rfind(|c| is_head(&c.1)).map(|c| c.0).or(column);
            let quantity = column.and_then(|at| cells.iter().min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs())).filter(|c| (c.0 - at).abs() < COLUMN)).and_then(|c| quantity(&c.1)).unwrap_or(0);
            out.insert(Line { kind: number(row, "DrawingType"), page: page.clone(), cells: cells.into_iter().map(|c| c.1).filter(|c| !c.is_empty()).collect(), quantity });
        }
    }
    out.into_iter().collect()
}

/// `3,00`, in thousandths.
fn quantity(s: &str) -> Option<u64> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let s = s.trim().replace(',', ".");
    let (whole, part) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    (digits(whole) && part.is_none_or(digits)).then(|| s.parse::<f64>().ok()).flatten().map(|v| (v * 1000.0).round() as u64)
}

fn of_thousandths(n: u64) -> Value {
    if n.is_multiple_of(1000) { (n / 1000).into() } else { (n as f64 / 1000.0).into() }
}

/// Further rows of a device that is drawn: what the bills of the source have at its tag is a part of it, in their
/// quantity. The rest is returned.
fn from_bill(p: &mut Pages, t: &Tables, left: Vec<Left>, lines: &[Line]) -> Vec<Left> {
    let mut by_cell: HashMap<&str, Vec<&Line>> = HashMap::new();
    for l in lines {
        l.cells.iter().for_each(|c| by_cell.entry(c).or_default().push(l));
    }
    // The largest sum of the kinds of bills, which show the same parts. A bill without quantities only proves one.
    let listed = |tag: &str, name: &str, kind: &str| -> Option<(u64, bool)> {
        let product = tag.rsplit_once('-').map_or(tag, |(_, n)| n);
        let names = [tag.to_owned(), name.to_owned(), product.to_owned(), format!("-{name}")];
        let mut sums: BTreeMap<i64, u64> = BTreeMap::new();
        for l in by_cell.get(kind).into_iter().flatten().filter(|l| names.iter().any(|n| !n.is_empty() && n != "-" && l.cells.contains(n))) {
            *sums.entry(l.kind).or_default() += l.quantity;
        }
        let most = *sums.values().max()?;
        Some(if most == 0 { (1000, false) } else { (most, true) })
    };
    let has_types = p.out.devices.iter().any(|(tag, d)| d.parts.iter().any(|(n, _)| listed(tag, tag, n).is_some()));
    let (mut rest, mut done, mut taken) = (Vec::new(), HashSet::new(), Vec::new());
    for mut l in left {
        if l.why != Why::Again {
            rest.push(l);
            continue;
        }
        l.why = if lines.is_empty() { Why::NoBill } else if has_types { Why::NotInBill } else { Why::BillWithoutTypes };
        if l.why == Why::NotInBill {
            let name = text(&t.components[&l.component], "Name");
            l.types.retain(|kind| {
                let Some((n, counted)) = listed(&l.tag, &name, kind) else { return true };
                if done.insert((l.tag.clone(), kind.clone())) {
                    let device = p.out.devices.entry(l.tag.clone()).or_default();
                    match device.parts.iter_mut().find(|q| q.0 == *kind) {
                        Some(q) if q.1.as_f64().unwrap_or(1.0) * 1000.0 < n as f64 => q.1 = of_thousandths(n),
                        Some(_) => {}
                        None => device.parts.push((kind.clone(), of_thousandths(n))),
                    }
                    without_record(&mut p.out.parts, kind);
                    taken.push((format!("{} ({kind})", l.tag), counted));
                }
                false
            });
        }
        if !l.types.is_empty() {
            rest.push(l);
        }
    }
    for (place, counted) in taken {
        let what = if counted { "second row of a device: its type and quantity are those of the bill of the source" } else { "second row of a device: the bill of the source has its type, without a quantity" };
        p.find(LossKind::Note, what, place);
    }
    rest
}

/// Types in the bills of the source that no device of the project has.
fn in_bill_only(t: &Tables, p: &mut Pages, lines: &[Line]) {
    let plain = |s: &str| s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | '-' | '/')).collect::<String>().to_uppercase();
    let known: BTreeMap<String, String> = t.types.iter().map(|r| text(r, "Type").trim().to_owned()).filter(|n| !n.is_empty()).map(|n| (plain(&n), n)).collect();
    let mut used: HashSet<String> = t.components.keys().flat_map(|&c| types_of(t, c)).map(|n| plain(&n)).collect();
    used.extend(t.assemblies.iter().map(|r| plain(&text(r, "Type"))));
    let mut found: BTreeMap<&str, u64> = BTreeMap::new();
    for l in lines {
        if let Some(name) = l.cells.iter().map(|c| plain(c)).filter(|c| c.chars().count() >= SHORTEST && !used.contains(c)).find_map(|c| known.get(&c)) {
            *found.entry(name).or_default() += l.quantity;
        }
    }
    for (name, n) in &found {
        p.find(LossKind::Missing, "type in the bill of the source only, at no device of the project: not in the bill of materials", if *n == 0 { (*name).to_owned() } else { format!("{name} ×{}", of_thousandths(*n)) });
    }
    if !found.is_empty() {
        p.out.raw.insert("see:types_in_bill_only".into(), json!(found.into_iter().map(|(name, n)| (name, of_thousandths(n))).collect::<BTreeMap<_, _>>()));
    }
}
