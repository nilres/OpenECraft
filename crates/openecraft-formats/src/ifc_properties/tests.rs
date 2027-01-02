use super::*;
use openecraft_core::model::DeviceData;
use openecraft_core::model::properties::ObjectClass;
use openecraft_i18n::{with_lang, Lang};
use serde_json::{json, Map, Value};

const ID: &str = "0YvctVUKr0kugbFTf53O9L";

/// A project with the devices -M1 and -M2 and the properties Rated power (kW), Class and Poles.
fn project() -> Project {
    let mut prj = Project::default();
    prj.info.id = "0198c0de-0000-7000-8000-000000000001".into();
    for tag in ["-M1", "-M2"] {
        prj.devices.insert(tag.into(), DeviceData::default());
    }
    prj.sync_device_ids();
    let def = |key: &str, name: &str, ty| PropDef { key: key.into(), name: name.into(), ty, class: ObjectClass::Device, ..Default::default() };
    properties::define(&mut prj, PropDef { unit_group: "power".into(), unit: "kW".into(), ..def("user.rated", "Rated power", DataType::Quantity) }).unwrap();
    properties::define(&mut prj, def("user.class", "Class", DataType::Text)).unwrap();
    properties::define(&mut prj, def("user.poles", "Poles", DataType::Integer)).unwrap();
    prj
}

/// An IFC file of motors: GlobalId, tag and the entities of their properties.
fn file(motors: &[(&str, &str, &[&str])]) -> String {
    let mut data = String::from("#1=IFCUNITASSIGNMENT((#2));\n#2=IFCSIUNIT(*,.POWERUNIT.,$,.WATT.);\n");
    let mut n = 10;
    for (id, tag, properties) in motors {
        let tag = if tag.is_empty() { "$".to_string() } else { format!("'{tag}'") };
        let refs: Vec<String> = (0..properties.len()).map(|i| format!("#{}", n + 3 + i)).collect();
        data.push_str(&format!("#{n}=IFCELECTRICMOTOR('{id}',$,'Motor',$,$,$,$,{tag},$);\n#{}=IFCPROPERTYSET('s{n}',$,'Pset_Motor',$,({}));\n#{}=IFCRELDEFINESBYPROPERTIES('r{n}',$,$,$,(#{n}),#{});\n", n + 1, refs.join(","), n + 2, n + 1));
        for (i, p) in properties.iter().enumerate() {
            data.push_str(&format!("#{}=IFCPROPERTYSINGLEVALUE({p},$);\n", n + 3 + i));
        }
        n += 100;
    }
    format!("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n")
}

const POWER: &str = "'Rated power',$,IFCPOWERMEASURE(1500.)";
const CLASS: &str = "'Class',$,IFCLABEL('IE3')";

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn read(prj: &Project, text: &str, a: Value) -> Proposal {
    propose(prj, &Analysis::default(), text.as_bytes(), &Args(&args(a))).unwrap()
}

fn write(prj: &mut Project, p: &Proposal) {
    apply(prj, &Analysis::default(), p, &Args(&Map::new())).unwrap();
}

fn value(prj: &Project, tag: &str, key: &str) -> String {
    properties::get(prj, &Object::Device(tag.into()), key)
}

#[test]
fn the_properties_of_the_same_name_are_filled_and_the_id_is_kept() {
    let mut prj = project();
    let text = file(&[(ID, "-M1", &[POWER, CLASS, "'Colour',$,IFCLABEL('red')"])]);
    let p = read(&prj, &text, json!({}));
    assert_eq!((p.rows.len(), p.rows[0].action, p.rows[0].matched, p.rows[0].changes.len()), (1, Action::Change, Some(Matched::Key), 2));
    assert_eq!(p.ignored, BTreeSet::from(["Pset_Motor.Colour".to_string()]));
    // Proposing changes nothing.
    assert_eq!(value(&prj, "-M1", "user.class"), "");
    write(&mut prj, &p);
    assert_eq!((value(&prj, "-M1", "user.rated"), value(&prj, "-M1", "user.class")), ("1500".into(), "IE3".into()));
    assert_eq!(prj.foreign_keys.object(SYSTEM, ID), prj.device_id("-M1"));
    // Stored in watts, the preview shows what is there with its unit.
    let p = read(&prj, &file(&[(ID, "-M1", &["'Rated power',$,IFCPOWERMEASURE(2000.)"])]), json!({}));
    assert_eq!((p.rows[0].changes[0].old.as_str(), p.rows[0].changes[0].new.as_str()), ("1.5 kW", "2000 W"));
    // The same file again changes nothing.
    let again = read(&prj, &text, json!({}));
    assert_eq!((again.rows[0].action, again.changes_anything()), (Action::Unchanged, false));
}

#[test]
fn a_number_means_the_same_in_a_language_with_a_decimal_comma() {
    // 1.125 would be over a thousand where the point groups the thousands.
    for number in ["1.125", "1234.5"] {
        for lang in [Lang::En, Lang::De] {
            let mut prj = project();
            with_lang(lang, || {
                let p = read(&prj, &file(&[(ID, "-M1", &[&format!("'Rated power',$,IFCPOWERMEASURE({number})")])]), json!({}));
                write(&mut prj, &p);
            });
            assert_eq!(with_lang(Lang::En, || value(&prj, "-M1", "user.rated")), number, "{lang:?}");
        }
    }
}

#[test]
fn a_device_renamed_since_is_found_by_its_id() {
    let mut prj = project();
    let p = read(&prj, &file(&[(ID, "-M1", &[CLASS])]), json!({}));
    write(&mut prj, &p);
    openecraft_core::ops::rename_device(&mut prj, "-M1", "-M7");
    let p = read(&prj, &file(&[(ID, "-M1", &["'Class',$,IFCLABEL('IE4')"])]), json!({}));
    assert_eq!((p.rows[0].key.as_str(), p.rows[0].matched), ("-M7", Some(Matched::ForeignKey)));
    write(&mut prj, &p);
    assert_eq!(value(&prj, "-M7", "user.class"), "IE4");
}

#[test]
fn what_matches_no_device_is_listed_and_makes_none() {
    let mut prj = project();
    let p = read(&prj, &file(&[("a", "-X9", &[CLASS]), ("b", "", &[CLASS]), ("c", "-M1", &[CLASS]), ("d", "-M1", &[CLASS])]), json!({}));
    let rows: Vec<(&str, Action)> = p.rows.iter().map(|r| (r.key.as_str(), r.action)).collect();
    // Two elements of one tag: neither is guessed.
    assert_eq!(rows, [("-X9", Action::Ambiguous), ("-M1", Action::Ambiguous)]);
    assert!(p.rows.iter().all(|r| !r.reason.is_empty()));
    assert_eq!(p.left_out, ["1 elements have such properties and neither an ID nor a tag of a device"]);
    assert!(!p.changes_anything());
    let before = prj.clone();
    write(&mut prj, &p);
    assert!(prj == before);
}

#[test]
fn a_value_that_does_not_fit_is_refused_and_the_others_are_taken() {
    let mut prj = project();
    let p = read(&prj, &file(&[(ID, "-M1", &["'Poles',$,IFCLABEL('four')", "'Rated power',$,IFCELECTRICVOLTAGEMEASURE(5.)", CLASS])]), json!({}));
    assert_eq!(p.rows[0].changes.iter().map(|c| c.field.as_str()).collect::<Vec<_>>(), ["user.class"]);
    assert_eq!(p.left_out.len(), 2, "{:?}", p.left_out);
    assert!(p.left_out.iter().any(|s| s.contains("does not state its unit")), "{:?}", p.left_out);
    write(&mut prj, &p);
    assert_eq!(value(&prj, "-M1", "user.class"), "IE3");
}

#[test]
fn a_property_and_the_tag_can_be_assigned() {
    let prj = project();
    let text = file(&[(ID, "77", &["'Mark',$,IFCLABEL('-M2')", "'Efficiency',$,IFCLABEL('IE3')"])]);
    let p = read(&prj, &text, json!({ "tag": "Pset_Motor.Mark", "map": "Pset_Motor.Efficiency=user.class; mark=user.poles" }));
    assert_eq!((p.rows[0].key.as_str(), p.rows[0].changes[0].field.as_str()), ("-M2", "user.class"));
    // The second assignment is read too: -M2 is no whole number.
    assert_eq!(p.left_out.len(), 1, "{:?}", p.left_out);
    let refused = |map: &str| propose(&prj, &Analysis::default(), text.as_bytes(), &Args(&args(json!({ "map": map })))).is_err();
    assert!(refused("Efficiency") && refused("Efficiency=user.unknown"));
}

#[test]
fn an_element_of_our_own_export_is_its_device_whatever_its_tag_is_now() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.id = "0198c0de-0000-7000-8000-000000000002".into();
    let e = prj.layout.enclosures.iter().find(|e| e.items.iter().any(|i| !i.tag.is_empty() && prj.device_id(&i.tag).is_some())).unwrap();
    let tag = e.items.iter().find(|i| prj.device_id(&i.tag).is_some()).unwrap().tag.clone();
    properties::define(&mut prj, PropDef { key: "user.weight".into(), name: "PartNumber".into(), ty: DataType::Text, class: ObjectClass::Device, ..Default::default() }).unwrap();
    let text = crate::export3d::ifc(&prj, "demo.ifc");
    openecraft_core::ops::rename_device(&mut prj, &tag, "-Z99");
    let p = read(&prj, &text, json!({}));
    let row = p.rows.iter().find(|r| r.key == "-Z99").unwrap_or_else(|| panic!("{tag}: {:?}", p.rows.iter().map(|r| (&r.key, &r.reason)).collect::<Vec<_>>()));
    // The ID is the project's own: no foreign key is recorded.
    assert_eq!((row.matched, row.records_key), (Some(Matched::ForeignKey), false));
}

#[test]
fn a_global_id_is_the_uuid_it_was_made_of() {
    assert_eq!(uuid("0000000000000000000000").as_deref(), Some("00000000-0000-0000-0000-000000000000"));
    assert_eq!(uuid("3$$$$$$$$$$$$$$$$$$$$$").as_deref(), Some("ffffffff-ffff-ffff-ffff-ffffffffffff"));
    assert!(uuid("4000000000000000000000").is_none() && uuid("short").is_none());
}
