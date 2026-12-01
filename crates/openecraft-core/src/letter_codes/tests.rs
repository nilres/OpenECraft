use super::*;
use crate::geom::p;
use crate::model::{Cable, Page, PageKind};
use crate::symbols::builtin as sym;

fn project() -> Project {
    Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic)], next_id: 10, ..Default::default() }
}

fn put(prj: &mut Project, key: &str, tag: &str) -> u64 {
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), tag: tag.into(), pos: p(40.0, 40.0 + id as f32 * 8.0), ..Default::default() });
    id
}

fn with(name: &str) -> Project {
    let mut prj = project();
    prj.structures.letters = Some(LetterScheme { name: name.into(), ..Default::default() });
    prj
}

#[test]
fn every_scheme_has_a_code_for_every_class() {
    let schemes = builtin();
    assert_eq!(schemes.len(), BUILTIN.len());
    let mut names = BTreeSet::new();
    for s in &schemes {
        assert!(names.insert(s.name.clone()), "{} twice", s.name);
        assert!(s.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{}", s.name);
        for c in CLASSES {
            let code = code(s, c.0).unwrap_or_else(|| panic!("{} lacks {}", s.name, c.0));
            assert!(code.chars().all(|c| c.is_ascii_uppercase()), "{}: {code}", s.name);
            if s.one_letter {
                assert_eq!(code.len(), 1, "{}: {}", s.name, c.0);
            }
        }
    }
}

#[test]
fn every_classified_symbol_exists_in_the_library() {
    let classes: BTreeSet<&str> = CLASSES.iter().map(|c| c.0).collect();
    let mut seen = BTreeSet::new();
    for (class, keys) in SYMBOLS {
        assert!(classes.contains(class), "{class}");
        for k in *keys {
            assert!(seen.insert(*k), "{k} in two classes");
            let d = sym(k).unwrap_or_else(|| panic!("no symbol {k}"));
            assert_eq!(class_of_symbol(d), Some(*class), "{k}");
        }
    }
}

#[test]
fn the_default_letters_of_the_symbols_fit_the_edition_of_2009() {
    let s = resolve(&LetterScheme { name: "iec_81346_2009".into(), ..Default::default() });
    for d in crate::symbols::library() {
        // The single-line contactor shows the coil placed last, found by the coil's letter.
        if d.key == "sl_contactor" {
            continue;
        }
        if let Some(class) = class_of_symbol(d) {
            assert!(fits(&s.codes[class], d.letter), "{} ({}) has {}", d.key, class, d.letter);
        }
    }
}

#[test]
fn letters_fit_coarser_and_finer_levels_of_a_code() {
    assert!(fits("QA", "QA"));
    assert!(fits("QA", "Q"));
    assert!(fits("QA", "QAA"));
    assert!(!fits("QA", "QB"));
    assert!(fits("QA|FC", "F"));
    assert!(!fits("K", "Q"));
    assert!(!fits("K", ""));
}

#[test]
fn letters_are_replaced_in_the_device_name_only() {
    assert_eq!(with_letters("-K1", "QA"), "-QA1");
    assert_eq!(with_letters("=A1+CAB1-K12", "QA"), "=A1+CAB1-QA12");
    assert_eq!(with_letters("-1CR2", "KF"), "-1KF2");
    assert_eq!(with_letters("=K1-U1-K3", "Q"), "=K1-U1-Q3");
    assert_eq!(with_letters("-12", "Q"), "-12");
}

#[test]
fn new_devices_get_the_letters_of_the_scheme() {
    let prj = project();
    assert_eq!(letter(&prj, sym("coil").unwrap()), "K");
    assert_eq!(letter(&prj, sym("fl_valve52").unwrap()), "QM");
    let prj = with("iec_81346_2019");
    assert_eq!(letter(&prj, sym("coil").unwrap()), "KF");
    assert_eq!(letter(&prj, sym("pb_no").unwrap()), "SJ");
    assert_eq!(letter(&prj, sym("fl_valve52").unwrap()), "QM", "no class: the letters of the symbol");
    let prj = with("iec_81346_2009");
    assert_eq!(letter(&prj, sym("fl_valve52").unwrap()), "Q", "one letter");
    assert_eq!(letter(&prj, sym("lamp").unwrap()), "P");
    let prj = with("din_40719");
    assert_eq!(letter(&prj, sym("lamp").unwrap()), "H");
    assert_eq!(letter(&prj, sym("gb_coil_km").unwrap()), "KM", "national sets keep their letters");
}

#[test]
fn placed_symbols_and_cables_are_numbered_with_the_scheme() {
    let mut prj = with("iec_81346_2009_two_letters");
    let ctx = crate::ops::PlaceCtx::default();
    let s = crate::ops::new_symbol(&mut prj, 0, &ctx, sym("coil").unwrap(), p(40.0, 40.0), 0, false);
    assert_eq!(s.tag, "-KF1");
    prj.pages[0].symbols.push(s);
    let s = crate::ops::new_symbol(&mut prj, 0, &ctx, sym("coil").unwrap(), p(80.0, 40.0), 0, false);
    assert_eq!(s.tag, "-KF2");
    assert_eq!(crate::ops::add_cable(&mut prj, ""), "-WD1");
}

#[test]
fn a_relay_with_main_contacts_is_a_contactor() {
    let mut prj = project();
    let coil = put(&mut prj, "coil", "-K1");
    put(&mut prj, "main3", "-K1");
    put(&mut prj, "coil", "-K2");
    put(&mut prj, "no", "-K2");
    prj.cables.push(Cable { id: 99, tag: "-W1".into(), ..Default::default() });
    let c = device_classes(&prj);
    assert_eq!(c["-K1"], Classified { class: "contactor", target: Some((0, coil)) });
    assert_eq!(c["-K2"].class, "relay");
    assert_eq!(c["-W1"], Classified { class: "cable", target: None });
}

#[test]
fn the_check_reports_letters_that_do_not_fit() {
    let mut prj = project();
    put(&mut prj, "coil", "-K1");
    put(&mut prj, "main3", "-K1");
    put(&mut prj, "lamp", "-H1");
    put(&mut prj, "pb_no", "-S1");
    assert!(problems(&prj).is_empty(), "no scheme, no check");
    prj.structures.letters = Some(LetterScheme { name: "iec_81346_2009".into(), ..Default::default() });
    let found: Vec<String> = problems(&prj).iter().map(Issue::message).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], "-H1: the class Signal lamp has the letter code P in IEC 81346-2:2009, one letter");
    assert!(found[1].starts_with("-K1: the class Contactor has the letter code Q"), "{found:?}");
    prj.structures.letters = Some(LetterScheme { name: "din_40719".into(), ..Default::default() });
    assert!(problems(&prj).is_empty());
}

#[test]
fn converting_renames_the_devices_with_all_their_functions() {
    let mut prj = with("din_40719");
    put(&mut prj, "coil", "-K1");
    put(&mut prj, "main3", "-K1");
    put(&mut prj, "cb3", "-Q1");
    put(&mut prj, "coil", "-K2");
    put(&mut prj, "lamp", "-H1");
    let renames = convert(&mut prj, &LetterScheme { name: "iec_81346_2009".into(), ..Default::default() }).unwrap();
    assert_eq!(renames, vec![("-H1".to_string(), "-P1".to_string()), ("-K1".to_string(), "-Q2".to_string())], "-Q1 is taken by the circuit breaker");
    let tags: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect();
    assert_eq!(tags, ["-Q2", "-Q2", "-Q1", "-K2", "-P1"]);
    assert_eq!(prj.structures.letters.as_ref().map(|l| (l.name.as_str(), l.codes.len())), Some(("iec_81346_2009", 0)), "a built-in scheme is stored by its name");
    assert!(problems(&prj).is_empty());
}

#[test]
fn converting_two_devices_into_each_others_tags_keeps_them_apart() {
    let mut prj = project();
    put(&mut prj, "coil", "-K1");
    put(&mut prj, "coil", "-Q1");
    put(&mut prj, "main3", "-Q1");
    let codes = [("relay".to_string(), "Q".to_string()), ("contactor".to_string(), "K".to_string())].into();
    let renames = convert(&mut prj, &LetterScheme { name: "swapped".into(), codes, ..Default::default() }).unwrap();
    assert_eq!(renames.len(), 2);
    let tags: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect();
    assert_eq!(tags, ["-Q1", "-K1", "-K1"]);
    assert_eq!(prj.structures.letters.as_ref().map(|l| l.codes.len()), Some(2), "a plugin's scheme is stored with its codes");
}

#[test]
fn a_taken_tag_gets_the_next_free_number() {
    let mut prj = with("iec_81346_2019");
    put(&mut prj, "pb_no", "-SF1");
    put(&mut prj, "sel", "-SJ1");
    let to = LetterScheme { name: "mine".into(), codes: [("manual_switch".to_string(), "SF".to_string())].into(), ..Default::default() };
    assert_eq!(convert(&mut prj, &to).unwrap(), vec![("-SJ1".to_string(), "-SF2".to_string())]);
}

#[test]
fn a_released_page_stops_the_conversion() {
    let mut prj = with("din_40719");
    put(&mut prj, "lamp", "-H1");
    prj.pages[0].locked = true;
    let before = prj.clone();
    assert!(convert(&mut prj, &LetterScheme { name: "iec_81346_2009".into(), ..Default::default() }).is_err());
    assert_eq!(prj, before);
}

#[test]
fn installation_items_take_the_letters_of_the_scheme() {
    use crate::installation::{code, Kind};
    let prj = project();
    assert_eq!(code(&prj, Kind::Socket), "XD");
    let prj = with("iec_81346_2009");
    assert_eq!(code(&prj, Kind::Light), "E");
    let prj = with("iec_81346_2019");
    assert_eq!(code(&prj, Kind::Switch), "SJ");
}
