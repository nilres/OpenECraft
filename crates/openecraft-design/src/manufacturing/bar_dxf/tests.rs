use super::*;
use crate::manufacturing::bars::{bend_allowance, BarHole, Bend};

/// A bar 40 x 5 mm of 100, 200 and 100 mm, bent up and down, with a hole off its middle and a slot.
fn z_bar() -> CopperBar {
    let bend = |angle: f32| Bend { angle, ..Default::default() };
    CopperBar {
        id: 7,
        enclosure: "+CAB1".into(),
        name: "L1".into(),
        width: 40.0,
        thickness: 5.0,
        count: 3,
        segments: vec![100.0, 200.0, 100.0],
        bends: vec![bend(90.0), bend(-90.0)],
        holes: vec![BarHole { segment: 0, at: 20.0, diameter: 9.0, across: 10.0, ..Default::default() }, BarHole { segment: 1, at: 100.0, diameter: 11.0, slot: 30.0, ..Default::default() }],
        ..Default::default()
    }
}

fn project(bars: Vec<CopperBar>) -> Project {
    let mut prj = Project::default();
    prj.layout.manufacturing.bars = bars;
    prj
}

/// The entities of a file, each with its group codes and values.
fn entities(dxf: &str) -> Vec<Vec<(&str, &str)>> {
    let lines: Vec<&str> = dxf.split_once("2\nENTITIES\n").unwrap().1.lines().collect();
    let mut out: Vec<Vec<(&str, &str)>> = Vec::new();
    for pair in lines.chunks(2) {
        if pair[0] == "0" {
            out.push(Vec::new());
        }
        out.last_mut().unwrap().push((pair[0], pair[1]));
    }
    out
}

/// The entities of a kind on a layer: the values of some group codes.
fn of<const N: usize>(dxf: &str, kind: &str, layer: &str, codes: [&str; N]) -> Vec<[f32; N]> {
    let value = |e: &[(&str, &str)], code: &str| e.iter().find(|c| c.0 == code).map_or(0.0, |c| c.1.parse::<f32>().unwrap());
    entities(dxf).iter().filter(|e| e[0].1 == kind && e[1] == ("8", layer)).map(|e| codes.map(|c| value(e, c))).collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.002
}

#[test]
fn the_outline_has_the_length_of_the_bend_calculation() {
    let prj = project(vec![z_bar()]);
    let text = dxf(&prj, &prj.layout.manufacturing.bars[0]).unwrap();
    let corners = of(&text, "VERTEX", "BAR", ["10", "20"]);
    assert_eq!(corners.len(), 4);
    let length = corners[1][0];
    // 400 mm outside, less the setbacks of 10 mm at both sides of two bends, plus two arcs of the neutral fibre
    // after DIN 6935: pi / 2 x (5 + 2.5 x 0.65) = 10.407 mm.
    assert!(near(length, 380.813), "{length}");
    let (arc, setback) = bend_allowance(5.0, 5.0, 90.0, 0.0);
    assert!(near(length, 400.0 - 4.0 * setback + 2.0 * arc));
    assert_eq!(corners, [[0.0, 0.0], [length, 0.0], [length, 40.0], [0.0, 40.0]]);
    // Each bend line in the middle of its arc, across the whole bar.
    let lines = of(&text, "LINE", "BEND", ["10", "20", "11", "21"]);
    assert_eq!(lines.len(), 2);
    for (l, x) in lines.iter().zip([90.0 + arc / 2.0, 270.0 + 1.5 * arc]) {
        assert!(near(l[0], x) && near(l[2], x) && l[1] == 0.0 && l[3] == 40.0, "{l:?} {x}");
    }
    assert!(text.contains("\nB1 90%%d R5\n") && text.contains("\nB2 -90%%d R5\n"), "{text}");

    // Another rule of the neutral fibre changes the file as it changes the calculation.
    let mut prj = prj;
    prj.layout.manufacturing.bar_rules.k_factor = 0.5;
    let text = dxf(&prj, &prj.layout.manufacturing.bars[0]).unwrap();
    assert!(near(of(&text, "VERTEX", "BAR", ["10"])[1][0], 360.0 + 2.0 * bend_allowance(5.0, 5.0, 90.0, 0.5).0));
}

#[test]
fn holes_and_slots_are_on_the_layers_of_the_nc_data() {
    let mut prj = project(vec![z_bar()]);
    let text = dxf(&prj, &prj.layout.manufacturing.bars[0]).unwrap();
    // Positive across the bar is towards its upper edge.
    assert_eq!(of(&text, "CIRCLE", "HOLE_D9.0", ["10", "20", "40"]), [[20.0, 30.0, 4.5]]);
    // The slot is 30 mm from end to end, around the middle of the bar; its ends are half circles.
    let slot = of(&text, "VERTEX", "CUTOUT", ["10", "20", "42"]);
    let middle = 380.813 / 2.0;
    for (v, want) in slot.iter().zip([[middle - 9.5, 14.5, 0.0], [middle + 9.5, 14.5, 1.0], [middle + 9.5, 25.5, 0.0], [middle - 9.5, 25.5, 1.0]]) {
        assert!(v.iter().zip(want).all(|(a, b)| near(*a, b)), "{slot:?}");
    }
    assert_eq!(slot.len(), 4);
    for layer in ["BAR", "BEND", "HOLE_D9.0", "CUTOUT"] {
        assert_eq!(text.matches(&format!("0\nLAYER\n2\n{layer}\n")).count(), 1, "{layer}");
    }

    let s = &mut prj.layout.manufacturing.nc_dxf;
    (s.outline.name, s.holes.name, s.cutouts.name) = ("CUT_{face}".into(), "DRILL".into(), "MILL".into());
    s.holes.color = 30;
    let text = dxf(&prj, &prj.layout.manufacturing.bars[0]).unwrap();
    assert!(text.contains("0\nLAYER\n2\nDRILL\n70\n0\n62\n30\n"));
    assert_eq!((of(&text, "VERTEX", "CUT_BAR", ["10"]).len(), of(&text, "CIRCLE", "DRILL", ["10"]).len(), of(&text, "VERTEX", "MILL", ["10"]).len()), (4, 1, 4));
    prj.layout.manufacturing.nc_dxf.limit_diameter = 8.0;
    let text = dxf(&prj, &prj.layout.manufacturing.bars[0]).unwrap();
    assert_eq!(of(&text, "CIRCLE", "MILL", ["40"]), [[4.5]], "over the limit diameter");
}

#[test]
fn an_edgewise_bend_is_marked_and_a_bar_without_all_its_bends_refused() {
    let mut b = z_bar();
    b.bends[1].edgewise = true;
    assert!(dxf(&Project::default(), &b).unwrap().contains("\nB2 -90%%d R40 EDGE\n"));
    b.bends.pop();
    assert!(dxf(&Project::default(), &b).unwrap_err().contains("L1"));
}

#[test]
fn a_bar_is_found_by_its_name_or_id() {
    let named = |id: u64, name: &str, enclosure: &str| CopperBar { id, name: name.into(), enclosure: enclosure.into(), ..z_bar() };
    assert!(find(&Project::default(), None).is_err() && zip(&Project::default(), None).is_err());
    assert_eq!(find(&project(vec![z_bar()]), None).unwrap().id, 7);
    let prj = project(vec![named(7, "L1", "+A"), named(8, "L1", "+B"), named(9, "7", "+B")]);
    assert!(find(&prj, None).is_err() && find(&prj, Some("L2")).is_err());
    assert!(find(&prj, Some("L1")).unwrap_err().contains("id"));
    assert_eq!(find(&prj, Some("8")).unwrap().id, 8);
    assert_eq!(find(&prj, Some("7")).unwrap().id, 9, "the name before the id");
}

#[test]
fn the_zip_has_a_file_for_every_bar() {
    let bar = |id: u64, name: &str, enclosure: &str| CopperBar { id, name: name.into(), enclosure: enclosure.into(), ..z_bar() };
    let mut prj = project(vec![bar(1, "L1 -Q1", "+A"), bar(2, "L1/-Q1", "+A"), bar(3, "L1", "+B")]);
    let names = |prj: &Project, enclosure: Option<&str>| crate::zip::read_zip(&zip(prj, enclosure).unwrap()).unwrap().into_iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(names(&prj, None), ["L1__Q1_A.dxf", "L1__Q1_A_2.dxf", "L1_B.dxf"]);
    assert_eq!(names(&prj, Some("+B")), ["L1_B.dxf"]);
    assert!(zip(&prj, Some("+C")).unwrap_err().contains("+C"));
    prj.layout.manufacturing.nc_dxf.file_name = "{enclosure}-{face}".into();
    assert_eq!(names(&prj, Some("+B")), ["_B-L1.dxf"]);
}
