use super::*;
use crate::builtin::testing::*;

#[test]
fn boxes_with_connection_points_are_drawn_by_commands() {
    let mut s = new_session();
    let b = run(&mut s, "add_device_box", json!({ "page": "1", "x": 100, "y": 100, "width": 48, "height": 24, "function_text": "Power supply" })).unwrap();
    assert_eq!((b["tag"].as_str(), b["width"].as_f64(), b["height"].as_f64()), (Some("-A1"), Some(48.0), Some(24.0)));
    let id = b["id"].as_u64().unwrap();
    // Top edge: L, N, PE pointing up; bottom edge: numbered on from 13.
    let top = run(&mut s, "add_device_connections", json!({ "page": "1", "x": 108, "y": 100, "designations": "L,N,PE" })).unwrap();
    let names: Vec<&str> = top.as_array().unwrap().iter().map(|p| p["designation"].as_str().unwrap()).collect();
    assert_eq!(names, ["L", "N", "PE"]);
    assert!(top.as_array().unwrap().iter().all(|p| p["direction"] == "up" && p["tag"] == "-A1" && p["box"] == id));
    assert_eq!((top[2]["x"].as_f64(), top[2]["pins"][0]["y"].as_f64()), (Some(124.0), Some(96.0)));
    let bottom = run(&mut s, "add_device_connections", json!({ "page": "1", "x": 108, "y": 124, "designations": "13", "count": 2 })).unwrap();
    assert_eq!((bottom[0]["designation"].as_str(), bottom[1]["designation"].as_str(), bottom[1]["direction"].as_str()), (Some("13"), Some("14"), Some("down")));
    let right = run(&mut s, "add_device_connections", json!({ "page": "1", "x": 148, "y": 108 })).unwrap();
    assert_eq!((right[0]["designation"].as_str(), right[0]["direction"].as_str()), (Some("15"), Some("right")));
    assert!(run(&mut s, "add_device_connections", json!({ "page": "1", "x": 300, "y": 200 })).unwrap_err().contains("no device box"));

    let list = run(&mut s, "list_device_boxes", json!({ "page": "1" })).unwrap();
    assert_eq!(list[0]["points"].as_array().map(Vec::len), Some(6));

    // Wider: the right edge moves with its point; a new tag takes the points along.
    let changed = run(&mut s, "update_device_box", json!({ "page": "1", "id": id, "width": 64, "tag": "-G1" })).unwrap();
    assert_eq!(changed["width"].as_f64(), Some(64.0));
    let points = changed["points"].as_array().unwrap();
    assert!(points.iter().all(|p| p["tag"] == "-G1"));
    assert!(points.iter().any(|p| p["designation"] == "15" && p["x"] == 164.0));
    // Moving the box moves its points.
    let moved = run(&mut s, "update_device_box", json!({ "page": "1", "id": id, "x": 120 })).unwrap();
    assert!(moved["points"].as_array().unwrap().iter().any(|p| p["designation"] == "L" && p["x"] == 128.0));

    let pid = points.iter().find(|p| p["designation"] == "PE").unwrap()["id"].as_u64().unwrap();
    let p = run(&mut s, "update_device_connection", json!({ "page": "1", "id": pid, "designation": "+24V", "label_dx": 2, "label_dy": -6, "label_align": "left" })).unwrap();
    assert_eq!((p["designation"].as_str(), p["designation_at"]["align"].as_str(), p["designation_at"]["dx"].as_f64()), (Some("+24V"), Some("left"), Some(2.0)));
    let p = run(&mut s, "update_device_connection", json!({ "page": "1", "id": pid, "label_auto": true, "direction": "left" })).unwrap();
    assert!(p["designation_at"].is_null());
    assert_eq!(p["direction"], "left");
    assert!(run(&mut s, "update_device_connection", json!({ "page": "1", "id": id })).is_err(), "a box is no connection point");
}

#[test]
fn copies_and_deletes_take_a_box_with_its_points() {
    let mut s = new_session();
    let id = run(&mut s, "add_device_box", json!({ "page": "1", "x": 100, "y": 100, "width": 32, "height": 16 })).unwrap()["id"].as_u64().unwrap();
    run(&mut s, "add_device_connections", json!({ "page": "1", "x": 108, "y": 100, "count": 2 })).unwrap();
    let copies = run(&mut s, "copy_items", json!({ "page": "1", "ids": [id], "dx": 0, "dy": 40 })).unwrap();
    assert_eq!(copies["ids"].as_array().map(Vec::len), Some(3));
    let list = run(&mut s, "list_device_boxes", json!({ "page": "1" })).unwrap();
    assert_eq!(list[1]["tag"], "-A2");
    assert_eq!(list[1]["points"].as_array().map(Vec::len), Some(2));
    let deleted = run(&mut s, "delete_items", json!({ "page": "1", "ids": [id] })).unwrap();
    assert_eq!(deleted["deleted"], 3);
    let symbols = run(&mut s, "list_symbols", json!({ "query": "devconn" })).unwrap();
    assert_eq!(symbols[0]["function"], "device_connection");
}
#[test]
fn a_view_box_shows_the_points_it_is_told_to() {
    let mut s = new_session();
    run(&mut s, "add_device_box", json!({ "page": "1", "x": 100, "y": 100, "width": 48, "height": 24, "tag": "-A1" })).unwrap();
    run(&mut s, "add_device_connections", json!({ "page": "1", "x": 108, "y": 100, "designations": "L,N,PE" })).unwrap();
    assert!(run(&mut s, "add_device_box", json!({ "page": "1", "x": 200, "y": 100, "width": 48, "height": 24, "role": "view" })).is_err());
    let v = run(&mut s, "add_device_box", json!({ "page": "1", "x": 200, "y": 100, "width": 48, "height": 24, "tag": "-A1", "role": "view" })).unwrap();
    assert_eq!(v["role"], "view");
    assert_eq!(v["device_pins"], json!(["L", "N", "PE"]));
    let shown = run(&mut s, "show_device_pins", json!({ "page": "1", "id": v["id"], "designations": "PE, N" })).unwrap();
    let names: Vec<&str> = shown["points"].as_array().unwrap().iter().map(|p| p["designation"].as_str().unwrap()).collect();
    assert_eq!(names, ["PE", "N"]);
    assert!(run(&mut s, "show_device_pins", json!({ "page": "1", "id": v["id"], "designations": "X" })).is_err());
    assert!(run(&mut s, "update_device_box", json!({ "page": "1", "id": v["id"], "role": "other" })).is_err());
}

#[test]
fn the_device_box_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let p = crate::Plugins::new(Vec::<String>::new());
    let prj = new_session().project().unwrap().clone();
    let prj = step(&p, &prj, "add_device_box", json!({ "page": "1", "x": 100, "y": 100, "width": 48, "height": 24, "tag": "-A1" }), true, &[]);
    let id = prj.pages[0].symbols.last().unwrap().id;
    let prj = step(&p, &prj, "add_device_connections", json!({ "page": "1", "x": 108, "y": 100, "designations": "L,N,PE" }), true, &[]);
    let pe = prj.pages[0].symbols.last().unwrap().id;
    let prj = step(&p, &prj, "update_device_box", json!({ "page": "1", "id": id, "width": 64, "tag": "-G1" }), true, &[]);
    let prj = step(&p, &prj, "update_device_connection", json!({ "page": "1", "id": pe, "designation": "+24V", "label_dx": 2, "label_dy": -6, "label_align": "left" }), true, &[]);
    let prj = step(&p, &prj, "add_device_box", json!({ "page": "1", "x": 200, "y": 100, "width": 48, "height": 24, "tag": "-G1", "role": "view" }), true, &[]);
    let view = prj.pages[0].symbols.last().unwrap().id;
    step(&p, &prj, "show_device_pins", json!({ "page": "1", "id": view, "designations": "N" }), true, &[]);
}

const L: [[f32; 2]; 6] = [[40.0, 40.0], [80.0, 40.0], [80.0, 60.0], [120.0, 60.0], [120.0, 100.0], [40.0, 100.0]];

#[test]
fn a_box_with_corners_holds_points_entered_with_their_device() {
    let mut s = new_session();
    let b = run(&mut s, "add_device_box", json!({ "page": "1", "outline": L, "tag": "-A1" })).unwrap();
    assert_eq!((b["x"].as_f64(), b["width"].as_f64(), b["outline"].as_array().map(Vec::len)), (Some(40.0), Some(80.0), Some(6)));
    let id = b["id"].as_u64().unwrap();
    let points = run(&mut s, "add_device_connections", json!({ "page": "1", "x": 88, "y": 60, "designations": "-A1:L,-A1:N,PE" })).unwrap();
    let named: Vec<(&str, &str, &str)> = points.as_array().unwrap().iter().map(|p| (p["tag"].as_str().unwrap(), p["designation"].as_str().unwrap(), p["direction"].as_str().unwrap())).collect();
    assert_eq!(named, [("-A1", "L", "up"), ("-A1", "N", "up"), ("-A1", "PE", "up")]);
    assert!(points.as_array().unwrap().iter().all(|p| p["box"] == id));
    let one = run(&mut s, "add_device_connections", json!({ "page": "1", "x": 60, "y": 100, "tag": "-A1:+24V" })).unwrap();
    assert_eq!((one[0]["tag"].as_str(), one[0]["designation"].as_str()), (Some("-A1"), Some("+24V")));
    let pid = one[0]["id"].as_u64().unwrap();
    // A point given to another device, and a designation with a sign alone.
    let p = run(&mut s, "update_device_connection", json!({ "page": "1", "id": pid, "designation": "-A1:13" })).unwrap();
    assert_eq!((p["tag"].as_str(), p["designation"].as_str()), (Some("-A1"), Some("13")));
    let p = run(&mut s, "update_device_connection", json!({ "page": "1", "id": pid, "designation": "+24V:1" })).unwrap();
    assert_eq!((p["tag"].as_str(), p["designation"].as_str()), (Some("-A1"), Some("+24V:1")));
    assert!(run(&mut s, "add_device_box", json!({ "page": "1", "outline": [[0, 0], [40, 40], [40, 0], [0, 20]] })).unwrap_err().contains("crosses itself"));
    // A copy is a new device with the same outline and its own points.
    run(&mut s, "copy_items", json!({ "page": "1", "ids": [id], "dx": 0, "dy": 80 })).unwrap();
    let list = run(&mut s, "list_device_boxes", json!({ "page": "1" })).unwrap();
    assert_eq!((list[1]["tag"].as_str(), list[1]["points"].as_array().map(Vec::len), list[1]["outline"][2][1].as_f64()), (Some("-A2"), Some(4), Some(140.0)));
}

#[test]
fn a_box_without_corners_needs_its_position_and_size() {
    let mut s = new_session();
    let whole = json!({ "page": "1", "x": 40, "y": 40, "width": 80, "height": 40 });
    for name in ["x", "y", "width", "height"] {
        let mut args = whole.clone();
        args.as_object_mut().unwrap().remove(name);
        let e = run(&mut s, "add_device_box", args).unwrap_err();
        assert!(e.contains(&format!("Missing parameter: {name}")), "{e}");
    }
    assert_eq!(run(&mut s, "list_device_boxes", json!({ "page": "1" })).unwrap(), json!([]));
    run(&mut s, "add_device_box", whole).unwrap();
}

#[test]
fn a_macro_keeps_the_outline_of_a_box() {
    let mut s = new_session();
    let id = run(&mut s, "add_device_box", json!({ "page": "1", "outline": L, "scale_texts": true })).unwrap()["id"].as_u64().unwrap();
    run(&mut s, "add_device_connections", json!({ "page": "1", "x": 100, "y": 60, "designations": "L" })).unwrap();
    let m = run(&mut s, "make_macro", json!({ "page": "1", "ids": [id], "name": "box" })).unwrap();
    run(&mut s, "insert_macro", json!({ "page": "1", "macro": m["macro"].to_string(), "x": 240, "y": 160 })).unwrap();
    let list = run(&mut s, "list_device_boxes", json!({ "page": "1" })).unwrap();
    let copy = list.as_array().unwrap().iter().find(|b| b["id"] != id).unwrap();
    assert_eq!((copy["outline"].as_array().map(Vec::len), copy["scale_texts"].as_bool(), copy["points"].as_array().map(Vec::len)), (Some(6), Some(true), Some(1)));
    let edge = |b: &Value, i: usize| b["outline"][i][0].as_f64().unwrap() - b["x"].as_f64().unwrap();
    assert_eq!(edge(copy, 3), edge(&list[0], 3));
}

#[test]
fn the_settings_of_a_box_with_corners_are_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let p = crate::Plugins::new(Vec::<String>::new());
    let prj = new_session().project().unwrap().clone();
    let prj = step(&p, &prj, "add_device_box", json!({ "page": "1", "outline": L, "tag": "-A1" }), true, &[]);
    let outer = prj.pages[0].symbols.last().unwrap().id;
    let prj = step(&p, &prj, "add_device_connections", json!({ "page": "1", "x": 100, "y": 60, "designations": "-A1:L" }), true, &[]);
    let mut wide = L;
    wide[2][1] = 72.0;
    wide[3][1] = 72.0;
    let prj = step(&p, &prj, "update_device_box", json!({ "page": "1", "id": outer, "outline": wide, "scale_texts": true }), true, &[]);
    assert!(prj.pages[0].symbols.iter().any(|s| s.pins.first().is_some_and(|d| d == "L") && s.pos.y == 72.0));
    let prj = step(&p, &prj, "add_device_box", json!({ "page": "1", "x": 44, "y": 80, "width": 24, "height": 12, "tag": "-X1", "nested": true }), true, &[]);
    let inner = prj.pages[0].symbols.last().unwrap();
    assert_eq!(inner.tag, "-A1-X1");
    let id = inner.id;
    let prj = step(&p, &prj, "update_device_box", json!({ "page": "1", "id": id, "nested": false }), true, &[]);
    assert_eq!(prj.pages[0].symbols.last().unwrap().tag, "-X1");
}
