//! What a symbol is in its device: a coil, a contact, a terminal. Names of its connections and its lines have to say
//! the same, and a contact needs another symbol of its device it belongs to; everything else is a device of its own.

use crate::page::{Page, Segment};
use crate::symbols::Group;
use crate::tags::Tagged;
use openecraft_core::symbols::ContactKind;
use openecraft_import::model::Function;
use std::collections::HashSet;

/// A blade leaves the direction of the sheet by at least this much, in millimetres, on both axes.
const SLANT: f64 = 0.5;

/// What the names of a symbol say it may be.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Named {
    Coil,
    /// Of the control circuit, by the second digit.
    Contact(ContactKind),
    /// Contacts of the main circuit, those of a contactor or a breaker.
    Poles,
}

fn named(names: &[String]) -> Option<Named> {
    let mut names: Vec<&str> = names.iter().map(|n| n.trim()).collect();
    names.sort_unstable();
    if names == ["A1", "A2"] {
        return Some(Named::Coil);
    }
    // `1/L1` and `1` are the same connection of a main circuit.
    let mut numbers: Vec<u32> = names.iter().map(|n| n.split_once('/').map_or(*n, |n| n.0).parse().ok()).collect::<Option<_>>()?;
    numbers.sort_unstable();
    if numbers.iter().all(|n| (1..=6).contains(n)) {
        let pairs = numbers.chunks(2).all(|p| p.len() == 2 && p[0] % 2 == 1 && p[1] == p[0] + 1);
        return (pairs && !numbers.is_empty()).then_some(Named::Poles);
    }
    let place = numbers.first().map(|n| n / 10).filter(|p| *p > 0 && numbers.iter().all(|n| n / 10 == *p))?;
    let digits: Vec<u32> = numbers.iter().map(|n| n % 10).collect();
    match digits[..] {
        [1, 2] => Some(Named::Contact(ContactKind::Nc)),
        [3, 4] => Some(Named::Contact(ContactKind::No)),
        [1, 2, 4] => Some(Named::Contact(ContactKind::Changeover)),
        // Those of an overload relay; elsewhere the digits mean a delay, on or off.
        [5, 6] if place == 9 => Some(Named::Contact(ContactKind::Nc)),
        [7, 8] if place == 9 => Some(Named::Contact(ContactKind::No)),
        _ => None,
    }
}

fn has_blade(page: &Page, g: &Group) -> bool {
    g.paths.iter().flat_map(|k| &page.paths[*k].segments).any(|s| matches!(s, Segment::Line(a, b) if (a[0] - b[0]).abs() >= SLANT && (a[1] - b[1]).abs() >= SLANT))
}

/// The devices with a coil, and those with a symbol that is no contact.
#[derive(Default)]
pub struct Devices {
    coils: HashSet<String>,
    whole: HashSet<String>,
}

impl Devices {
    pub fn add(&mut self, t: &Tagged) {
        if t.tag.is_empty() {
            return;
        }
        match named(&t.names) {
            Some(Named::Coil) => {
                self.coils.insert(t.tag.clone());
                self.whole.insert(t.tag.clone());
            }
            Some(Named::Contact(_)) => {}
            _ if t.names.iter().any(|n| !n.is_empty()) => {
                self.whole.insert(t.tag.clone());
            }
            _ => {}
        }
    }

    pub fn function(&self, page: &Page, g: &Group, t: &Tagged) -> Function {
        match named(&t.names) {
            Some(Named::Coil) => Function::Coil,
            Some(Named::Contact(kind)) if self.whole.contains(&t.tag) && has_blade(page, g) => Function::Contact(kind),
            Some(Named::Poles) if self.coils.contains(&t.tag) && has_blade(page, g) => Function::Contact(ContactKind::MainNo),
            _ => Function::Main,
        }
    }
}

#[cfg(test)]
mod tests;
