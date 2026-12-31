use openecraft_analysis::{builtin_analysis, checked_analysis};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::spare_ends::{apply, plan, Plan, Use};
use openecraft_core::testkit::Kit;
use openecraft_core::{line, placement_ops, strips, terminal_gen};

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
    plan(prj, &connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false)), CABLE, None, Use::New)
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

/// New terminals of `strip` on no page, and their ids.
fn spare(prj: &mut Project, strip: &str, designations: &str) -> Vec<u64> {
    let had: Vec<u64> = prj.unplaced_functions().map(|s| s.id).collect();
    terminal_gen::generate(prj, strip, &terminal_gen::Pattern::read(designations, 1, true).unwrap()).unwrap();
    prj.unplaced_functions().map(|s| s.id).filter(|id| !had.contains(id)).collect()
}

/// Puts the free cores on the free terminals of the strips.
fn on_free(prj: &mut Project) -> Plan {
    let plan = plan(prj, &connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false)), CABLE, None, Use::Free).unwrap();
    apply(prj, CABLE, &plan).unwrap();
    plan
}

/// Spare terminals the strips have take the cores: a protective one only a protective core.
#[test]
fn free_cores_take_the_free_terminals_of_their_kind() {
    let mut prj = two_strips("1 2 3 GNYE", 1);
    for strip in ["-X1", "-X2"] {
        spare(&mut prj, strip, "9PE, 7");
    }
    let before = prj.unplaced_functions().count();
    let done = on_free(&mut prj);
    let got: Vec<_> = done.cores.iter().map(|c| (c.core.as_str(), c.terminals.clone())).collect();
    assert_eq!(got, [("2", ["7".to_string(), "7".to_string()]), ("GNYE", ["9PE".to_string(), "9PE".to_string()])]);
    assert_eq!(done.without, ["3"], "no third terminal");
    assert_eq!(prj.unplaced_functions().count(), before, "none is made");
    let on: Vec<(String, [String; 2])> = line::unplaced(&prj).into_iter().map(|u| (u.core, u.tags)).collect();
    assert_eq!(on.iter().map(|u| u.0.as_str()).collect::<Vec<_>>(), ["2", "GNYE"]);
    let again = on_free(&mut prj);
    assert!(again.cores.is_empty() && again.without == ["3"], "a terminal with a core is not free");
}

#[test]
fn a_terminal_on_a_jumper_or_on_one_strip_only_is_not_free() {
    let mut prj = two_strips("1 2", 1);
    spare(&mut prj, "-X1", "5");
    assert_eq!(on_free(&mut prj).without, ["2"], "-X2 has none");
    let ids = spare(&mut prj, "-X2", "5, 6");
    let pin = |symbol| JumperEnd { symbol, ..Default::default() };
    prj.strips.entry("-X2".into()).or_default().links.push(JumperLink { a: pin(ids[0]), b: pin(999_999), ..Default::default() });
    assert_eq!(on_free(&mut prj).cores[0].terminals, ["5".to_string(), "6".to_string()]);
}

/// Lays the cable from one strip to the other.
fn lay(prj: &mut Project, strips: [&str; 2], terminals: Use) -> Result<Plan, String> {
    let plan = plan(prj, &connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false)), CABLE, Some(strips), terminals)?;
    apply(prj, CABLE, &plan)?;
    Ok(plan)
}

/// A predefined cable without a drawn connection goes between two strips, and its reports say where.
#[test]
fn a_predefined_cable_is_laid_between_two_strips() {
    let mut prj = two_strips("1 2 GNYE", 0);
    for (i, strip) in ["-X1", "-X2"].into_iter().enumerate() {
        let mut k = Kit::new();
        k.prj = prj;
        k.sym("term", 60.0, 60.0 + 90.0 * i as f32, strip, "1");
        prj = k.prj;
    }
    assert!(planned(&prj).unwrap_err().contains("name the two strips"));
    let findings = |prj: &Project| checked_analysis(prj).issues.iter().map(|i| i.message()).collect::<Vec<_>>();
    let had = findings(&prj);
    let done = lay(&mut prj, ["-X2", "-X1"], Use::New).unwrap();
    assert_eq!(done.cores.iter().map(|c| c.terminals.clone()).collect::<Vec<_>>(), [["2", "2"], ["3", "3"], ["4", "4"]].map(|t| t.map(String::from)));
    let overview = |prj: &Project| report(prj, ReportKind::CableOverview)[0].clone();
    // Source and target by the rules of the project, whatever the way it was laid.
    assert_eq!(overview(&prj)[5..7], ["-X1", "-X2"]);
    assert_eq!(overview(&prj)[2], "0/3");
    let row = &report(&prj, ReportKind::CableDiagram)[0];
    assert!(row[2].starts_with("-X1:2") && row[3].starts_with("-X2:2"), "{row:?}");
    let new: Vec<String> = findings(&prj).into_iter().filter(|m| !had.contains(m)).collect();
    // The sizing of a cable without a drawn connection is not verified, and says so.
    assert!(matches!(&new[..], [one] if one.contains("not verified")), "{new:#?}");
    // Exchanged on demand, and the strips are known from now on.
    prj.cables[0].exchange_ends = true;
    assert_eq!(overview(&prj)[5..7], ["-X2", "-X1"]);
    prj.cables[0].cores = "1 2 GNYE 4".into();
    let more = run(&mut prj);
    assert_eq!((more.cores.len(), more.strips), (1, ["-X2".to_string(), "-X1".to_string()]));
}

/// It leaves at the bottom and arrives at the top; on free terminals every core runs the same way round.
#[test]
fn a_laid_cable_takes_free_terminals_and_the_usual_sides() {
    let mut prj = two_strips("1 2", 0);
    // The ids of the terminals are in another order on the two strips.
    let mut ids = Vec::new();
    for (strip, label) in [("-X1", "1"), ("-X2", "1"), ("-X2", "2"), ("-X1", "2")] {
        ids.extend(spare(&mut prj, strip, label));
    }
    let done = lay(&mut prj, ["-X1", "-X2"], Use::Free).unwrap();
    assert_eq!((done.cores.len(), prj.unplaced_functions().count()), (2, 4));
    let cable = line::unplaced(&prj);
    let ends = openecraft_core::spare_ends::ends_of(&prj, &cable, CABLE, &[]);
    assert!(ends.iter().all(|(_, [a, b])| a.starts_with("-X1") && b.starts_with("-X2")), "{ends:?}");
    for u in &cable {
        for ((_, pin), tag) in u.ends.iter().zip(&u.tags) {
            assert_eq!(*pin, usize::from(tag == "-X1"), "bottom of -X1, top of -X2");
        }
    }
}

#[test]
fn naming_the_strips_settles_a_cable_on_several_and_refuses_what_is_none() {
    let mut prj = two_strips("1 2 3", 2);
    prj.pages[0].symbols.iter_mut().filter(|s| s.tag == "-X2" && s.label == "2").for_each(|s| s.set_tag("-X3"));
    assert!(lay(&mut prj, ["-X1", "-X9"], Use::New).unwrap_err().contains("-X9"));
    assert!(lay(&mut prj, ["-X1", "-X1"], Use::New).unwrap_err().contains("both ends"));
    let done = lay(&mut prj, ["-X1", "-X3"], Use::New).unwrap();
    assert_eq!(done.cores.iter().map(|c| c.core.as_str()).collect::<Vec<_>>(), ["3"]);
    assert_eq!(labels(&prj, "-X3"), ["2", "3"]);
}

/// A motor -M1 beside the cable, which no connection draws, and the strip -X1.
fn motor_beside(cores: &str) -> Project {
    let mut k = Kit::new();
    k.prj = two_strips(cores, 0);
    k.sym("motor3", 60.0, 150.0, "-M1", "");
    k.sym("term", 60.0, 60.0, "-X1", "1");
    k.prj
}

/// A motor cable: every core on a connection point, the protective one on PE, the rest of the cores named.
#[test]
fn a_predefined_cable_is_laid_from_a_strip_to_a_device() {
    let mut prj = motor_beside("1 2 3 4 GNYE");
    let done = lay(&mut prj, ["-X1", "-M1"], Use::New).unwrap();
    let got: Vec<_> = done.cores.iter().map(|c| (c.core.as_str(), c.terminals[0].as_str(), c.terminals[1].as_str())).collect();
    assert_eq!(got, [("1", "2", "U1"), ("2", "3", "V1"), ("3", "4", "W1"), ("GNYE", "5", "PE")]);
    assert_eq!(done.without, ["4"]);
    assert_eq!(labels(&prj, "-X1"), ["1", "2", "3", "4", "5"], "no terminal for the core left");
    assert_eq!(report(&prj, ReportKind::CableOverview)[0][5..7], ["-X1", "-M1"]);
    let row = &report(&prj, ReportKind::CableDiagram)[0];
    assert!(row[2].starts_with("-X1:2") && row[3] == "-M1:U1", "{row:?}");
    assert_eq!(checked_analysis(&prj).issues.iter().filter(|i| i.message().contains("not drawn")).count(), 0);
    // The points are taken now, and the terminal once placed and wired carries the core.
    assert!(lay(&mut prj, ["-X1", "-M1"], Use::New).unwrap().cores.is_empty());
    let ends = |prj: &Project| report(prj, ReportKind::CableOverview)[0][5..7].to_vec();
    let laid = ends(&prj);
    let id = prj.unplaced_functions().next().unwrap().id;
    placement_ops::place_unplaced(&mut prj, id, 0, p(200.0, 60.0), 0, false).unwrap();
    let at = |tag: &str, id: Option<u64>, pin: usize| {
        let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag && id.is_none_or(|id| s.id == id)).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let u1 = prj.pages[0].symbols.iter().find(|s| s.tag == "-M1").unwrap().pins.iter().position(|l| l == "U1").unwrap();
    let pts = [at("-X1", Some(id), 1), at("-M1", None, u1)];
    let wire = prj.new_id();
    prj.pages[0].wires.push(Wire { id: wire, a: pts[0], b: pts[1], ..Default::default() });
    let found = connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    assert_eq!(found.iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().core, "1");
    assert_eq!(ends(&prj), laid, "drawn, it keeps its source and target");
}

#[test]
fn a_wired_connection_point_is_left_out_and_one_end_is_a_strip() {
    let mut prj = motor_beside("1 2");
    let motor = prj.pages[0].symbols.iter().find(|s| s.tag == "-M1").unwrap();
    let u1 = motor.pins.iter().position(|l| l == "U1").unwrap();
    let a = prj.symbol("motor3").unwrap().pin_world(u1, motor.pos, motor.rot, motor.mirror);
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b: p(a.x, a.y - 5.0), ..Default::default() });
    assert!(lay(&mut prj, ["-M1", "-Q9"], Use::New).unwrap_err().contains("-Q9"));
    let mut k = Kit::new();
    k.prj = prj;
    k.sym("motor3", 160.0, 150.0, "-M2", "");
    let mut prj = k.prj;
    assert!(lay(&mut prj, ["-M1", "-M2"], Use::New).unwrap_err().contains("has to be a terminal strip"));
    spare(&mut prj, "-X1", "7");
    let done = lay(&mut prj, ["-M1", "-X1"], Use::Free).unwrap();
    assert_eq!(done.cores.iter().map(|c| c.terminals.clone()).collect::<Vec<_>>(), [["V1".to_string(), "7".to_string()]]);
    assert_eq!(done.without, ["2"], "the strip has one free terminal");
}
