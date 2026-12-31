use super::*;
use crate::model::Axis3;

fn solid(z: f32) -> Solid {
    Solid { name: "s".into(), color: [1, 2, 3], transparent: false, triangles: vec![[[0.0, 0.0, z], [10.0, 0.0, z], [0.0, 10.0, z + 1.0]]], colors: Vec::new() }
}

#[test]
fn a_section_keeps_one_side_of_the_plane_and_reports_the_cut() {
    let tri = [[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]];
    let plane = SectionPlane { axis: Axis3::X, at: 5.0, flip: false };
    let (kept, cuts) = cut(&tri, &plane);
    assert!(!kept.is_empty() && kept.iter().flatten().all(|q| q[0] <= 5.0 + 1e-4));
    assert_eq!(cuts.len(), 1);
    assert!(cuts[0].iter().all(|q| (q[0] - 5.0).abs() < 1e-4));
    let (other, _) = cut(&tri, &SectionPlane { flip: true, ..plane });
    assert!(other.iter().flatten().all(|q| q[0] >= 5.0 - 1e-4));
    let (none, no_cuts) = cut(&tri, &SectionPlane { at: -1.0, ..plane });
    assert!(none.is_empty() && no_cuts.is_empty());
    let (all, _) = cut(&tri, &SectionPlane { at: 50.0, ..plane });
    assert_eq!(all, tri);
}

#[test]
fn an_exploded_view_moves_parts_away_from_the_middle() {
    let solids = [solid(0.0), solid(50.0), solid(100.0)];
    let mut v = ModelView { explode_axis: Axis3::Z, ..ModelView::default() };
    assert!(explode_offsets(&solids, &v).iter().all(|o| *o == [0.0; 3]));
    v.explode = 1.0;
    let o = explode_offsets(&solids, &v);
    assert!(o[0][2] < 0.0 && o[1][2].abs() < 1.0 && o[2][2] > 0.0);
    assert_eq!(o[0][0], 0.0);
    let moved = shown(&solids, &v, false);
    assert!(moved[2].triangles[0][0][2] > solids[2].triangles[0][0][2]);
}

#[test]
fn views_project_onto_the_page() {
    assert_eq!(project(ViewDir::Front, [1.0, 2.0, 3.0])[..2], [1.0, 2.0]);
    assert_eq!(project(ViewDir::Right, [1.0, 2.0, 3.0])[..2], [-3.0, 2.0]);
    assert_eq!(project(ViewDir::Top, [1.0, 2.0, 3.0])[..2], [1.0, -3.0]);
    assert_eq!(project(ViewDir::Back, [1.0, 2.0, 3.0]), [-1.0, 2.0, -3.0]);
    assert_eq!(project(ViewDir::Left, [1.0, 2.0, 3.0]), [3.0, 2.0, -1.0]);
    // Every view looks at the model from outside: the side it faces is nearest.
    for (dir, near) in [(ViewDir::Front, [0.0, 0.0, 1.0]), (ViewDir::Back, [0.0, 0.0, -1.0]), (ViewDir::Left, [-1.0, 0.0, 0.0]), (ViewDir::Right, [1.0, 0.0, 0.0]), (ViewDir::Top, [0.0, 1.0, 0.0])] {
        assert!(project(dir, near)[2] > 0.0, "{dir:?}");
    }
    let up = project(ViewDir::Iso, [0.0, 10.0, 0.0])[1] - project(ViewDir::Iso, [0.0; 3])[1];
    assert!(up > 0.0);
    assert_eq!(length(&HandDim { a: [0.0; 3], b: [3.0, 4.0, 0.0] }), 5.0);
}

#[test]
fn closed_doors_are_shown_only_when_asked_for() {
    let mut door = solid(200.0);
    door.transparent = true;
    let solids = [solid(0.0), door];
    let v = ModelView::default();
    assert_eq!(shown(&solids, &v, false).len(), 1);
    assert_eq!(shown(&solids, &v, true).len(), 2);
}

/// The demo project with a model view page of its enclosure at the end.
fn demo_page(m: ModelView) -> (Project, usize) {
    let mut prj = crate::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let mut page = Page::new(99_001, "MV", "", PageKind::Model(id));
    page.model = m;
    prj.pages.push(page);
    let at = prj.pages.len() - 1;
    (prj, at)
}

fn names(prj: &Project, at: usize, c: &ViewContent) -> Vec<String> {
    let e = enclosures(prj, &prj.pages[at])[0];
    chosen(prj, &crate::export3d::lineup_sources(prj, e, false), c).into_iter().map(|s| s.name).collect()
}

#[test]
fn a_view_shows_the_items_that_meet_every_condition() {
    let (prj, at) = demo_page(ModelView::default());
    let e = &prj.layout.enclosures[0];
    let all = names(&prj, at, &ViewContent::default());
    assert_eq!(all, crate::export3d::enclosure_solids(&prj, e).into_iter().map(|s| s.name).collect::<Vec<_>>());
    let on = |f: panel::Face, k: ItemKind| e.items.iter().filter(|i| i.face == f && i.kind == k).map(|i| i.tag.clone()).collect::<Vec<_>>();
    let door = ViewContent { face: Some(panel::Face::Door), kinds: vec![ItemKind::Device], ..Default::default() };
    assert!(!on(panel::Face::Door, ItemKind::Device).is_empty());
    assert_eq!(names(&prj, at, &door), on(panel::Face::Door, ItemKind::Device));
    // With the enclosure: its components too, still without the other items.
    let around = names(&prj, at, &ViewContent { enclosure: true, ..door.clone() });
    assert!(around.len() > names(&prj, at, &door).len() && around.iter().any(|n| n.contains(&e.name)) && !around.contains(&"Cable duct".to_string()));
    // A rail brings the devices on it.
    let rail = e.items.iter().find(|i| i.kind == ItemKind::Rail && panel::mounting::mounted_items(e, &[i.id]).len() > 1).unwrap();
    let chosen = names(&prj, at, &ViewContent { items: vec![rail.id], ..Default::default() });
    assert_eq!(chosen.len(), panel::mounting::mounted_items(e, &[rail.id]).len());
    assert!(chosen.contains(&"Mounting rail".to_string()));
    assert!(names(&prj, at, &ViewContent { items: vec![987_654_321], ..Default::default() }).is_empty(), "an item that is gone");
}

#[test]
fn a_picture_is_kept_to_a_hundredth_of_a_millimetre() {
    let m = ModelView { section: Some(SectionPlane { axis: crate::model::Axis3::Z, at: 100.0, flip: false }), ..ModelView::default() };
    let (prj, at) = demo_page(m);
    let now = live(&prj, &prj.pages[at], 0).unwrap();
    let kept = thawed(&freeze(&prj, &prj.pages[at], 0).unwrap()).unwrap();
    assert!(!now.cuts.is_empty() && !now.faces.is_empty());
    assert_eq!((now.faces.len(), now.cuts.len()), (kept.faces.len(), kept.cuts.len()));
    for (a, b) in now.faces.iter().zip(&kept.faces) {
        assert_eq!(a.1, b.1);
        assert!(a.0.iter().zip(&b.0).all(|(p, q)| p.dist(*q) < 0.01), "{a:?} {b:?}");
    }
    // Small enough to live in a project: some bytes a face.
    let size = freeze(&prj, &prj.pages[at], 0).unwrap().bytes().unwrap().len();
    assert!(size < now.faces.len() * 16, "{size} bytes for {} faces", now.faces.len());
}

#[test]
fn damaged_and_later_pictures_are_not_read() {
    let (prj, at) = demo_page(ModelView::default());
    let good = bytes_of(&live(&prj, &prj.pages[at], 0).unwrap());
    assert!(picture_of(&good).is_some());
    for n in [0, 1, 2, 10, good.len() - 1] {
        assert!(picture_of(&good[..n]).is_none(), "{n}");
    }
    let mut later = good.clone();
    later[0] = PICTURE_VERSION + 1;
    assert!(picture_of(&later).is_none() && picture_of(&[good, vec![0]].concat()).is_none());
    assert!(thawed(&Document::new("x", b"no archive")).is_none());
    // A count larger than the file does not reserve room for it.
    assert!(picture_of(&[PICTURE_VERSION, 0xff, 0xff, 0xff, 0xff, 0x7f]).is_none());
}

#[test]
fn a_frozen_view_is_outdated_once_what_it_shows_changed() {
    let (mut prj, at) = demo_page(ModelView { views: vec![ViewPlace { content: ViewContent { kinds: vec![ItemKind::Duct], ..Default::default() }, ..Default::default() }], ..Default::default() });
    for i in 0..2 {
        let mut v = prj.pages[at].model.places().swap_remove(i);
        v.frozen = Some(freeze(&prj, &prj.pages[at], i).unwrap());
        prj.pages[at].model.set_place(i, v);
    }
    assert!(outdated(&prj, &prj.pages[at]).is_empty());
    let device = prj.layout.enclosures[0].items.iter().position(|i| i.kind == ItemKind::Device).unwrap();
    prj.layout.enclosures[0].items[device].x += 5.0;
    assert_eq!(outdated(&prj, &prj.pages[at]), [0], "the ducts of the second view stand as before");
}

#[test]
fn what_a_frozen_view_shows_is_locked() {
    let (prj, at) = demo_page(ModelView::default());
    let mut m = prj.pages[at].model.clone();
    m.views.push(ViewPlace::default());
    m.frozen = Some(freeze(&prj, &prj.pages[at], 0).unwrap());
    let changed = |f: &dyn Fn(&mut ModelView)| {
        let mut after = m.clone();
        f(&mut after);
        check_frozen(&m, &after).is_ok()
    };
    for f in [&(|m: &mut ModelView| m.dir = ViewDir::Top) as &dyn Fn(&mut ModelView), &|m| m.doors = true, &|m| m.content.enclosure = true, &|m| m.explode = 1.0, &|m| m.lineup = true, &|m| m.section = Some(SectionPlane::default())] {
        assert!(!changed(f));
    }
    assert!(changed(&|m| m.at = Some([1.0, 2.0])) && changed(&|m| m.overall = true) && changed(&|m| m.dimensions.push(HandDim { a: [0.0; 3], b: [1.0; 3] })));
    assert!(changed(&|m| m.views.clear()) && changed(&|m| m.views[0].dir = ViewDir::Top), "the other view is free");
    assert!(changed(&|m| (m.frozen, m.dir) = (None, ViewDir::Top)), "released");
}
