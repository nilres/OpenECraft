//! Data of `crate::ops` that the project file holds (see `docs/architecture.md`).

use super::*;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub magic: String,
    /// Explicit insertion point for imported window macros.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<P>,
    /// Structure of the page the clip was copied from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assignment: String,
    pub function: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub installation: String,
    pub location: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub other: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub product: String,
    pub symbols: Vec<SymbolInst>,
    /// Definitions needed when this clip is inserted into another project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub symbol_defs: super::symlib::SymbolList,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub devices: BTreeMap<String, DeviceData>,
    /// Explicit literal accessory articles to add when extending an existing device.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub device_part_additions: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// Cable definitions owned by this clip, with their catalog references.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cables: Vec<Cable>,
    /// Strip data of the copied terminals: their order, jumpers and levels.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub strips: BTreeMap<String, StripData>,
    /// Pin order of the copied plug pins.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plugs: BTreeMap<String, super::plugs::PlugData>,
    /// Cards of the copied PLC points and the stations they are plugged into.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plc_cards: BTreeMap<String, PlcCard>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plc_stations: Vec<super::plc_hw::Station>,
    pub wires: Vec<Wire>,
    pub texts: Vec<TextItem>,
    pub shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageItem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conn_defs: Vec<ConnDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cable_defs: Vec<CableDef>,
    #[serde(skip)]
    pub(crate) symbol_cache: crate::symlib::SymbolCache,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub junctions: Vec<Junction>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure_boxes: Vec<super::structure::StructureBox>,
}
