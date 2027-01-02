//! Import of sPlan 8 drawings (`.spl8`).
//!
//! The file holds drawn objects only: no connection points and no nets. [`analysis`] reads them from the geometry.

pub mod analysis;
pub mod file;
pub mod source;
