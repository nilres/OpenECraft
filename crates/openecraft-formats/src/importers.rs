//! The built-in importers as registry entries ([`Importer`]): project files of other
//! programs that are opened as a project of their own. The front ends offer them next
//! to the importers of plugins.

use crate::ext::{Imported, Importer, Registry};
use crate::params::{optional, Kind, Param};
use openecraft_i18n::tr_const;

const FIT: Param = optional("fit", Kind::Bool, tr_const!("Scale sheets whose drawing is larger than the drawing area of the page down to fit"));

const ROOMS: Param = optional("rooms", Kind::Bool, tr_const!("Build the floor plans of the sheets as a building with levels and rooms in the layout, with their doors and devices; such a sheet becomes the installation plan page of its level"));
const PLAN_SCALE: Param = optional("plan_scale", Kind::Num, tr_const!("Scale of the floor plans, 1 : n (default: what a text of the sheet says, such as M 1:50, else 50)"));

/// The built-in importers.
pub fn builtin() -> Vec<Importer> {
    let mut reg = Registry::default();
    reg.importer_with("epr", tr_const!("Elektroplanung project (.epr)"), &["epr"], vec![FIT, ROOMS, PLAN_SCALE], |bytes, a| {
        let options = crate::epr::Options { fit: a.flag("fit"), rooms: a.flag("rooms"), plan_scale: a.num("plan_scale").unwrap_or(0.0) };
        crate::epr::import_with(bytes, options).map(|i| Imported { project: i.project, left_out: i.left_out })
    })
    .notes(crate::epr::notes);
    reg.importer_with("epj", tr_const!("EPLAN project export (.epj)"), &["epj"], vec![], |bytes, _| {
        crate::epj::import(bytes).map(|i| Imported { project: i.project, left_out: i.left_out })
    });
    reg.importers
}

#[cfg(test)]
mod tests;
