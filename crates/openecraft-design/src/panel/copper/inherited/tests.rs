use super::*;
use crate::manufacturing::bars::{program, CopperBarExt, Flat};
use crate::manufacturing::{bar_dxf, machines};
use crate::model::manufacturing::{BarPlace, Bend};

fn hole(segment: usize, at: f32, across: f32, diameter: f32) -> BarHole {
    BarHole { segment, at, across, diameter, ..Default::default() }
}

/// A bar of 40 x 5 mm on the mounting plate, across upwards for one along x.
fn bar(id: u64, name: &str, length: f32, at: [f32; 3]) -> CopperBar {
    let place = BarPlace { at, along: [1.0, 0.0, 0.0], across: [0.0, -1.0, 0.0], ..Default::default() };
    CopperBar { id, enclosure: "+B1".into(), name: name.into(), width: 40.0, thickness: 5.0, count: 1, segments: vec![length], place: Some(place), ..Default::default() }
}

/// The bar with the holes: on the plate from x 100 to 500, its middle at y 300, its upper face 5 mm from the plate.
fn main_bar(holes: Vec<BarHole>) -> CopperBar {
    CopperBar { holes, ..bar(1, "MAIN", 400.0, [100.0, 300.0, 2.5]) }
}

/// The bar that takes holes over, flat on [`main_bar`].
fn tap(at: [f32; 3]) -> CopperBar {
    CopperBar { inherit_holes: true, ..bar(2, "TAP", 200.0, at) }
}

fn project(bars: Vec<CopperBar>) -> Project {
    let mut prj = Project::default();
    prj.layout.enclosures.push(Enclosure { name: "+B1".into(), width: 800.0, height: 1000.0, depth: 400.0, ..Default::default() });
    prj.layout.manufacturing.bars = bars;
    prj
}

/// What a bar takes over: segment, place along and across and diameter of each hole.
fn taken(prj: &Project, bar: usize) -> Vec<(usize, f32, f32, f32)> {
    inherited_drilling(prj, &prj.layout.manufacturing.bars[bar]).holes.into_iter().map(|h| (h.hole.segment, h.hole.at, h.hole.across, h.hole.diameter)).collect()
}

fn problems(prj: &Project) -> Vec<String> {
    inherited_drilling(prj, &prj.layout.manufacturing.bars[1]).problems
}

fn flat(prj: &Project, bar: usize) -> Flat {
    let b = &prj.layout.manufacturing.bars[bar];
    b.flat_with(&prj.layout.manufacturing.bar_rules, &inherited_drilling(prj, b))
}

/// A bar bent up at a right angle whose second leg stands with its outer face at x = 200, and a bar standing flat
/// against that face, its hole `z` mm from the plate.
fn bent(z: f32) -> Project {
    let tap = CopperBar { segments: vec![100.0, 100.0], bends: vec![Bend { angle: 90.0, ..Default::default() }], ..tap([100.0, 300.0, 2.5]) };
    let mut main = CopperBar { holes: vec![hole(0, 100.0, 0.0, 11.0)], ..bar(1, "MAIN", 200.0, [202.5, 200.0, z]) };
    let pl = main.place.as_mut().unwrap();
    (pl.along, pl.across) = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    project(vec![main, tap])
}

#[test]
fn a_bar_flat_on_another_takes_its_holes_over() {
    let prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0), hole(0, 100.0, 10.0, 9.0), hole(0, 350.0, 0.0, 9.0)]), tap([120.0, 300.0, 7.5])]);
    // The holes are at x 150, 200 and 450; the bar reaches from 120 to 320.
    assert_eq!(taken(&prj, 1), [(0, 30.0, 0.0, 11.0), (0, 80.0, 10.0, 9.0)]);
    assert!(problems(&prj).is_empty());
    let f = flat(&prj, 1);
    assert_eq!(f.holes.iter().map(|h| (h.at, h.from.as_str())).collect::<Vec<_>>(), [(30.0, "MAIN"), (80.0, "MAIN")]);
    assert!(f.problems.is_empty(), "{:?}", f.problems);
    // Only the bar that asks for it, and its own flat pattern stays as it is.
    assert!(taken(&prj, 0).is_empty());
    assert!(prj.layout.manufacturing.bars[1].flat(&prj.layout.manufacturing.bar_rules).holes.is_empty());
    // The weight is without them.
    let kg = |prj: &Project| crate::panel::enclosure_weight(prj, &prj.layout.enclosures[0]).bars;
    let mut off = prj.clone();
    off.layout.manufacturing.bars[1].inherit_holes = false;
    let gone = std::f32::consts::PI / 4.0 * (11.0 * 11.0 + 9.0 * 9.0) * 5.0 * 8.93e-6;
    assert!((kg(&off) - kg(&prj) - gone).abs() < 1e-5, "{} {}", kg(&off), kg(&prj));
}

#[test]
fn the_holes_turn_with_the_bar() {
    let mut prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0), hole(0, 60.0, 10.0, 9.0)]), tap([150.0, 250.0, 7.5])]);
    let pl = prj.layout.manufacturing.bars[1].place.as_mut().unwrap();
    // Down the plate, its positive edge to the right.
    (pl.along, pl.across) = ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    // The holes are at x 150, y 300 and at x 160, y 290.
    assert_eq!(taken(&prj, 1), [(0, 40.0, 10.0, 9.0), (0, 50.0, 0.0, 11.0)]);
    assert!(problems(&prj).is_empty());
}

#[test]
fn a_slot_is_taken_over_along_the_bar_only() {
    let slot = BarHole { slot: 20.0, ..hole(0, 50.0, 0.0, 9.0) };
    let mut prj = project(vec![main_bar(vec![slot]), tap([120.0, 300.0, 7.5])]);
    assert_eq!(flat(&prj, 1).holes[0].slot, 20.0);
    let pl = prj.layout.manufacturing.bars[1].place.as_mut().unwrap();
    (pl.at, pl.along, pl.across) = ([150.0, 250.0, 7.5], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(taken(&prj, 1).is_empty());
    assert_eq!(problems(&prj), ["Copper bar TAP: slot 9 x 20 mm of copper bar MAIN is not taken over, it does not run along the bar (segment 1, 50 mm)"]);
}

#[test]
fn a_slot_and_a_round_hole_at_one_place_become_a_slot_for_both() {
    // The round one in a further bar on the other side.
    let slot = BarHole { slot: 20.0, ..hole(0, 50.0, 0.0, 9.0) };
    let back = CopperBar { holes: vec![hole(0, 30.0, 0.0, 11.0)], ..bar(3, "BACK", 200.0, [120.0, 300.0, 12.5]) };
    let mut prj = project(vec![main_bar(vec![slot]), tap([120.0, 300.0, 7.5]), back]);
    let holes = |prj: &Project| inherited_drilling(prj, &prj.layout.manufacturing.bars[1]).holes.iter().map(|h| (h.hole.at, h.hole.diameter, h.hole.slot)).collect::<Vec<_>>();
    assert_eq!(holes(&prj), [(30.0, 11.0, 20.0)]);
    // A slot across the bar cannot become part of it: it is told.
    let bars = &mut prj.layout.manufacturing.bars;
    bars[0].place.as_mut().unwrap().at = [150.0, 250.0, 2.5];
    (bars[0].place.as_mut().unwrap().along, bars[0].place.as_mut().unwrap().across) = ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    assert_eq!(holes(&prj), [(30.0, 11.0, 0.0)]);
    assert_eq!(problems(&prj), ["Copper bar TAP: slot 9 x 20 mm of copper bar MAIN is not taken over, it does not run along the bar (segment 1, 30 mm)"]);
}

#[test]
fn a_hole_behind_a_bend_lies_on_the_flat_bar_where_it_is_drilled() {
    let prj = bent(62.5);
    // 62.5 mm from the outside of the first leg, which lies on the plate.
    assert_eq!(taken(&prj, 1), [(1, 62.5, 0.0, 11.0)]);
    // Flat: 90 mm straight, the arc of the neutral fibre after DIN 6935, pi / 2 x (5 + 2.5 x 0.65) = 10.407 mm, and 52.5 mm
    // (62.5 less the setback of 10 mm).
    let f = flat(&prj, 1);
    assert!((f.holes[0].at - 152.907).abs() < 0.002, "{:?}", f.holes);
    assert!(f.problems.is_empty(), "{:?}", f.problems);

    // The files for the workshop have it.
    let text = bar_dxf::dxf(&prj, &prj.layout.manufacturing.bars[1]).unwrap();
    let circle = text.split("0\nCIRCLE\n").nth(1).unwrap();
    let values: Vec<&str> = circle.lines().collect();
    assert_eq!(values[..2], ["8", "HOLE_D11.0"]);
    let value = |code: &str| values.chunks(2).find(|c| c[0] == code).unwrap()[1].parse::<f32>().unwrap();
    assert!((value("10") - 152.907).abs() < 0.002 && value("20") == 20.0 && value("40") == 5.5, "{circle}");
    let m = machines::find(&prj, machines::DEFAULT_BAR).unwrap();
    let (csv, _) = program(&prj, &m, Some("+B1"));
    assert!(csv.lines().any(|l| l.starts_with("TAP;+B1;40x5;1;punch;152.90")), "{csv}");

    // A hole that reaches into the bend is not taken over.
    let prj = bent(19.0);
    assert!(taken(&prj, 1).is_empty());
    assert_eq!(problems(&prj), ["Copper bar TAP: hole Ø11 of copper bar MAIN is not taken over, it is too close to an edge, a bend or another hole (segment 2, 19 mm)"]);
    assert!(crate::manufacturing::bars::problems(&prj).iter().any(|p| p.contains("not taken over")), "the project check says so");
}

#[test]
fn the_holes_in_a_bend_and_at_the_ends_of_the_other_bar() {
    // The other way round: the straight bar takes over the hole of the bent one, at 62.5 mm of its second leg.
    let mut prj = bent(62.5);
    prj.layout.manufacturing.bars[0].inherit_holes = true;
    prj.layout.manufacturing.bars[0].holes.clear();
    prj.layout.manufacturing.bars[1].holes = vec![hole(1, 62.5, 0.0, 11.0), hole(1, 5.0, 0.0, 11.0)];
    assert_eq!(taken(&prj, 0), [(0, 100.0, 0.0, 11.0)]);
    // The hole at an end, one width from it.
    let main = CopperBar { end_holes: 9.0, ..main_bar(Vec::new()) };
    assert_eq!(taken(&project(vec![main, tap([120.0, 300.0, 7.5])]), 1), [(0, 20.0, 0.0, 9.0)]);
}

#[test]
fn an_own_hole_at_the_same_place_wins() {
    let mut prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0), hole(0, 100.0, 0.0, 11.0)]), tap([120.0, 300.0, 7.5])]);
    prj.layout.manufacturing.bars[1].holes = vec![hole(0, 30.5, 0.0, 13.0)];
    assert_eq!(taken(&prj, 1), [(0, 80.0, 0.0, 11.0)]);
    assert_eq!(flat(&prj, 1).holes.iter().map(|h| h.diameter).collect::<Vec<_>>(), [13.0, 11.0]);
    assert!(problems(&prj).is_empty());
    // One beside it is neither: the two would run into each other.
    prj.layout.manufacturing.bars[1].holes[0].at = 38.0;
    assert_eq!(taken(&prj, 1), [(0, 80.0, 0.0, 11.0)]);
    assert!(problems(&prj)[0].contains("another hole"), "{:?}", problems(&prj));
    // Two bars with a hole at one place: one hole, the larger.
    let third = CopperBar { holes: vec![hole(0, 50.0, 0.0, 13.0)], ..bar(3, "TOP", 400.0, [100.0, 300.0, 12.5]) };
    let prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0)]), tap([120.0, 300.0, 7.5]), third]);
    assert_eq!(taken(&prj, 1), [(0, 30.0, 0.0, 13.0)]);
}

#[test]
fn a_hole_that_is_not_whole_on_the_bar_is_told() {
    // The bar ends at y 295: 5 mm above the middle of the first hole; the second is clear of it.
    let holes = vec![hole(0, 50.0, 0.0, 11.0), hole(0, 100.0, 10.0, 9.0)];
    let prj = project(vec![main_bar(holes.clone()), tap([120.0, 315.0, 7.5])]);
    assert!(taken(&prj, 1).is_empty());
    assert_eq!(problems(&prj), ["Copper bar TAP: hole Ø11 of copper bar MAIN is not taken over, it does not lie whole on the bar (segment 1, 30 mm)"]);
    // Whole on it, but with a web of 1.5 mm where 2.5 mm are needed.
    let prj = project(vec![main_bar(holes[..1].to_vec()), tap([120.0, 313.0, 7.5])]);
    assert!(taken(&prj, 1).is_empty());
    assert!(problems(&prj)[0].contains("too close to an edge"), "{:?}", problems(&prj));
    // Over its end.
    let prj = project(vec![main_bar(holes[..1].to_vec()), tap([147.0, 300.0, 7.5])]);
    assert!(problems(&prj)[0].contains("does not lie whole on the bar"), "{:?}", problems(&prj));
}

#[test]
fn only_faces_that_touch_pass_holes_on() {
    let holes = || main_bar(vec![hole(0, 50.0, 0.0, 11.0)]);
    let of = |z: f32| project(vec![holes(), tap([120.0, 300.0, z])]);
    assert_eq!(taken(&of(7.55), 1).len(), 1, "a gap within the tolerance");
    for z in [7.7, 17.5] {
        assert!(taken(&of(z), 1).is_empty() && problems(&of(z)).is_empty(), "{z}");
    }
    // Crossing it at a distance.
    let mut prj = of(17.5);
    let pl = prj.layout.manufacturing.bars[1].place.as_mut().unwrap();
    (pl.at, pl.along, pl.across) = ([150.0, 250.0, 17.5], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(taken(&prj, 1).is_empty() && problems(&prj).is_empty());
    // Standing on its edge: a narrow side touches, no flat face.
    let pl = prj.layout.manufacturing.bars[1].place.as_mut().unwrap();
    (pl.at, pl.along, pl.across) = ([120.0, 300.0, 25.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(taken(&prj, 1).is_empty() && problems(&prj).is_empty());
    // In another enclosure, and not placed.
    let mut prj = of(7.5);
    prj.layout.manufacturing.bars[0].enclosure = "+B2".into();
    assert!(taken(&prj, 1).is_empty());
    let mut prj = of(7.5);
    prj.layout.manufacturing.bars[0].place = None;
    assert!(taken(&prj, 1).is_empty());
}

#[test]
fn a_bar_moved_away_loses_the_holes_and_nothing_is_stored() {
    let mut prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0)]), tap([120.0, 300.0, 7.5])]);
    assert_eq!(flat(&prj, 1).holes.len(), 1);
    prj.layout.manufacturing.bars[1].place.as_mut().unwrap().at = [120.0, 600.0, 7.5];
    assert!(flat(&prj, 1).holes.is_empty() && prj.layout.manufacturing.bars[1].holes.is_empty());
    prj.layout.manufacturing.bars[1].place.as_mut().unwrap().at = [140.0, 300.0, 7.5];
    assert_eq!(taken(&prj, 1), [(0, 10.0, 0.0, 11.0)]);
    // The setting is written only where it is on.
    let text = |b: &CopperBar| serde_json::to_string(b).unwrap();
    assert!(text(&prj.layout.manufacturing.bars[1]).contains("\"inherit_holes\":true"));
    assert!(!text(&prj.layout.manufacturing.bars[0]).contains("inherit_holes"));
}

#[test]
fn bars_take_over_own_holes_only() {
    let main = CopperBar { inherit_holes: true, ..main_bar(vec![hole(0, 50.0, 0.0, 11.0)]) };
    let middle = CopperBar { holes: vec![hole(0, 130.0, 0.0, 9.0)], ..tap([120.0, 300.0, 7.5]) };
    let top = CopperBar { id: 3, name: "TOP".into(), ..tap([120.0, 300.0, 12.5]) };
    let prj = project(vec![main, middle, top]);
    // Both ways between the two that touch; the third gets what the middle one has of its own.
    assert_eq!(taken(&prj, 0), [(0, 150.0, 0.0, 9.0)]);
    assert_eq!(taken(&prj, 1), [(0, 30.0, 0.0, 11.0)]);
    assert_eq!(taken(&prj, 2), [(0, 130.0, 0.0, 9.0)]);
}

#[test]
fn the_bars_of_a_count_stay_equal() {
    let mut two = CopperBar { count: 2, ..tap([120.0, 300.0, 7.5]) };
    two.place.as_mut().unwrap().pitch = [0.0, 60.0, 0.0];
    let mut prj = project(vec![main_bar(vec![hole(0, 50.0, 0.0, 11.0)]), two]);
    assert_eq!(taken(&prj, 1).len(), 1);
    assert_eq!(problems(&prj), ["Copper bar TAP: the hole Ø11 taken over from copper bar MAIN lies on only 1 of its 2 bars, but all of them get it"]);
    // One behind the other, the hole goes through both.
    prj.layout.manufacturing.bars[1].place.as_mut().unwrap().pitch = [0.0, 0.0, 5.0];
    assert!(taken(&prj, 1).len() == 1 && problems(&prj).is_empty());
}
