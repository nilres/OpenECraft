use super::*;

#[test]
fn the_selected_projects_are_copied_into_a_folder_with_the_scope_chosen() {
    let dir = std::env::temp_dir().join(format!("openecraft-copy-selected-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("to")).unwrap();
    let prj = openecraft_core::sample::demo_project();
    let paths: Vec<String> = ["a.oec", "b.oec"].iter().map(|f| {
        let path = dir.join(f);
        std::fs::write(&path, prj.to_json()).unwrap();
        path.display().to_string()
    }).collect();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.projects_ui.copy_scope = openecraft_core::project_copy::Scope::HeaderOnly;
    let to = dir.join("to").display().to_string();
    app.copy_projects(&paths, &to);
    assert_eq!(app.projects_ui.log.len(), 2, "{:?}", app.projects_ui.log);
    for f in ["a.oec", "b.oec"] {
        let (copy, _, _) = openecraft_core::projects::read_path(&dir.join("to").join(f)).unwrap();
        assert!(copy.devices.is_empty() && copy.pages.len() == 1, "{f}");
    }
    // Copied again: refused, nothing is written over.
    app.copy_projects(&paths[..1], &to);
    assert!(app.projects_ui.log[0].starts_with(&format!("{}: ", paths[0])) && app.projects_ui.log[0].contains("exists already"), "{:?}", app.projects_ui.log);
    let _ = std::fs::remove_dir_all(&dir);
}
