//! Data of `crate::plugs` that the project file holds (see `docs/architecture.md`).


use super::{natural_cmp, Project};
use crate::symbols::PinKind;
use serde::{Deserialize, Serialize};

/// Plug data beyond the placed pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlugData {
    /// Pin designations in plug order of an older file or clip: turned into the keys of the
    /// pins on load (`model::terminal_order::upgrade`), so empty in a project read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The device id ([`crate::Project::device_id`]) of the counterpart plug, whose pins mate
    /// with the pins of the same designation (E-08-098); set on both plugs by
    /// `plugs::couple`. A rename of either plug keeps the coupling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mate: Option<u64>,
}

/// A plug pin symbol as placed in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub page: usize,
    pub sym: usize,
    pub id: u64,
    pub label: String,
    pub kind: PinKind,
}

/// The tag of the counterpart plug of `plug` (E-08-098), as its row names it; also one coupled
/// one way only or no plug any more (`plugs::problems` reports those).
pub fn counterpart(prj: &Project, plug: &str) -> Option<String> {
    let id = prj.plugs.get(plug)?.mate?;
    prj.names.tag_of(id).map(String::from)
}

/// The plugs coupled both ways, each pair once (the smaller tag first): their pins of the same
/// designation mate.
pub fn coupled(prj: &Project) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for (tag, _) in prj.plugs.iter() {
        if let Some(other) = counterpart(prj, tag) {
            if natural_cmp(tag, &other).is_lt() && counterpart(prj, &other).as_deref() == Some(tag.as_str()) {
                v.push((tag.clone(), other));
            }
        }
    }
    v
}
