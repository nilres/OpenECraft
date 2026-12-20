use super::*;
use crate::symbols::{iec, library, tables};

/// The tables with the national sets, as `library()` built them before the files.
fn tables_with_national_sets() -> Vec<SymbolDef> {
    let mut v = tables::reference().to_vec();
    national::add(&mut v);
    v
}

#[test]
fn every_shipped_symbol_draws_as_the_tables_built_it() {
    let reference = tables_with_national_sets();
    let shipped = library();
    let keys = |defs: &[SymbolDef]| defs.iter().map(|d| d.key).collect::<HashSet<_>>();
    let missing: Vec<_> = reference.iter().map(|d| d.key).filter(|k| !keys(shipped).contains(k)).collect();
    assert!(missing.is_empty(), "symbols of the tables without a file (UPDATE_GOLDEN=1 cargo test -p openecraft-core shipped_symbols writes them): {missing:?}");
    assert_eq!(shipped.len(), reference.len(), "symbols without a symbol of the tables");
    for want in &reference {
        let got = shipped.iter().find(|d| d.key == want.key).unwrap();
        // Debug writes every f32 in its shortest form that reads back to its bits, and -0.0 apart from 0.0.
        assert_eq!(format!("{got:?}"), format!("{want:?}"), "{} draws otherwise than the tables built it", want.key);
        assert_eq!(iec_kind(want.key), iec::kind(want.key), "function kind of {}", want.key);
        assert_eq!(latching(want.key), iec::latching(want.key), "latching of {}", want.key);
    }
}

#[test]
fn the_shipped_symbols_keep_the_order_of_the_tables_in_each_standard() {
    let shipped = library();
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
