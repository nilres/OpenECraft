use super::*;
use openecraft_core::model::Project;

#[test]
fn the_upload_of_a_connector_file_is_one_export_step() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let i = CONNECTORS.iter().position(|c| c.id == "pdm").unwrap();
    let (before, rev) = (Project::clone(&app.session.prj), app.session.history.rev);
    let bytes = app.vault_content(&What::Connector(i)).unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("documents"));
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    assert_eq!(app.session.prj.integration.log.len(), 1);
    assert!(app.session.prj.integration.baseline.contains_key("pdm"));
    app.session.undo();
    assert_eq!(Project::clone(&app.session.prj), before);
}
