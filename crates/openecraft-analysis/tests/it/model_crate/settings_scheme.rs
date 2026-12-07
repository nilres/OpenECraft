#![allow(unused_imports)]
use openecraft_core::settings_scheme::*;
// uses of the module
use openecraft_core::model::checks::Level;
use openecraft_core::model::graphics::{DefaultLayers, Layer};
use openecraft_core::model::potentials::{PotentialDef, WireDefaults};
use openecraft_core::model::{CrossRefs, Project, WireNumbering, WireSettings};
use openecraft_i18n::{tr_const, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use openecraft_core::sample::demo_project;

#[test]
fn settings_go_from_one_project_to_another() {
    let mut a = demo_project();
    a.wire_colors = true;
    a.wire_settings.jump = openecraft_core::model::JumpStyle::Bridge;
    a.wire_settings.reroute = true;
    a.marking.wire_material = "SHOP.WIRE".into();
    a.check_settings.disabled.push("cables".into());
    openecraft_core::settings::set(&mut a, openecraft_core::settings::WARN_MOVED, "true").unwrap();
    let json = export(&a);
    let mut b = openecraft_core::model::Project::default();
    let taken = apply(&mut b, &json).unwrap();
    assert_eq!(taken.len(), 12);
    assert_eq!(openecraft_core::settings::project_values(&b), openecraft_core::settings::project_values(&a));
    assert!(openecraft_core::settings::get_bool(&b, openecraft_core::settings::WARN_MOVED));
    assert_eq!(b.potentials, a.potentials);
    assert_eq!(b.wire_numbering, a.wire_numbering);
    assert!(b.wire_colors);
    assert_eq!(b.wire_settings, a.wire_settings);
    assert_eq!(b.marking.wire_material, "SHOP.WIRE");
    assert_eq!(b.check_settings.disabled, vec!["cables".to_string()]);
}

#[test]
fn partial_schemes_change_only_their_parts() {
    let mut b = demo_project();
    let potentials = b.potentials.clone();
    let taken = apply(&mut b, r#"{ "wire_colors": true }"#).unwrap();
    assert_eq!(taken, vec!["Wire colours"]);
    assert!(b.wire_colors);
    assert_eq!(b.potentials, potentials);
    assert!(apply(&mut b, "[]").is_err());
}

#[test]
fn layers_go_to_another_project_with_their_settings() {
    let a = Project {
        layers: vec![
            Layer { name: "Background".into(), visible: true, locked: true, print: false, color: Some([128, 128, 128]), ..Default::default() },
            Layer { name: "Texts".into(), visible: false, locked: false, print: true, color: None, ..Default::default() },
        ],
        ..Default::default()
    };
    let json = export_layers(&a);
    assert!(!json.contains("wire_numbering"));
    let mut b = Project {
        layers: vec![
            Layer { name: "Texts".into(), visible: true, locked: true, print: false, color: None, ..Default::default() },
            Layer { name: "Own".into(), visible: true, locked: false, print: true, color: None, ..Default::default() },
        ],
        ..Default::default()
    };
    assert_eq!(apply(&mut b, &json).unwrap(), vec!["Layers"]);
    // Layers of the file take its settings, the project's own stay.
    let names: Vec<&str> = b.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Texts", "Own", "Background"]);
    assert_eq!(b.layers[0], a.layers[1]);
    assert_eq!(b.layers[2], a.layers[0]);
    // The whole scheme carries them too.
    let mut c = Project::default();
    apply(&mut c, &export(&a)).unwrap();
    assert_eq!(c.layers, a.layers);
}

#[test]
fn the_warning_of_an_older_scheme_file_becomes_the_setting() {
    let mut b = demo_project();
    apply(&mut b, r#"{ "wire_settings": { "warn_moved": true } }"#).unwrap();
    assert!(!b.wire_settings.warn_moved);
    assert_eq!(openecraft_core::settings::project_values(&b).get(openecraft_core::settings::WARN_MOVED).map(String::as_str), Some("true"));
}
