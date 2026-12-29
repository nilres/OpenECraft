//! What a code on a label or a list of the workshop stands for: the wires and the items of the panel layout it names,
//! for the field of the assistants that takes a scanned code.

use crate::analysis::Analysis;
use crate::harness::{self, HarnessWire};
use crate::harness_export::wire_id;
use crate::model::Project;
use openecraft_core::panel::PanelItem;

/// The code as it is compared: without blanks at its ends and characters a scanner sends around it.
fn cleaned(code: &str) -> String {
    code.trim_matches(|c: char| c.is_whitespace() || c.is_control()).to_lowercase()
}

/// Whether `code` names the device or connection point `tag`: as a whole, or from a `-` on without its structure.
fn names(tag: &str, code: &str) -> bool {
    let tag = tag.trim().to_lowercase();
    !tag.is_empty() && (tag == code || code.starts_with('-') && tag.strip_suffix(code).is_some_and(|structure| !structure.contains('-')))
}

/// The device of a connection point such as `-K1:A1`.
fn device(point: &str) -> &str {
    point.rsplit_once(':').map_or(point, |(device, _)| device)
}

/// The first kind of `kinds` that has a hit in `all`: a number that is also a part of something else means the number.
fn first_kind<T>(all: &[T], kinds: &[&dyn Fn(&T) -> bool]) -> Vec<usize> {
    let hits = |kind: &&dyn Fn(&T) -> bool| all.iter().enumerate().filter(|(_, x)| kind(x)).map(|(i, _)| i).collect::<Vec<_>>();
    kinds.iter().map(hits).find(|v| !v.is_empty()).unwrap_or_default()
}

/// The routed wires (indices of `an.wiring`) a code stands for: the ID of a wire in the lists for wire machines, else
/// its number, else a connection point of it, else a device it goes to.
pub fn wires(prj: &Project, an: &Analysis, code: &str) -> Vec<usize> {
    let code = cleaned(code);
    if code.is_empty() {
        return Vec::new();
    }
    // As a GUID; in a project without an ID the wires have none.
    let plain = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let id = plain(&code);
    if id.len() == 32 {
        let with_id = harness::panel_wires(prj, an).into_iter().find(|(_, key)| plain(&wire_id(prj, &HarnessWire { key: *key, ..Default::default() })) == id);
        if let Some(i) = with_id.and_then(|(w, _)| an.wiring.iter().position(|x| std::ptr::eq(x, w))) {
            return vec![i];
        }
    }
    first_kind(
        &an.wiring,
        &[
            &|w| w.number.trim().to_lowercase() == code,
            &|w| names(&w.from, &code) || names(&w.to, &code),
            &|w| names(device(&w.from), &code) || names(device(&w.to), &code),
        ],
    )
}

/// The items of the panel layout (enclosure and id) a code stands for: a device by its tag, else the items of a part
/// by its number.
pub fn items(prj: &Project, code: &str) -> Vec<(usize, u64)> {
    let code = cleaned(code);
    if code.is_empty() {
        return Vec::new();
    }
    let all: Vec<(usize, &PanelItem)> = prj.layout.enclosures.iter().enumerate().flat_map(|(e, x)| x.items.iter().map(move |i| (e, i))).collect();
    let found = first_kind(&all, &[&|(_, i)| names(&i.tag, &code), &|(_, i)| i.part.trim().to_lowercase() == code]);
    found.into_iter().map(|i| (all[i].0, all[i].1.id)).collect()
}

#[cfg(test)]
mod tests;
