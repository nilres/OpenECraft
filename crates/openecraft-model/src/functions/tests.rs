use super::*;

#[test]
fn every_library_symbol_has_a_definition() {
    let prj = Project::default();
    for sym in symbols::library() {
        let d = default_for_symbol(&prj, sym.key);
        assert!(!d.title().is_empty());
        // Symbols of a known function kind get a definition of that kind.
        if let Some(kind) = crate::parts::kind_of_symbol(sym.key) {
            assert_eq!(d.kind, kind, "{}", sym.key);
        }
    }
    assert_eq!(default_for_symbol(&prj, "pot_l1").key, "fn.potential");
    assert_eq!(default_for_symbol(&prj, "box2").key, "fn.black_box");
    assert_eq!(default_for_symbol(&prj, "no-such-symbol").key, "fn.generic");
}

#[test]
fn builtin_definitions_are_consistent() {
    let mut keys = std::collections::HashSet::new();
    for d in builtin() {
        assert!(keys.insert(d.key.as_str()), "duplicate {}", d.key);
        assert!(d.symbol.is_empty() || crate::symbols::builtin(&d.symbol).is_some(), "{}", d.key);
    }
    for c in FnCategory::ALL {
        assert!(!c.title().is_empty());
        assert!(!c.groups().is_empty());
    }
}

#[test]
fn project_definitions_are_assigned_to_symbols() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    let mut d = derive(&prj, builtin_def("fn.coil").unwrap());
    assert_eq!(d.key, "user.coil");
    d.name = "Coupling relay 24 V".into();
    d.pins = "X1 X2".into();
    d.scheme = "Part data".into();
    d.defaults.insert("device.coil_voltage".into(), "24".into());
    define(&mut prj, d.clone()).unwrap();
    assert_eq!(derive(&prj, &d).key, "user.coil_2");
    assert!(define(&mut prj, FunctionDef { key: "fn.coil".into(), ..d.clone() }).is_err());
    assert!(define(&mut prj, FunctionDef { symbol: "nope".into(), ..d.clone() }).is_err());
    let mut bad = d.clone();
    bad.defaults.insert("no.such".into(), "1".into());
    assert!(define(&mut prj, bad).is_err());

    assign(&mut prj, 7, "user.coil").unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!(s.function_def, "user.coil");
    assert_eq!(s.pins, vec!["X1", "X2"]);
    assert_eq!(s.scheme, "Part data");
    assert_eq!(s.props.len(), 3);
    assert_eq!(of_symbol(&prj, s).unwrap().title(), "Coupling relay 24 V");
    assert!(fitting(&prj, s).iter().any(|f| f.key == "fn.timer_on"));
    assert!(!fitting(&prj, s).iter().any(|f| f.key == "fn.motor3"));
    assert_eq!(usage(&prj)["user.coil"], 1);

    // The symbol's own built-in definition is stored as none.
    assign(&mut prj, 7, "fn.coil").unwrap();
    assert!(prj.pages[0].symbols[0].function_def.is_empty());
    assign(&mut prj, 7, "user.coil").unwrap();
    assert_eq!(remove(&mut prj, "user.coil"), 1);
    assert_eq!(of_symbol(&prj, &prj.pages[0].symbols[0]).unwrap().key, "fn.coil");
    assert!(assign(&mut prj, 7, "user.coil").is_err());
    assert!(assign(&mut prj, 99, "fn.coil").is_err());
}

#[test]
fn a_user_symbol_can_take_every_device_function() {
    let mut prj = Project::default();
    let fuse = crate::symlib::from_def(&prj.symbol("fuse").unwrap(), &prj.symbols);
    let contact = crate::symlib::from_def(&prj.symbol("no").unwrap(), &prj.symbols);
    let (fuse_key, contact_key) = (fuse.key.clone(), contact.key.clone());
    prj.symbols.extend([fuse, contact]);
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: fuse_key.clone(), tag: "-F1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: contact_key, tag: "-K1".into(), ..Default::default() });
    let keys = |prj: &Project, i: usize| fitting(prj, &prj.pages[0].symbols[i]).into_iter().map(|d| d.key.clone()).collect::<Vec<_>>();

    // A copy of the fuse has no known kind: every device function, no connection point.
    assert_eq!(default_for_symbol(&prj, &fuse_key).key, "fn.generic");
    let device = keys(&prj, 0);
    for key in ["fn.generic", "fn.fuse", "fn.main_switch", "fn.coil", "fn.motor3", "fn.no", "fn.plc_card"] {
        assert!(device.contains(&key.to_string()), "{key}");
    }
    for key in ["fn.terminal", "fn.plug_pair", "fn.plc_di", "fn.potential"] {
        assert!(!device.contains(&key.to_string()), "{key}");
    }
    // A contact symbol of its own takes the contacts.
    let contacts = keys(&prj, 1);
    assert!(contacts.contains(&"fn.no".to_string()) && contacts.contains(&"fn.main3".to_string()));
    assert!(!contacts.contains(&"fn.fuse".to_string()));

    // Project definitions go by their kind, whatever category they are filed under.
    let def = |key: &str, category: FnCategory, kind: FnKind| FunctionDef { key: key.into(), name: key.into(), category, kind, ..Default::default() };
    define(&mut prj, def("user.strip", FnCategory::General, FnKind::Terminal)).unwrap();
    define(&mut prj, def("user.pin", FnCategory::General, FnKind::PlugPin)).unwrap();
    define(&mut prj, def("user.aux", FnCategory::Relays, FnKind::No)).unwrap();
    let device = keys(&prj, 0);
    assert!(!device.contains(&"user.strip".to_string()) && !device.contains(&"user.pin".to_string()));
    assert!(device.contains(&"user.aux".to_string()));
    assert!(keys(&prj, 1).contains(&"user.aux".to_string()));

    assign(&mut prj, 7, "fn.fuse").unwrap();
    assert_eq!(of_symbol(&prj, &prj.pages[0].symbols[0]).unwrap().kind, FnKind::Fuse);
    // A built-in symbol of a known kind keeps its own list.
    prj.pages[0].symbols[0].sym = "fuse".into();
    assert!(!keys(&prj, 0).contains(&"fn.coil".to_string()));
}

#[test]
fn semiconductor_definitions_are_not_passive_components() {
    let category = |key: &str| builtin_def(key).unwrap().category;
    for key in ["fn.diode", "fn.led", "fn.zener_diode", "fn.photodiode", "fn.transistor", "fn.thyristor", "fn.optocoupler", "fn.bridge_rectifier"] {
        assert_eq!(category(key), FnCategory::Semiconductors, "{key}");
    }
    for key in ["fn.resistor", "fn.capacitor", "fn.inductor", "fn.varistor", "fn.ntc"] {
        assert_eq!(category(key), FnCategory::Passive, "{key}");
    }
}

#[test]
fn a_function_default_at_a_level_the_property_does_not_allow_is_refused() {
    let mut prj = Project::default();
    let d = crate::properties::PropDef { key: "custom.zone".into(), name: "Zone".into(), class: crate::properties::ObjectClass::Device, override_levels: vec!["object".into()], ..Default::default() };
    crate::properties::define(&mut prj, d).unwrap();
    let mut f = derive(&prj, builtin_def("fn.motor3").unwrap());
    f.defaults.insert("custom.zone".into(), "B".into());
    assert!(define(&mut prj, f.clone()).is_err());
    f.defaults.clear();
    define(&mut prj, f).unwrap();
    let mut lib = prj.property_db.clone();
    lib.functions[0].defaults.insert("custom.zone".into(), "B".into());
    crate::properties::merge_library(&mut prj, lib);
    assert!(prj.property_db.functions[0].defaults.is_empty());
}
