#![allow(unused_imports)]
use openecraft_core::plugs::*;
// uses of the module
use openecraft_i18n::tr_fmt;
use openecraft_core::model::*;
use openecraft_core::netlist::{pin_designation, Netlist};
use openecraft_core::parts::FnKind;
use openecraft_core::symbols::{Func, PinKind};
use openecraft_core::model::plugs::{Pin, PlugData};
use openecraft_core::geom::p;
use openecraft_core::ops::{self, PlaceCtx};
use openecraft_core::parts::{FunctionTemplate, Part, PartRef};
use openecraft_core::analysis::Analysis;

fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str, label: &str) -> u64 {
    let def = prj.symbol(key).unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst {
        id,
        sym: key.into(),
        pos: p(x, y),
        tag: tag.into(),
        label: label.into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(),
        ..Default::default()
    });
    id
}

fn wire(prj: &mut Project, x1: f32, y1: f32, x2: f32, y2: f32) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(x1, y1), b: p(x2, y2), ..Default::default() });
    id
}

/// +24V → pin pair -X10:1 → coil -K1 at x = 100.
fn pair_circuit(prj: &mut Project) -> (u64, u64) {
    sym(prj, "pot_24", 100.0, 76.0, "", "+24V");
    let w1 = wire(prj, 100.0, 80.0, 100.0, 96.0);
    sym(prj, "plug_pair", 100.0, 100.0, "-X10", "1");
    let w2 = wire(prj, 100.0, 104.0, 100.0, 116.0);
    sym(prj, "coil", 100.0, 120.0, "-K1", "");
    (w1, w2)
}

fn plug_part(number: &str, pins: usize) -> Part {
    Part { number: number.into(), functions: (1..=pins).map(|i| FunctionTemplate::new(FnKind::PlugPin, &i.to_string())).collect(), ..Default::default() }
}

fn assign(prj: &mut Project, tag: &str, part: Part) {
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: part.number.clone(), count: 1, total:false, ..Default::default() });
    prj.parts.push(part);
}

#[test]
fn pin_pairs_pass_the_potential_and_separate_the_connections() {
    let mut prj = Project::default();
    let (w1, w2) = pair_circuit(&mut prj);
    let nl = Netlist::build(&prj, true);
    let open = Netlist::build(&prj, false);
    assert_eq!(nl.net_of_wire(w2).unwrap().name, "+24V");
    assert_ne!(open.wire_net[&w1], open.wire_net[&w2]);
    let an = Analysis::build(&prj);
    let ends: Vec<(String, String)> = an.connections.iter().map(|c| (pin_designation(&prj, c.a), pin_designation(&prj, c.b))).collect();
    assert_eq!(ends, vec![("-X10:1".to_string(), "-K1:A1".to_string())]);
}

#[test]
fn male_and_female_pins_of_one_designation_are_mated() {
    let mut prj = Project::default();
    sym(&mut prj, "pot_24", 100.0, 76.0, "", "+24V");
    wire(&mut prj, 100.0, 80.0, 100.0, 96.0);
    sym(&mut prj, "plug_f", 100.0, 100.0, "-X10", "1");
    sym(&mut prj, "plug_m", 200.0, 100.0, "-X10", "1");
    let w = wire(&mut prj, 200.0, 104.0, 200.0, 116.0);
    sym(&mut prj, "coil", 200.0, 120.0, "-K1", "");
    let nl = Netlist::build(&prj, true);
    assert_eq!(nl.net_of_wire(w).unwrap().name, "+24V");
    // Mated, not placed twice.
    assert!(problems(&prj).is_empty());
    // A second male pin 1 is.
    sym(&mut prj, "plug_m", 300.0, 100.0, "-X10", "1");
    let msgs: Vec<String> = problems(&prj).into_iter().map(|x| x.0).collect();
    assert_eq!(msgs, vec!["-X10: pin 1 placed 2 times".to_string()]);
    let an = Analysis::build(&prj);
    assert!(!an.issues.iter().any(|i| i.message().contains("used more than once")));
}

#[test]
fn rows_show_both_sides_order_and_spare_pins() {
    let mut prj = Project::default();
    pair_circuit(&mut prj);
    sym(&mut prj, "plug_pair", 140.0, 100.0, "-X10", "2");
    let nl = Netlist::build(&prj, true);
    let open = Netlist::build(&prj, false);
    let r = rows(&prj, "-X10", &nl, &open);
    assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    assert_eq!((r[0].socket.as_str(), r[0].pin.as_str(), r[0].potential.as_str()), ("=+24V", "-K1:A1", "+24V"));
    move_pin(&mut prj, "-X10", "2", Some("1")).unwrap();
    assert_eq!(designations(&prj, "-X10"), ["2", "1"]);
    sort(&mut prj, "-X10");
    assert_eq!(designations(&prj, "-X10"), ["1", "2"]);

    assign(&mut prj, "-X10", plug_part("ACME.M12-4F", 4));
    assign(&mut prj, "-X10", plug_part("ACME.M12-4M", 4));
    assert_eq!(capacity(&prj, "-X10"), Some(4));
    let r = rows(&prj, "-X10", &nl, &open);
    assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "4"]);
    assert!(r[2].pins.is_empty() && r[3].function_text == "spare");
}

#[test]
fn placement_numbers_pins_per_plug() {
    let mut prj = Project::default();
    let mut ctx = PlaceCtx::default();
    let pair = prj.symbol("plug_pair").unwrap();
    let a = ops::new_symbol(&mut prj, 0, &ctx, &pair, p(100.0, 100.0), 0, false);
    assert_eq!((a.tag.as_str(), a.label.as_str()), ("-X1", "1"));
    ctx.remember(&prj, &a);
    prj.pages[0].symbols.push(a);
    let b = ops::new_symbol(&mut prj, 0, &ctx, &pair, p(120.0, 100.0), 0, false);
    assert_eq!((b.tag.as_str(), b.label.as_str()), ("-X1", "2"));
    prj.pages[0].symbols.push(b);
    // Single sided pins continue after the pairs.
    let male = prj.symbol("plug_m").unwrap();
    let m = ops::new_symbol(&mut prj, 0, &ctx, &male, p(140.0, 100.0), 0, false);
    assert_eq!(m.label, "3");
}

#[test]
fn a_pin_moves_before_another_or_to_the_end_and_a_new_one_takes_its_place_by_designation() {
    let mut prj = Project::default();
    for (i, label) in ["1", "2", "3"].into_iter().enumerate() {
        sym(&mut prj, "plug_pair", 100.0 + 40.0 * i as f32, 100.0, "-X10", label);
    }
    move_pin(&mut prj, "-X10", "3", Some("1")).unwrap();
    assert_eq!(designations(&prj, "-X10"), ["3", "1", "2"]);
    move_pin(&mut prj, "-X10", "1", None).unwrap();
    assert_eq!(designations(&prj, "-X10"), ["3", "2", "1"]);
    let before = prj.pages.clone();
    move_pin(&mut prj, "-X10", "2", Some("2")).unwrap();
    move_pin(&mut prj, "-X10", "1", None).unwrap();
    assert_eq!(prj.pages, before, "nothing to move");
    assert!(move_pin(&mut prj, "-X10", "9", None).unwrap_err().contains("No pin 9 on plug -X10"));
    assert!(move_pin(&mut prj, "-X10", "1", Some("9")).is_err());
    // A new pin 4 after 3, the last listed before it by designation; a new 0 first.
    sym(&mut prj, "plug_pair", 300.0, 100.0, "-X10", "4");
    sym(&mut prj, "plug_pair", 340.0, 100.0, "-X10", "0");
    assert_eq!(designations(&prj, "-X10"), ["0", "3", "4", "2", "1"]);
}

/// #561 review: a lettered pin not in the order goes after it, not after the highest number.
#[test]
fn a_new_pin_of_a_kind_not_listed_goes_last() {
    let mut prj = Project::default();
    for (i, label) in ["1", "2", "3", "PE"].into_iter().enumerate() {
        sym(&mut prj, "plug_pair", 100.0 + 40.0 * i as f32, 100.0, "-X10", label);
    }
    // An older file with the order 3, 1, 2: its pins are keyed in the order they were shown.
    prj.plugs.entry("-X10".into()).or_default().order = vec!["3".into(), "1".into(), "2".into()];
    prj.normalize();
    assert_eq!(designations(&prj, "-X10"), ["3", "1", "2", "PE"]);
}

/// +24V → female -X2:1 and a male -X3:1 → coil -K1; female -X2:2 and male -X3:2 → coil -K2.
/// Returns the wires at the coils.
fn two_plugs(prj: &mut Project) -> (u64, u64) {
    sym(prj, "pot_24", 100.0, 76.0, "", "+24V");
    wire(prj, 100.0, 80.0, 100.0, 96.0);
    sym(prj, "plug_f", 100.0, 100.0, "-X2", "1");
    sym(prj, "plug_f", 140.0, 100.0, "-X2", "2");
    sym(prj, "plug_m", 200.0, 100.0, "-X3", "1");
    let w1 = wire(prj, 200.0, 104.0, 200.0, 116.0);
    sym(prj, "coil", 200.0, 120.0, "-K1", "");
    sym(prj, "plug_m", 300.0, 100.0, "-X3", "2");
    let w2 = wire(prj, 300.0, 104.0, 300.0, 116.0);
    sym(prj, "coil", 300.0, 120.0, "-K2", "");
    (w1, w2)
}

fn net_name(prj: &Project, w: u64) -> String {
    Netlist::build(prj, true).net_of_wire(w).unwrap().name.clone()
}

/// E-08-098: a plug with another tag than its counterpart mates pin by pin once coupled.
#[test]
fn a_plug_coupled_to_its_counterpart_joins_the_potential_pin_by_pin() {
    let mut prj = Project::default();
    let (w1, w2) = two_plugs(&mut prj);
    assert_ne!(net_name(&prj, w1), "+24V");
    couple(&mut prj, "-X2", "-X3").unwrap();
    assert_eq!((counterpart(&prj, "-X2").as_deref(), counterpart(&prj, "-X3").as_deref()), (Some("-X3"), Some("-X2")));
    assert_eq!(coupled(&prj), [("-X2".to_string(), "-X3".to_string())]);
    assert_eq!(net_name(&prj, w1), "+24V");
    assert_ne!(net_name(&prj, w2), "+24V", "pin 2 mates with pin 2 only");
    assert!(problems(&prj).is_empty());
    // The other side of each pin is the counterpart's.
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let r = rows(&prj, "-X3", &nl, &open);
    assert_eq!((r[0].socket.as_str(), r[0].pin.as_str(), r[0].potential.as_str()), ("=+24V", "-K1:A1", "+24V"));
    assert_eq!(r[0].pins.len(), 1, "the counterpart's pins are not its own");
    // The queries of the editor join them too.
    let mut q = openecraft_core::netlist::queries::NetQueries::default();
    q.sync(&prj);
    assert!(q.netlists(&prj).0 == nl);
    // A sort of the pins and a rename keep the coupling.
    move_pin(&mut prj, "-X2", "2", Some("1")).unwrap();
    sort(&mut prj, "-X2");
    assert_eq!(counterpart(&prj, "-X3").as_deref(), Some("-X2"));
    ops::rename_device(&mut prj, "-X3", "-X4");
    assert_eq!(counterpart(&prj, "-X2").as_deref(), Some("-X4"));
    assert_eq!(net_name(&prj, w1), "+24V");
    q.sync(&prj);
    assert!(q.netlists(&prj).0 == Netlist::build(&prj, true));

    assert_eq!(uncouple(&mut prj, "-X4").as_deref(), Some("-X2"));
    assert_eq!((counterpart(&prj, "-X2"), counterpart(&prj, "-X4")), (None, None));
    assert!(prj.plugs.get("-X2").is_none() && prj.plugs.get("-X4").is_none(), "empty rows go");
    assert_ne!(net_name(&prj, w1), "+24V");
    q.sync(&prj);
    assert!(q.netlists(&prj).0 == Netlist::build(&prj, true));
    assert_eq!(uncouple(&mut prj, "-X4"), None);
}

#[test]
fn coupling_to_another_plug_uncouples_the_former_counterpart() {
    let mut prj = Project::default();
    two_plugs(&mut prj);
    sym(&mut prj, "plug_m", 400.0, 100.0, "-X5", "1");
    couple(&mut prj, "-X2", "-X3").unwrap();
    couple(&mut prj, "-X5", "-X2").unwrap();
    assert_eq!((counterpart(&prj, "-X2").as_deref(), counterpart(&prj, "-X3")), (Some("-X5"), None));
    assert!(problems(&prj).is_empty());
}

#[test]
fn a_plug_is_not_coupled_to_a_strip_or_itself_and_a_one_way_coupling_is_reported() {
    let mut prj = Project::default();
    let (w1, _) = two_plugs(&mut prj);
    sym(&mut prj, "term", 400.0, 100.0, "-X1", "1");
    assert!(couple(&mut prj, "-X2", "-X1").unwrap_err().contains("No plug -X1"));
    assert!(couple(&mut prj, "-X1", "-X2").unwrap_err().contains("No plug -X1"));
    assert!(couple(&mut prj, "-X2", "-X2").unwrap_err().contains("own counterpart"));
    assert!(prj.plugs.is_empty());

    couple(&mut prj, "-X2", "-X3").unwrap();
    prj.plugs.get_mut("-X3").unwrap().mate = None;
    let msgs: Vec<String> = problems(&prj).into_iter().map(|x| x.0).collect();
    assert_eq!(msgs, ["-X2: counterpart -X3 is not coupled back"]);
    assert_ne!(net_name(&prj, w1), "+24V", "only plugs coupled both ways mate");
    // A counterpart that is no plug, and one that is gone.
    prj.plugs.get_mut("-X2").unwrap().mate = prj.device_id("-X1");
    let msgs: Vec<String> = problems(&prj).into_iter().map(|x| x.0).collect();
    assert_eq!(msgs, ["-X2: counterpart -X1 is no plug"]);
    prj.plugs.get_mut("-X2").unwrap().mate = Some(9999);
    let msgs: Vec<String> = problems(&prj).into_iter().map(|x| x.0).collect();
    assert_eq!(msgs, ["-X2: the counterpart plug no longer exists"]);
}

#[test]
fn deleting_a_coupled_plug_is_reported_once_and_uncoupling_clears_both_rows() {
    let mut prj = Project::default();
    two_plugs(&mut prj);
    couple(&mut prj, "-X2", "-X3").unwrap();
    prj.pages[0].symbols.retain(|s| s.tag != "-X3");
    prj.sync_device_ids();
    let msgs: Vec<String> = problems(&prj).into_iter().map(|x| x.0).collect();
    assert_eq!(msgs, ["-X2: the counterpart plug no longer exists"], "the deleted plug's row is not reported");
    assert_eq!(uncouple(&mut prj, "-X2"), None);
    assert!(prj.plugs.is_empty(), "both rows are cleared");
    assert!(problems(&prj).is_empty());
}

#[test]
fn a_coupled_plug_is_saved_in_format_11_and_read_back() {
    let mut prj = Project::default();
    two_plugs(&mut prj);
    assert!(prj.file_format() < openecraft_core::model::NEWEST_FORMAT);
    couple(&mut prj, "-X2", "-X3").unwrap();
    assert_eq!(prj.file_format(), openecraft_core::model::NEWEST_FORMAT);
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(counterpart(&back, "-X2").as_deref(), Some("-X3"));
    assert_eq!(coupled(&back), coupled(&prj));
}
