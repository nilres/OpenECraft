//! Accessories entered on a terminal strip (roadmap F08.4): parts on the rail at a place of their
//! own, beside the end brackets, end plates and jumpers that come from the terminal parts. Each
//! stands beside a terminal and goes with it wherever the terminal moves.

use super::is_zero;
use serde::{Deserialize, Serialize};

/// An accessory on the rail beside a terminal of the strip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StripAccessory {
    /// Part number.
    pub part: String,
    /// ID of the terminal symbol it stands beside, with its whole block; 0: of none, at the end of
    /// the strip.
    #[serde(skip_serializing_if = "is_zero")]
    pub terminal: u64,
    /// Before the terminal instead of after it (without a terminal: at the start of the strip).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub before: bool,
}

/// The accessories `list` on the new IDs `ids` gives for the old ones; one of a terminal it does not
/// map is left out.
pub fn remapped(list: &[StripAccessory], ids: impl Fn(u64) -> Option<u64>) -> Vec<StripAccessory> {
    let one = |a: &StripAccessory| Some(StripAccessory { terminal: if a.terminal == 0 { 0 } else { ids(a.terminal)? }, ..a.clone() });
    list.iter().filter_map(one).collect()
}
