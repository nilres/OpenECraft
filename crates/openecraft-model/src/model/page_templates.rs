//! Data of `crate::page_templates` that the project file holds (see `docs/architecture.md`).


use super::PageKind;
use super::ops::Clip;
use super::structure::Dt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageTemplate {
    pub name: String,
    pub kind: PageKind,
    /// The page type (`Page::type_key`); empty: the built-in type of its kind.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub type_key: String,
    /// Plot frame; empty = the project default.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub frame: String,
    /// Title block; empty = the project default.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_block: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Drawing scale of the page (real length per millimetre).
    #[serde(skip_serializing_if = "super::is_unit")]
    pub scale: f32,
    /// Grid size of the page in mm (`Page::grid`); 0: none of its own.
    #[serde(skip_serializing_if = "super::no_grid_size", deserialize_with = "super::grid_size")]
    pub grid: f32,
    pub structure: Dt,
    /// Initial editable page properties, including fields of imported frames.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String,String>,
    /// Items placed on the new page (positions kept).
    pub content: Clip,
}

impl Default for PageTemplate {
    fn default() -> Self {
        PageTemplate {
            name: String::new(),
            kind: PageKind::Schematic,
            type_key: String::new(),
            frame: String::new(),
            title_block: String::new(),
            description: String::new(),
            scale: 1.0,
            grid: 0.0,
            structure: Dt::default(),
            values: Default::default(),
            content: Clip::default(),
        }
    }
}
