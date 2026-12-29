//! A cable in short: the number of its cores with their cross-section (`4G1.5 mm²`), alone, behind the type and before
//! the length, as reports and labels name it.

use super::{line, Cable, CableLengthUnit};

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase().replace(',', ".").replace('×', "X")
}

/// A core of this name or colour is a protective conductor.
fn protective(text: &str) -> bool {
    let bare: String = text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase();
    matches!(bare.as_str(), "GNYE" | "YEGN" | "PE")
}

/// `4G1.5 mm²` with a protective core, else `4x1.5 mm²`; empty without cores or without a cross-section.
pub fn size(c: &Cable) -> String {
    let (cores, section) = (c.core_list(), c.cross_section.trim());
    if cores.is_empty() || section.is_empty() {
        return String::new();
    }
    let ground = c.media == line::LineMedia::Cable && cores.iter().any(|n| protective(n) || c.core_row(n).is_some_and(|r| protective(&r.color)));
    format!("{}{}{section}", cores.len(), if ground { 'G' } else { 'x' })
}

/// Whether the type names the size already, as `H07RN-F 4G1.5` does.
fn names_size(c: &Cable) -> bool {
    let section = compact(&c.cross_section);
    let section = section.strip_suffix("MM²").or_else(|| section.strip_suffix("MM2")).unwrap_or(&section);
    let (text, count) = (compact(&c.cable_type), c.core_list().len());
    ['G', 'X'].iter().any(|sign| {
        let size = format!("{count}{sign}{section}");
        text.match_indices(&size).any(|(at, _)| {
            let digit = |c: char| c.is_ascii_digit() || c == '.';
            !text[..at].ends_with(digit) && !text[at + size.len()..].starts_with(digit)
        })
    })
}

/// The type with the size behind it, once where the type names it.
pub fn type_and_size(c: &Cable) -> String {
    let size = size(c);
    joined([c.cable_type.trim(), if names_size(c) { "" } else { &size }])
}

/// `text` with the length of the cable in `unit` behind it; without a length `text` alone.
pub fn with_length(text: &str, c: &Cable, unit: CableLengthUnit) -> String {
    let length = unit.text(c.length);
    let length = if length.is_empty() { length } else { format!("{length} {}", unit.key()) };
    joined([text, &length])
}

fn joined(parts: [&str; 2]) -> String {
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
