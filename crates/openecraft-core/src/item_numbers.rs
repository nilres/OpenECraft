//! The item numbers of the shipped library items (roadmap 3.7): each kind by the default
//! scheme of `item_schemes`. Symbols have frozen numbers, function definitions a column of
//! their table; the numbers of the other kinds follow from what an item is (paper size and
//! orientation of a plot frame, product groups of a part, name of a property). Numbers are
//! derived and never stored, so project files do not change.

use crate::item_number::ItemNumber;
use crate::model::ReportKind;
use crate::{forms, frame, functions, item_schemes, letter_codes, page_templates, panel, properties, props, symbols};

/// The kinds with shipped items, in the order of `list_numbering_schemes`.
pub const KINDS: &[&str] = &[
    "symbol", "function_definition", "part", "plot_frame", "report_form", "macro", "property", "title_block", "page_template", "report_scheme", "property_scheme", "letter_scheme", "numbering_scheme",
];

/// `<kind>.<n>` for the items of a kind named by a list.
fn counted(kind: &str, names: impl IntoIterator<Item = String>) -> Vec<(String, ItemNumber)> {
    names.into_iter().enumerate().filter_map(|(i, name)| Some((name, ItemNumber::from_segments([kind.to_string(), (i + 1).to_string()])?))).collect()
}

/// The number of a macro: the levels of its category path (`/` between them), then its name.
pub fn macro_number(category: &str, name: &str) -> Option<ItemNumber> {
    ItemNumber::from_segments(category.split('/').map(str::trim).filter(|s| !s.is_empty()).chain([name.trim()]))
}

/// The number of a part: top group, product group and subgroup (EPLAN's numbers,
/// `openecraft_parts::productgroups`, `0` for none), then the part number.
pub fn part_number(part: &openecraft_parts::Part) -> Option<ItemNumber> {
    let c = openecraft_parts::productgroups::classify(part);
    ItemNumber::from_segments([c.top_group.to_string(), c.group.to_string(), c.subgroup.to_string(), part.number.clone()])
}

/// The shipped items of a kind with their numbers, by key (name, key or part number) in
/// number order; an unknown kind has none.
pub fn shipped(kind: &str) -> Vec<(String, ItemNumber)> {
    let mut out: Vec<(String, ItemNumber)> = match kind {
        "symbol" => symbols::library().iter().filter_map(|d| Some((d.key.to_string(), item_schemes::symbol_number(d.key)?.clone()))).collect(),
        "function_definition" => functions::builtin().iter().filter_map(|d| Some((d.key.clone(), ItemNumber::parse(functions::number(&d.key)?)?))).collect(),
        "part" => openecraft_parts::bundled::default_parts().iter().filter_map(|p| Some((p.number.clone(), part_number(p)?))).collect(),
        "plot_frame" => {
            let frames = frame::builtin();
            frames
                .iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    let n = frames[..i].iter().filter(|g| g.paper == f.paper && g.landscape == f.landscape).count() + 1;
                    let orientation = if f.landscape { "landscape" } else { "portrait" };
                    Some((f.name.clone(), ItemNumber::from_segments([format!("{:?}", f.paper), orientation.to_string(), n.to_string()])?))
                })
                .collect()
        }
        "report_form" => ReportKind::ALL.iter().filter_map(|k| Some((k.name().to_string(), ItemNumber::from_segments([k.name(), "1"])?))).collect(),
        "macro" => panel::macros::BUILTIN.iter().filter_map(|name| Some((name.to_string(), macro_number("panel", name)?))).collect(),
        "property" => properties::builtin().iter().filter_map(|p| Some((p.key.clone(), ItemNumber::parse(&p.key).or_else(|| ItemNumber::from_segments([p.key.as_str()]))?))).collect(),
        "title_block" => counted(kind, forms::builtin().into_iter().map(|f| f.name)),
        "page_template" => counted(kind, page_templates::builtin().into_iter().map(|t| t.name)),
        "property_scheme" => counted(kind, props::builtin_schemes().iter().map(|s| s.name.clone())),
        "letter_scheme" => counted(kind, letter_codes::BUILTIN.iter().map(|s| s.0.to_string())),
        "numbering_scheme" => counted(kind, item_schemes::builtin().iter().map(|s| s.kind.to_string())),
        _ => Vec::new(),
    };
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// The number of a shipped item.
pub fn item_number(kind: &str, key: &str) -> Option<ItemNumber> {
    match kind {
        "symbol" => item_schemes::symbol_number(key).cloned(),
        "function_definition" => ItemNumber::parse(functions::number(key)?),
        _ => shipped(kind).into_iter().find(|(k, _)| k == key).map(|(_, n)| n),
    }
}

#[cfg(test)]
mod tests;
