use super::*;
use crate::model::{Axis3, HandDim, SectionPlane, ViewDir};
use crate::sample::demo_project;

fn page_with(view: ModelView) -> String {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = { let n = prj.pages.len(); crate::ops::add_page(&mut prj, PageKind::Model(id), n) };
    assert!(prj.pages[at].description.contains(&prj.layout.enclosures[0].name));
    prj.pages[at].model = view;
    crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at)
}

fn polygons(svg: &str) -> usize {
    svg.matches("<polygon").count() + svg.matches("<path").count()
}

#[test]
fn a_model_view_page_draws_the_enclosure() {
    let svg = page_with(ModelView::default());
    assert!(polygons(&svg) > 50, "{}", polygons(&svg));
    assert!(svg.contains("(1:"));
}

#[test]
fn a_section_view_leaves_out_what_lies_beyond_the_plane_and_marks_the_cut() {
    let whole = page_with(ModelView { dir: ViewDir::Front, ..ModelView::default() });
    let cut = page_with(ModelView { dir: ViewDir::Front, section: Some(SectionPlane { axis: Axis3::Z, at: 100.0, flip: false }), ..ModelView::default() });
    assert_ne!(whole, cut);
    assert!(polygons(&cut) < polygons(&whole), "{} < {}", polygons(&cut), polygons(&whole));
    assert!(cut.contains("section at z = 100 mm"));
}

#[test]
fn an_exploded_view_spreads_the_parts_over_a_larger_drawing() {
    let whole = page_with(ModelView::default());
    let exploded = page_with(ModelView { explode: 1.0, explode_axis: Axis3::Z, ..ModelView::default() });
    assert_ne!(whole, exploded);
    assert!(exploded.contains("exploded"));
}

#[test]
fn a_hand_dimension_shows_the_distance_of_its_points() {
    let plain = page_with(ModelView::default());
    let dim = page_with(ModelView { dir: ViewDir::Front, dimensions: vec![HandDim { a: [0.0, 0.0, 0.0], b: [123.0, 0.0, 0.0] }], ..ModelView::default() });
    assert!(dim.contains(">123<"), "no 123");
    assert!(!plain.contains(">123<"));
}

#[test]
fn old_files_load_without_a_model_view_and_new_ones_keep_it() {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), 0);
    let json = serde_json::to_value(&prj.pages[at]).unwrap();
    assert!(json.get("model").is_none());
    prj.pages[at].model.explode = 0.5;
    prj.pages[at].model.section = Some(SectionPlane { axis: Axis3::X, at: 12.0, flip: true });
    let back: crate::model::Page = serde_json::from_value(serde_json::to_value(&prj.pages[at]).unwrap()).unwrap();
    assert_eq!(back.model, prj.pages[at].model);
}

#[test]
fn a_model_view_without_its_enclosure_says_so() {
    let mut prj = demo_project();
    let at = { let n = prj.pages.len(); crate::ops::add_page(&mut prj, PageKind::Model(9_999_999), n) };
    assert!(crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at).contains("Enclosure not found"));
}
