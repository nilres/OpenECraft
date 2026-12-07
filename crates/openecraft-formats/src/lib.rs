//! The 3D exports of OpenECraft (glTF, STEP, IGES, IFC, JT, Parasolid XT) and the registry entries of
//! the built-in exports and importers (`exporters`, `importers`): core's lists with the entries of the
//! format crates (PDF, DWG, KiCad, FreeCAD, AutomationML, the harness formats, Elektroplanung) at
//! their places. They read what `openecraft-core` holds (the project, its analysis and the drawing
//! code) and core never refers back, so that a server that draws nothing builds without them.

use openecraft_core::{ext, params};
use openecraft_dwg::dwg;
use openecraft_epr::epr;
use openecraft_pdf::pdf;

pub mod export3d;
pub mod exporters;
pub mod importers;
pub mod simulation;
