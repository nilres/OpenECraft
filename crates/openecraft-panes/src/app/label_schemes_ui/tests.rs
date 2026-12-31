use super::*;
use crate::test_steps::{click, one_step, refused, texts_seen};
use openecraft_core::model::PageKind;

/// The demo project with the place of its first mounting layout page.
fn mounting() -> (Session, PageAt, usize) {
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let pi = session.prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let page = PageAt::of(&session.prj, pi);
    (session, page, pi)
}

#[test]
fn every_click_of_the_card_is_one_step_and_undo_takes_it_back() {
    let (mut session, page, pi) = mounting();
    let ctx = egui::Context::default();
    let steps = click(&ctx, tr("New"), |ui| card(ui, &session.prj, ""));
    let [LabelStep::New(new)] = &steps[..] else { panic!("{steps:?}") };
    let new = new.clone();
    one_step(&mut session, "set_panel_label_scheme", |s| run(s, page, steps[0].clone())).unwrap();
    assert_eq!((session.prj.pages[pi].label_scheme.as_str(), session.prj.panel_label_schemes.len()), (new.name.as_str(), 1));
    let rules = vec![LabelRule { hidden: true, ..LabelRule::new(Labelled::Duct) }];
    one_step(&mut session, "set_panel_label_scheme", |s| run(s, page, LabelStep::Set(PanelLabelScheme { rules: rules.clone(), ..new.clone() }))).unwrap();
    assert_eq!(session.prj.panel_label_schemes[0].rules, rules);
    one_step(&mut session, "set_page", |s| run(s, page, LabelStep::Choose(String::new()))).unwrap();
    one_step(&mut session, "set_page", |s| run(s, page, LabelStep::Choose(new.name.clone()))).unwrap();
    let steps = click(&ctx, tr("Remove"), |ui| card(ui, &session.prj, &new.name));
    assert_eq!(steps, [LabelStep::Remove(new.name.clone())]);
    one_step(&mut session, "set_panel_label_scheme", |s| run(s, page, steps[0].clone())).unwrap();
    assert!(session.prj.pages[pi].label_scheme.is_empty() && session.prj.panel_label_schemes.is_empty());
}

#[test]
fn a_scheme_that_another_page_uses_or_that_is_wrong_is_refused() {
    let (mut session, page, pi) = mounting();
    let new = PanelLabelScheme { name: "Mine".into(), rules: Vec::new() };
    run(&mut session, page, LabelStep::New(new.clone())).unwrap();
    let other = PageAt::of(&session.prj, (0..session.prj.pages.len()).find(|i| *i != pi).unwrap());
    run(&mut session, other, LabelStep::Choose("Mine".into())).unwrap();
    refused(&mut session, |s| run(s, page, LabelStep::Remove("Mine".into())));
    assert_eq!(session.prj.pages[pi].label_scheme, "Mine", "the page keeps it too");
    let wrong = LabelRule { format: "item.nothing".into(), ..LabelRule::new(Labelled::Rail) };
    refused(&mut session, |s| run(s, page, LabelStep::Set(PanelLabelScheme { rules: vec![wrong], ..new })));
}

#[test]
fn a_scheme_of_a_standard_is_shown_without_its_fields() {
    let (mut session, _, _) = mounting();
    let ctx = egui::Context::default();
    let own = PanelLabelScheme { name: "House".into(), rules: Vec::new() };
    session.prj.test_edit().panel_label_schemes.push(own.clone());
    let seen = texts_seen(&ctx, |ui| _ = card(ui, &session.prj, "House"));
    assert!(seen.iter().any(|t| t == tr("Cable ducts")), "{seen:?}");
    let mut prj = session.prj.test_edit();
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().panel_label_scheme.push(own);
    drop(prj);
    let seen = texts_seen(&ctx, |ui| _ = card(ui, &session.prj, "House"));
    assert!(!seen.iter().any(|t| t == tr("Cable ducts")) && seen.iter().any(|t| t.contains("acme")), "{seen:?}");
}

/// A page a branch holds keeps its scheme, and a branch limited to a section leaves the schemes of the project alone.
#[test]
fn a_working_section_keeps_the_scheme_of_its_page_and_the_schemes_of_the_project() {
    use openecraft_core::collab::held;
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let (session, page, pi) = mounting();
    let kept = |session: &mut Session, step: LabelStep| {
        let before = openecraft_core::model::Project::clone(&session.prj);
        let steps = session.history.undo_steps();
        assert!(run(session, page, step).unwrap_err().contains("Kept"));
        assert!(before == *session.prj && session.history.undo_steps() == steps);
    };
    let mut prj = openecraft_core::model::Project::clone(&session.prj);
    let filter = format!("page.name = \"{}\"", prj.pages[pi].name);
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Page, filter, working_section: true, ..Default::default() });
    prj.panel_label_schemes.push(PanelLabelScheme { name: "House".into(), rules: Vec::new() });
    let limit = held::take(&prj, "sub", "Kept").unwrap();
    let new = PanelLabelScheme { name: "Mine".into(), rules: Vec::new() };
    let set = PanelLabelScheme { name: "House".into(), rules: vec![LabelRule { hidden: true, ..LabelRule::new(Labelled::Duct) }] };
    let mut main = prj.clone();
    held::hold(&mut main.subprojects, limit.clone());
    let mut session = Session::new(main, None);
    for step in [LabelStep::Choose("House".into()), LabelStep::New(new.clone())] {
        kept(&mut session, step);
    }
    prj.subprojects.limit = Some(limit);
    let mut session = Session::new(prj, None);
    for step in [LabelStep::New(new), LabelStep::Set(set), LabelStep::Remove("House".into())] {
        kept(&mut session, step);
    }
    run(&mut session, page, LabelStep::Choose("House".into())).unwrap();
    assert_eq!(session.prj.pages[pi].label_scheme, "House", "the page is the branch's");
}
