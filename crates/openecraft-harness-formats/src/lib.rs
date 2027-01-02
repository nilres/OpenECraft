//! Harness exchange files of a project of openecraft-core: KBL (VDA 4964), the harness interface (JSON, wire processing list) and the files of wire processing machines (Komax, Schleuniger, Rittal); the wires and items a scanned code of the workshop stands for.

use openecraft_core::{analysis, export3d, harness, model, netlist, panel, parts, plugs, production, routing3d, xml, zip};
#[cfg(test)]
use openecraft_core::{options, sample, testkit};

pub mod kbl;
pub mod harness_export;
pub mod wire_machines;
pub mod wire_record;
mod wire_way;
pub mod workshop_code;
