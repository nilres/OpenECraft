use openecraft_core::manufacturing::bars::CopperBarExt;
use openecraft_analysis::builtin_analysis;
use openecraft_core::forms::ReportForm;
use openecraft_core::geom::{p, P};
use openecraft_core::manufacturing::bars::{BarHole, Bend, CopperBar};
use openecraft_core::manufacturing::num;
use openecraft_core::model::{Page, PageKind, Project, ReportKind};
use openecraft_core::render::bar_drawing::draw;
use openecraft_core::render::{Draw, Ink, VAnchor};
use openecraft_core::report_blocks::BAR_DRAWINGS_PER_PAGE;
use openecraft_core::symbols::Anchor;

fn add_page(prj: &mut Project, name: &str, desc: &str, kind: PageKind) -> usize {
    let id = prj.new_id();
    prj.pages.push(Page::new(id, name, desc, kind));
    prj.pages.len() - 1
}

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
    let an = builtin_analysis(prj);
    let idx = openecraft_core::index::Index::build(prj);
    let mut s = Sheet::default();
    openecraft_core::render::draw_page(&mut s, prj, &idx, &an, page, &openecraft_core::render::Opts::default());
    s.0.join("\n")
}

#[test]
fn copper_bars_are_listed_and_drawn_flat_and_bent() {
    let mut prj = openecraft_core::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    // The joggle and a bar bent edgewise.
    let joggle = joggle(&e);
    let edge = CopperBar { id: 2, enclosure: e.clone(), name: "N".into(), width: 50.0, thickness: 10.0, count: 1, segments: vec![200.0, 250.0], bends: vec![Bend { angle: 90.0, edgewise: true, radius: 50.0 }], ..Default::default() };
    let flat = joggle.flat(&prj.layout.manufacturing.bar_rules);
    let (length, first_bend) = (num(flat.length), num(flat.bends[0].at));
    prj.layout.manufacturing.bars = vec![joggle, edge];
    let page = add_page(&mut prj, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let an = builtin_analysis(&prj);
    // The list: a row per bar.
    let t = an.report(&prj, ReportKind::CopperBars).unwrap();
    assert_eq!(t.rows.len(), 2);
    assert_eq!(t.rows[0][..8], ["L1", e.as_str(), "100 x 10", "3", length.as_str(), "2", "4", "1"]);
    assert!(t.rows[0][8].is_empty(), "{:?}", t.rows[0]);
    // The drawing: both bars on the page with their profile, bends, holes and slots and
    // the dimensions from the start of the bar and from its lower edge.
    let mut s = Sheet::default();
    openecraft_core::render::draw_page(&mut s, &prj, &openecraft_core::index::Index::build(&prj), &an, page, &openecraft_core::render::Opts::default());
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

/// A hole taken over from another bar counts in the list and is drawn with the name of that bar.
#[test]
fn a_hole_taken_over_is_drawn_with_the_name_of_its_bar() {
    use openecraft_core::manufacturing::bars::BarPlace;
    let mut prj = openecraft_core::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    let bar = |id: u64, name: &str, z: f32| CopperBar {
        id,
        enclosure: e.clone(),
        name: name.into(),
        width: 40.0,
        thickness: 5.0,
        count: 1,
        segments: vec![300.0],
        place: Some(BarPlace { at: [100.0, 300.0, z], along: [1.0, 0.0, 0.0], across: [0.0, -1.0, 0.0], ..Default::default() }),
        ..Default::default()
    };
    let main = CopperBar { holes: vec![BarHole { segment: 0, at: 50.0, diameter: 11.0, ..Default::default() }], ..bar(1, "MAIN", 2.5) };
    prj.layout.manufacturing.bars = vec![main, CopperBar { inherit_holes: true, ..bar(2, "TAP", 7.5) }];
    let page = add_page(&mut prj, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let an = builtin_analysis(&prj);
    let holes: Vec<String> = an.report(&prj, ReportKind::CopperBars).unwrap().rows.iter().map(|r| r[6].clone()).collect();
    assert_eq!(holes, ["1", "1"]);
    let text = page_texts(&prj, page);
    let has = |x: &str| text.lines().any(|l| l == x);
    assert!(has("Ø11") && has("Ø11 (MAIN)") && has("Holes with the name of a copper bar are taken over from it"), "{text}");
}

/// The rows per page of a report form do not change the two bars a page of the drawing,
/// and a page of more rows still keeps every bar inside the frame.
#[test]
fn every_bar_stays_on_the_page() {
    let mut prj = openecraft_core::sample::demo_project();
    let e = prj.layout.enclosures[0].name.clone();
    prj.layout.manufacturing.bars = (1..=5).map(|i| CopperBar { id: i, name: format!("L{i}"), ..joggle(&e) }).collect();
    prj.forms.reports.insert(ReportKind::CopperBars.into(), ReportForm { rows: 30, graphic: true, ..Default::default() });
    let page = add_page(&mut prj, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let an = builtin_analysis(&prj);
    let mut t = openecraft_core::report_blocks::page_table(&prj, &an, page).unwrap();
    assert!(t.graphic);
    assert_eq!(t.rows.len(), BAR_DRAWINGS_PER_PAGE);
    t.rows = an.report(&prj, ReportKind::CopperBars).unwrap().rows.clone();
    let frame = openecraft_core::frame::of_page(&prj, page);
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
    let mut src = openecraft_core::sample::demo_project();
    src.info.name = "Source".into();
    let e = src.layout.enclosures[0].name.clone();
    src.layout.manufacturing.bars = vec![joggle(&e)];
    let page = add_page(&mut src, "90", "Copper bars", PageKind::Report(ReportKind::CopperBars.into()));
    let mut target = openecraft_core::sample::demo_project();
    target.info.name = "Target".into();
    target.layout.manufacturing.bars = vec![CopperBar { id: 7, enclosure: e.clone(), name: "L1".into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![500.0], ..Default::default() }];
    let an = builtin_analysis(&src);
    assert_eq!(openecraft_core::report_blocks::output_to_project(&src, &an, &[page], &mut target), Ok(1));
    let out = target.pages.iter().position(|pg| pg.report.as_ref().is_some_and(|r| r.frozen.is_some())).unwrap();
    let text = page_texts(&target, out);
    assert!(text.contains(&format!("L1 ({e}): Cu 100 x 10 mm, 3 pieces")), "{text}");
    assert!(text.contains("Bending order: B1, B2") && !text.contains("Cu 20 x 5"), "{text}");
    // Without any bars of its own.
    target.layout.manufacturing.bars.clear();
    assert!(page_texts(&target, out).contains("Cu 100 x 10 mm"));
}
