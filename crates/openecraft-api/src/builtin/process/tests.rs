use super::*;
use crate::builtin::testing::*;

#[test]
fn user_fluid_port_roles_are_editable_through_the_shared_registry() {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    use openecraft_core::symbols::SymbolDomain;
    let mut s = new_session();
    s.project_mut().unwrap().symbols.push(UserSymbol {
        key: "user:silencer".into(), domain: SymbolDomain::Fluid,
        pins: vec![UserPin::default()], ..Default::default()
    });
    let result = run(&mut s, "set_fluid_port_role", json!({"symbol":"user:silencer", "pin":0, "role":"exhaust"})).unwrap();
    assert_eq!(result["role"], "exhaust");
    assert_eq!(s.project().unwrap().symbols[0].fluid_ports[&0], fluid::PortKind::Exhaust);
    let definitions = run(&mut s, "list_symbols", json!({"query":"user:silencer"})).unwrap();
    assert_eq!(definitions[0]["fluid_ports"]["0"], "exhaust");
    assert!(run(&mut s, "set_fluid_port_role", json!({"symbol":"user:silencer", "pin":1, "role":"pressure"})).is_err());
    assert!(run(&mut s, "set_fluid_port_role", json!({"symbol":"user:silencer", "pin":0, "role":"unknown"})).is_err());
    run(&mut s, "set_fluid_port_role", json!({"symbol":"user:silencer", "pin":0, "role":"automatic"})).unwrap();
    assert!(s.project().unwrap().symbols[0].fluid_ports.is_empty());
}

#[test]
fn lists_of_devices_take_no_connection_points() {
    // Issue #2809: the point was gone when the project was opened again.
    let mut s = new_session();
    for (command, args) in [
        ("link_fluid_device", json!({ "tag": "-QM1", "devices": "-MB1 -MB2:A1" })),
        ("set_fluid_group", json!({ "tag": "-KH1", "members": "-QM1:1" })),
        ("set_pct_loop", json!({ "name": "101", "devices": "-BT1:3" })),
    ] {
        let refused = run(&mut s, command, args).unwrap_err();
        assert!(refused.contains("must not contain"), "{command}: {refused}");
    }
    let prj = s.project().unwrap();
    assert!(prj.fluid.links.is_empty() && prj.fluid.groups.is_empty() && prj.pct_loops.is_empty());
}

#[test]
fn pct_loops_of_the_pre_planning() {
    let mut s = new_session();
    let v = run(&mut s, "set_pct_loop", json!({ "name": "101", "description": "Tank temperature", "devices": "-KF101 -TA101" })).unwrap();
    assert_eq!(v[0]["devices"], json!(["-KF101", "-TA101"]));
    assert_eq!(v[0]["status"], "planned");
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "pid_instrument", "x": 100, "y": 100, "tag": "-BT101", "label": "TIC 101" })).unwrap();
    let v = run(&mut s, "list_pct_loops", json!({})).unwrap();
    assert_eq!(v[0]["functions"], json!(["TIC"]));
    assert_eq!(v[0]["measured_variable"], "Temperature");
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 200, "y": 100, "tag": "-KF101" })).unwrap();
    assert_eq!(run(&mut s, "list_pct_loops", json!({})).unwrap()[0]["status"], "in_engineering");
    assert!(run(&mut s, "set_pct_loop", json!({ "name": "102", "rename": "101" })).unwrap_err().contains("already exists"));
    run(&mut s, "set_pct_loop", json!({ "name": "101", "rename": "110" })).unwrap();
    let v = run(&mut s, "delete_pct_loop", json!({ "name": "110" })).unwrap();
    // The instrument still names loop 101.
    assert_eq!(v.as_array().unwrap().iter().filter(|l| l["defined"] == true).count(), 0);
    assert!(run(&mut s, "delete_pct_loop", json!({ "name": "110" })).is_err());
}

#[test]
fn the_process_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    use crate::Plugins;
    use openecraft_core::symbols::SymbolDomain;
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::new_default();
    prj.symbols.push(UserSymbol { key: "user:silencer".into(), domain: SymbolDomain::Fluid, pins: vec![UserPin::default()], ..Default::default() });
    let prj = step(&p, &prj, "set_fluid_port_role", json!({ "symbol": "user:silencer", "pin": 0, "role": "exhaust" }), true, &[]);
    let prj = step(&p, &prj, "set_fluid_defaults", json!({ "medium": "hydraulic_oil", "prefix": "S", "pressure": 12 }), true, &[]);
    let prj = step(&p, &prj, "set_medium_defaults", json!({ "medium": "hydraulic_oil", "line": "pipe", "size": "20 mm" }), true, &[]);
    let prj = step(&p, &prj, "set_line_layer", json!({ "kind": "pressure", "layer": "Supply" }), true, &[]);
    assert_eq!(prj.fluid.layers[&LineKind::Pressure], "Supply");
    let prj = step(&p, &prj, "create_line_layers", json!({}), true, &[]);
    assert_eq!((prj.fluid.layers.len(), prj.fluid.layers[&LineKind::Pressure].as_str()), (8, "Supply"));
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "fl_source", "x": 100, "y": 120 }), true, &[]);
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "fl_filter", "x": 100, "y": 100 }), true, &[]);
    let prj = step(&p, &prj, "add_wire", json!({ "page": "1", "points": [[100, 124], [100, 140], [130, 140], [130, 96], [100, 96]] }), true, &[]);
    let net = fluid::fluid_nets(&prj, &Netlist::build(&prj, false))[0].net.clone();
    let page = prj.pages[0].id;
    let prj = step(&p, &prj, "configure_hose", json!({ "hose": net, "line": "tube", "kind": "leakage", "part": "PUN-8", "length": 1.5 }), true, &[page]);
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "fl_valve52", "x": 200, "y": 100, "tag": "-QM1" }), true, &[]);
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 300, "y": 100, "tag": "-MB1" }), true, &[]);
    let prj = step(&p, &prj, "set_fluid_group", json!({ "tag": "-KH1", "kind": "valve_terminal", "slots": 4, "members": "-QM1" }), true, &[]);
    let prj = step(&p, &prj, "delete_fluid_group", json!({ "tag": "-KH1" }), true, &[]);
    let prj = step(&p, &prj, "sync_electro_fluid", json!({}), true, &[]);
    let prj = step(&p, &prj, "link_fluid_device", json!({ "tag": "-QM1", "devices": "-MB2" }), true, &[]);
    let prj = step(&p, &prj, "set_pct_loop", json!({ "name": "101", "description": "Tank temperature" }), true, &[]);
    step(&p, &prj, "delete_pct_loop", json!({ "name": "101" }), true, &[]);
}

/// #2618: `list_hoses` gives the lengths `list_routing` gives.
#[test]
fn hoses_are_listed_as_long_as_they_are_routed_in_3d() {
    let mut s = with_project(openecraft_core::sample::example("pump_room").unwrap());
    let routes = run(&mut s, "list_routing", json!({ "kind": "tube" })).unwrap();
    let hoses = run(&mut s, "list_hoses", json!({})).unwrap();
    for h in hoses["hoses"].as_array().unwrap() {
        let key = fluid::route_key(h["from"].as_str().unwrap(), h["to"].as_str().unwrap());
        let route = routes["items"].as_array().unwrap().iter().find(|r| r["key"] == key.as_str()).unwrap();
        assert!((h["routed_m"].as_f64().unwrap() * 1000.0 - route["length_mm"].as_f64().unwrap()).abs() < 1.0, "{h} {route}");
    }
}
