use super::*;
use crate::geom::p;
use crate::model::{Shape, SymbolInst, TextItem, Wire};

/// A coil (1), its single-line symbol (2), a wire (3), a text (4) and a shape (5).
fn project() -> Project {
    let mut prj = Project::default();
    let symbol = |id: u64, sym: &str| SymbolInst { id, sym: sym.into(), tag: format!("-K{id}"), pos: p(20.0 * id as f32, 40.0), ..Default::default() };
    let page = &mut prj.pages[0];
    page.symbols = vec![symbol(2, "sl_contactor"), symbol(1, "coil")];
    page.wires = vec![Wire { id: 3, b: p(20.0, 0.0), ..Default::default() }];
    page.texts = vec![TextItem { id: 4, text: "Pump".into(), ..Default::default() }];
    page.graphics_mut().shapes_mut().push(Shape { id: 5, ..Default::default() });
    prj.next_id = 10;
    prj
}

fn set(ids: &[u64]) -> BTreeSet<u64> {
    ids.iter().copied().collect()
}

#[test]
fn groups_nest_and_break_up_level_by_level() {
    let mut prj = project();
    let page = &mut prj.pages[0];
    assert_eq!(group(page, &set(&[1, 4])), Ok(set(&[1, 4])));
    assert!(group(page, &set(&[1])).unwrap_err().contains("already"));
    assert!(group(page, &set(&[5])).is_err(), "one object alone");
    assert_eq!(group(page, &set(&[4, 5])), Ok(set(&[1, 4, 5])), "the group of the text comes whole");
    assert_eq!(whole(page, &set(&[5])), set(&[1, 4, 5]));
    assert_eq!(whole(page, &set(&[2])), set(&[2]));
    assert_eq!(ungroup(page, &set(&[5])), Ok(1));
    assert_eq!((whole(page, &set(&[5])), whole(page, &set(&[1]))), (set(&[5]), set(&[1, 4])));
    assert_eq!(ungroup(page, &set(&[1])), Ok(1));
    assert!(ungroup(page, &set(&[1])).is_err());
    assert!(page.groups.is_empty());
}

#[test]
fn a_copy_of_a_whole_group_is_a_group_and_a_part_of_it_is_none() {
    let mut prj = project();
    group(&mut prj.pages[0], &set(&[1, 4])).unwrap();
    let clip = ops::copy(&prj.pages[0], &set(&[1, 4, 5]));
    let new = ops::paste(&mut prj, 0, &clip, p(60.0, 80.0));
    assert_eq!((new.len(), prj.pages[0].groups.len()), (3, 2));
    let copy = prj.pages[0].groups[1].all();
    assert!(copy.len() == 2 && copy.is_subset(&new), "{copy:?} of {new:?}");
    assert!(ops::copy(&prj.pages[0], &set(&[1, 5])).groups.is_empty());
}

#[test]
fn deleting_items_leaves_no_group_of_one() {
    let mut prj = project();
    let page = &mut prj.pages[0];
    group(page, &set(&[1, 4, 5])).unwrap();
    ops::delete(page, &set(&[4]));
    assert_eq!(whole(page, &set(&[1])), set(&[1, 5]));
    ops::delete(page, &set(&[5]));
    assert!(page.groups.is_empty());
}

#[test]
fn the_properties_of_a_group_are_those_of_the_picked_function_or_the_first_one() {
    let mut prj = project();
    let all = set(&[1, 2, 3, 4, 5]);
    assert_eq!(object(&prj, 0, &all, Some(1)), None, "no group");
    group(&mut prj.pages[0], &all).unwrap();
    let object = |sel: &BTreeSet<u64>, picked| object(&prj, 0, sel, picked);
    assert_eq!(object(&all, Some(2)), Some(2), "picked by hand");
    assert_eq!(object(&all, Some(3)), Some(3));
    assert_eq!(object(&all, Some(4)), Some(1), "multi-line before single-line");
    assert_eq!(object(&all, None), Some(1));
    assert_eq!(object(&set(&[2]), None), None, "an item picked alone is edited as itself anyway");
    let mut drawn = project();
    group(&mut drawn.pages[0], &set(&[4, 5])).unwrap();
    assert_eq!(super::object(&drawn, 0, &set(&[4, 5]), Some(4)), None, "graphics are edited as a block");
}
