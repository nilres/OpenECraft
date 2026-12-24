use super::*;

#[test]
fn routes_laid_by_hand_run_as_recorded() {
    let s = laid_by_hand();
    let prj = s.project().unwrap();
    let now = result(prj);
    is_as_recorded("hand_laid.json", include_str!("hand_laid.json"), &now);
    // Written and read again, they run the same way.
    let read = Project::from_json(&prj.to_json()).unwrap();
    is_as_recorded("hand_laid.json", include_str!("hand_laid.json"), &result(&read));
}

#[test]
fn a_pipe_laid_by_hand_runs_as_recorded() {
    let mut s = with_project(openecraft_core::sample::example("building_services").unwrap());
    let before = s.project().unwrap().clone();
    let key = "hose:=WAT+HR-BF1:2|=WAT+HR-RM1:1";
    let shown = run(&mut s, "show_route", json!({ "key": key, "surfaces": false })).unwrap();
    let way = shown["way"].as_array().unwrap();
    let middle = |i: usize| (way[0]["in_enclosure"][i].as_f64().unwrap() + way[way.len() - 1]["in_enclosure"][i].as_f64().unwrap()) / 2.0;
    let point = json!({ "enclosure": way[0]["enclosure"], "x": middle(0), "y": middle(1) - 200.0, "z": middle(2) + 100.0 });
    run(&mut s, "lay_route", json!({ "key": key, "points": [point] })).unwrap();
    let prj = s.project().unwrap();
    let an = Analysis::build(prj);
    let now = route_json(prj, &an, key);
    let kept: serde_json::Map<String, Value> = ["status", "length_mm", "control_points", "missed_points", "problem", "way"].iter().map(|k| (k.to_string(), now[*k].clone())).collect();
    let before = Analysis::build(&before);
    let others: BTreeMap<&str, f32> = an.routing.items.iter().filter(|i| i.key != key && before.routing.item(&i.key).is_none_or(|b| (b.length - i.length).abs() > 0.5)).map(|i| (i.key.as_str(), i.length.round())).collect();
    is_as_recorded("hand_laid_pipe.json", include_str!("hand_laid_pipe.json"), &json!({ "route": kept, "moved": others }));
}

/// A slanted stretch runs straight from the point before it to its own; from the other end of the wire it is the
/// same way.
#[test]
fn a_slanted_stretch_runs_straight_to_its_point() {
    let mut s = demo_session();
    let points = json!([{ "face": "plate", "x": 330, "y": 480 }, { "face": "plate", "x": 400, "y": 560 }]);
    let slants = |route: &Value| -> f64 {
        let way: Vec<[f64; 3]> = route["way"].as_array().unwrap().iter().map(|w| [0, 1, 2].map(|i| w["in_enclosure"][i].as_f64().unwrap())).collect();
        // How far it runs aslant: the stretch lifts off the plate on its way, so it has several pieces.
        way.windows(2).map(|w| [0, 1].map(|i| (w[0][i] - w[1][i]).abs())).filter(|d| d[0] > 5.0 && d[1] > 5.0).map(|d| d[1]).sum()
    };
    let out = run(&mut s, "lay_route", json!({ "key": SLANTED, "points": points })).unwrap();
    assert!(slants(&out["route"]) < 5.0 && out["route"]["problem"].is_null(), "{}", out["route"]);
    let square = out["route"]["length_mm"].as_f64().unwrap();
    let out = run(&mut s, "set_route_slant", json!({ "key": SLANTED, "index": 2 })).unwrap();
    assert!(slants(&out["route"]) > 70.0 && out["route"]["problem"].is_null(), "{}", out["route"]);
    let slanted = out["route"]["length_mm"].as_f64().unwrap();
    assert!(slanted < square - 20.0, "{slanted} {square}");
    // The ends of the wire exchanged: the same way from the other end, with the same stretch aslant.
    let (from, to) = SLANTED.split_once('|').unwrap();
    run(&mut s, "exchange_connection_ends", json!({ "from": from, "to": to })).unwrap();
    let turned = format!("{to}|{from}");
    let out = run(&mut s, "show_route", json!({ "key": turned, "surfaces": false })).unwrap();
    let at: Vec<f64> = out["control_points"].as_array().unwrap().iter().map(|p| p["at"][0].as_f64().unwrap()).collect();
    assert!(out["key"] == json!(turned) && at[0] > at[1], "{out}");
    assert!(slants(&out) > 70.0 && out["problem"].is_null(), "{out}");
    assert!((out["length_mm"].as_f64().unwrap() - slanted).abs() <= NEAR, "{slanted} {out}");
    // In right angles again.
    let out = run(&mut s, "set_route_slant", json!({ "key": turned, "index": 2, "slant": false })).unwrap();
    assert!(slants(&out["route"]) < 5.0 && (out["route"]["length_mm"].as_f64().unwrap() - square).abs() <= NEAR, "{square} {}", out["route"]);
}

#[test]
fn whole_numbers_of_a_result_differ_by_any_change() {
    let mut out = Vec::new();
    differences("", &json!({ "layer": 0, "length_mm": 903.0 }), &json!({ "layer": -1, "length_mm": 903.6 }), &mut out);
    assert_eq!(out, ["/layer: 0 -> -1"]);
}
