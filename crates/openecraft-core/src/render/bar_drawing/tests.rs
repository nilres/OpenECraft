use super::*;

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
