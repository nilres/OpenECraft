use super::*;

/// Items on level 1 with blocks of their own.
fn items(labels: &[&str]) -> Vec<Item> {
    labels.iter().enumerate().map(|(i, l)| Item { label: l.to_string(), level: 1, block: i, conductor: Conductor::Number, chosen: true }).collect()
}

/// Items of blocks of `levels` levels each.
fn blocks(labels: &[&str], levels: usize) -> Vec<Item> {
    let mut v = items(labels);
    for (i, it) in v.iter_mut().enumerate() {
        it.level = (i % levels + 1) as u8;
        it.block = i - i % levels;
    }
    v
}

/// The designations after a numbering in the order of the items.
fn after(items: &[Item], rule: &Numbering) -> Vec<String> {
    let order: Vec<usize> = (0..items.len()).collect();
    assign(items, &order, &[], rule).unwrap().into_iter().zip(items).map(|(new, it)| new.unwrap_or_else(|| it.label.clone())).collect()
}

fn keep() -> Numbering {
    Numbering { letters: Letters::Keep, ..Default::default() }
}

#[test]
fn numbers_begin_at_the_start_and_go_on_by_the_step() {
    let list = items(&["7", "PE", "3", ""]);
    assert_eq!(after(&list, &Numbering::default()), ["1", "PE", "2", "3"]);
    let rule = Numbering { start: 10, step: 5, prefix: "T".into(), suffix: "x".into(), ..Default::default() };
    assert_eq!(after(&list, &rule), ["T10x", "PE", "T15x", "T20x"]);
    // Numbered again, the prefix and suffix are no letters of the designation.
    assert_eq!(after(&items(&["T10x", "PE", "T15x"]), &Numbering { start: 1, ..rule }), ["T1x", "PE", "T6x"]);
}

/// The example of roadmap F08.13.
#[test]
fn the_levels_of_a_block_take_one_number_and_keep_their_letters() {
    let list = blocks(&["7", "8a", "9b", "10", "11a", "12b"], 3);
    let rule = Numbering { levels: Levels::Block, ..keep() };
    assert_eq!(after(&list, &rule), ["1", "1a", "1b", "2", "2a", "2b"]);
    // Without the letters the levels share the bare number, their level tells them apart.
    let rule = Numbering { levels: Levels::Block, letters: Letters::Replace, ..Default::default() };
    assert_eq!(after(&list, &rule), ["1", "1", "1", "2", "2", "2"]);
    let rule = Numbering { levels: Levels::Each, letters: Letters::Replace, ..Default::default() };
    assert_eq!(after(&list, &rule), ["1", "2", "3", "4", "5", "6"]);
}

#[test]
fn letters_stay_give_way_or_follow_the_number() {
    let list = items(&["3", "3+", "3-", "3", "PE", "L1"]);
    assert_eq!(after(&list, &Numbering::default()), ["1", "3+", "3-", "2", "PE", "L1"]);
    // One after the other with the same number and other letters: one number; a repeated designation begins the next.
    assert_eq!(after(&list, &keep()), ["1", "1+", "1-", "2", "3PE", "L4"]);
    assert_eq!(after(&list, &Numbering { letters: Letters::Replace, ..Default::default() }), ["1", "2", "3", "4", "5", "6"]);
}

#[test]
fn levels_that_share_a_designation_keep_sharing_one() {
    let mut list = blocks(&["5", "5", "6", "7"], 2);
    assert_eq!(after(&list, &Numbering::default()), ["1", "1", "2", "3"]);
    assert_eq!(after(&list, &Numbering { levels: Levels::Each, ..Default::default() }), ["1", "2", "3", "4"]);
    // Two terminals on one level cannot have one designation.
    list[1].level = 1;
    assert_eq!(after(&list, &Numbering { levels: Levels::Block, ..Default::default() })[..2], ["1", "2"]);
}

#[test]
fn what_stays_keeps_its_number_to_itself() {
    let mut list = items(&["1", "2", "?", "?", "6"]);
    let open = Numbering { open_only: true, ..Default::default() };
    assert_eq!(after(&list, &open), ["1", "2", "3", "4", "6"]);
    // Going on after the highest number instead.
    assert_eq!(after(&list, &Numbering { fill_gaps: false, ..open.clone() }), ["1", "2", "7", "8", "6"]);
    assert_eq!(after(&list, &Numbering { fill_gaps: false, step: 10, ..open }), ["1", "2", "11", "21", "6"]);
    // Only the chosen ones.
    list.iter_mut().enumerate().for_each(|(i, it)| it.chosen = i > 2);
    assert_eq!(after(&list, &Numbering::default()), ["1", "2", "?", "3", "4"]);
    // The designations of others too, whatever is numbered.
    let new = assign(&items(&["9"]), &[0], &["1".into(), "2".into()], &Numbering::default()).unwrap();
    assert_eq!(new, [Some("3".to_string())]);
}

#[test]
fn a_question_mark_is_the_place_of_the_number() {
    let list = items(&["X?", "?+", "??"]);
    assert_eq!(after(&list, &Numbering { open_only: true, ..keep() }), ["X1", "2+", "3"]);
    // With letters left alone only the bare one.
    assert_eq!(after(&list, &Numbering { open_only: true, ..Default::default() }), ["X?", "?+", "1"]);
}

#[test]
fn the_conductors_are_counted_or_left_out() {
    let mut list = items(&["1", "PE", "2", "3"]);
    list[1].conductor = Conductor::Count;
    let all = Numbering { letters: Letters::Replace, ..Default::default() };
    assert_eq!(after(&list, &all), ["1", "PE", "3", "4"]);
    list[1].conductor = Conductor::Skip;
    assert_eq!(after(&list, &all), ["1", "PE", "2", "3"]);
    list[1].conductor = Conductor::Number;
    assert_eq!(after(&list, &all), ["1", "2", "3", "4"]);
}

#[test]
fn the_sequence_decides_who_is_first() {
    let list = blocks(&["1", "2", "3", "4"], 2);
    let new = assign(&list, &[0, 2, 1, 3], &[], &Numbering::default()).unwrap();
    assert_eq!(new, [None, Some("3".into()), Some("2".into()), None]);
}

#[test]
fn a_rule_that_cannot_number_is_refused() {
    assert!(Numbering::default().problem().is_none());
    for rule in [Numbering { step: 0, ..Default::default() }, Numbering { start: MAX_NUMBER + 1, ..Default::default() }, Numbering { prefix: "a@".into(), ..Default::default() }, Numbering { suffix: "?".into(), ..Default::default() }] {
        assert!(rule.problem().is_some(), "{rule:?}");
    }
}

/// The external side of a terminal is that its strip chooses (#1826).
#[test]
fn the_external_cable_is_that_of_the_chosen_side() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "term".into(), tag: "-X1".into(), label: "1".into(), ..Default::default() });
    let pin = |pin| PinRef { page: 0, sym: 0, pin };
    let cables = Cables { at: [(pin(0), (0, 3)), (pin(1), (1, 0))].into() };
    assert_eq!(cables.of(&prj, 0, 0), Some((0, 3)));
    prj.strips.entry("-X1".into()).or_default().external_below = true;
    assert_eq!(cables.of(&prj, 0, 0), Some((1, 0)));
}

/// A terminal drawn with a copy of the N or PE symbol in the project is numbered as the rule says for its conductor.
#[test]
fn copied_n_and_pe_symbols_carry_their_conductor() {
    let mut prj = Project::default();
    let rule = Numbering { n: Conductor::Count, pe: Conductor::Skip, ..Default::default() };
    for (of, wanted) in [("term", Conductor::Number), ("term_n", Conductor::Count), ("term_pe", Conductor::Skip)] {
        let copy = crate::symlib::from_def(&prj.symbol(of).unwrap(), &prj.symbols);
        let s = SymbolInst { id: 1, sym: copy.key.clone(), ..Default::default() };
        prj.symbols.push(copy);
        assert_eq!(conductor(&prj, &Netlist::build(&prj, true), &s, &rule), wanted, "{of}");
    }
}

/// A list gives its designations in the sequence of the numbering, whatever stood there before.
#[test]
fn a_list_gives_its_designations_one_after_the_other() {
    let list = |texts: &str| Numbering { designations: Numbering::read_designations(texts), start: 7, prefix: "T".into(), ..Default::default() };
    let rule = list("U1\r\nV1\tW1; PE");
    assert_eq!(rule.designations, ["U1", "V1", "W1", "PE"]);
    assert_eq!(after(&items(&["1", "A2", "3", "4"]), &rule), ["U1", "V1", "W1", "PE"]);
    // Numbered again nothing changes; what is beyond the list stays.
    assert_eq!(after(&items(&["U1", "V1", "W1", "PE", "9"]), &rule), ["U1", "V1", "W1", "PE", "9"]);
    // A list longer than what is numbered, and one that swaps designations.
    assert_eq!(after(&items(&["2", "1"]), &list("1,2,3")), ["1", "2"]);
    // The levels of a block share one, or have one each.
    let block = blocks(&["7", "8a", "9b", "10"], 3);
    assert_eq!(after(&block, &Numbering { levels: Levels::Block, ..list("A,B") }), ["A", "A", "A", "B"]);
    assert_eq!(after(&block, &Numbering { levels: Levels::Each, ..list("A,B") }), ["A", "B", "9b", "10"]);
    // A conductor that is counted uses one up.
    let mut counted = items(&["1", "PE", "2"]);
    counted[1].conductor = Conductor::Count;
    assert_eq!(after(&counted, &list("A,B,C")), ["A", "PE", "C"]);
}

/// No designation is given twice: not one of the list, nor one that stays.
#[test]
fn a_list_with_a_designation_in_use_is_refused() {
    let rule = |texts: &str| Numbering { designations: Numbering::read_designations(texts), ..Default::default() };
    let mut some = items(&["1", "2", "3"]);
    some[2].chosen = false;
    let order = [0, 1, 2];
    assert!(assign(&some, &order, &[], &rule("4,3")).is_err());
    assert!(assign(&items(&["1", "2", "3"]), &order, &[], &rule("3")).is_err());
    assert!(assign(&some, &order, &["9".into()], &rule("9")).is_err());
    assert!(assign(&some, &order, &[], &rule("2,1,3")).is_ok(), "3 is not given to any");
    for bad in ["1,1", "1,2?", "1@2"] {
        assert!(rule(bad).problem().is_some(), "{bad}");
    }
}
