use super::*;
use crate::app::tests::demo_app;
use crate::commands::Cmd;

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-rescue-ui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Draws the window until the project is read.
fn asked(app: &mut App, ctx: &egui::Context) {
    for _ in 0..600 {
        ctx.run_ui(egui::RawInput::default(), |ui| app.rescue_window(ui.ctx())).drop_without_applying_deltas();
        if !matches!(app.rescue, Some(Rescuing::Reading { .. })) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the project is not read");
}

/// The open project, whose save is refused, is copied with the values typed; the copy opens, the project stays open.
#[test]
fn the_open_project_is_rescued_into_a_copy() {
    let dir = temp_dir("open");
    let (mut app, ctx) = demo_app();
    app.session.prj.test_edit().electrical.supply.voltage = 400.0;
    app.session.commit(true);
    app.session.sync(|prj| {
        let mut prj = prj.clone();
        prj.electrical.supply.voltage = f32::INFINITY;
        prj
    });
    assert!(app.session.prj.checked_json().unwrap_err().contains("electrical.supply.voltage"));
    app.run(&ctx, Cmd::RescueCopy);
    let Some(Rescuing::Asking(mut dialog)) = app.rescue.take() else { panic!("the dialog opens") };
    let path = dir.join("Copy.oec").display().to_string();
    assert!(!app.save_rescue(&ctx, &dialog, Some(path.clone())) && !dir.join("Copy.oec").exists(), "not without the value");
    dialog.set_value("electrical.supply.voltage", "230");
    assert!(app.save_rescue(&ctx, &dialog, Some(path.clone())));
    let copy = io::read_project(&path, &std::fs::read(&path).unwrap()).unwrap().0;
    assert!(copy.electrical.supply.voltage == 230.0 && copy.info.properties.contains_key("Replaced values"));
    assert!(app.session.prj.electrical.supply.voltage.is_infinite());
    let _ = std::fs::remove_dir_all(dir);
}

/// A file that does not open for a missing number brings the dialog, one damaged otherwise does not.
#[test]
fn a_project_that_does_not_open_is_offered_as_a_copy() {
    let (mut app, ctx) = demo_app();
    let mut json: serde_json::Value = serde_json::from_str(&openecraft_core::sample::demo_project().to_json()).unwrap();
    json["pages"][1]["symbols"][0]["pos"]["x"] = serde_json::Value::Null;
    app.offer_rescue(&ctx, "Plant.oec".into(), json.to_string().into_bytes());
    asked(&mut app, &ctx);
    let Some(Rescuing::Asking(dialog)) = &app.rescue else { panic!("the dialog opens") };
    assert!(dialog.file_name("oec").contains("Plant") && dialog.values().is_some(), "nothing only the user knows is missing");
    app.rescue = None;
    let messages = app.messages.len();
    app.offer_rescue(&ctx, "Plant.oec".into(), b"{ \"pages\": 7 }".to_vec());
    asked(&mut app, &ctx);
    assert!(app.rescue.is_none() && app.messages.len() == messages, "told already");
    app.read_rescue(&ctx, "Plant.oec".into(), openecraft_core::sample::demo_project().to_json().into_bytes(), true);
    asked(&mut app, &ctx);
    assert!(app.rescue.is_none() && app.messages.len() == messages + 1, "nothing to rescue is told to who asked");
}
