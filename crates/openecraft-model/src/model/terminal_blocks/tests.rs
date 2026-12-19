use super::*;

fn term(id: u64, label: &str, level: Option<u8>) -> SymbolInst {
    SymbolInst { id, tag: "-X1".into(), label: label.into(), level, ..Default::default() }
}

fn run(symbols: &mut [SymbolInst], strip: &mut StripData) -> Blocks {
    let tag = "-X1".to_string();
    let mut all: Vec<(bool, &mut SymbolInst)> = symbols.iter_mut().map(|s| (true, s)).collect();
    upgrade(&mut all, [(&tag, strip)], |_| Some(true))
}

#[test]
fn levels_of_the_strip_join_the_block_before_and_levels_of_the_symbol_that_of_their_designation() {
    let mut symbols = vec![term(1, "1", None), term(2, "1+", None), term(3, "1-", None), term(4, "2", None), term(5, "2", Some(2)), term(6, "3", Some(2))];
    let mut strip = StripData { levels: [("1+".to_string(), 2), ("1-".to_string(), 3)].into(), ..Default::default() };
    run(&mut symbols, &mut strip);
    assert!(strip.levels.is_empty());
    let got: Vec<(Option<u8>, u64)> = symbols.iter().map(|s| (s.level, s.block)).collect();
    // 2@2 stands on 2; 3@2 has no terminal 3 below it and starts a block of its own.
    assert_eq!(got, [(None, 0), (Some(2), 1), (Some(3), 1), (None, 0), (Some(2), 4), (Some(2), 0)]);
}

#[test]
fn a_level_of_the_strip_without_a_block_before_starts_one_and_its_jumper_follows_its_key() {
    let mut symbols = vec![term(1, "5", None), term(2, "6", None)];
    let mut strip = StripData { levels: [("5".to_string(), 2)].into(), jumpers: [("5".to_string(), 1), ("6".to_string(), 1)].into(), ..Default::default() };
    run(&mut symbols, &mut strip);
    assert_eq!((symbols[0].level, symbols[0].block), (Some(2), 0));
    assert_eq!(symbols[0].terminal_key(), "5@2");
    assert_eq!(strip.jumpers.keys().collect::<Vec<_>>(), ["5@2", "6"]);
}

#[test]
fn a_terminal_on_the_block_of_another_designation_is_called_by_its_own() {
    let mut s = term(2, "1+", Some(2));
    assert_eq!(key(&s, Some("1")), "1+@2", "no block: the key of the symbol");
    s.block = 1;
    assert_eq!(key(&s, Some("1")), "1+");
    assert_eq!(key(&s, None), "1+@2", "a base not in the strip");
    s.label = "1".into();
    assert_eq!(key(&s, Some("1")), "1@2");
}

#[test]
fn blocks_follow_their_bases_into_a_copy_or_stand_alone() {
    let mut symbols = [term(10, "1+", Some(2)), term(11, "2+", Some(2))];
    symbols[0].block = 1;
    symbols[1].block = 2;
    remap(symbols.iter_mut(), |id| (id == 1).then_some(100));
    assert_eq!([symbols[0].block, symbols[1].block], [100, 0]);
}

#[test]
fn a_level_on_a_symbol_without_a_block_gets_the_block_of_its_designation_once() {
    let mut symbols = vec![term(1, "1", None), term(2, "1", Some(2)), term(3, "1", Some(3)), term(4, "4", Some(2))];
    let mut strip = StripData::default();
    let given = run(&mut symbols, &mut strip);
    assert_eq!(symbols.iter().map(|s| s.block).collect::<Vec<_>>(), [0, 1, 1, 0]);
    assert_eq!(given.keys().copied().collect::<Vec<_>>(), [2, 3]);
    assert!(run(&mut symbols, &mut strip).is_empty(), "a second load changes nothing");
}
