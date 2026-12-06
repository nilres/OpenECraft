use super::*;
use crate::builtin::testing::*;

#[test]
fn settings_operators_and_requirements() {
    let mut s = demo_session();
    let e = run(&mut s, "grid_settings", json!({ "operator": "de-netze-bw", "postcode": "70173", "reserve": 20.0 })).unwrap();
    assert_eq!((e["country"].as_str(), e["operator_name"].as_str()), (Some("DE"), Some("Netze BW GmbH")));
    assert!(run(&mut s, "grid_settings", json!({ "operator": "de-nobody" })).unwrap_err().contains("de-nobody"));
    let o = run(&mut s, "grid_operators", json!({ "postcode": "10115" })).unwrap();
    assert_eq!(o["suggested"][0]["id"].as_str(), Some("de-stromnetz-berlin"));
    assert!(o["countries"].as_array().unwrap().len() >= 6);
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["network"].as_str(), Some("tn"));
    assert_eq!(r["requirements"]["main_breaker_default"].as_f64(), Some(35.0));
    let mine = json!([{ "id": "de-local", "name": "Local grid", "country": "DE", "rules": { "meter_mountings": ["three_point"] } }]);
    run(&mut s, "import_grid_profiles", json!({ "json": mine.to_string() })).unwrap();
    run(&mut s, "grid_settings", json!({ "operator": "de-local" })).unwrap();
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["meter_mountings"], json!(["three_point"]));
    let x = run(&mut s, "export_grid_profiles", json!({})).unwrap();
    assert!(x["json"].as_str().unwrap().contains("de-local"));
    // An operator without a profile gets one of the project's with the national rules;
    // a known name takes the known profile.
    let e = run(&mut s, "grid_settings", json!({ "operator_name": "Stadtwerke Müllheim" })).unwrap();
    assert_eq!((e["operator"].as_str(), e["operator_name"].as_str()), (Some("de-stadtwerke-muellheim"), Some("Stadtwerke Müllheim")));
    let r = run(&mut s, "grid_requirements", json!({})).unwrap();
    assert_eq!(r["requirements"]["main_breaker_default"].as_f64(), Some(35.0));
    assert_eq!(r["verified"].as_bool(), Some(false));
    let e = run(&mut s, "grid_settings", json!({ "operator_name": " netze  bw gmbh" })).unwrap();
    assert_eq!(e["operator"].as_str(), Some("de-netze-bw"));
}

#[test]
fn the_wizard_plans_and_generates_a_project() {
    let mut s = demo_session();
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" }, "makers": { "protection": "Siemens" } });
    let p = run(&mut s, "plan_meter_cabinet", json!({ "wizard": answers })).unwrap();
    assert_eq!(p["meters"].as_array().unwrap().len(), 2);
    assert!(!p["cabinets"].as_array().unwrap().is_empty());
    let g = run(&mut s, "generate_meter_cabinet", json!({ "wizard": answers })).unwrap();
    assert_eq!(g["name"].as_str(), Some("Bohlweg 1"));
    let f = run(&mut s, "module_fill", json!({})).unwrap();
    assert!(f["free_percent"].as_f64().unwrap() > 0.0);
    let set = run(&mut s, "grid_settings", json!({})).unwrap();
    assert_eq!(set["operator"].as_str(), Some("de-bs-netz"));
    assert!(run(&mut s, "plan_meter_cabinet", json!({ "wizard": { "building": "castle" } })).unwrap_err().contains("castle"));
}

#[test]
fn a_generated_project_goes_on_as_the_working_copy_it_replaces() {
    let mut copy = openecraft_core::sample::demo_project();
    copy.work_as(&openecraft_core::working_copy::Computer::new(|| 1), "p", 4);
    let (client, clients) = (copy.client, copy.clients.clone());
    let mut s = with_project(copy);
    let answers = json!({ "building": "two_family", "units": 2, "operator": "de-bs-netz", "site": { "street": "Bohlweg 1", "postcode": "38100", "town": "Braunschweig" } });
    run(&mut s, "generate_meter_cabinet", json!({ "wizard": answers })).unwrap();
    let prj = s.project().unwrap();
    assert_eq!((prj.client, &prj.clients), (client, &clients));
    assert_eq!(openecraft_core::objectid::client_of(prj.clone().new_id()), client);
}

#[test]
fn the_grid_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "grid_settings", json!({ "operator": "de-netze-bw", "postcode": "70173", "reserve": 20.0 }), true, &[]);
    let mine = json!([{ "id": "de-local", "name": "Local grid", "country": "DE", "rules": { "meter_mountings": ["three_point"] } }]);
    let prj = step(&p, &prj, "import_grid_profiles", json!({ "json": mine.to_string() }), true, &[]);
    step(&p, &prj, "grid_settings", json!({ "operator_name": "Stadtwerke Müllheim" }), true, &[]);
}
