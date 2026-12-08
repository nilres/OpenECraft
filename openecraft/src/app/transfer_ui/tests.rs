use super::*;
use crate::projects::MAIN;

/// The demo project in the main window and an empty project in a window of its own.
fn two_projects() -> (App, egui::Context, u32) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.own_windows = true;
    *app.session.prj.legacy_mut() = openecraft_core::sample::demo_project();
    let mut prj = Project::new_default();
    prj.info.name = "Target".into();
    app.open_project_window(prj, None);
    let n = *app.projects.ids().last().unwrap();
    (app, ctx, n)
}

#[test]
fn copy_to_project_offers_the_other_open_projects() {
    let (mut app, _ctx, n) = two_projects();
    assert_eq!(app.copy_targets().iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![n]);
    assert!(app.cmd_enabled(Cmd::CopyToProject));
    app.activate(n);
    assert_eq!(app.copy_targets().iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![MAIN]);
    app.activate(MAIN);
    app.projects.close(n);
    app.parked.retain(|p| p.project != n);
    assert!(!app.cmd_enabled(Cmd::CopyToProject));
}

#[test]
fn a_page_copied_to_another_window_arrives_there_and_the_source_stays() {
    let (mut app, ctx, n) = two_projects();
    let before = app.session.prj.clone();
    let page = app.session.prj.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().clone();
    app.copy_pages_to(&ctx, &[page.id], n);
    assert_eq!(app.session.prj, before, "the source is unchanged");
    let target = app.session_of(n).unwrap();
    assert_eq!(target.prj.pages.len(), 2);
    let copy = &target.prj.pages[1];
    assert_eq!(copy.symbols.len(), page.symbols.len());
    assert_ne!(copy.id, page.id);
    assert_eq!(target.page, 1, "the copy is shown there");
    assert!(target.dirty() && target.history.can_undo(), "one step to undo in the target");

    // The selection goes onto the current page of the other project, selected there.
    let i = app.session.prj.pages.iter().position(|p| p.id == page.id).unwrap();
    let one: BTreeSet<u64> = [page.symbols[0].id].into();
    app.copy_objects_to(&ctx, page.id, &one, n);
    let target = app.parked.iter().find(|p| p.project == n).unwrap();
    assert_eq!(target.editor.selection.len(), 1);
    assert!(target.session.prj.pages[1].symbols.iter().any(|s| target.editor.selection.contains(&s.id)));
    assert_eq!(app.session.prj.pages[i], before.pages[i]);
}
