//! Enterprise integration of a project of openecraft-core: ERP, PLM and MCAD connectors, their field mappings, the bill of materials as data and the checks of the integration settings.

use openecraft_core::{analysis, issue, model, netlist, panel, parts, structure, wiring};
use openecraft_freecad::freecad;
use openecraft_kicad::kicad;
#[cfg(test)]
use openecraft_core::sample;

pub mod integration;
