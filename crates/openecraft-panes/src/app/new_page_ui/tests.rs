use super::*;
use openecraft_core::sample::demo_project;

fn session() -> Session {
    Session::new(demo_project(), None)
}

#[test]
fn pages_created_in_a_row_follow_each_other_and_are_one_undo_step_each() {
    let mut s = session();
    let before = s.prj.pages.len();
    let mut form = NewPageForm::like(&s.prj, 0);
    form.page.description = "Reserve".into();
    form.page.name = Some("900".into());
    let first = form.create(&mut s).unwrap();
    let second = form.create(&mut s).unwrap();
    assert_eq!((first, second, form.created), (1, 2, 2));
    let names: Vec<_> = s.prj.pages[1..3].iter().map(|p| (p.name.as_str(), p.description.as_str())).collect();
    assert_eq!(names, [("900", "Reserve"), ("901", "Reserve")]);
    s.undo();
    assert_eq!(s.prj.pages.len(), before + 1);
    s.undo();
    assert_eq!(s.prj.pages.len(), before);
}

#[test]
fn a_refused_page_changes_nothing_and_keeps_the_form() {
    let mut s = session();
    let before = s.prj.pages.len();
    let mut form = NewPageForm::like(&s.prj, 0);
    form.page.name = Some(s.prj.pages[1].name.clone());
    form.page.structure = openecraft_core::structure::Dt::of_page(&s.prj.pages[1]);
    form.page.codes = s.prj.pages[1].designation.clone();
    assert!(form.create(&mut s).is_err());
    assert_eq!((s.prj.pages.len(), form.created, form.page.name.is_some()), (before, 0, true));
}

#[test]
fn drawing_the_window_changes_no_field() {
    let s = session();
    let mut form = NewPageForm::like(&s.prj, 0);
    let before = form.page.clone();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput::default(), |ui| assert_eq!(new_page(ui, &mut form, &s), None)).textures_delta.clear();
    }
    form.page.codes.retain(|_, c| !c.is_empty());
    assert_eq!(form.page, before);
}
