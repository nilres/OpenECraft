//! The premade properties of the gallery.
use openecraft_core::block_format;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, get, Object};
use openecraft_core::property_gallery::{add, entry, preview, ENTRIES};

fn station() -> Project {
    openecraft_core::sample::example("pump_station").unwrap()
}

#[test]
fn every_entry_is_a_format_without_errors_and_is_shown_somewhere() {
    let prj = station();
    for (i, e) in ENTRIES.iter().enumerate() {
        let c = block_format::check(&prj, e.class, e.format);
        assert_eq!(c.errors, Vec::<String>::new(), "{}", e.key);
        assert!(c.cost <= block_format::EXPENSIVE_STEPS, "{}: {}", e.key, c.cost);
        assert!(ENTRIES[..i].iter().all(|x| x.key != e.key), "{} is there twice", e.key);
        // The example has no module with all its channels on one symbol.
        if e.key != "plc_channel_list" {
            let (object, text) = preview(&prj, e).unwrap_or_else(|| panic!("{} gives nothing", e.key));
            assert!(object.exists(&prj) && !text.trim().is_empty(), "{}", e.key);
        }
    }
}

#[test]
fn an_entry_is_no_part_of_the_project_until_it_is_added_and_then_belongs_to_the_user() {
    let mut prj = station();
    let before = properties::all_defs(&prj).count();
    let table = entry("plc_io_table").unwrap();
    let (card, text) = preview(&prj, table).unwrap();
    assert!(text.lines().count() > 3 && text.starts_with("I0.0 Pump 1 ready =P1+CAB1/3.2.2"), "{text}");
    assert_eq!(properties::all_defs(&prj).count(), before);
    assert_eq!(add(&mut prj, table, None).unwrap(), "user.plc_io_table");
    assert_eq!(get(&prj, &card, "user.plc_io_table"), text);
    // The parts keep their looks and links.
    assert!(block_format::parts(&prj, &card, "user.plc_io_table").is_some_and(|r| !r.is_empty()));
    assert_eq!(add(&mut prj, table, None).unwrap(), "user.plc_io_table_2");
    assert!(add(&mut prj, table, Some("user.plc_io_table")).is_err());
    assert_eq!(add(&mut prj, entry("plc_io_list").unwrap(), Some("user.io")).unwrap(), "user.io");
    assert_eq!(get(&prj, &card, "user.io[1].description"), "Pump 1 ready");
    properties::undefine(&mut prj, "user.plc_io_table").unwrap();
    assert_eq!(properties::all_defs(&prj).count(), before + 2);
}

#[test]
fn a_filter_finds_an_entry_by_its_name_and_description() {
    let found = |f: &str| ENTRIES.iter().filter(|e| e.matches(f)).map(|e| e.key).collect::<Vec<_>>();
    assert_eq!(found("").len(), ENTRIES.len());
    assert_eq!(found("Channel list"), ["plc_channel_list"]);
    assert_eq!(found("contacts"), ["device_function_list"]);
    assert!(matches!(preview(&Project::default(), entry("plc_io_list").unwrap()), None::<(Object, String)>));
}
