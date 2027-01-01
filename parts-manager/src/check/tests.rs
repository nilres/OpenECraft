use super::*;
use openecraft_parts::quality;

fn part(number: &str) -> Part {
    let rest = number.split_once('.').map_or(number, |(_, rest)| rest);
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), order_number: rest.into(), type_number: rest.into(), erp_number: "100".into(), ..Default::default() }
}

/// The acceptance of F15.6: a reference to nothing, an empty property and an ERP number given twice, one finding each.
#[test]
fn the_parts_are_checked_while_the_window_is_open() {
    let parts = [Part { accessories: vec!["ACME.9".into()], ..part("ACME.1") }, part("ACME.2"), Part { description: String::new(), erp_number: String::new(), ..part("ACME.3") }];
    let makers = Manufacturers::default();
    let mut check = Check::default();
    check.run(&parts, &makers);
    assert!(check.found.is_empty() && check.marks().is_empty());
    check.open = true;
    check.run(&parts, &makers);
    let found: Vec<(&str, &str)> = check.found.iter().map(|(n, f)| (n.as_str(), f.check)).collect();
    assert_eq!(found, [("ACME.1", "reference"), ("ACME.1", "system_number"), ("ACME.2", "system_number"), ("ACME.3", "part")]);
    assert_eq!(check.counts(), (1, 3));
    assert_eq!(check.marks()["ACME.3"].0, Mark::Error);
    assert_eq!((check.marks()["ACME.1"].0, check.marks()["ACME.1"].1.len()), (Mark::Warning, 2));
    // A check left out.
    check.without.insert("system_number".into());
    check.run(&parts, &makers);
    assert_eq!(check.found.len(), 2);
    assert!(!check.marks().contains_key("ACME.2"));
}

#[test]
fn the_window_draws_and_closing_it_ends_the_check() {
    let parts = [Part { accessories: vec!["ACME.9".into()], ..part("ACME.1") }];
    let mut check = Check { open: true, ..Default::default() };
    check.run(&parts, &Manufacturers::default());
    let ctx = egui::Context::default();
    let mut shown = (None, false);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| shown = check.window(&ui.ctx().clone(), None));
    out.textures_delta.clear();
    assert_eq!(shown, (None, false));
    check.open = false;
    check.run(&parts, &Manufacturers::default());
    assert!(check.found.is_empty() && check.marks().is_empty());
}

#[test]
fn every_check_of_a_library_can_be_left_out() {
    let named: Vec<&str> = CHECKS.iter().map(|(name, _)| *name).collect();
    assert_eq!(named, [quality::CHECKS, library::CHECKS].concat());
}
