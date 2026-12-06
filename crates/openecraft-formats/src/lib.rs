//! The output and exchange formats of OpenECraft that hold heavy dependencies: PDF (with the
//! fonts it embeds), DWG (`acadrust`) and the 3D exports (glTF, STEP, IGES, IFC, JT, Parasolid XT),
//! and the registry entries of the built-in exports (`exporters`). They are read from
//! `openecraft-core` (the project, its analysis and the drawing code) and are kept out of it, so
//! that a server that draws nothing builds without them.

pub mod dwg;
pub mod export3d;
pub mod exporters;
pub mod pdf;
pub mod simulation;
