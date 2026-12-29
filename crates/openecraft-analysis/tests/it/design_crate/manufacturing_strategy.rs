use openecraft_core::manufacturing::strategy::*;
// uses of the module
use openecraft_core::manufacturing::machines::{Machine, ToolKind};
use openecraft_core::model::Project;
use openecraft_core::panel::{Face, ItemKind};
use openecraft_core::model::manufacturing::{Method, OpKind, Strategy};
use openecraft_core::manufacturing::machines::{builtin, find};
use openecraft_core::panel::{Enclosure, PanelItem};
use openecraft_core::sample::demo_project;

fn project() -> Project {
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    let item = |id, kind, x, y, w, h, round, face| PanelItem { id, kind, x, y, w, h, d: 30.0, round, face, ..Default::default() };
    e.items.push(item(1, ItemKind::Rail, 50.0, 100.0, 400.0, 35.0, false, Face::Plate));
    e.items.push(item(2, ItemKind::Cutout, 100.0, 300.0, 22.5, 22.5, true, Face::Door));
    e.items.push(item(3, ItemKind::Cutout, 300.0, 300.0, 92.0, 92.0, false, Face::Door));
    e.items.push(item(4, ItemKind::Cutout, 300.0, 500.0, 60.0, 40.0, false, Face::Door));
    prj.layout.enclosures.push(e);
    prj
}

fn machine(id: &str) -> Machine {
    builtin().into_iter().find(|m| m.id == id).unwrap()
}

#[test]
fn drilling_and_tapping_on_a_machining_centre() {
    let prj = project();
    let m = machine("drill_mill_iso");
    let p = plan(&prj, 0, Face::Plate, &m, &Strategy::default());
    let holes = openecraft_core::production::holes_on(&prj.layout.enclosures[0], &prj.parts, Face::Plate).len();
    assert_eq!(p.count("drill"), holes);
    assert_eq!(p.count("tap"), holes);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    // Drills first, then taps; numbered in order.
    let first_tap = p.ops.iter().position(|o| o.kind.key() == "tap").unwrap();
    assert!(p.ops[..first_tap].iter().all(|o| o.kind.key() == "drill"));
    assert!(p.ops.iter().enumerate().all(|(i, o)| o.seq == i + 1));
    assert_eq!(p.tool_changes, 2);
    assert!(p.time > 0.0 && p.travel > 0.0);
    // Without tapping the threads are reported.
    let s = Strategy { tap: false, ..Default::default() };
    let p = plan(&prj, 0, Face::Plate, &m, &s);
    assert_eq!(p.count("tap"), 0);
    assert_eq!(p.problems.len(), 1);
}

#[test]
fn openings_are_milled_or_punched() {
    let prj = project();
    let mill = plan(&prj, 0, Face::Door, &machine("drill_mill_iso"), &Strategy::default());
    assert_eq!(mill.count("mill_circle"), 1);
    assert_eq!(mill.count("mill_rect"), 2);
    assert!(mill.milled > 0.0);
    let punch = machine("punch_turret");
    let p = plan(&prj, 0, Face::Door, &punch, &Strategy::default());
    // Ø22.5 and 92 x 92 have their punch, 60 x 40 is nibbled.
    assert_eq!(p.count("punch"), 2);
    assert_eq!(p.count("nibble"), 1);
    let op = p.ops.iter().find(|o| o.item == 4).unwrap();
    let OpKind::Nibble { hits } = &op.kind else { panic!() };
    assert!(hits.len() > 4);
    assert!(hits.iter().all(|h| (h.x - op.pos.x).abs() <= 30.0 && (h.y - op.pos.y).abs() <= 20.0));
    // Contour strategy: everything nibbled.
    let s = Strategy { cutouts: Method::Contour, ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &punch, &s);
    assert_eq!((p.count("punch"), p.count("nibble")), (0, 3));
}

#[test]
fn limits_of_the_machine() {
    let prj = project();
    let mut m = machine("drill_mill_iso");
    m.area = (300.0, 300.0);
    m.max_thickness = 1.0;
    m.tools.retain(|t| t.kind != ToolKind::Mill);
    let p = plan(&prj, 0, Face::Door, &m, &Strategy::default());
    assert_eq!(p.count("manual"), 3);
    assert!(p.ops.iter().all(|o| o.tool.is_none()));
    // Working area, thickness and three openings.
    assert_eq!(p.problems.len(), 5, "{:?}", p.problems);
    assert!(!plan(&prj, 0, Face::Plate, &machine("busbar_cnc"), &Strategy::default()).problems.is_empty());
}

#[test]
fn path_optimisation_shortens_the_travel() {
    let prj = demo_project();
    let m = find(&prj, "drill_mill_iso").unwrap();
    let on = plan(&prj, 0, Face::Plate, &m, &Strategy::default());
    let off = plan(&prj, 0, Face::Plate, &m, &Strategy { optimize: false, ..Default::default() });
    assert_eq!(on.ops.len(), off.ops.len());
    assert!(on.travel <= off.travel + 0.01, "{} > {}", on.travel, off.travel);
    assert_eq!(duration(65.0), "1 min 5 s");
    assert_eq!(duration(5.4), "5 s");
}

/// A door device with a cutout of its part, 60 x 40 mm, turned and with rounded corners.
fn shaped(angle: f32, radius: f32) -> Project {
    use openecraft_core::parts::{Cutout, Part, PlacedCutout};
    let mut prj = Project::default();
    let mut part = Part { number: "X.1".into(), ..Default::default() };
    part.mounting_data.door_cutouts = vec![PlacedCutout { angle, radius, ..PlacedCutout::centered(Cutout::Rect { w: 60.0, h: 40.0 }) }];
    prj.parts.push(part);
    let mut e = Enclosure::default();
    e.items.push(PanelItem { id: 7, kind: ItemKind::Device, tag: "-P1".into(), part: "X.1".into(), face: Face::Door, x: 200.0, y: 300.0, w: 80.0, h: 60.0, d: 30.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    prj
}

/// The radius of the corners was dropped and a turned cutout left to the hand.
#[test]
fn turned_and_rounded_cutouts_are_made_along_their_contour() {
    let mill = machine("drill_mill_iso");
    for (angle, radius) in [(0.0, 8.0), (30.0, 0.0), (30.0, 8.0)] {
        let p = plan(&shaped(angle, radius), 0, Face::Door, &mill, &Strategy::default());
        assert_eq!((p.count("mill_contour"), p.count("mill_rect"), p.count("manual")), (1, 0, 0), "{angle} {radius}");
        assert!(p.problems.is_empty() && p.milled > 100.0, "{:?}", p.problems);
        let op = p.ops.iter().find(|o| o.kind.key() == "mill_contour").unwrap();
        let OpKind::MillContour { path, .. } = &op.kind else { panic!() };
        assert_eq!(path.iter().filter(|m| m.centre.is_some()).count(), if radius > 0.0 { 4 } else { 0 });
    }
    // Neither turned nor rounded: a rectangle as before.
    assert_eq!(plan(&shaped(0.0, 0.0), 0, Face::Door, &mill, &Strategy::default()).count("mill_rect"), 1);
    // The thickest tool that gets into the corners.
    let tool = |radius| plan(&shaped(0.0, radius), 0, Face::Door, &mill, &Strategy::default()).ops.iter().find(|o| o.kind.key() == "mill_contour").unwrap().tool;
    assert_eq!((tool(8.0), tool(4.0)), (Some(32), Some(31)));
    // None gets into them: the thinnest, and the plan says so.
    let p = plan(&shaped(0.0, 2.0), 0, Face::Door, &mill, &Strategy::default());
    assert!(p.count("mill_contour") == 1 && p.problems.len() == 1 && p.problems[0].contains("3 mm instead of 2 mm"), "{:?}", p.problems);
    // A punching machine nibbles them, each hit inside the cutout.
    let p = plan(&shaped(30.0, 8.0), 0, Face::Door, &machine("punch_turret"), &Strategy::default());
    let op = p.ops.iter().find(|o| o.item == 7).unwrap();
    let OpKind::Nibble { hits } = &op.kind else { panic!("{:?}", op.kind) };
    assert!(hits.len() > 10 && hits.iter().all(|h| h.dist(op.pos) < 36.1) && p.problems.is_empty(), "{:?}", p.problems);
}

/// A plate with one hole of 4.1 mm and one M5 thread: neither the drills nor the punches have 4.1 mm.
fn odd_holes() -> Project {
    use openecraft_core::parts::Part;
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    for (id, tag, thread, x) in [(1, "-A1", "Ø4.35", 100.0), (2, "-A2", "M5", 300.0)] {
        let mut part = Part { number: format!("X.{id}"), ..Default::default() };
        part.mounting_data.hole_thread = thread.into();
        part.mounting_data.holes = vec![[10.0, 10.0]];
        prj.parts.push(part);
        e.items.push(PanelItem { id, kind: ItemKind::Device, tag: tag.into(), part: format!("X.{id}"), x, y: 200.0, w: 40.0, h: 40.0, d: 30.0, ..Default::default() });
    }
    prj.layout.enclosures.push(e);
    prj
}

/// A hole without a tool of its size takes the next one only where the strategy says so, and the plan names it.
#[test]
fn the_next_tool_makes_a_hole_that_has_none_of_its_size() {
    let prj = odd_holes();
    let mut m = machine("drill_mill_iso");
    // No mill thin enough: without the rule the hole is left to the hand.
    let made = |m: &Machine, s: &Strategy, item: u64| {
        let p = plan(&prj, 0, Face::Plate, m, s);
        let sizes: Vec<f32> = p.ops.iter().filter(|o| o.item == item).filter_map(|o| if let OpKind::Drill { diameter } = o.kind { Some(diameter) } else { None }).collect();
        (sizes, p.other_size, p.problems.len())
    };
    let rule = |next_tool| Strategy { next_tool, ..Default::default() };
    assert_eq!(made(&m, &rule(NextTool::None), 1), (vec![], vec![], 1));
    assert_eq!(made(&m, &rule(NextTool::Smaller), 1), (vec![4.2], vec!["-A1: Ø4.35 with D4.2".to_string()], 0));
    assert_eq!(made(&m, &rule(NextTool::Bigger), 1), (vec![4.5], vec!["-A1: Ø4.35 with D4.5".to_string()], 0));
    // Not farther off than the limit.
    assert_eq!(made(&m, &Strategy { next_limit: 0.1, ..rule(NextTool::Smaller) }, 1), (vec![], vec![], 1));
    // A thread keeps its tap drill: without it the rule takes no other.
    m.tools.retain(|t| (t.diameter - 4.2).abs() > 0.01);
    assert_eq!(made(&m, &rule(NextTool::Bigger), 2).0, Vec::<f32>::new());
    // An exception is asked for by its size and holds for a thread too.
    let mut m = machine("drill_mill_iso");
    m.exceptions = openecraft_core::manufacturing::machines::parse_exceptions("4.35 T6; 4.2 T5").unwrap();
    assert_eq!(made(&m, &rule(NextTool::None), 1), (vec![5.0], vec!["-A1: Ø4.35 with D5".to_string(), "-A2: Ø4.2 with D4.5".to_string()], 0));
    assert_eq!(made(&m, &rule(NextTool::None), 2).0, [4.5]);
    // A punching machine.
    let punch = machine("punch_turret");
    let p = plan(&prj, 0, Face::Plate, &punch, &rule(NextTool::Smaller));
    assert_eq!((p.count("punch"), p.other_size.as_slice()), (2, &["-A1: Ø4.35 with R4.2".to_string()][..]));
}

#[test]
fn exceptions_are_read_and_checked() {
    use openecraft_core::manufacturing::machines::{check_exceptions, exceptions_text, parse_exceptions};
    let mut m = machine("drill_mill_iso");
    m.exceptions = parse_exceptions("4,1 T4; Ø22 t14").unwrap();
    assert_eq!(exceptions_text(&m.exceptions), "4.1 T4; 22 T14");
    check_exceptions(&m).unwrap();
    for bad in ["4.1", "x T4", "-1 T4", "4.1 T", "NaN T4"] {
        assert!(parse_exceptions(bad).is_err(), "{bad}");
    }
    // An end mill, no tool, and one size twice.
    for bad in ["8 T31", "8 T99", "4.1 T4; 4.1 T5"] {
        m.exceptions = parse_exceptions(bad).unwrap();
        assert!(check_exceptions(&m).is_err(), "{bad}");
    }
}

#[test]
fn milled_cutouts_keep_their_holding_tabs() {
    let (prj, mill) = (project(), machine("drill_mill_iso"));
    let off = plan(&prj, 0, Face::Door, &mill, &Strategy::default());
    assert_eq!(off.tabs(), 0);
    let s = Strategy { tab_width: 2.0, tabs_from: [80.0, 400.0, 800.0], ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &mill, &s);
    // Only the 92 x 92 cutout has edges of that length.
    assert_eq!((p.tabs(), p.ops.iter().find(|o| o.item == 3).unwrap().tabs.len()), (4, 4));
    assert!(p.problems.is_empty() && p.milled < off.milled && p.travel > off.travel, "{:?}", p.problems);
    // Every edge is to have one, but one of 20 mm fits none of the smaller cutouts.
    let s = Strategy { tab_width: 20.0, tabs_from: [1.0; 3], ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &mill, &s);
    assert!(!p.problems.is_empty() && p.problems.iter().all(|t| t.contains("no room for a holding tab of 20 mm")), "{:?}", p.problems);
    let bare = p.ops.iter().filter(|o| o.kind.key().starts_with("mill") && o.tabs.is_empty()).count();
    assert_eq!(p.problems.len(), bare);
    // A punching machine mills nothing.
    assert_eq!(plan(&prj, 0, Face::Door, &machine("punch_turret"), &s).tabs(), 0);
}
