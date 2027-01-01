//! The property sets of the elements of an IFC file (IFC2x3 / IFC4 / IFC4x3, STEP physical
//! file), without geometry: single values (`IfcPropertySingleValue`) of the sets given to an
//! element or to its type. Other kinds of property (lists, tables, quantities) are counted.

use super::{parse_entities, Entities, Value};
use std::collections::{BTreeMap, HashMap};

/// An element with properties.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IfcElement {
    /// The class as the file writes it (`IFCELECTRICMOTOR`).
    pub class: String,
    /// The GlobalId, 22 characters.
    pub id: String,
    pub name: String,
    /// The tag of the element (`IfcElement.Tag`), empty when it has none.
    pub tag: String,
    /// Its properties by set and name; one of the element itself hides that of its type.
    pub properties: BTreeMap<(String, String), IfcProperty>,
}

/// A value of the file: numbers with a decimal point, `true` / `false`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IfcProperty {
    pub value: String,
    /// The symbol of its unit (`kW`), empty for a value without one.
    pub unit: String,
    /// It is a measure whose unit the file does not state or this reader does not know, so the
    /// number alone says nothing.
    pub unknown_unit: bool,
}

/// The elements of the file that have properties, in the order of the file, and how many
/// properties are of a kind that is not read.
pub fn parse_properties(bytes: &[u8]) -> Result<(Vec<IfcElement>, usize), String> {
    let e = parse_entities(bytes)?;
    let units = assigned_units(&e);
    let mut ids: Vec<u64> = e.keys().copied().collect();
    ids.sort_unstable();
    let arg = |id: u64, n: usize| e.get(&id).and_then(|(_, a)| a.get(n));
    let refs = |v: Option<&Value>| -> Vec<u64> {
        match v {
            Some(Value::Ref(r)) => vec![*r],
            Some(Value::List(l)) => l.iter().filter_map(Value::reference).collect(),
            _ => Vec::new(),
        }
    };
    // The sets of each element: those of its type first, so that its own replace them.
    let mut sets: HashMap<u64, Vec<u64>> = HashMap::new();
    for relation in ["IFCRELDEFINESBYTYPE", "IFCRELDEFINESBYPROPERTIES"] {
        for &id in ids.iter().filter(|id| e[id].0 == relation) {
            let given = refs(arg(id, 5));
            let given = if relation == "IFCRELDEFINESBYTYPE" { given.iter().flat_map(|t| refs(arg(*t, 5))).collect() } else { given };
            for element in refs(arg(id, 4)) {
                sets.entry(element).or_default().extend(&given);
            }
        }
    }
    let mut not_read = 0;
    let mut out = Vec::new();
    for id in ids.iter().filter(|id| sets.contains_key(id)) {
        let Some((class, args)) = e.get(id) else { continue };
        let text = |n: usize| args.get(n).map(Value::text).unwrap_or_default().trim().to_string();
        // Spaces, storeys and the project have other data in the place of the tag.
        let spatial = matches!(class.as_str(), "IFCPROJECT" | "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY" | "IFCSPACE" | "IFCSPATIALZONE");
        let mut element = IfcElement { class: class.clone(), id: text(0), name: text(2), tag: if spatial { String::new() } else { text(7) }, ..Default::default() };
        for set in &sets[id] {
            if !e.get(set).is_some_and(|(class, _)| class == "IFCPROPERTYSET") {
                continue;
            }
            let set_name = arg(*set, 2).map(Value::text).unwrap_or_default().trim().to_string();
            for property in refs(arg(*set, 4)) {
                let Some((class, p)) = e.get(&property) else { continue };
                if class != "IFCPROPERTYSINGLEVALUE" {
                    not_read += 1;
                    continue;
                }
                let name = p.first().map(Value::text).unwrap_or_default().trim().to_string();
                let value = p.get(2).and_then(|v| property_value(&e, v, p.get(3), &units));
                if let Some(value) = value.filter(|v| !name.is_empty() && !v.value.trim().is_empty()) {
                    element.properties.insert((set_name.clone(), name), value);
                }
            }
        }
        if !element.properties.is_empty() {
            out.push(element);
        }
    }
    Ok((out, not_read))
}

/// The value of a single value property: `unit` is its own unit, else that of its measure in
/// the file counts.
fn property_value(e: &Entities, value: &Value, unit: Option<&Value>, units: &HashMap<String, Option<String>>) -> Option<IfcProperty> {
    let (measure, inner) = match value {
        Value::Typed(name, v) => (name.as_str(), &**v),
        v => ("", v),
    };
    let text = match inner {
        Value::Str(s) => return Some(IfcProperty { value: s.clone(), ..Default::default() }),
        Value::Enum(t) => {
            let value = match t.as_str() {
                "T" => "true",
                "F" => "false",
                // Unknown, as a value nobody has stated.
                "U" => return None,
                other => other,
            };
            return Some(IfcProperty { value: value.into(), ..Default::default() });
        }
        Value::Num(n) => n.to_string(),
        _ => return None,
    };
    let symbol = match unit.and_then(Value::reference) {
        Some(u) => symbol_of(e, u),
        None => {
            let kind = measure.strip_prefix("IFC").and_then(|m| m.strip_suffix("MEASURE")).map(|m| m.trim_start_matches("POSITIVE").trim_start_matches("NONNEGATIVE"));
            match kind {
                // Numbers without a dimension.
                None | Some("COUNT" | "RATIO" | "NORMALISEDRATIO" | "DESCRIPTIVE" | "NUMERIC") => return Some(IfcProperty { value: text, ..Default::default() }),
                Some(kind) => units.get(&format!("{kind}UNIT")).cloned().flatten(),
            }
        }
    };
    Some(IfcProperty { value: text, unknown_unit: symbol.is_none(), unit: symbol.unwrap_or_default() })
}

/// The units the file gives its measures (`IfcUnitAssignment`), by their type.
fn assigned_units(e: &Entities) -> HashMap<String, Option<String>> {
    let assigned = e.values().filter(|(class, _)| class == "IFCUNITASSIGNMENT").flat_map(|(_, a)| a.first().map(Value::list).unwrap_or_default());
    assigned
        .filter_map(Value::reference)
        .filter_map(|u| {
            let kind = e.get(&u)?.1.get(1)?.enumeration();
            // `IfcThermodynamicTemperatureMeasure`, `IfcMassMeasure` … name the types of the units.
            Some((kind.to_string(), symbol_of(e, u)))
        })
        .collect()
}

/// The symbol of an SI unit; none for a converted, derived or context dependent one.
fn symbol_of(e: &Entities, unit: u64) -> Option<String> {
    let (class, args) = e.get(&unit)?;
    if class != "IFCSIUNIT" {
        return None;
    }
    let prefix = match args.get(2).map(Value::enumeration).unwrap_or_default() {
        "" => "",
        "GIGA" => "G",
        "MEGA" => "M",
        "KILO" => "k",
        "HECTO" => "h",
        "DECI" => "d",
        "CENTI" => "c",
        "MILLI" => "m",
        "MICRO" => "µ",
        "NANO" => "n",
        "PICO" => "p",
        _ => return None,
    };
    let name = match args.get(3).map(Value::enumeration).unwrap_or_default() {
        "METRE" => "m",
        "SQUARE_METRE" => "m²",
        "CUBIC_METRE" => "m³",
        "GRAM" => "g",
        "SECOND" => "s",
        "AMPERE" => "A",
        "VOLT" => "V",
        "WATT" => "W",
        "OHM" => "Ω",
        "FARAD" => "F",
        "HENRY" => "H",
        "HERTZ" => "Hz",
        "JOULE" => "J",
        "NEWTON" => "N",
        "PASCAL" => "Pa",
        "KELVIN" => "K",
        "DEGREE_CELSIUS" => "°C",
        "LUMEN" => "lm",
        "LUX" => "lx",
        "RADIAN" => "rad",
        _ => return None,
    };
    Some(format!("{prefix}{name}"))
}

#[cfg(test)]
mod tests;
