use openecraft_core::manufacturing::post::*;
// uses of the module
use openecraft_core::manufacturing::num;

use openecraft_core::manufacturing::strategy::{OpKind, Plan};

use openecraft_core::manufacturing::machines::{builtin, Dialect, Machine};
use openecraft_core::manufacturing::strategy::{plan, Strategy};
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

fn program_of(machine: &str, face: Face) -> (Plan, String) {
    let prj = demo_project();
    let m = builtin().into_iter().find(|m| m.id == machine).unwrap();
    let p = plan(&prj, 0, face, &m, &Strategy::default());
    let text = program(&p, &m);
    (p, text)
}

#[test]
fn iso_program() {
    let (p, text) = program_of("drill_mill_iso", Face::Plate);
    assert!(text.starts_with("%\nO0001 (OPENECRAFT +CAB1 PLATE)"), "{text}");
    assert!(text.contains("G81 X") && text.contains("G84 X") && text.contains("T4 M6 (D4.2)"), "{text}");
    assert!(text.trim_end().ends_with("M30\n%"));
    // Coordinates from the bottom left: the first hole.
    let first = &p.ops[0];
    assert!(text.contains(&format!("X{} Y{}", num(first.pos.x), num(p.height - first.pos.y))));
    let (_, door) = program_of("drill_mill_iso", Face::Door);
    assert!(door.contains("G2 X") || door.contains("G1 X"), "{door}");
    assert_eq!(text, program_of("drill_mill_iso", Face::Plate).1, "programs are deterministic");
}

#[test]
fn heidenhain_punch_and_csv() {
    let (_, h) = program_of("drill_mill_heidenhain", Face::Plate);
    assert!(h.starts_with("0 BEGIN PGM CAB1_PLATE MM\n"), "{h}");
    assert!(h.contains("CYCL DEF 200 DRILLING") && h.contains("CYCL DEF 207 RIGID TAPPING Q200=+2 Q201=-4 Q239=+0.8"), "{h}");
    assert!(h.lines().last().unwrap().ends_with("END PGM CAB1_PLATE MM"));
    let (p, punch) = program_of("punch_turret", Face::Door);
    assert!(punch.contains("G92 X"));
    let hits: usize = p
        .ops
        .iter()
        .map(|o| match &o.kind {
            OpKind::Nibble { hits } => hits.len(),
            OpKind::Punch { .. } | OpKind::Tap { .. } | OpKind::Drill { .. } => 1,
            _ => 0,
        })
        .sum();
    assert_eq!(punch.lines().filter(|l| l.starts_with('X')).count(), hits);
    let (p, csv) = program_of("busbar_cnc", Face::Door);
    assert_eq!(csv.lines().count(), p.ops.len() + 1);
    assert!(csv.starts_with("Enclosure;Face;Machine;Seq;"));
    assert_eq!(thread_pitch("M5"), 0.8);
    let m = builtin().remove(0);
    assert_eq!(file_name(&p, &m), "CAB1_door.nc");
}

/// A contour in the program: straight runs and arcs whose centres are where the start and the end of the arc have them.
#[test]
fn a_contour_is_written_with_its_arcs() {
    use openecraft_core::geom::p;
    use openecraft_core::manufacturing::contour;
    use openecraft_core::production::Opening;
    let prj = demo_project();
    let o = Opening { item: 1, center: p(200.0, 300.0), w: 80.0, h: 40.0, round: false, shape: Default::default(), angle: 0.0, radius: 10.0, points: Vec::new() };
    let written = |machine: &str| {
        let m = builtin().into_iter().find(|m| m.id == machine).unwrap();
        let mut plan = plan(&prj, 0, Face::Door, &m, &Strategy::default());
        plan.height = 1000.0;
        plan.ops.truncate(1);
        plan.ops[0].tool = Some(31);
        plan.ops[0].kind = OpKind::MillContour { shape: Default::default(), w: 80.0, h: 40.0, angle: 0.0, radius: 10.0, path: contour::path(&o, 6.0).unwrap() };
        program(&plan, &m)
    };
    let iso = written("drill_mill_iso");
    let expected = "G0 X170 Y683\nG0 Z2\nG1 Z-3 F300\nG1 X230 Y683 F600\nG3 X237 Y690 I0 J7\nG1 X237 Y710\nG3 X230 Y717 I-7 J0\nG1 X170 Y717\nG3 X163 Y710 I0 J-7\nG1 X163 Y690\nG3 X170 Y683 I7 J0\nG0 Z50\n";
    assert!(iso.contains(expected), "{iso}");
    let h = written("drill_mill_heidenhain");
    assert!(h.contains("L X+230 Y+683 F600\n") && h.contains("CC X+230 Y+690\n") && h.contains("C X+237 Y+690 DR+\n"), "{h}");
}

/// The tool is lifted over a holding tab and goes down again with the feed of a plunge.
#[test]
fn the_tool_is_lifted_over_a_holding_tab() {
    use openecraft_core::geom::p;
    use openecraft_core::manufacturing::contour;
    let prj = demo_project();
    let written = |machine: &str, kind: OpKind, from: f32| {
        let m = builtin().into_iter().find(|m| m.id == machine).unwrap();
        let mut plan = plan(&prj, 0, Face::Door, &m, &Strategy::default());
        plan.height = 1000.0;
        plan.ops.truncate(1);
        let o = &mut plan.ops[0];
        (o.pos, o.tool, o.kind) = (p(200.0, 300.0), Some(31), kind);
        o.tabs = contour::tabs(&contour::tool_path(o, 6.0).unwrap(), 6.0, 2.0, [from, 999.0, 999.0]).unwrap();
        program(&plan, &m)
    };
    let rect = OpKind::MillRect { w: 106.0, h: 46.0 };
    let iso = written("drill_mill_iso", rect.clone(), 40.0);
    let expected = "G0 X150 Y680\nG0 Z2\nG1 Z-3 F300\nG1 X196 Y680 F600\nG0 Z2\nG0 X204 Y680\nG1 Z-3 F300\nG1 X250 Y680 F600\nG1 X250 Y696\nG0 Z2\nG0 X250 Y704\nG1 Z-3 F300\nG1 X250 Y720 F600\nG1 X204 Y720\nG0 Z2\nG0 X196 Y720\nG1 Z-3 F300\nG1 X150 Y720 F600\nG1 X150 Y704\nG0 Z2\nG0 X150 Y696\nG1 Z-3 F300\nG1 X150 Y680 F600\nG0 Z50\n";
    assert!(iso.contains(expected), "{iso}");
    let h = written("drill_mill_heidenhain", rect, 40.0);
    assert!(h.contains("L X+196 Y+680 F600\n") && h.contains("L Z+2 R0 FMAX\n") && h.contains("L X+204 Y+680 R0 FMAX\n"), "{h}");
    // Every arc of a circle goes round its centre, from where the tool is.
    let iso = written("drill_mill_iso", OpKind::MillCircle { diameter: 106.0 }, 80.0);
    let arcs: Vec<&str> = iso.lines().filter(|l| l.starts_with("G2 ")).collect();
    assert_eq!((arcs.len(), iso.matches("G0 Z2\n").count()), (8, 5), "{iso}");
    let value = |line: &str, key: char| line.split(' ').find_map(|w| w.strip_prefix(key)).map(|v| v.parse::<f32>().unwrap());
    let mut at = p(0.0, 0.0);
    for line in iso.lines().filter(|l| l.starts_with('G')) {
        if line.starts_with("G2 ") {
            let centre = at + p(value(line, 'I').unwrap(), value(line, 'J').unwrap());
            assert!(centre.dist(p(200.0, 700.0)) < 0.01, "{line}: {centre:?}");
        }
        if let (Some(x), Some(y)) = (value(line, 'X'), value(line, 'Y')) {
            at = p(x, y);
        }
    }
    // Without tabs the circle is one arc as before.
    assert!(written("drill_mill_iso", OpKind::MillCircle { diameter: 106.0 }, 900.0).contains("G2 X250 Y700 I-50 J0\n"));
}

/// What a G-code program does: the holes with their tool, and the cuts as straight runs and arcs. Arcs that go on round
/// the same centre are one.
fn done(program: &str) -> Vec<String> {
    let mut v: Vec<(String, f32)> = Vec::new();
    let (mut tool, mut mode, mut cycle) = (String::new(), 0, 0);
    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 50.0f32);
    for line in program.lines().map(|l| l.split('(').next().unwrap().trim()) {
        let word = |k: char| line.split(' ').find_map(|w| w.strip_prefix(k)).and_then(|w| w.parse::<f32>().ok());
        if line.starts_with('T') {
            tool = line.split(' ').next().unwrap().into();
        }
        match word('G').map(|g| g as i32) {
            Some(g @ (81 | 84)) => cycle = g,
            Some(80) => cycle = 0,
            Some(g @ 0..=3) => mode = g,
            _ => {}
        }
        let (nx, ny) = (word('X').unwrap_or(x), word('Y').unwrap_or(y));
        if cycle > 0 {
            if word('X').is_some() {
                v.push((format!("{tool} G{cycle} {nx} {ny}"), 0.0));
            }
        } else {
            z = word('Z').unwrap_or(z);
            if z < 0.0 && mode == 1 && (nx, ny) != (x, y) {
                v.push((format!("{tool} line {x} {y} {nx} {ny}"), 0.0));
            } else if z < 0.0 && mode > 1 && word('I').is_some() {
                let (cx, cy) = (x + word('I').unwrap(), y + word('J').unwrap());
                let turn = ((ny - cy).atan2(nx - cx) - (y - cy).atan2(x - cx)).to_degrees() * if mode == 2 { -1.0 } else { 1.0 };
                let turn = if turn < 0.01 { turn + 360.0 } else { turn };
                let name = format!("{tool} G{mode} {cx:.1} {cy:.1}");
                match v.last_mut().filter(|l| l.0 == name) {
                    Some(l) => l.1 += turn,
                    None => v.push((name, turn)),
                }
            }
        }
        (x, y) = (nx, ny);
    }
    v.into_iter().map(|(name, turn)| format!("{name} {turn:.0}")).collect()
}

/// The example is the ISO format: the same text where holes are drilled and tapped, the same holes and cuts where a
/// cutout is milled.
#[test]
fn the_example_template_does_what_the_iso_format_does() {
    use openecraft_core::manufacturing::template::EXAMPLE;
    use openecraft_core::model::panel::{CutoutForm, CutoutShape};
    use openecraft_core::panel::{ItemKind, PanelItem};
    let mut prj = demo_project();
    let next = prj.layout.enclosures[0].items.iter().map(|i| i.id).max().unwrap() + 1;
    let cutout = |k: u64, x: f32, shape, angle, radius| PanelItem { id: next + k, kind: ItemKind::Cutout, face: Face::Left, x, y: 100.0 + 150.0 * k as f32, w: 110.0, h: 70.0, cutout: CutoutForm { shape, angle, radius }, ..Default::default() };
    prj.layout.enclosures[0].items.extend([cutout(0, 40.0, CutoutShape::Rect, 0.0, 0.0), cutout(1, 40.0, CutoutShape::Rect, 20.0, 12.0), cutout(2, 40.0, CutoutShape::Slot, 0.0, 0.0)]);
    let iso = builtin().remove(0);
    let own = Machine { dialect: Dialect::Template, template: EXAMPLE.into(), ..iso.clone() };
    for (face, tab_width) in [(Face::Plate, 0.0), (Face::Door, 0.0), (Face::Left, 0.0), (Face::Left, 3.0)] {
        let s = Strategy { tab_width, ..Default::default() };
        let of = |m: &Machine| program(&plan(&prj, 0, face, m, &s), m);
        let (a, b) = (of(&iso), of(&own));
        if face == Face::Plate {
            assert_eq!(a, b);
        }
        assert!(done(&a).len() > 3, "{a}");
        assert_eq!(done(&a), done(&b), "{face:?} {tab_width}");
    }
}

/// The program that mills what stays of the holding tabs: it stops first, and cuts only where the first one lifted.
#[test]
fn a_rework_program_stops_and_cuts_the_tabs() {
    use openecraft_core::manufacturing::template::EXAMPLE;
    let mut prj = demo_project();
    let mut it = openecraft_core::panel::new_cutout(&mut prj, 0, Face::Door, openecraft_core::geom::R::from_points(openecraft_core::geom::p(300.0, 600.0), openecraft_core::geom::p(500.0, 750.0)));
    it.cutout.radius = 10.0;
    prj.layout.enclosures[0].items.push(it);
    let s = Strategy { tab_width: 2.0, ..Default::default() };
    let machine = |id: &str| builtin().into_iter().find(|m| m.id == id).unwrap();
    let iso = machine("drill_mill_iso");
    let first = plan(&prj, 0, Face::Door, &iso, &s);
    let rework = first.rework(&iso, "_rework").unwrap();
    assert_eq!((rework.tabs(), rework.program.as_str()), (first.tabs(), "CAB1_door_rework"));
    assert!(first.tabs() >= 4 && rework.milled < 0.2 * first.milled && rework.problems.is_empty());
    let text = program(&rework, &iso);
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
    assert!(at("M0 (REWORK") < at("M6"));
    assert!(!text.contains("G81") && !text.contains("G84"));
    let plunges = |t: &str| t.matches("G1 Z-").count();
    assert_eq!(plunges(&text), first.tabs());
    assert!(!program(&first, &iso).contains("REWORK"));
    let tnc = machine("drill_mill_heidenhain");
    let h = program(&rework, &tnc);
    assert!(h.contains("STOP M0") && h.contains("BEGIN PGM CAB1_DOOR_REWORK MM"));
    assert_eq!(h.matches("L Z-").count(), first.tabs());
    // As a template: the same cuts; one without the stop is named.
    let mut own = Machine { dialect: Dialect::Template, template: EXAMPLE.into(), ..iso.clone() };
    let written = program(&rework, &own);
    assert!(written.contains("M0 (REWORK") && plunges(&written) == first.tabs());
    own.template = EXAMPLE.replace("[rework]", "[manual]").replacen("[manual]\nM0 (REWORK CUTS THE TABS: BREAK OUT OR HOLD THE PIECES FIRST)\n", "", 1);
    assert!(first.rework(&own, "_r").unwrap().problems[0].contains("[rework]"));
    // Nothing to rework: no tabs, or a list without paths.
    assert!(plan(&prj, 0, Face::Door, &iso, &Strategy::default()).rework(&iso, "_rework").is_none());
    assert!(first.rework(&machine("busbar_cnc"), "_rework").is_none());
}
