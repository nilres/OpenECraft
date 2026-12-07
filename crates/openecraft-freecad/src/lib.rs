//! Exchange with FreeCAD: the panel layout as a FreeCAD macro and device positions read from a FreeCAD document.

use openecraft_core::{export3d, model, panel, xml, zip};
#[cfg(test)]
use openecraft_core::{analysis, sample};
#[cfg(test)]
use openecraft_integration::integration;

pub mod freecad;
