use super::*;
use crate::analysis::Analysis;
use crate::forms::ReportForm;
use crate::manufacturing::bars::{BarHole, Bend};
use crate::model::{PageKind, Project, ReportKind};

/// Records the texts drawn and the points of everything drawn.
#[derive(Default)]
struct Sheet(Vec<String>, Vec<P>);

impl Draw for Sheet {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.1.extend([a, b]);
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, _: Ink, _: bool) {
        self.1.extend_from_slice(pts);
    }
    fn circle(&mut self, c: P, r: f32, _: f32, _: Ink, _: bool) {
        self.1.extend([p(c.x - r, c.y - r), p(c.x + r, c.y + r)]);
    }
    fn text(&mut self, pos: P, text: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.0.push(text.into());
        self.1.push(pos);
    }
}

/// A joggle of 100 × 10 with a joint of 2 × 2 holes and a slot.
fn joggle(enclosure: &str) -> CopperBar {
    let hole = |segment, at, across| BarHole { segment, at, diameter: 13.5, across, ..Default::default() };
    CopperBar {
        id: 1,
        enclosure: enclosure.into(),
        name: "L1".into(),
        width: 100.0,
        thickness: 10.0,
        count: 3,
        segments: vec![300.0, 80.0, 400.0],
        bends: vec![Bend { angle: 90.0, ..Default::default() }, Bend { angle: -90.0, ..Default::default() }],
        holes: vec![hole(0, 40.0, -25.0), hole(0, 40.0, 25.0), hole(0, 90.0, -25.0), hole(0, 90.0, 25.0), BarHole { segment: 2, at: 200.0, diameter: 11.0, slot: 30.0, ..Default::default() }],
        ..Default::default()
    }
}

/// The texts of report page `page` as drawn.
fn page_texts(prj: &Project, page: usize) -> String {
    let an = Analysis::with_builtin(prj);
    let idx = crate::index::Index::build(prj);
    let mut s = Sheet::default();
    crate::render::draw_page(&mut s, prj, &idx, &an, page, &crate::render::Opts::default());
    s.0.join("\n")
}

#[test]
fn copper_bars_are_listed_and_drawn_flat_and_bent() {
    let mut prj = crate::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    // The joggle and a bar bent edgewise.
    let joggle = joggle(&e);
    let edge = CopperBar { id: 2, enclosure: e.clone(), name: "N".into(), width: 50.0, thickness: 10.0, count: 1, segments: vec![200.0, 250.0], bends: vec![Bend { angle: 90.0, edgewise: true, radius: 50.0 }], ..Default::default() };
    let flat = joggle.flat(&prj.layout.manufacturing.bar_rules);
    let (length, first_bend) = (num(flat.length), num(flat.bends[0].at));
    prj.layout.manufacturing.bars = vec![joggle, edge];
    let page = crate::sample::add_page(&mut prj, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let an = Analysis::with_builtin(&prj);
    // The list: a row per bar.
    let t = an.report(&prj, ReportKind::CopperBars).unwrap();
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[0][..8], ["L1", e.as_str(), "100 x 10", "3", length.as_str(), "2", "4", "1"]);
    assert!(t.rows[0][8].is_empty(), "{:?}", t.rows[0]);
    // The drawing: both bars on the page with their profile, bends, holes and slots and
    // the dimensions from the start of the bar and from its lower edge.
    let mut s = Sheet::default();
    crate::render::draw_page(&mut s, &prj, &crate::index::Index::build(&prj), &an, page, &crate::render::Opts::default());
    let has = |x: &str| s.0.iter().any(|t| t == x);
    let text = s.0.join("\n");
    assert!(has(&format!("L1 ({e}): Cu 100 x 10 mm, 3 pieces, developed length {length} mm")), "{text}");
    assert!(text.contains("B1: 90° up, R 10 mm, at ") && text.contains("B2: 90° down, R 10 mm, at "), "{text}");
    assert!(text.contains("B1: 90° edgewise to the upper edge, R 50 mm, at "), "{text}");
    assert!(has("Bending order: B1, B2"), "{text}");
    assert!(has("Ø13.5") && has("11 x 30"), "{text}");
    assert!(["0", "40", "90", "25", "75", "100", &length, &first_bend].iter().all(|v| has(v)), "{text}");
    // The bent shape with the outer length of each segment.
    assert!(["300", "80", "400"].iter().all(|v| has(v)), "{text}");
}

/// The rows per page of a report form do not change the two bars a page of the drawing,
/// and a page of more rows still keeps every bar inside the frame.
#[test]
fn every_bar_stays_on_the_page() {
    let mut prj = crate::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    prj.layout.manufacturing.bars = (1..=5).map(|i| CopperBar { id: i, name: format!("L{i}"), ..joggle(&e) }).collect();
    prj.forms.reports.insert(ReportKind::CopperBars.into(), ReportForm { rows: 30, graphic: true, ..Default::default() });
    let page = crate::sample::add_page(&mut prj, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let an = Analysis::with_builtin(&prj);
    let mut t = crate::report_blocks::page_table(&prj, &an, page).unwrap();
    assert!(t.graphic);
    assert_eq!(t.rows.len(), BAR_DRAWINGS_PER_PAGE);
    t.rows = an.report(&prj, ReportKind::CopperBars).unwrap().rows.clone();
    let frame = crate::frame::of_page(&prj, page);
    let mut s = Sheet::default();
    draw(&mut s, &t, &frame);
    assert!(s.0.iter().any(|x| x.starts_with("L5 (")), "{:?}", s.0);
    let a = frame.area();
    let outside: Vec<&P> = s.1.iter().filter(|q| q.x < a.min.x || q.x > a.max.x || q.y < a.min.y || q.y > a.max.y).collect();
    assert!(outside.is_empty(), "{a:?}: {outside:?}");
}

/// A page output to another project draws the bars of the project it comes from, not
/// the bars of the same name in the other project.
#[test]
fn an_output_page_draws_the_bars_of_its_own_project() {
    let mut src = crate::sample::demo_project();
    src.info.name = "Source".into();
    let e = src.layout.enclosures[0].name.clone();
    src.layout.manufacturing.bars = vec![joggle(&e)];
    let page = crate::sample::add_page(&mut src, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let mut target = crate::sample::demo_project();
    target.info.name = "Target".into();
    target.layout.manufacturing.bars = vec![CopperBar { id: 7, enclosure: e.clone(), name: "L1".into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![500.0], ..Default::default() }];
    let an = Analysis::with_builtin(&src);
    assert_eq!(crate::report_blocks::output_to_project(&src, &an, &[page], &mut target), Ok(1));
    let out = target.pages.iter().position(|pg| pg.report.as_ref().is_some_and(|r| r.frozen.is_some())).unwrap();
    let text = page_texts(&target, out);
    assert!(text.contains(&format!("L1 ({e}): Cu 100 x 10 mm, 3 pieces")), "{text}");
    assert!(text.contains("Bending order: B1, B2") && !text.contains("Cu 20 x 5"), "{text}");
    // Without any bars of its own.
    target.layout.manufacturing.bars.clear();
    assert!(page_texts(&target, out).contains("Cu 100 x 10 mm"));
}

/// Records the polygons drawn.
#[derive(Default)]
struct Polys(Vec<(Vec<P>, Ink, bool)>);

impl Draw for Polys {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, pts: &[P], _: bool, _: f32, ink: Ink, fill: bool) {
        self.0.push((pts.to_vec(), ink, fill));
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
}

#[test]
fn placed_bars_are_drawn_on_the_mounting_layout_of_their_face() {
    let mut prj = crate::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    let place = crate::manufacturing::BarPlace { at: [100.0, 200.0, 2.5], ..Default::default() };
    prj.layout.manufacturing.bars = vec![CopperBar { id: 987_654, enclosure: e, name: "L1".into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![400.0], place: Some(place), ..Default::default() }];
    let draw = |face: Face| {
        let mut d = Polys::default();
        let problems = BTreeSet::from([987_654]);
        crate::render::draw_enclosure(&mut d, &prj.layout.enclosures[0], face, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &problems, &prj);
        d.0
    };
    let polys = draw(Face::Plate);
    // Filled, its four edges and both ends, marked as a problem.
    let marked: Vec<&Vec<P>> = polys.iter().filter(|(_, ink, fill)| *ink == Ink::Error && !fill).map(|(pts, _, _)| pts).collect();
    assert_eq!(marked.len(), 6);
    let span = |pts: &Vec<P>| pts.iter().map(|q| q.x).fold(f32::MIN, f32::max) - pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    assert_eq!(marked.iter().filter(|pts| (span(pts) - 400.0).abs() < 0.01).count(), 4);
    assert!(polys.iter().any(|(_, ink, fill)| *ink == Ink::Fill && *fill));
    assert!(!draw(Face::Door).iter().any(|(_, ink, _)| *ink == Ink::Error));
}
