use super::*;
use crate::builtin::testing::*;

#[test]
fn climate_and_sizing_of_the_demo() {
    let mut s = demo_session();
    let c = run(&mut s, "enclosure_climate", json!({})).unwrap();
    assert_eq!(c[0]["installation"], "wall_mounted");
    assert!(c[0]["power_loss_w"].as_f64().unwrap() > 10.0);
    assert!(c[0]["fan_m3_per_h"].is_null());
    let name = c[0]["enclosure"].as_str().unwrap().to_string();
    let c = run(&mut s, "enclosure_climate", json!({ "enclosure": name, "material": "plastic", "extra_loss": 300.0 })).unwrap();
    assert_eq!(c[0]["material"], "plastic");
    assert!(c[0]["fan_m3_per_h"].as_f64().unwrap() > 0.0);
    assert!(run(&mut s, "enclosure_climate", json!({ "enclosure": name, "material": "wood" })).unwrap_err().contains("Unknown material"));
    let c = run(&mut s, "enclosure_climate", json!({ "enclosure": name, "sealed": true, "humidity": 60.0, "altitude": 1500.0 })).unwrap();
    assert!(c[0]["fan_m3_per_h"].is_null() && c[0]["heat_exchanger_w_per_k"].as_f64().unwrap() > 0.0);
    let dew = climate::dew_point(c[0]["ambient"][1].as_f64().unwrap() as f32, 60.0);
    assert!((c[0]["dew_point"].as_f64().unwrap() as f32 - dew).abs() < 0.01, "{}", c[0]["dew_point"]);
    assert_eq!((c[0]["sealed"].as_bool(), c[0]["altitude_m"].as_f64()), (Some(true), Some(1500.0)));

    let all_on = c[0]["power_loss_all_on_w"].as_f64().unwrap();
    assert_eq!((c[0]["power_loss_w"].as_f64(), c[0]["simultaneity"].as_f64()), (Some(all_on), Some(1.0)));
    let c = run(&mut s, "enclosure_climate", json!({ "enclosure": name, "simultaneity": 0.5 })).unwrap();
    assert_eq!((c[0]["power_loss_all_on_w"].as_f64(), &c[0]["invalid_simultaneity"]), (Some(all_on), &json!([])));
    assert!((c[0]["power_loss_w"].as_f64().unwrap() - (300.0 + (all_on - 300.0) / 2.0)).abs() < 0.01, "{}", c[0]);
    for wrong in [0.0, 1.1] {
        assert!(run(&mut s, "enclosure_climate", json!({ "enclosure": name, "simultaneity": wrong })).is_err());
    }

    let z = run(&mut s, "electrical_sizing", json!({})).unwrap();
    assert_eq!(z["too_thin"], json!([]));
    assert_eq!(z["voltage_drop_limit_percent"], 5.0);
    assert!(!z["cables"].as_array().unwrap().is_empty());
}

#[test]
fn the_engineering_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let name = prj.layout.enclosures.iter().find(|e| !e.is_room()).unwrap().name.clone();
    let prj = step(&p, &prj, "enclosure_climate", json!({ "enclosure": name, "material": "plastic", "extra_loss": 300.0, "simultaneity": 0.75 }), true, &[]);
    let mut thin = prj.clone();
    thin.pages.iter_mut().flat_map(|pg| &mut pg.wires).for_each(|w| w.cross_section = "0.05 mm²".into());
    step(&p, &thin, "size_wires", json!({}), true, &[]);
}

#[test]
fn assembly_ratings_are_set_and_verified() {
    let t = openecraft_core::project_templates::builtin("Distribution board (IEC 61439)").unwrap();
    let mut s = with_project(t);
    let r = run(&mut s, "assembly_ratings", json!({})).unwrap();
    let a = &r["assemblies"][0];
    assert_eq!((a["assembly"].as_str(), a["rated_current_a"].as_f64(), &a["separation"]), (Some("+DB1"), Some(32.0), &json!(["1"])));
    assert_eq!(a["incoming"][0]["device"], "+DB1-F1");
    assert_eq!(a["outgoing"].as_array().unwrap().len(), 3);
    assert_eq!(r["issues"], json!([]));
    // A rated current below the incoming fuse.
    let r = run(&mut s, "assembly_ratings", json!({ "enclosure": "+DB1", "current": 25.0, "ip": "IP54" })).unwrap();
    let a = &r["assemblies"][0];
    assert_eq!((a["rated_current_a"].as_f64(), a["ip"].as_str()), (Some(25.0), Some("IP54")));
    let issues = r["issues"].as_array().unwrap();
    assert!(issues.iter().any(|i| i["severity"] == "warning" && i["message"].as_str().unwrap().contains("+DB1-F1 let 32 A flow in")), "{issues:?}");
    assert!(run(&mut s, "assembly_ratings", json!({ "enclosure": "+DB1", "diversity": 1.5 })).is_err());
    assert!(run(&mut s, "assembly_ratings", json!({ "enclosure": "+XX" })).unwrap_err().contains("No enclosure"));
}
