use super::*;
use crate::symbols::{library, tables};

/// The tables with the national sets, as `library()` built them before the files.
fn tables_with_national_sets() -> Vec<SymbolDef> {
    let mut v = tables::reference().to_vec();
    national::add_from_tables(&mut v);
    v
}

#[test]
fn every_shipped_symbol_draws_as_the_tables_built_it() {
    let reference = tables_with_national_sets();
    let shipped = library();
    let keys = |defs: &[SymbolDef]| defs.iter().map(|d| d.key).collect::<HashSet<_>>();
    let missing: Vec<_> = reference.iter().map(|d| d.key).filter(|k| !keys(shipped).contains(k)).collect();
    assert!(missing.is_empty(), "symbols of the tables without a file (UPDATE_GOLDEN=1 cargo test -p openecraft-core shipped_symbols writes them): {missing:?}");
    for want in &reference {
        let got = shipped.iter().find(|d| d.key == want.key).unwrap();
        // Debug writes every f32 in its shortest form that reads back to its bits, and -0.0 apart from 0.0.
        assert_eq!(format!("{got:?}"), format!("{want:?}"), "{} draws otherwise than the tables built it", want.key);
        assert_eq!(latching(want.key), tables::latching_by_key(want.key), "latching of {}", want.key);
    }
}

#[test]
fn the_shipped_symbols_keep_the_order_of_the_tables_in_each_standard() {
    // Symbols contributed as files, which the tables do not have, are left out.
    let shipped: Vec<SymbolDef> = library().iter().filter(|d| tables::reference().iter().any(|r| r.key == d.key) || national::iec_equivalent(d.key).is_some()).cloned().collect();
    for standard in STANDARDS {
        let want: Vec<&str> = tables::reference().iter().filter(|d| tables::standard(d) == standard).map(|d| d.key).collect();
        let got: Vec<&str> = shipped.iter().filter(|d| want.contains(&d.key)).map(|d| d.key).collect();
        assert_eq!(got, want, "{standard}");
    }
    // The standards follow each other, the national sets last.
    let at = |d: &SymbolDef| STANDARDS.iter().position(|s| tables::reference().iter().any(|r| r.key == d.key && tables::standard(r) == *s)).unwrap_or(STANDARDS.len());
    assert!(shipped.windows(2).all(|w| at(&w[0]) <= at(&w[1])));
    assert_eq!(shipped[0].key, "coil");
}

#[test]
fn a_library_file_of_another_kind_is_no_symbol() {
    let text = r#"{"format": 1, "id": "x", "kind": "plot_frame", "standard": "general", "key": "A3", "name": "A3", "item": {}}"#;
    assert!(read_file(text).is_err());
    let text = r#"{"format": 1, "id": "x", "kind": "symbol", "standard": "ch", "key": "user:t", "name": "T", "item": {"key": "user:t", "name": "T"}}"#;
    let (standard, item) = read_file(text).unwrap();
    assert_eq!((standard.as_str(), item.key.as_str(), item.category), ("ch", "user:t", None));
}

#[test]
fn no_two_shipped_symbols_share_an_id() {
    let mut ids = HashMap::new();
    for &(standard, _, files) in FILES {
        for &(stem, text) in files {
            let id = serde_json::from_str::<serde_json::Value>(text).unwrap()["id"].as_str().unwrap_or_default().to_string();
            assert!(!id.is_empty(), "{standard}/{stem} has no ID");
            if let Some(other) = ids.insert(id, format!("{standard}/{stem}")) {
                panic!("{standard}/{stem} has the ID of {other}");
            }
        }
    }
}

/// A contributed symbol is one file in the folder of its standard (3.32 PR 2): read without an
/// entry in the order file, after the symbols it lists.
#[test]
fn a_symbol_file_without_an_entry_in_the_order_file_is_read_after_the_listed_ones() {
    let &(_, order, general) = FILES.iter().find(|f| f.0 == "general").unwrap();
    let source = read_file(general[0].1).unwrap().1;
    let mut value: serde_json::Value = serde_json::from_str(general[0].1).unwrap();
    value["key"] = "acme_lamp".into();
    value["item"]["key"] = "acme_lamp".into();
    let text: &'static str = Box::leak(value.to_string().into_boxed_str());
    let mut files = general.to_vec();
    files.push(("acme_lamp~00000000", text));
    let files: &'static [(&str, &str)] = Box::leak(files.into_boxed_slice());
    let all: Vec<Folder> = FILES.iter().map(|f| if f.0 == "general" { ("general", order, files) } else { *f }).collect();
    let shipped = load(&all);
    // The last of the files, before the national sets; the Swiss drawings of IEC keys are
    // found by their standard only, the NFPA ones also by their old keys.
    let read = all.iter().filter(|f| f.0 != "ch").map(|f| f.2.len()).sum::<usize>();
    assert_eq!(shipped.defs[read - 1].key, "acme_lamp", "the last of the files");
    let want = format!("{:?}", to_def(&source)).replacen(&format!("key: {:?}", source.key), "key: \"acme_lamp\"", 1);
    assert_eq!(format!("{:?}", shipped.defs[read - 1]), want);
}

/// The standards `nfpa` and `ch` hold other drawings of IEC keys (roadmap 3.32 PR 3): found by
/// their standard, and by the old key as an alias; without a list a key draws as IEC.
#[test]
fn other_standards_hold_other_drawings_of_the_iec_keys() {
    for &(old, key) in national::NFPA {
        let (standard, nfpa) = drawing("nfpa", key).unwrap_or_else(|| panic!("{key}"));
        assert_eq!(standard, "nfpa");
        assert_eq!(format!("{:?}", SymbolDef { key: old, category: super::super::Category::Nfpa, ..nfpa.clone() }), format!("{:?}", super::super::builtin(old).unwrap()), "{old}");
        assert_eq!(nfpa.category, super::super::builtin(key).unwrap().category, "{key} keeps the category of its key");
        assert_eq!(super::super::builtin(key).unwrap().prims, drawing("iec", key).unwrap().1.prims, "{key} draws as IEC without a list");
        assert_eq!(standards_of(key), ["iec", "nfpa"]);
        assert_eq!(national::alias(old), Some(("nfpa", key)));
    }
    for &(old, key, _, _) in national::CH {
        assert_eq!(drawing("ch", key).unwrap().1.prims, super::super::builtin(old).unwrap().prims, "{old}");
        assert_eq!(national::alias(old), Some(("ch", key)));
    }
    assert_eq!(national::alias("gb_coil_km"), Some(("iec", "coil")));
    assert!(national::alias("coil").is_none() && national::alias("nfpa_ol").is_none());
    assert!(holds("ch") && !holds("acme"));
}
