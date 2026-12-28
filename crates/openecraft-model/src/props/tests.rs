//! Tests of the texts placed at symbols by a scheme.

use super::*;

const POWER: &str = "device.rated_power";
const CURRENT: &str = "device.rated_current";

/// Motors with the ids from 1 on places that do not divide evenly, each with the texts of the scheme `Mine`, which
/// places the properties `keys`.
fn motors(count: u64, keys: &[&str]) -> Project {
    let mut prj = Project::default();
    for id in 1..=count {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: format!("-M{id}"), pos: p(37.3 + 41.7 * id as f32, 81.1), ..Default::default() });
    }
    let entries = keys.iter().enumerate().map(|(i, k)| PlacedProp { key: k.to_string(), offset: p(0.1, i as f32 * 2.8), ..Default::default() }).collect();
    define_scheme(&mut prj, Scheme { name: "Mine".into(), entries, ..Default::default() }).unwrap();
    assert_eq!(apply_to(&mut prj, "Mine", &(1..=count).collect::<Vec<_>>()), Ok(count as usize));
    prj
}

/// The scheme takes the settings of the text, as the panel does for all schemes.
fn take(prj: &mut Project, from: &PlacedProp) {
    edit_many(prj, &[], |sc| Ok(take_settings(sc, from))).unwrap();
    unmark_as_placed(prj, &from.key);
}

fn sizes(prj: &Project, symbol: usize) -> Vec<(f32, bool)> {
    prj.pages[0].symbols[symbol].props.iter().map(|pp| (pp.size, pp.local)).collect()
}

#[test]
fn a_text_follows_its_scheme_again_once_the_scheme_took_its_settings() {
    let mut prj = motors(3, &[POWER, CURRENT]);
    let at = reference(&prj.symbol_table(), &prj.pages[0].symbols[0]);
    assert!(at.x > 1.0 && at.y > 1.0, "the texts are placed away from the entries of the scheme");
    let symbols = &mut prj.pages[0].symbols;
    // The size of the first is taken; the second has it too, but its text was moved; the third has a text of its own.
    (symbols[0].props[0].size, symbols[0].props[0].local) = (6.5, true);
    (symbols[1].props[0].size, symbols[1].props[0].local) = (6.5, true);
    symbols[1].props[0].offset.x += 5.0;
    (symbols[2].props[1].size, symbols[2].props[1].local) = (4.5, true);
    let from = symbols[0].props[0].clone();
    take(&mut prj, &from);
    assert_eq!(sizes(&prj, 0), [(6.5, false), (2.0, false)]);
    assert_eq!(sizes(&prj, 1), [(6.5, true), (2.0, false)], "a text moved at the symbol is its own");
    assert_eq!(sizes(&prj, 2), [(6.5, false), (4.5, true)], "a text of another property keeps its mark");
    // The next change of the scheme reaches the one that follows it.
    take(&mut prj, &PlacedProp { size: 3.0, ..from });
    assert_eq!([0, 1, 2].map(|i| sizes(&prj, i)[0]), [(3.0, false), (6.5, true), (3.0, false)]);
}

#[test]
fn a_text_the_scheme_was_made_from_follows_it() {
    let mut prj = motors(1, &[POWER]);
    let symbols = prj.symbol_table();
    prj.pages[0].symbols[0].props[0].offset = p(13.37, 7.77);
    let made = capture(&symbols, &prj.pages[0].symbols[0], "Mine");
    define_scheme(&mut prj, made).unwrap();
    let pp = &mut prj.pages[0].symbols[0].props[0];
    (pp.size, pp.local) = (6.5, true);
    let from = pp.clone();
    take(&mut prj, &from);
    assert_eq!(sizes(&prj, 0), [(6.5, false)]);
}

#[test]
fn texts_of_one_property_keep_their_marks_together() {
    let mut prj = motors(1, &[POWER, POWER]);
    let props = &mut prj.pages[0].symbols[0].props;
    props.iter_mut().for_each(|pp| (pp.size, pp.local) = (6.5, true));
    props[1].offset.y += 5.0;
    let from = props[0].clone();
    take(&mut prj, &from);
    assert_eq!(sizes(&prj, 0), [(6.5, true), (6.5, true)]);
    // So none of them is lost when the scheme is placed again.
    reapply(&mut prj, "Mine");
    assert_eq!(sizes(&prj, 0).len(), 2);
    // Both as the scheme places them: both follow it.
    prj.pages[0].symbols[0].props[1].offset.y -= 5.0;
    unmark_as_placed(&mut prj, POWER);
    assert_eq!(sizes(&prj, 0), [(6.5, false), (6.5, false)]);
}

#[test]
fn a_text_without_the_mark_stays_with_the_marked_one_of_its_property() {
    // As older versions wrote it: one of the two is marked.
    let mut prj = motors(1, &[POWER, CURRENT, POWER]);
    let props = &mut prj.pages[0].symbols[0].props;
    (props[2].size, props[2].local) = (6.5, true);
    let places = |prj: &Project| prj.pages[0].symbols[0].props.iter().filter(|pp| pp.key == POWER).map(|pp| (pp.offset.x, pp.offset.y)).collect::<Vec<_>>();
    let before = places(&prj);
    for _ in 0..2 {
        reapply(&mut prj, "Mine");
        assert_eq!(sizes(&prj, 0), [(2.0, true), (6.5, true), (2.0, false)], "both texts of the property, then the other one");
        assert_eq!(places(&prj), before);
    }
}

#[test]
fn a_text_removed_at_the_symbol_does_not_come_back() {
    let mut prj = motors(1, &[POWER, POWER]);
    let props = &mut prj.pages[0].symbols[0].props;
    props.remove(1);
    (props[0].size, props[0].local) = (6.5, true);
    let from = props[0].clone();
    take(&mut prj, &from);
    reapply(&mut prj, "Mine");
    assert_eq!(sizes(&prj, 0), [(6.5, true)], "one text of two");
    // Two texts in the place of one entry are not those of the scheme either.
    let props = &mut prj.pages[0].symbols[0].props;
    props.push(props[0].clone());
    unmark_as_placed(&mut prj, POWER);
    assert_eq!(sizes(&prj, 0), [(6.5, true), (6.5, true)]);
}
