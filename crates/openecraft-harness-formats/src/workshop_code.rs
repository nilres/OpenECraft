//! What a code on a label or a list of the workshop stands for: the wires and the items of the panel layout it names,
//! for the field of the assistants that takes a scanned code.

use crate::analysis::Analysis;
use crate::harness::HarnessWire;
use crate::harness_export::wire_id;
use crate::model::Project;
use crate::netlist::pin_designation;

/// A code without what a scanner adds: blanks and control characters at its ends, and the identifier of its kind of
/// barcode in front (`]C1`, `]Q3`).
fn cleaned(code: &str) -> &str {
    let code = code.trim_matches(|c: char| c.is_whitespace() || c.is_control());
    match code.as_bytes() {
        [b']', kind, modifier, _, ..] if kind.is_ascii_alphabetic() && modifier.is_ascii_alphanumeric() => code[3..].trim_start(),
        _ => code,
    }
}

/// Whether `code` names the device or connection point `tag`: as a whole, or from a `-` on without its structure.
fn names(tag: &str, code: &str) -> bool {
    !tag.is_empty() && (tag == code || (code.starts_with('-') && tag.strip_suffix(code).is_some_and(|structure| !structure.contains(['-', ':']))))
}

/// Whether `code` names the connection point `point`, or the terminal or device it belongs to: `-X1:3:a` is at `-X1:3`
/// and at `-X1`.
fn is_at(point: &str, code: &str) -> bool {
    names(point, code) || point.match_indices(':').any(|(i, _)| names(&point[..i], code))
}

/// What `hits` finds for the code as it is written, else for any upper and lower case: some barcodes and scanners have
/// capitals only.
fn in_either_case<T>(code: &str, hits: impl Fn(&str, fn(&str) -> String) -> Vec<T>) -> Vec<T> {
    let exact = hits(code, |s| s.trim().to_string());
    if exact.is_empty() { hits(&code.to_lowercase(), |s| s.trim().to_lowercase()) } else { exact }
}

/// The routed wire with the ID `code` of the lists for wire machines ([`wire_id`]).
fn with_id(prj: &Project, an: &Analysis, code: &str) -> Option<usize> {
    let plain = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let id = plain(code);
    if id.len() != 32 {
        return None;
    }
    let c = an.connections.iter().find(|c| plain(&wire_id(prj, &HarnessWire { key: c.key, cable: c.cable.clone(), core: c.core.clone(), ..Default::default() })) == id)?;
    let (a, b) = (pin_designation(prj, c.a), pin_designation(prj, c.b));
    an.wiring.iter().position(|w| w.cable == c.cable && ((w.from == a && w.to == b) || (w.from == b && w.to == a)))
}

/// The routed wires (indices of `an.wiring`) a code stands for: the ID of a wire in the lists for wire machines, else
/// its number, else a connection point, terminal or device it goes to.
pub fn wires(prj: &Project, an: &Analysis, code: &str) -> Vec<usize> {
    let code = cleaned(code);
    if code.is_empty() {
        return Vec::new();
    }
    if let Some(wire) = with_id(prj, an, code) {
        return vec![wire];
    }
    in_either_case(code, |code, text| {
        let all = 0..an.wiring.len();
        let numbered: Vec<usize> = all.clone().filter(|&i| text(&an.wiring[i].number) == code).collect();
        if numbered.is_empty() {
            all.filter(|&i| is_at(&text(&an.wiring[i].from), code) || is_at(&text(&an.wiring[i].to), code)).collect()
        } else {
            numbered
        }
    })
}

/// The items of the panel layout (enclosure and id) a code stands for: a device by its tag, else the items of a part
/// by its number.
pub fn items(prj: &Project, code: &str) -> Vec<(usize, u64)> {
    let code = cleaned(code);
    if code.is_empty() {
        return Vec::new();
    }
    let all = || prj.layout.enclosures.iter().enumerate().flat_map(|(e, x)| x.items.iter().map(move |i| (e, i)));
    in_either_case(code, |code, text| {
        let tagged: Vec<(usize, u64)> = all().filter(|(_, i)| names(&text(&i.tag), code)).map(|(e, i)| (e, i.id)).collect();
        if tagged.is_empty() {
            all().filter(|(_, i)| text(&i.part) == code).map(|(e, i)| (e, i.id)).collect()
        } else {
            tagged
        }
    })
}

#[cfg(test)]
mod tests;
