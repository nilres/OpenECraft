//! The position numbers of the bill of materials (roadmap F13.13): kept by part number, so that a line keeps its number
//! when parts are added or removed. How they are given is `openecraft_analysis::bill::numbers`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where the position numbers begin again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Restart {
    /// One count for the whole bill.
    #[default]
    Never,
    Manufacturer,
    ProductGroup,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BillNumbers {
    pub restart: Restart,
    /// The number by part number. One of a part the bill no longer has stays reserved until all are given anew.
    pub numbers: BTreeMap<String, u32>,
}

impl BillNumbers {
    /// Nothing is stored: the report counts its lines.
    pub fn is_empty(&self) -> bool {
        self.numbers.is_empty()
    }
}
