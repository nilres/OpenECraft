use openecraft_analysis::{builtin_analysis, checked_analysis};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::spare_ends::{apply, plan, Plan};
use openecraft_core::testkit::Kit;
use openecraft_core::{line, placement_ops, strips};

const CABLE: &str = "-W1";

/// The cable -W1 of the cores `cores` between the strips -X1 and -X2, the first `wired` of them drawn
/// from the bottom of the terminals of -X1 to the top of those of -X2.
fn two_strips(cores: &str, wired: usize) -> Project {
    let mut k = Kit::new();
    k.cable(CABLE, cores, "1.5 mm²", 5.0);
    for (i, core) in cores.split(' ').take(wired).enumerate() {
        let (x, label) = (60.0 + 20.0 * i as f32, (i + 1).to_string());
        let (a, b) = (k.sym("term", x, 60.0, "-X1", &label), k.sym("term", x, 150.0, "-X2", &label));
        let id = k.wire_at((a, 1), (b, 0));
        let w = k.prj.pages[0].wires.iter_mut().find(|w| w.id == id).unwrap();
        w.set_cable(CABLE);
        w.core = core.into();
    }
    let mut prj = k.prj;
    line::migrate(&mut prj);
    prj
}

fn planned(prj: &Project) -> Result<Plan, String> {
    plan(prj, &connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false)), CABLE)
}

fn run(prj: &mut Project) -> Plan {
    let plan = planned(prj).unwrap();
    apply(prj, CABLE, &plan).unwrap();
    plan
}

fn labels(prj: &Project, strip: &str) -> Vec<String> {
    strips::all_terminals(prj, strip).into_iter().map(|t| t.label).collect()
}

/// The rows of a report.
fn report(prj: &Project, kind: ReportKind) -> Vec<Vec<String>> {
    let an = builtin_analysis(prj);
    openecraft_analysis::reports::table(prj, &an, kind).rows
}

/// The acceptance case of the roadmap: two of four cores wired give two spare terminals per strip.
#[test]
fn the_free_cores_get_a_spare_terminal_on_both_strips() {
    let mut prj = two_strips("1 2 3 GNYE", 2);
    let done = run(&mut prj);
    assert_eq!(done.strips, ["-X1", "-X2"]);
    assert_eq!(done.cores.iter().map(|c| (c.core.as_str(), c.pe)).collect::<Vec<_>>(), [("3", false), ("GNYE", true)]);
    for strip in ["-X1", "-X2"] {
        assert_eq!(labels(&prj, strip), ["1", "2", "3", "4"], "{strip}");
        let new: Vec<&str> = prj.unplaced_functions().filter(|s| s.tag == strip).map(|s| s.sym.as_str()).collect();
        assert_eq!(new, ["term", strips::PE_SYMBOL], "{strip}");
    }
    let on: Vec<(String, [String; 2])> = line::unplaced(&prj).into_iter().map(|u| (u.core, u.tags)).collect();
    let tags = || ["-X1".to_string(), "-X2".to_string()];
    assert_eq!(on, [("3".to_string(), tags()), ("GNYE".to_string(), tags())]);
    // The drawn cores are as they were, and a second run finds none free.
    assert_eq!(connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false)).iter().filter(|c| c.cable == CABLE).count(), 2);
    assert!(planned(&prj).unwrap().cores.is_empty());
}

/// On the side of the strip where the cable lands: the bottom of -X1, the top of -X2.
#[test]
fn the_new_terminals_take_the_side_of_the_cable() {
    let mut prj = two_strips("1 2", 1);
    run(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let last = |strip| strips::rows(&prj, strip, &nl, &open).pop().unwrap();
    let (a, b) = (last("-X1"), last("-X2"));
    assert!(a.external.is_empty() && a.internal.starts_with("-X2:2"), "{a:?}");
    assert!(b.internal.is_empty() && b.external.starts_with("-X1:2"), "{b:?}");
}

/// A cable on the external side of a terminal with swapped sides is on that side of the new ones too.
#[test]
fn a_drawn_terminal_with_swapped_sides_gives_the_side_the_cable_has() {
    let mut prj = two_strips("1 2", 1);
    let id = strips::terminals(&prj, "-X1")[0].id;
    strips::swap_sides(&mut prj, "-X1", &[id]).unwrap();
    run(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let rows = strips::rows(&prj, "-X1", &nl, &open);
    assert_eq!(rows.len(), 2);
    for (row, to) in rows.iter().zip(["-X2:1", "-X2:2"]) {
        assert!(row.internal.is_empty() && row.external.starts_with(to), "{row:?}");
    }
}

#[test]
fn a_shield_core_stays_free_and_is_named() {
    let mut prj = two_strips("1 2 SH", 1);
    let done = run(&mut prj);
    assert_eq!((done.cores.len(), done.shields), (1, vec!["SH".to_string()]));
    assert!(prj.cable(CABLE).unwrap().core_row("SH").is_none_or(|r| r.connection.is_none()));
}

/// In the order of the strip the new terminals stand last, whatever the designations before them.
#[test]
fn the_new_terminals_stand_at_the_end() {
    let mut prj = two_strips("1 2 3", 2);
    prj.pages[0].symbols.iter_mut().filter(|s| s.tag == "-X1" && s.label == "2").for_each(|s| s.label = "PE".into());
    run(&mut prj);
    assert_eq!(labels(&prj, "-X1"), ["1", "PE", "2"]);
    assert_eq!(labels(&prj, "-X2"), ["1", "2", "3"]);
}

#[test]
fn a_cable_not_between_two_strips_is_refused() {
    let problem = |prj: &Project| planned(prj).unwrap_err();
    assert!(problem(&two_strips("1 2", 0)).contains("no core connects"));
    let mut prj = two_strips("1 2 3", 2);
    prj.pages[0].symbols.iter_mut().filter(|s| s.tag == "-X2" && s.label == "2").for_each(|s| s.set_tag("-X3"));
    assert!(problem(&prj).contains("several pairs"));
    let mut prj = two_strips("1 2", 1);
    prj.pages[0].symbols.iter_mut().for_each(|s| { s.set_tag("-X1"); });
    assert!(problem(&prj).contains("both ends"));
}

/// The reports name the terminals of a spare core and still call it a reserve; the check has nothing to say.
#[test]
fn the_reports_show_the_spare_terminals() {
    let mut prj = two_strips("1 2", 1);
    let free = report(&prj, ReportKind::CableDiagram);
    assert_eq!(free[1][2..5], ["reserve", "", ""]);
    run(&mut prj);
    let row = &report(&prj, ReportKind::CableDiagram)[1];
    assert!(row[2].starts_with("-X1:2") && row[3].starts_with("-X2:2") && row[4] == "reserve", "{row:?}");
    let used = &report(&prj, ReportKind::CableOverview)[0][2];
    assert_eq!(used, "1/2", "a spare core is not in use");
    let not_drawn = |prj: &Project| checked_analysis(prj).issues.iter().filter(|i| i.message().contains("not drawn")).count();
    assert_eq!(not_drawn(&prj), 0);
    // Placed but not wired, the core is reported like any other that is not drawn.
    for (i, id) in prj.unplaced_functions().map(|s| s.id).collect::<Vec<_>>().into_iter().enumerate() {
        placement_ops::place_unplaced(&mut prj, id, 0, p(200.0, 60.0 + 90.0 * i as f32), 0, false).unwrap();
    }
    assert_eq!(not_drawn(&prj), 1);
}

/// The terminals keep their ids: placed and wired, the connection is on the core at once.
#[test]
fn placed_and_wired_the_connection_is_on_its_core() {
    let mut prj = two_strips("1 2", 1);
    run(&mut prj);
    let ids: Vec<u64> = prj.unplaced_functions().map(|s| s.id).collect();
    for (id, y) in ids.iter().zip([60.0, 150.0]) {
        placement_ops::place_unplaced(&mut prj, *id, 0, p(200.0, y), 0, false).unwrap();
    }
    let at = |id: u64, pin: usize| {
        let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let pts = [at(ids[0], 1), at(ids[1], 0)];
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: pts[0], b: pts[1], ..Default::default() });
    let found = connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    let c = found.iter().find(|c| c.wires.iter().any(|w| w.1 == id)).unwrap();
    assert_eq!((c.cable.as_str(), c.core.as_str()), (CABLE, "2"));
}

#[test]
fn deleting_a_spare_terminal_frees_its_core() {
    let mut prj = two_strips("1 2 3", 1);
    run(&mut prj);
    let id = prj.unplaced_functions().next().unwrap().id;
    placement_ops::delete_unplaced(&mut prj, id).unwrap();
    let carried = |core: &str| prj.cable(CABLE).unwrap().core_row(core).unwrap().connection.is_some();
    assert_eq!((carried("1"), carried("2"), carried("3")), (true, false, true));
}
