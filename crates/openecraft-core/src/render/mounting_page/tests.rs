use super::*;
use crate::sample::demo_project;

fn mounting(prj: &Project) -> usize {
    prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap()
}

/// Where the outlines of the page lie: the corners of every polygon drawn.
#[derive(Default)]
struct Corners(Vec<P>);

impl Draw for Corners {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.0.extend([a, b]);
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, _: Ink, _: bool) {
        self.0.extend(pts);
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
    fn image(&mut self, _: &ImageItem) {}
}

#[test]
fn the_views_say_where_the_page_draws_the_items() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    let an = Analysis::build(&prj);
    // All faces side by side, and the plate alone at a larger scale.
    for only in [None, Some(Face::Plate)] {
        prj.pages[pi].mounting_face = only;
        let (ei, views) = views(&prj, pi).unwrap();
        let e = &prj.layout.enclosures[ei];
        let mut drawn = Corners::default();
        draw_page(&mut drawn, &prj, &an.index, &an, pi, &Opts::default());
        let v = views.iter().find(|v| v.face == Face::Plate).unwrap();
        let ducts: Vec<_> = e.items.iter().filter(|i| i.face == Face::Plate && i.kind == ItemKind::Duct).collect();
        assert!(!ducts.is_empty());
        for it in ducts {
            for q in [it.rect().min, it.rect().max] {
                let at = v.at(q);
                assert!(v.area.expand(0.01).contains(at), "{q:?} {:?}", v.area);
                assert!(drawn.0.iter().any(|c| c.dist(at) < 0.05), "{only:?} {q:?}");
                assert!(v.on_face(at).dist(q) < 0.1);
            }
        }
    }
}

#[test]
fn only_a_mounting_layout_page_has_views() {
    let mut prj = demo_project();
    let pi = mounting(&prj);
    assert!(views(&prj, 0).is_none() && views(&prj, 10_000).is_none());
    prj.layout.enclosures.clear();
    assert!(views(&prj, pi).is_none());
}

/// Roadmap F07.5: a main function names page and column of its device on the mounting layout page.
#[test]
fn a_main_function_refers_to_its_device_in_the_panel_layout() {
    use crate::references::{shown, Reference};
    install();
    let mut prj = demo_project();
    let pi = mounting(&prj);
    let all = |prj: &Project, main: bool| -> Vec<Reference> {
        let an = Analysis::build(prj);
        let e = &prj.layout.enclosures[0];
        let found = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s))).find_map(|(i, s)| {
            let def = prj.symbol(&s.sym)?;
            let placed = e.items.iter().any(|it| it.kind == ItemKind::Device && it.tag == s.tag);
            let wanted = if main { matches!(s.func(&def), Func::Main { mirror: true }) } else { matches!(s.func(&def), Func::Aux(_)) };
            (placed && wanted).then(|| shown(prj, &an.index, i, &def, s))
        });
        found.unwrap()
    };
    let refs = |prj: &Project, main: bool| -> Vec<Reference> { all(prj, main).into_iter().filter(|r| r.page == Some(pi)).collect() };
    assert!(refs(&prj, true).is_empty(), "off in a new project");
    prj.xref.panel_places = true;
    prj.xref.format.prefixes.insert("panel".into(), "%".into());
    let at = refs(&prj, true);
    let [r] = &at[..] else { panic!("one place: {at:?}") };
    assert!(r.text.starts_with(&format!("%{}.", prj.pages[pi].name)), "{r:?}");
    assert!(prj.layout.enclosures[0].items.iter().any(|i| i.id == r.sym_id));
    assert!(refs(&prj, false).is_empty(), "a contact refers to its main function alone");
    // Another page of the same enclosure is a second place; where only the first reference is wanted, it is left out.
    let id = prj.new_id();
    let kind = prj.pages[pi].kind;
    prj.pages.push(Page::new(id, "99", "", kind));
    let second = |prj: &Project| all(prj, true).iter().filter(|r| r.text.starts_with("%99.")).count();
    assert_eq!((refs(&prj, true).len(), second(&prj)), (1, 1));
    prj.xref.first_only = true;
    assert_eq!((refs(&prj, true).len(), second(&prj)), (1, 0));
    prj.pages.remove(pi);
    assert_eq!(second(&prj), 1);
}

/// The places are kept with the index: the one built after a device moved gives the new place.
#[test]
fn a_moved_device_is_referred_to_at_its_new_place() {
    install();
    let mut prj = demo_project();
    prj.xref.panel_places = true;
    let i = prj.layout.enclosures[0].items.iter().position(|i| i.kind == ItemKind::Device && i.face == Face::Plate).unwrap();
    let tag = prj.layout.enclosures[0].items[i].tag.clone();
    let mut db = crate::index::IndexDb::default();
    let place = |prj: &Project, db: &mut crate::index::IndexDb| crate::references::panel_places(prj, &db.build(prj), &tag)[0].pos;
    let before = place(&prj, &mut db);
    prj.layout.enclosures[0].items[i].x += 10.0;
    assert!(place(&prj, &mut db).x > before.x);
}
