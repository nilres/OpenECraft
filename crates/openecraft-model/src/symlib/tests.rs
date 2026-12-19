use super::*;
use crate::model::SymbolInst;

/// A project with the user symbol `key` and one placed symbol of it on its first page.
fn placed(key: &str, id: u64, sym: &str) -> Project {
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: key.into(), name: "Test symbol".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), ..Default::default() });
    prj
}

/// The ids a selection holds.
fn sel(ids: &[u64]) -> BTreeSet<u64> {
    ids.iter().copied().collect()
}

#[test]
fn selected_gives_the_key_of_the_selected_user_symbol() {
    let prj = placed("user:test", 7, "user:test");
    assert_eq!(selected(&prj, 0, &sel(&[7])).as_deref(), Some("user:test"));
    // Nothing selected, another id and another page.
    assert_eq!(selected(&prj, 0, &sel(&[])), None);
    assert_eq!(selected(&prj, 0, &sel(&[8])), None);
    assert_eq!(selected(&prj, 1, &sel(&[7])), None);
}

#[test]
fn selected_gives_the_key_without_the_scale_of_a_placed_symbol() {
    let prj = placed("user:test", 7, "user:test@0.5");
    assert_eq!(selected(&prj, 0, &sel(&[7])).as_deref(), Some("user:test"));
}

#[test]
fn selected_passes_over_builtin_and_missing_symbols() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "user:gone".into(), ..Default::default() });
    assert_eq!(selected(&prj, 0, &sel(&[7])), None);
    assert_eq!(selected(&prj, 0, &sel(&[8])), None);
}

#[test]
fn selected_takes_the_first_symbol_of_the_page() {
    let mut prj = placed("user:test", 7, "user:test");
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "coil".into(), ..Default::default() });
    // The page decides, not the order the selection was made in.
    assert_eq!(selected(&prj, 0, &sel(&[8, 7])).as_deref(), Some("user:test"));
    assert_eq!(selected(&prj, 0, &sel(&[7, 8])).as_deref(), Some("user:test"));
}

#[test]
fn usage_counts_count_every_symbol_at_any_scale() {
    let mut prj = placed("user:a", 1, "user:a");
    let scaled = format!("user:a{SCALE_MARK}2");
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: scaled, ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 3, sym: "heater".into(), ..Default::default() });
    let counts = usage_counts(&prj);
    assert_eq!(counts.get("user:a"), Some(&2));
    assert_eq!(counts.get("heater"), Some(&1));
    assert_eq!(counts.get("user:a").copied(), Some(usage(&prj, "user:a")));
}

#[test]
fn copies_of_a_symbol_get_names_of_their_own() {
    let def = crate::symbols::builtin("heater").unwrap();
    let mut symbols = Vec::new();
    for _ in 0..3 {
        let copy = from_def(def, &symbols);
        symbols.push(copy);
    }
    let names: Vec<&str> = symbols.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["Heating element (copy)", "Heating element (copy) 2", "Heating element (copy) 3"]);
    assert_eq!(unique_name(&symbols, "User", " Lamp "), "Lamp");
    assert_eq!(unique_name(&symbols, "Plant", "Heating element (copy)"), "Heating element (copy)", "another library");
}
