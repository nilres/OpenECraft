//! Headless project model of OpenECraft, shared by the editor and the command line /
//! MCP front end: pages, symbols, devices, netlist, checks, reports, panel layout and
//! the SVG / DXF export. Contains no UI code. PDF, DWG and the 3D exchange files are in
//! `openecraft-formats`.
#![cfg_attr(not(test), warn(clippy::too_many_lines))]

pub use openecraft_base::{
    format_lang, formula, fsys, geom, issue, keywords, parallel, params, qr, raster, sexpr, sort_key, table, ttf, units, wallscan, xlsx, xml, zip,
};
pub use openecraft_model::{block_format, changes, checks, devdesc, document, draw, engine, frame, functions, graphics, history, identity, model, mounting, names, objectid, options, parts, properties, props, schema, sections, settings_scheme, snap_lines, solidcraft, structure, symbols, symlib, text, translation, working_copy};

pub mod archive;
pub mod assembly;
pub mod arrange;
pub mod climate;
pub mod collab;
pub mod compare;
pub mod config;
pub mod cross_select;
pub mod analysis;
pub mod cabledef;
pub mod conndef;
pub mod device_boxes;
pub mod dxf;
pub mod dxf_header;
pub mod electrical;
pub mod electrofluid;
pub mod emc;
pub mod ext;
pub mod field;
pub mod export3d;
pub mod exporters;
pub mod fluid;
pub mod forms;
pub mod grid;
pub mod grips;
pub mod harness;
pub mod index;
pub mod installation;
pub mod inspection;
pub mod references;
pub mod letter_codes;
pub mod loads;
pub mod macros;
pub mod macro_boxes;
pub mod manufacturing;
pub mod marking;
pub mod modelview;
pub mod netlist;
pub mod numbering;
pub mod ops;
pub mod page_templates;
pub mod panel;
pub mod nailboard;
pub mod page_select;
pub mod preplanning;
pub mod pinout;
pub mod plotstyle;
pub mod plc;
pub mod plc_hw;
pub mod plugs;
pub mod potentials;
pub mod process;
pub mod project_templates;
pub mod project_wizard;
pub mod projects;
pub mod production;
pub mod protection;
pub mod render;
pub mod report_blocks;
pub mod report_queries;
pub mod review;
pub mod revision;
pub mod routing;
pub mod routing3d;
pub mod rules;
pub mod safety;
pub mod search;
pub mod page_tree;
pub mod share;
pub mod sample;
pub mod shortcircuit;
pub mod simulation;
pub mod singleline;
pub mod sizing;
pub mod spatial;
pub mod storage;
pub mod store;
pub mod strips;
pub mod structure_boxes;
pub mod subproject;
pub mod svg;
pub mod symbol_image;
pub mod tables;
pub mod verify;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
pub mod unplaced;
pub mod wirenum;
pub mod wiring;
