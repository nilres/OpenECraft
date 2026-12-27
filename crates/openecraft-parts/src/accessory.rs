//! Accessories: parts that only work together with the parts they fit (auxiliary and
//! signal contacts, shunt trips, contact blocks). A main part lists its accessories
//! ([`Part::accessories`]), an accessory the parts it fits ([`Part::fits`]); either
//! side makes a pair, so one accessory can serve many main parts and the data of a
//! manufacturer can add an accessory without changing its main parts.

use crate::{natural_cmp, Part};
use serde::{Deserialize, Serialize};

/// Where an accessory sits on the part it is attached to; also read in lower case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AccessoryMount {
    /// In front if it is not wider than the main part (auxiliary contact blocks),
    /// otherwise not drawn.
    #[default]
    #[serde(alias = "auto")]
    Auto,
    /// Snapped onto the front of the main part.
    #[serde(alias = "front")]
    Front,
    /// Next to the main part on the rail, on its left.
    #[serde(alias = "left")]
    Left,
    /// Next to the main part on the rail, on its right.
    #[serde(alias = "right")]
    Right,
    /// Not mounted on the main part (keys, markers, covers in the box).
    #[serde(alias = "loose")]
    Loose,
    /// Under the main part, which sits on it: mounting bases and modules (the
    /// component modules of a distribution system), busbar adapters, relay sockets.
    #[serde(alias = "behind")]
    Behind,
    /// Built into the main part, in one of its accessory slots: releases and
    /// auxiliary switches of circuit breakers; its terminals are on the main part.
    #[serde(alias = "inside")]
    Inside,
}

impl AccessoryMount {
    pub const ALL: [AccessoryMount; 7] = [
        AccessoryMount::Auto,
        AccessoryMount::Front,
        AccessoryMount::Left,
        AccessoryMount::Right,
        AccessoryMount::Loose,
        AccessoryMount::Behind,
        AccessoryMount::Inside,
    ];

    pub fn title(self) -> &'static str {
        match self {
            AccessoryMount::Auto => "Automatic",
            AccessoryMount::Front => "On the front",
            AccessoryMount::Left => "On the left side",
            AccessoryMount::Right => "On the right side",
            AccessoryMount::Loose => "Not mounted",
            AccessoryMount::Behind => "Under the part (base)",
            AccessoryMount::Inside => "Built into the part",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            AccessoryMount::Auto => "auto",
            AccessoryMount::Front => "front",
            AccessoryMount::Left => "left",
            AccessoryMount::Right => "right",
            AccessoryMount::Loose => "loose",
            AccessoryMount::Behind => "behind",
            AccessoryMount::Inside => "inside",
        }
    }

    pub fn from_key(key: &str) -> Option<AccessoryMount> {
        let key = key.trim();
        if key.is_empty() {
            return Some(AccessoryMount::Auto);
        }
        AccessoryMount::ALL.into_iter().find(|m| m.key().eq_ignore_ascii_case(key) || format!("{m:?}").eq_ignore_ascii_case(key))
    }

    pub fn is_auto(&self) -> bool {
        *self == AccessoryMount::Auto
    }

    /// Mounted beside the main part, taking room on the rail.
    pub fn is_side(self) -> bool {
        matches!(self, AccessoryMount::Left | AccessoryMount::Right)
    }
}

/// What a part record is to the shared accessory lists (roadmap F13.4). A list is a record of its own
/// among the parts: its number is the key the parts refer to in their accessories, its description the
/// name shown, its components are the accessories in it with their quantities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessoryList {
    /// A part, no list.
    #[default]
    No,
    /// A list to choose from: when it is required, one of its accessories has to be chosen.
    Choice,
    /// A list inserted complete: when it is required, all its accessories come with the part.
    Complete,
}

impl AccessoryList {
    pub fn is_no(&self) -> bool {
        *self == AccessoryList::No
    }

    /// The name in files and command results, empty for a part.
    pub fn key(self) -> &'static str {
        match self {
            AccessoryList::No => "",
            AccessoryList::Choice => "choice",
            AccessoryList::Complete => "complete",
        }
    }

    pub fn from_key(key: &str) -> AccessoryList {
        [AccessoryList::Choice, AccessoryList::Complete].into_iter().find(|l| l.key().eq_ignore_ascii_case(key.trim())).unwrap_or_default()
    }
}

/// The product group of the accessory lists in the part trees.
pub const LIST_GROUP: &str = "Accessory lists";

/// What the key of an accessory list begins with, so that a reference to a list whose record is not at
/// hand is not taken for a part.
pub const LIST_KEY: &str = "LIST.";

/// A new accessory list with the key `number` and the name `name`.
pub fn new_list(number: String, name: &str) -> Part {
    Part { number, description: name.to_string(), group: LIST_GROUP.to_string(), accessory_list: AccessoryList::Choice, ..Default::default() }
}

/// Whether accessories can be given to `part`: not to an accessory or an accessory list.
pub fn can_hold(part: &Part) -> bool {
    !part.accessory && !part.is_accessory_list()
}

/// The accessories of the list `list` with their quantities (at least 1 each).
pub fn list_positions(list: &Part) -> impl Iterator<Item = (&str, u32)> {
    list.components.iter().map(|c| (c.number.as_str(), c.quantity.round().clamp(1.0, 9999.0) as u32))
}

/// [`fits`], also when `accessory` is in one of the accessory lists of `main`, which `find` looks up.
pub fn fits_with<'a>(accessory: &Part, main: &Part, find: &dyn Fn(&str) -> Option<&'a Part>) -> bool {
    fits(accessory, main) || main.accessories.iter().filter_map(|n| find(n)).any(|l| l.is_accessory_list() && list_positions(l).any(|(n, _)| n == accessory.number))
}

/// True if `accessory` fits `main`: the main part lists it or it lists the main part.
pub fn fits(accessory: &Part, main: &Part) -> bool {
    accessory.number != main.number && (main.accessories.iter().any(|a| a == &accessory.number) || accessory.fits.iter().any(|m| m == &main.number))
}

/// The accessories of `main` among `parts`: those it lists, in its order, then those
/// that list it, by number. What a part that is an accessory itself lists is left out ([`can_hold`]).
pub fn accessories_of<'a>(parts: impl IntoIterator<Item = &'a Part>, main: &Part) -> Vec<&'a Part> {
    let mut listed: Vec<&Part> = Vec::new();
    let mut others: Vec<&Part> = Vec::new();
    for p in parts {
        if listed.iter().chain(&others).any(|q| q.number == p.number) || !fits(p, main) || (!can_hold(main) && !p.fits.contains(&main.number)) {
            continue;
        }
        if main.accessories.contains(&p.number) {
            listed.push(p);
        } else {
            others.push(p);
        }
    }
    listed.sort_by_key(|p| main.accessories.iter().position(|a| a == &p.number));
    others.sort_by(|a, b| natural_cmp(&a.number, &b.number));
    listed.extend(others);
    listed
}

/// The parts among `parts` that `accessory` fits, also through an accessory list among them, by number.
pub fn mains_of<'a>(parts: impl IntoIterator<Item = &'a Part>, accessory: &Part) -> Vec<&'a Part> {
    let parts: Vec<&Part> = parts.into_iter().collect();
    let lists: Vec<&str> = parts.iter().filter(|l| l.is_accessory_list() && list_positions(l).any(|(n, _)| n == accessory.number)).map(|l| l.number.as_str()).collect();
    let mut v: Vec<&Part> = Vec::new();
    for p in parts {
        if (fits(accessory, p) || p.accessories.iter().any(|n| lists.contains(&n.as_str()))) && !v.iter().any(|q| q.number == p.number) {
            v.push(p);
        }
    }
    v.sort_by(|a, b| natural_cmp(&a.number, &b.number));
    v
}

#[cfg(test)]
mod tests;
