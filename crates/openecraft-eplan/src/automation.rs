//! The export of a project as AutomationML (CAEX): devices, parts, functions, cables and connections, but no pages.
//!
//! The roles of its elements are those of the `EPLANRoleClassLib`. An attribute names the property it holds with
//! `EPLANProperty:<number>`: its own name depends on the language of the program.

#[cfg(test)]
mod tests;

use openecraft_i18n::tr;
use crate::report::Report;
use openecraft_core::xml::{self, Element};
use openecraft_import::model::{Cable, Core, LossKind, Source};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

const LIBRARY: &str = "EPLANRoleClassLib/";
const PROPERTY: &str = "EPLANProperty:";
const TAG: u32 = 20006;
const PART: u32 = 20100;
const QUANTITY: u32 = 20102;
const ORDER_NUMBER: u32 = 20919;
const MANUFACTURER: u32 = 20921;
const PART_NAME: u32 = 31014;
const FUNCTION_DEFINITION: u32 = 20026;
const PIN_NAMES: u32 = 20038;
const ADDRESS: u32 = 20400;
const CORE: u32 = 31004;
const SOURCE: u32 = 31019;
const TARGET: u32 = 31020;
const DESIGNATION: u32 = 31011;
/// What a function says besides its tag, by the names of the kept data.
const OF_FUNCTION: [(u32, &str); 11] = [(FUNCTION_DEFINITION, "definition"), (20010, "shown_tag"), (20011, "text"), (PIN_NAMES, "pins"), (20039, "pin_descriptions"), (ADDRESS, "address"), (20407, "channel"), (20402, "symbolic_address"), (20405, "data_type"), (20024, "mounting_site"), (20025, "engraving")];
/// The function definition of a card in the languages of the program that are known.
const CARDS: [&str; 2] = ["plc box", "sps-kasten"];

/// Whether this is an export of this program, not the hardware of a PLC.
pub fn is_export(bytes: &[u8]) -> bool {
    bytes.windows(LIBRARY.len()).any(|w| w == LIBRARY.as_bytes())
}

/// What an element is, without the name of the library.
fn role(e: &Element) -> &str {
    let stated = e.child("RoleRequirements").and_then(|r| r.attr("RefBaseRoleClassPath"));
    let path = stated.or_else(|| e.child("SupportedRoleClass")?.attr("RefRoleClassPath")).unwrap_or_default();
    path.strip_prefix(LIBRARY).unwrap_or(path)
}

fn elements(e: &Element) -> impl Iterator<Item = &Element> {
    e.children("InternalElement")
}

/// The values of an element by the numbers of their properties.
fn properties(e: &Element) -> HashMap<u32, String> {
    e.children("Attribute").filter_map(|a| {
        let number = a.children("RefSemantic").find_map(|s| s.attr("CorrespondingAttributePath")?.strip_prefix(PROPERTY)?.parse().ok())?;
        let value = a.child("Value")?.text.trim();
        (!value.is_empty()).then(|| (number, value.to_string()))
    }).collect()
}

/// A whole number of pieces above zero.
fn pieces(text: &str) -> Option<u32> {
    let n: f64 = text.trim().replace(',', ".").parse().ok()?;
    (n > 0.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

/// A connection point: its function and its place in the names of that.
type Points = HashMap<String, (usize, usize)>;

struct Function {
    tag: String,
    pins: Vec<String>,
}

#[derive(Default)]
struct Export {
    out: Source,
    report: Report,
    functions: Vec<Function>,
    points: Points,
    kept_functions: Vec<Value>,
    connections: Vec<Value>,
    addresses: usize,
}

pub fn read(bytes: &[u8], name: &str) -> Result<Source, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| tr("it is not a text in UTF-8"))?;
    let root = xml::parse(text)?;
    if root.name != "CAEXFile" || !is_export(bytes) {
        return Err(tr("no AutomationML export of an EPLAN project").into());
    }
    let mut export = Export { out: Source { name: name.into(), format: "eplan_aml".into(), ..Default::default() }, ..Default::default() };
    let all = root.descendants("InternalElement");
    let mut cores = Vec::new();
    for e in all.into_iter().filter(|e| role(e) == "DeviceItem") {
        export.device(e, &mut cores);
    }
    if export.out.devices.is_empty() {
        return Err(tr("the AutomationML export has no devices").into());
    }
    export.links(&root, &cores);
    Ok(export.finish())
}

impl Export {
    fn device<'e>(&mut self, e: &'e Element, cores: &mut Vec<&'e Element>) {
        // Its name is the tag as functions and connections write it, with the sign of an empty location (`=A1+-K1`).
        let tag = e.attr("Name").unwrap_or_default().trim().to_string();
        if tag.is_empty() {
            self.report.find_some(LossKind::Missing, "device without a tag", 1, "");
            return;
        }
        // Each terminal is a device of its own with the tag of its strip.
        self.out.devices.entry(tag.clone()).or_default();
        for part in elements(e) {
            match role(part) {
                "Function" => self.function(part, &tag),
                "ArticleReference" => {
                    let number = self.part(part, &tag);
                    for c in elements(part) {
                        match role(c) {
                            "Function" => self.function(c, &tag),
                            "Connection" => {
                                self.core(c, &tag, &number);
                                cores.push(c);
                            }
                            other => self.report.find_some(LossKind::Missing, "element of a kind that is not known", 1, other),
                        }
                    }
                }
                other => self.report.find_some(LossKind::Missing, "element of a kind that is not known", 1, other),
            }
        }
    }

    /// The part at a device; its number.
    fn part(&mut self, e: &Element, tag: &str) -> String {
        let of = properties(e);
        let text = |id: u32| of.get(&id).map(String::as_str).unwrap_or_default();
        let number = if text(PART).is_empty() { e.attr("Name").unwrap_or_default().trim() } else { text(PART) }.to_string();
        if number.is_empty() {
            return number;
        }
        let record = || json!({ "number": number, "order_number": text(ORDER_NUMBER), "type_number": "", "manufacturer": text(MANUFACTURER), "description": text(PART_NAME) });
        self.out.parts.entry(number.clone()).or_insert_with(record);
        let Some(n) = pieces(text(QUANTITY)) else {
            self.report.find_some(LossKind::Missing, "part at a device without a whole number of pieces, not at the device", 1, format!("{tag}: {number}"));
            return number;
        };
        let parts = &mut self.out.devices.entry(tag.into()).or_default().parts;
        match parts.iter_mut().find(|p| p.0 == number) {
            Some(p) => p.1 = json!(p.1.as_u64().unwrap_or_default() + u64::from(n)),
            None => parts.push((number.clone(), json!(n))),
        }
        number
    }

    fn function(&mut self, e: &Element, device: &str) {
        let of = properties(e);
        let tag = of.get(&TAG).cloned().unwrap_or_else(|| device.into());
        let pins: Vec<String> = of.get(&PIN_NAMES).map(|t| t.split(';').map(|p| p.trim().to_string()).collect()).unwrap_or_default();
        for (i, point) in elements(e).filter(|p| role(p) == "ConnPoint").enumerate() {
            self.points.insert(point.attr("ID").unwrap_or_default().into(), (self.functions.len(), i));
        }
        let mut kept: Map<String, Value> = OF_FUNCTION.iter().filter_map(|(id, name)| Some((name.to_string(), of.get(id)?.as_str().into()))).collect();
        kept.insert("tag".into(), tag.as_str().into());
        self.kept_functions.push(kept.into());
        if of.get(&FUNCTION_DEFINITION).is_some_and(|d| CARDS.contains(&d.to_lowercase().as_str())) {
            self.out.plc_cards.entry(tag.clone()).or_insert_with(|| json!({}));
        }
        self.addresses += usize::from(of.contains_key(&ADDRESS));
        self.functions.push(Function { tag, pins });
    }

    fn core(&mut self, e: &Element, device: &str, part: &str) {
        let of = properties(e);
        let cable: &mut Cable = self.out.cables.entry(of.get(&TAG).cloned().unwrap_or_else(|| device.into())).or_default();
        if cable.part.is_empty() {
            cable.part = part.into();
        }
        let color = of.get(&CORE).cloned().unwrap_or_default();
        let same = cable.cores.iter().filter(|c| c.color == color).count();
        let name = if color.is_empty() { "?".to_string() } else { color.split_whitespace().collect::<Vec<_>>().join("_") };
        // Cores of one name are different ones.
        let name = if same > 0 { format!("{name}#{}", same + 1) } else { name };
        cable.cores.push(Core { id: e.attr("ID").unwrap_or_default().into(), name, color, ..Default::default() });
    }

    /// `=A1+S1-K1:A1` as far as the function says it.
    fn point(&self, id: &str) -> Option<String> {
        let &(f, i) = self.points.get(id)?;
        let f = &self.functions[f];
        Some(format!("{}:{}", f.tag, f.pins.get(i).map(String::as_str).unwrap_or_default()))
    }

    /// What is connected: the cores of cables, and connection points without one.
    fn links(&mut self, root: &Element, cores: &[&Element]) {
        let mut sides: BTreeMap<(&str, &str), &str> = BTreeMap::new();
        for link in root.descendants("InternalLink") {
            let [a, b] = ["RefPartnerSideA", "RefPartnerSideB"].map(|n| link.attr(n).unwrap_or_default()).map(|s| s.split_once(':').unwrap_or((s, "")));
            match (self.point(a.0), self.point(b.0)) {
                (Some(from), Some(to)) => self.connections.push(json!({ "from": from, "to": to })),
                (None, Some(_)) => _ = sides.insert(a, b.0),
                (Some(_), None) => _ = sides.insert(b, a.0),
                (None, None) => self.report.find_some(LossKind::Missing, "connection whose ends are not in the export", 1, link.attr("Name").unwrap_or_default()),
            }
        }
        for e in cores {
            let of = properties(e);
            let id = e.attr("ID").unwrap_or_default();
            // The text names the terminal too, which the function does not.
            let end = |property, side| of.get(&property).cloned().or_else(|| self.point(sides.get(&(id, side))?));
            let (from, to) = (end(SOURCE, "SideA"), end(TARGET, "SideB"));
            if from.is_none() && to.is_none() {
                continue;
            }
            let mut kept = Map::new();
            for (name, value) in [("from", from), ("to", to), ("cable", of.get(&TAG).cloned()), ("core", of.get(&CORE).cloned()), ("designation", of.get(&DESIGNATION).cloned())] {
                kept.extend(value.map(|v| (name.to_string(), v.into())));
            }
            self.connections.push(kept.into());
        }
    }

    fn finish(mut self) -> Source {
        // A cable has its part itself.
        for (tag, cable) in &self.out.cables {
            if self.out.devices.get(tag).is_some_and(|d| d.parts.iter().all(|p| p.0 == cable.part)) {
                self.out.devices.remove(tag);
            }
        }
        let devices = self.out.devices.len();
        self.report.find_some(LossKind::Note, "devices without a place: the export has no pages", devices, "");
        if !self.connections.is_empty() {
            self.report.find_some(LossKind::Missing, "connections, as the export has no pages: kept with the project as data only", self.connections.len(), "");
            self.out.raw.insert("eplan:connections".into(), self.connections.into());
        }
        if self.addresses > 0 {
            self.report.find_some(LossKind::Missing, "PLC addresses, as the export has no pages: kept with the project as data only", self.addresses, "");
        }
        if !self.kept_functions.is_empty() {
            self.out.raw.insert("eplan:functions".into(), self.kept_functions.into());
        }
        self.out.losses = self.report.losses();
        self.out
    }
}
