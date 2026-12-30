//! EDZ import of OpenECraft: EPLAN Data Portal archives. An EDZ file is a 7-Zip
//! archive with a `manifest.xml` and the items of its packages below `items/<type>/`:
//! EPLAN parts XML (part, connection points, drilling pattern, manufacturer), pictures
//! and macros. The parts are read with [`openecraft_parts::from_eplan_documents`];
//! pictures and macros are returned as files of their parts. The parts carry the
//! decoded 2D macro representations alongside their original EMA attachments and a
//! small copy of their picture ([`picture`]). Enclosure packages of configurators (ZIP
//! archives with a bill of materials, an EPLAN macro and a STEP model) are read by
//! [`package`]; what any other ZIP archive holds is decided by [`zipped`], which the
//! front ends call for every ZIP archive that is no EDZ file. What an import made
//! of a file, for the dialog after it and for a bug report, is told by [`report`].

mod aasx;
mod archive;
mod drawing;
pub mod folder;
pub mod layout;
pub mod master_data;
pub mod package;
pub mod picture;
mod portal;
pub mod report;
mod views;
mod wscad;
pub mod zipped;

pub use archive::{import, is_edz, is_macro, read, text as decode_text, unpack_to, Edz, EdzFile, IN_MEMORY, MACRO_EXTENSIONS};
