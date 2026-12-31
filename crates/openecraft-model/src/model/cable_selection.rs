//! The preselection list of the automatic cable selection (roadmap F09.9): the cable parts a project
//! takes, in their order, and the cores to leave free. Part of the wire settings, so that it goes
//! along with them to other projects and into settings schemes.

use serde::{Deserialize, Serialize};

/// The settings of the automatic cable selection.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CableSelection {
    /// The parts to choose from, the first that fits; empty: every cable part.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<CableChoice>,
    /// Cores to leave free.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub spares: u32,
    /// Only for cables with at least this many cores in use.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub spares_from: u32,
}

impl CableSelection {
    pub fn is_default(&self) -> bool {
        *self == CableSelection::default()
    }
}

/// An entry of the preselection list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CableChoice {
    /// The part number.
    pub part: String,
    /// The highest voltage it is taken for, in volts; 0: that of the part, unlimited without one.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub max_voltage: f32,
}
