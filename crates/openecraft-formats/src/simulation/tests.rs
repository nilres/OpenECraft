use super::*;
use openecraft_core::simulation::Circuit;

fn relay() -> (Project, Analysis) {
    let prj = openecraft_core::sample::example("self_holding_relay").unwrap();
    let an = openecraft_analysis::builtin_analysis(&prj);
    (prj, an)
}

/// The page of the first symbol of a device.
fn page_of(run: &Run, tag: &str) -> usize {
    let c = run.circuit();
    c.elements[c.devices[c.find_device(tag).unwrap()].elements[0]].page
}

#[test]
fn the_pdf_has_the_pages_chosen_in_the_colours_of_the_live_state() {
    let (prj, an) = relay();
    let run = Run::new(Circuit::build(&prj, &an.netlist));
    let page = page_of(&run, "-K1");
    let pdf = pages_pdf(&run, &prj, &an, &[page]);
    assert!(pdf.starts_with("%PDF-1.4") && pdf.contains("/Count 1"));
    assert_ne!(pdf, crate::pdf::document_pages(&prj, &an, &[page]));
}
