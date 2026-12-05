//! Still pictures of a simulation as PDF: the pages with the live state
//! (`openecraft_core::simulation::snapshot` draws them as SVG).

use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::simulation::live::{self, Live};
use openecraft_core::simulation::Run;
use std::collections::HashMap;

/// The pages `sel` (indices in project order) with the live state as PDF.
pub fn pages_pdf(run: &Run, prj: &Project, an: &Analysis, sel: &[usize]) -> String {
    let states: HashMap<usize, Live> = sel.iter().map(|&i| (i, live::page(run, prj, &an.netlist, i))).collect();
    crate::pdf::document_pages_drawn(prj, an, sel, &|i| states[&i].opts(), &|d, i| live::draw(d, &states[&i], None))
}

#[cfg(test)]
mod tests;
