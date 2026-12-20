//! The quality gate of parts: the automated checks a part passes before it reaches the
//! users of a parts database. The parts server runs them on the suggestions of its users;
//! the other ways parts come in (catalogs, imports, pull requests) are to run the same
//! ones (#1071), so a new check belongs here and not at one of the callers. [`problems`] checks
//! one part; [`check_parts`] a set of them (a catalog, a parts folder, an import) and adds the
//! checks that need the others and the warnings.

use crate::Part;
use serde::Serialize;
use std::collections::BTreeMap;

/// The units a voltage, a current and a power may be given in: also the current of a switch
/// for inductive loads (`10 AX`), the peak power of a PV module (`405 Wp`) and the energy of a
/// storage, its power by which it is chosen (`4.8 kWh`).
const VOLTAGE: &[&str] = &["V", "mV", "kV", "VAC", "VDC", "Vac", "Vdc"];
const CURRENT: &[&str] = &["A", "mA", "µA", "kA", "AAC", "ADC", "AX"];
const POWER: &[&str] = &["W", "mW", "kW", "MW", "VA", "kVA", "MVA", "var", "kvar", "Mvar", "hp", "HP", "PS", "Wp", "kWp", "Wh", "kWh", "MWh"];

/// Longest edge (mm), weight (kg) that can be meant.
const MAX_SIZE: f32 = 20_000.0;
const MAX_WEIGHT: f32 = 20_000.0;

/// A current more than this many times the highest power over the lowest voltage is not what
/// the part draws (an inrush current, the rating of its contacts).
const CURRENT_FACTOR: f64 = 10.0;

/// How bad a finding is: an error keeps a part out where the route can refuse it (a suggestion
/// on the parts server, a pull request), a warning is only reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// One finding of [`check_parts`], in English.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// The check that found it: `part` ([`problems`]), `duplicate`, `number_case` or
    /// `current_power` ([`warnings`]); a parts folder adds the checks of its files.
    pub check: &'static str,
    pub message: String,
}

impl Finding {
    pub fn error(check: &'static str, message: String) -> Finding {
        Finding { severity: Severity::Error, check, message }
    }
}

/// The quality gate over a set of parts, with the index of the part each finding is about:
/// [`problems`] of every part, a manufacturer checked against the names of the EPLAN codes
/// ([`crate::tidy::MANUFACTURERS`]) and the most used spelling of the set, a number given twice
/// or in another case, and the [`warnings`].
pub fn check_parts(parts: &[Part]) -> Vec<(usize, Finding)> {
    let known = spellings(parts);
    let mut seen: BTreeMap<String, (usize, &str)> = BTreeMap::new();
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        out.extend(problems(part, &known).into_iter().map(|m| (i, Finding::error("part", m))));
        let number = part.number.trim();
        if !number.is_empty() {
            match seen.get(&number.to_lowercase()) {
                Some((_, first)) if *first == number => out.push((i, Finding::error("duplicate", format!("the part number '{number}' is given twice")))),
                Some((_, first)) => out.push((i, Finding::error("number_case", format!("the part number '{number}' differs from '{first}' only in case")))),
                None => {
                    seen.insert(number.to_lowercase(), (i, number));
                }
            }
        }
        out.extend(warnings(part).into_iter().map(|message| (i, Finding { severity: Severity::Warning, check: "current_power", message })));
    }
    out
}

/// The spelling of each manufacturer: the name of its EPLAN code, else the one most parts of
/// the set use (the first in order on a tie).
fn spellings(parts: &[Part]) -> Vec<String> {
    let mut known: Vec<String> = crate::tidy::MANUFACTURERS.iter().map(|(_, name)| name.to_string()).collect();
    let mut counts: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    for p in parts {
        let name = p.manufacturer.trim();
        if !name.is_empty() && !known.iter().any(|k| k.to_lowercase() == name.to_lowercase()) {
            *counts.entry(name.to_lowercase()).or_default().entry(name).or_default() += 1;
        }
    }
    for names in counts.values() {
        let most = names.values().max().copied().unwrap_or_default();
        known.extend(names.iter().find(|(_, n)| **n == most).map(|(name, _)| name.to_string()));
    }
    known
}

/// Values of `part` that are plausible by their units but not together, in English: a current
/// far above the highest power over the lowest voltage (the inrush current of a controller
/// given as its current).
pub fn warnings(part: &Part) -> Vec<String> {
    let (Some(amperes), Some(volts), Some(watts)) = (current(&part.current), lowest_voltage(&part.voltage), highest_power(&part.power)) else {
        return Vec::new();
    };
    let draws = watts / volts;
    if amperes > CURRENT_FACTOR * draws {
        return vec![format!("the current '{}' is far above power over voltage (about {draws:.1} A): an inrush current?", part.current.trim())];
    }
    Vec::new()
}

/// The numbers of `text` with the word after each (`20,4…28,8 V` → `(20.4, "")`, `(28.8, "V")`);
/// a comma is a decimal point.
fn values(text: &str) -> Vec<(f64, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || (matches!(chars[i], '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit))) {
            i += 1;
        }
        let number: String = chars[start..i].iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
        let mut j = i;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let unit: String = chars[j..].iter().take_while(|c| c.is_alphabetic()).collect();
        if let Ok(value) = number.parse() {
            out.push((value, unit));
        }
    }
    out
}

/// The factor of the prefix of `unit` before `base` (`kW` of `W`: 1000); none when `unit` is
/// not `base` with a prefix.
fn scale(unit: &str, base: &str) -> Option<f64> {
    let prefix = unit.strip_suffix(base).or_else(|| unit.strip_suffix(&format!("{base}p")))?;
    match prefix {
        "" => Some(1.0),
        "m" => Some(1e-3),
        "µ" => Some(1e-6),
        "k" => Some(1e3),
        "M" => Some(1e6),
        _ => None,
    }
}

/// The first value of a current, in A.
fn current(text: &str) -> Option<f64> {
    let (value, unit) = values(text).into_iter().next()?;
    let unit = unit.strip_suffix("AC").or_else(|| unit.strip_suffix("DC")).filter(|u| !u.is_empty()).unwrap_or(&unit);
    Some(value * scale(unit, "A")?).filter(|a| *a > 0.0)
}

/// The lowest voltage, in V; a number without a unit counts as volts (`20,4…28,8 V`).
fn lowest_voltage(text: &str) -> Option<f64> {
    values(text).into_iter().filter(|(_, u)| u != "Hz").filter_map(|(v, u)| Some(v * if u.is_empty() { 1.0 } else { scale(u.trim_end_matches("AC").trim_end_matches("DC"), "V").unwrap_or(1.0) })).filter(|v| *v > 0.0).reduce(f64::min)
}

/// The highest power, in W or VA; none for an energy (`kWh`).
fn highest_power(text: &str) -> Option<f64> {
    if text.contains("Wh") {
        return None;
    }
    values(text).into_iter().filter_map(|(v, u)| Some(v * scale(&u, "W").or_else(|| scale(&u, "VA"))?)).filter(|w| *w > 0.0).reduce(f64::max)
}

/// What keeps `part` from being accepted, in English; empty if nothing does.
/// `manufacturers`: the names in use, for one spelling of each.
pub fn problems(part: &Part, manufacturers: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (name, value) in [("part number", &part.number), ("description", &part.description), ("manufacturer", &part.manufacturer), ("licence or source", &part.licence)] {
        if value.trim().is_empty() {
            out.push(format!("the {name} is missing"));
        }
    }
    if let Some(known) = other_spelling(&part.manufacturer, manufacturers) {
        out.push(format!("the manufacturer '{}' is spelled '{known}' in the other parts", part.manufacturer));
    }
    let numbers = [
        ("width", part.width, MAX_SIZE),
        ("height", part.height, MAX_SIZE),
        ("depth", part.depth, MAX_SIZE),
        ("weight", part.weight, MAX_WEIGHT),
        ("price", part.price, f32::MAX),
    ];
    for (name, value, max) in numbers {
        if !(0.0..=max).contains(&value) {
            out.push(format!("the {name} {value} is not plausible"));
        }
    }
    for (name, value, units) in [("voltage", &part.voltage, VOLTAGE), ("current", &part.current, CURRENT), ("power", &part.power, POWER)] {
        if value.chars().any(|c| c.is_ascii_digit()) && !names_unit(value, units) {
            out.push(format!("the {name} '{value}' needs its unit, e.g. {}", units[0]));
        }
    }
    let sheet = part.datasheet.trim();
    if !sheet.is_empty() && !is_web_address(sheet) && !part.attachments.iter().any(|a| a.name == sheet) {
        out.push(format!("the datasheet '{sheet}' is neither a web address nor a file of the part"));
    }
    out
}

/// The spelling of `name` the `known` names have, if it differs.
fn other_spelling<'a>(name: &str, known: &'a [String]) -> Option<&'a str> {
    let lower = name.trim().to_lowercase();
    if lower.is_empty() || known.iter().any(|k| k == name) {
        return None;
    }
    known.iter().find(|k| k.trim().to_lowercase() == lower).map(String::as_str)
}

/// Whether one of the words of `text` (`24 V DC`, `230V/400V`) is one of `units`.
fn names_unit(text: &str, units: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| units.contains(&word))
}

fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

#[cfg(test)]
mod tests;
