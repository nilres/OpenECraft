//! Import of EPLAN projects.
//!
//! A project backup (`.zw1`) is a 7-Zip archive with the tables of the project ([`eod`]) and its symbol libraries.
//! [`project`] makes pages, functions, connections, cables and parts of the tables. An export archive (`.epdz`) has a
//! database of its objects ([`manifest`]) and the drawing of each page as SVG ([`svg`]); [`export`] makes a project of
//! them.

pub mod archive;
pub mod autoconnect;
pub mod automation;
pub mod definitions;
pub mod e3d;
pub mod eod;
pub mod export;
pub mod graphics;
pub mod import;
pub mod layout;
pub mod manifest;
pub mod plc;
pub mod project;
mod pxf;
mod report;
pub mod settings;
pub mod svg;
pub mod symbols;
