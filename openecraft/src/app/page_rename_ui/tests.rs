use super::*;
use openecraft_core::model::Project;

/// A frame of the dialog with Enter pressed in its field.
fn enter(app: &mut App) {
    let ctx = egui::Context::default();
    let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    for events in [Vec::new(), Vec::new(), vec![key(true)], vec![key(false)]] {
        ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| app.rename_pages_window(ui.ctx())).drop_without_applying_deltas();
    }
}

fn app(change: impl Fn(&mut Project)) -> App {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.pages[0].function = "QQ1".into();
    prj.pages[0].location.clear();
    change(&mut prj);
    app.session = crate::session::Session::new(prj, None);
    let mut draft = Draft::of_node(&app.session.prj, "=QQ1", vec![0]).unwrap();
    draft.text = "QQ3".into();
    app.rename_pages = Some(draft);
    app
}

#[test]
fn enter_renames_the_pages_and_closes_the_dialog() {
    let mut app = app(|_| {});
    enter(&mut app);
    assert_eq!(app.session.prj.pages[0].function, "QQ3");
    assert!(app.rename_pages.is_none());
}

#[test]
fn a_released_page_is_offered_the_next_revision() {
    let mut app = app(|prj| prj.pages[0].locked = true);
    enter(&mut app);
    assert_eq!(app.session.prj.pages[0].function, "QQ1");
    assert_eq!(app.released.as_ref().map(|p| p.command), Some("rename_page_structure"));
}
