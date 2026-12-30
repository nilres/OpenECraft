//! Packages of WSCAD Universe (`.wspak`), read by `openecraft-wscad`: here their symbols become representations of
//! the parts, in the form of those of EPLAN macros, so that a part brings its symbol into any project.

use crate::archive::Edz;
use openecraft_parts::Part;
use serde_json::{json, Value};

/// The function type of a representation for the schematic ([`openecraft_core::macros`]).
const MULTI_LINE: u32 = 1;

/// A package, or an archive with packages as the portal gives it.
pub(crate) fn is_package<'a>(names: impl Iterator<Item = &'a str> + Clone) -> bool {
    openecraft_wscad::package::is_package(names.clone()) || names.into_iter().any(|n| n.to_lowercase().ends_with(".wspak"))
}

pub(crate) fn read(bytes: &[u8]) -> Result<Edz, String> {
    let package = openecraft_wscad::package::read(bytes)?;
    let mut parts = package.parts;
    for part in &mut parts {
        let key = std::mem::take(&mut part.symbol);
        if let Some(symbol) = package.symbols.iter().find(|s| s.key == key) {
            let mut symbol = symbol.clone();
            // Two packages may name their symbols alike.
            symbol.key = format!("{key}:{}", part.manufacturer.to_lowercase());
            let description = part.functions.first().map(|f| f.description.clone()).unwrap_or_default();
            part.eplan_variants.push(json!({ "function_type": MULTI_LINE, "variant_id": 0, "description": description, "symbol": symbol, "warnings": [] }).into());
        }
    }
    for loss in package.losses {
        let error = if loss.place.is_empty() { loss.text } else { format!("{} ({})", loss.text, loss.place) };
        let at = parts.iter().position(|p| names(&loss.place, p)).unwrap_or(0);
        if let Some(part) = parts.get_mut(at) {
            let note: Value = json!({ "source": part.number, "error": error });
            part.eplan_variants.push(note.into());
        }
    }
    Ok(Edz { parts, files: Vec::new() })
}

/// Whether the place of a loss is the part: its number, alone or before a colon.
fn names(place: &str, part: &Part) -> bool {
    place.strip_prefix(part.number.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

#[cfg(test)]
mod tests;
