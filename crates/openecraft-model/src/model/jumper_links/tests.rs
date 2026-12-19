use super::*;
use std::collections::BTreeMap;

fn pairs(links: &[JumperLink]) -> Vec<(u64, u64)> {
    links.iter().map(|l| (l.a.symbol, l.b.symbol)).collect()
}

fn terminal(id: u64, label: &str) -> SymbolInst {
    SymbolInst { id, tag: "-X1".into(), label: label.into(), ..Default::default() }
}

#[test]
fn a_terminal_taken_out_of_the_middle_of_a_chain_leaves_its_neighbours_linked() {
    let mut links = vec![JumperLink::new(1, 2, JumperKind::Saddle), JumperLink::new(2, 3, JumperKind::Saddle)];
    assert!(bridge(&mut links, &BTreeSet::from([2]), |id| id as usize));
    assert_eq!(pairs(&links), [(1, 3)]);
    assert_eq!(links[0].kind, JumperKind::Saddle);
    // Both middles of a-b-c-d: a-d.
    let mut links = vec![JumperLink::new(1, 2, JumperKind::PlugIn), JumperLink::new(2, 3, JumperKind::PlugIn), JumperLink::new(3, 4, JumperKind::PlugIn)];
    bridge(&mut links, &BTreeSet::from([2, 3]), |id| id as usize);
    assert_eq!(pairs(&links), [(1, 4)]);
    // An end of a chain: the rest stays as it is; a jumper begun on it goes.
    let mut links = vec![JumperLink::new(1, 2, JumperKind::PlugIn), JumperLink::new(2, 3, JumperKind::PlugIn), JumperLink::lone(5, JumperKind::Wire, 4)];
    bridge(&mut links, &BTreeSet::from([1, 5]), |id| id as usize);
    assert_eq!(pairs(&links), [(2, 3)]);
    assert!(!bridge(&mut links, &BTreeSet::from([9]), |id| id as usize));
}

#[test]
fn jumpers_by_number_become_chains_in_strip_order() {
    let symbols = [terminal(10, "3"), terminal(11, "1"), terminal(12, "2"), terminal(13, "2"), terminal(14, "5"), terminal(15, "4")];
    let refs: Vec<&SymbolInst> = symbols.iter().collect();
    let data = StripData {
        jumpers: [("1", 7), ("2", 7), ("3", 7), ("5", 2), ("9", 2), ("4", 0), ("8", 3)].into_iter().map(|(k, n)| (k.to_string(), n)).collect(),
        jumper_kinds: [(7, JumperKind::Wire)].into(),
        ..Default::default()
    };
    let mut strips = BTreeMap::from([("-X1".to_string(), data)]);
    upgrade(&refs, strips.iter_mut(), |_| true, SymbolInst::terminal_key);
    let data = &strips["-X1"];
    assert!(!is_legacy(data));
    // 2: 5 alone (9 is not placed); 3: no terminal; 7: 1-2-3 with the first symbol of 2, as a wire jumper.
    assert_eq!(pairs(&data.links), [(14, 14), (11, 12), (12, 10)]);
    assert_eq!((data.links[0].number, data.links[1].number), (2, 0));
    assert!(data.links[1..].iter().all(|l| l.kind == JumperKind::Wire));
    assert_eq!(data.links[0].kind, JumperKind::PlugIn);
}

#[test]
fn links_are_written_with_their_ends_and_read_back() {
    let link = JumperLink { a: JumperEnd { symbol: 4, point: 0 }, b: JumperEnd { symbol: 5, point: 2 }, kind: JumperKind::Busbar, number: 0 };
    let text = serde_json::to_string(&link).unwrap();
    assert_eq!(text, r#"{"a":{"symbol":4},"b":{"symbol":5,"point":2},"kind":"Busbar"}"#);
    assert_eq!(serde_json::from_str::<JumperLink>(&text).unwrap(), link);
}

#[test]
fn a_copy_keeps_the_links_between_copied_terminals_joined_over_the_others() {
    let symbols = [terminal(1, "1"), terminal(2, "2"), terminal(3, "3")];
    let refs: Vec<&SymbolInst> = symbols.iter().collect();
    let links = vec![JumperLink::new(1, 2, JumperKind::PlugIn), JumperLink::new(2, 3, JumperKind::PlugIn)];
    assert_eq!(pairs(&copied(&links, &BTreeSet::from([1, 3]), &refs, "-X1")), [(1, 3)]);
    assert!(copied(&links, &BTreeSet::from([1]), &refs, "-X1").is_empty());
    assert_eq!(pairs(&remapped(&links, |id| (id != 3).then_some(id + 10))), [(11, 12)]);
}
