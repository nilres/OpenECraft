//! Projects of Elektroplanung (.epr) read as a project of openecraft-core: the container, its records, the symbols and floor plans.

use openecraft_core::{frame, geom, installation, model, panel, structure, symbols, symlib};
#[cfg(test)]
use openecraft_core::{analysis, forms, issue, netlist, svg};

pub mod epr;
