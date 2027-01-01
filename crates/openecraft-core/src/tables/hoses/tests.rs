use super::*;
use crate::tables::{apply_file, replace, rows, to_csv, to_xlsx, ViewUnits};

fn press() -> (Project, Netlist, Netlist) {
    let prj = crate::sample::example("pneumatic_press").unwrap();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    (prj, nl, open)
}

fn at(name: &str) -> usize {
    TableKind::Hoses.column(name).unwrap()
}

/// The acceptance of F17.15: the pressure of six hoses at once.
#[test]
fn a_column_is_filled_for_many_hoses_at_once() {
    let (mut prj, nl, open) = press();
    let all = rows(&prj, &nl, &open, TableKind::Hoses);
    assert!(all.len() > 6, "{}", all.len());
    let (done, _) = replace(&mut prj, &open, TableKind::Hoses, &all[..6], at("Max. pressure (bar)"), "", "12,5", &ViewUnits::new(), &|_, _, _, _| None);
    assert_eq!((done.changed, done.problems.len()), (6, 0));
    let cells: Vec<String> = rows(&prj, &nl, &open, TableKind::Hoses).into_iter().map(|r| r.cells[at("Max. pressure (bar)")].clone()).collect();
    assert!(cells[..6].iter().all(|c| c == "12.5") && cells[6..].iter().zip(&all[6..]).all(|(c, r)| *c == r.cells[at("Max. pressure (bar)")]), "{cells:?}");
}

#[test]
fn a_hose_is_changed_by_its_cells() {
    let (mut prj, nl, open) = press();
    let key = rows(&prj, &nl, &open, TableKind::Hoses)[0].key.clone();
    let mut set = |column: &str, value: &str| {
        let changed = super::set(&mut prj, &open, &key, at(column), value);
        (changed, rows(&prj, &nl, &open, TableKind::Hoses)[0].cells[at(column)].clone())
    };
    for (column, value, shown) in [
        ("Hose number", "S7", "S7"),
        ("Line", "leakage", LineKind::Leakage.title()),
        ("Type", "pipe", LineType::Pipe.title()),
        ("Medium", "Vakuum", Medium::Vacuum.title()),
        ("Nominal size", "20x2", "20x2"),
        ("Colour", "BK", "BK"),
        ("Length (m)", "1,5", "1.5"),
        ("Part", "P-20", "P-20"),
        ("Fitting at the start", "FA", "FA"),
        ("Fitting at the end", "FB", "FB"),
        ("Min. bend radius (mm)", "40", "40"),
    ] {
        assert_eq!(set(column, value), (Ok(true), shown.to_string()), "{column}");
        assert_eq!(set(column, value).0, Ok(false), "{column}: the same again");
    }
    assert_eq!(set("Type", ""), (Ok(true), LineType::Hose.title().to_string()), "back to the default");
    assert!(set("Type", "rope").0.unwrap_err().contains("Unknown line type"));
    assert!(set("Medium", "lava").0.unwrap_err().contains("Unknown medium"));
    assert!(set("Length (m)", "-1").0.is_err());
    // A conductor is no hose.
    let wire = open.nets.iter().find(|n| !n.fluid && !n.wires.is_empty()).unwrap().wires[0].1.to_string();
    assert!(super::set(&mut prj, &open, &wire, at("Part"), "x").unwrap_err().contains("No hose"));
}

#[test]
fn the_table_goes_through_a_file_in_another_language_and_back() {
    let (mut prj, nl, open) = press();
    let all = rows(&prj, &nl, &open, TableKind::Hoses);
    let none = |_: &Project, _: &Row, _: usize, _: &str| None;
    for bytes in [to_csv(&prj, TableKind::Hoses, &all).into_bytes(), to_xlsx(&prj, TableKind::Hoses, &all)] {
        let same = apply_file(&mut prj, &nl, &open, TableKind::Hoses, &bytes, &none).unwrap();
        assert_eq!((same.changed, same.problems.len()), (0, 0), "{:?}", same.problems);
    }
    let german = with_lang(Lang::De, || to_csv(&prj, TableKind::Hoses, &rows(&prj, &nl, &open, TableKind::Hoses)));
    let same = apply_file(&mut prj, &nl, &open, TableKind::Hoses, german.as_bytes(), &none).unwrap();
    assert_eq!((same.changed, same.problems.len()), (0, 0), "{:?}", same.problems);
    let key = &all[1].key;
    let edited = format!("Key;Part;Length (m)\n{key};PUN-6;2.5\n");
    assert_eq!(apply_file(&mut prj, &nl, &open, TableKind::Hoses, edited.as_bytes(), &none).unwrap().changed, 2);
    let row = rows(&prj, &nl, &open, TableKind::Hoses).into_iter().find(|r| r.key == *key).unwrap();
    assert_eq!((row.cells[at("Part")].as_str(), row.cells[at("Length (m)")].as_str()), ("PUN-6", "2.5"));
}

#[test]
fn a_hose_on_a_released_page_stays() {
    let (mut prj, nl, open) = press();
    let row = &rows(&prj, &nl, &open, TableKind::Hoses)[0];
    prj.pages[row.target.unwrap().0].locked = true;
    assert!(super::set(&mut prj, &open, &row.key, at("Part"), "x").is_err());
    assert!(rows(&prj, &nl, &open, TableKind::Hoses)[0].locked);
}
