use super::*;
use super::super::tests::{errors, opened_demo};
use openecraft_core::manufacturing::{machine_file, machines};

#[test]
fn the_file_of_a_machine_reaches_the_project_and_a_bad_one_is_reported() {
    let (ctx, mut app) = opened_demo();
    let own = machines::Machine { id: "own_mill".into(), name: "Own mill".into(), ..machines::get(&app.session.prj, "drill_mill_iso").unwrap() };
    app.machine_loaded(&ctx, &machine_file::write(&own).unwrap());
    assert!(errors(&app).is_empty(), "{:?}", errors(&app));
    assert_eq!(machines::get(&app.session.prj, "own_mill").unwrap(), own);
    app.machine_loaded(&ctx, "no machine");
    assert_eq!(errors(&app).len(), 1);
}

/// What a command refuses and an export whose plugin is switched off are said, not dropped.
#[test]
fn what_cannot_be_done_is_reported() {
    let (ctx, mut app) = opened_demo();
    app.plugins.set_enabled("panel_manufacturing", false);
    let export = Some(("cnc_programs", "CAB1_programs.zip".to_string(), serde_json::json!({ "enclosure": "+CAB1" })));
    app.machining_asked(&ctx, MachiningOut { export, errors: vec!["refused".into()], ..Default::default() });
    assert_eq!(errors(&app), ["refused", "Unknown export: cnc_programs"]);
}
