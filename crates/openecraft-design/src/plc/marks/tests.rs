use super::*;
use crate::model::{Page, PlcCard};

#[test]
fn marks_are_found_by_the_check_and_go_again() {
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    prj.pages[0].symbols.push(SymbolInst { id: 11, sym: "plc_in".into(), tag: "-A1".into(), label: "I0.0".into(), ..Default::default() });
    prj.plc_cards.insert("-A1".into(), PlcCard::default());
    let found = |prj: &Project| crate::plc_hw::problems(prj).iter().filter(|i| i.message().contains("marked for deletion")).count();
    assert_eq!(found(&prj), 0);
    assert!(mark_point(&mut prj, 11, true).unwrap() && mark_card(&mut prj, "-A1", true));
    assert!(!mark_point(&mut prj, 11, true).unwrap() && !mark_card(&mut prj, "-A1", true), "marked already");
    assert_eq!(found(&prj), 2);
    prj.pages[0].locked = true;
    assert!(mark_point(&mut prj, 11, false).is_err(), "a released page");
    prj.pages[0].locked = false;
    assert!(mark_point(&mut prj, 11, false).unwrap() && mark_card(&mut prj, "-A1", false));
    assert_eq!(found(&prj), 0);
}
