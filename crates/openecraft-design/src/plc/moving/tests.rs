use super::*;
use crate::model::{Page, PlcCard, SymbolInst};

/// Card -A1 with the drawn inputs 1 and 2 and the output 5, the point 3 it keeps, and card -A2 with the input 1.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    for (id, card, sym, pin, address, text) in [(11, "-A1", "plc_in", "1", "I0.0", "Start"), (12, "-A1", "plc_in", "2", "I0.1", "Stop"), (13, "-A1", "plc_out", "5", "Q0.0", "Valve"), (21, "-A2", "plc_in", "1", "I4.0", "Level")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: card.into(), label: address.into(), pins: vec![pin.into()], function_text: text.into(), ..Default::default() });
    }
    for card in ["-A1", "-A2"] {
        prj.plc_cards.insert(card.into(), PlcCard::default());
    }
    prj.plc_cards.get_mut("-A1").unwrap().points = vec![CardPoint { designation: "3".into(), address: "I0.2".into(), ..Default::default() }];
    prj.put_function_value(11, "plc.symbolic", "xStart");
    prj
}

fn run(prj: &mut Project, from: &str, to: &str, channels: bool, swap: bool) -> Result<Vec<Moved>, String> {
    move_points(prj, &moves(from, to)?, channels, swap)
}

/// Card, designation, address, text and symbolic address of a symbol.
fn at(prj: &Project, id: u64) -> [String; 5] {
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    [s.tag.clone(), s.pins[0].clone(), s.label.clone(), s.function_text.clone(), s.own(prj, "plc.symbolic").map(|v| v.into_owned()).unwrap_or_default()]
}

fn free(prj: &Project) -> Vec<String> {
    places(prj).iter().filter(|p| p.is_free()).map(|p| format!("{} {}", p.name(), p.address)).collect()
}

#[test]
fn a_drawn_point_becomes_a_free_one_and_leaves_its_own_free() {
    let mut prj = project();
    assert_eq!(free(&prj), ["-A1:3 I0.2"]);
    let done = run(&mut prj, "-A1:1", "-A1:3", true, false).unwrap();
    assert_eq!(at(&prj, 11), ["-A1", "3", "I0.2", "Start", "xStart"]);
    assert_eq!((done.len(), done[0].from.as_str(), done[0].to_address.as_str()), (1, "-A1:1", "I0.2"));
    assert_eq!(free(&prj), ["-A1:1 I0.0"], "the card keeps the point it left");
    run(&mut prj, "-A1:3", "-A1:1", true, false).unwrap();
    assert_eq!((at(&prj, 11), free(&prj)), (at(&project(), 11), free(&project())), "and back");
}

#[test]
fn points_in_use_are_exchanged_only_on_purpose_also_between_cards() {
    let mut prj = project();
    assert!(run(&mut prj.clone(), "-A1:1", "-A2:1", true, false).is_err());
    assert_eq!(run(&mut prj, "-A1:1", "-A2:1", true, true).unwrap().len(), 2);
    assert_eq!(at(&prj, 11), ["-A2", "1", "I4.0", "Start", "xStart"]);
    assert_eq!(at(&prj, 21), ["-A1", "1", "I0.0", "Level", ""]);
    // An address names a point too, if only one has it.
    run(&mut prj, "I4.0", "I0.0", true, true).unwrap();
    assert_eq!(at(&prj, 11), at(&project(), 11));
}

#[test]
fn several_points_move_up_by_one_together() {
    let mut prj = project();
    run(&mut prj, "-A1:1, -A1:2", "-A1:2, -A1:3", true, false).unwrap();
    assert_eq!((at(&prj, 11)[2].as_str(), at(&prj, 12)[2].as_str()), ("I0.1", "I0.2"));
    assert_eq!(free(&prj), ["-A1:1 I0.0"]);
}

#[test]
fn what_does_not_fit_is_refused() {
    let prj = project();
    let refused = |from: &str, to: &str| run(&mut prj.clone(), from, to, true, true).unwrap_err();
    for (from, to) in [("-A1:1", "-A1:5"), ("-A1:3", "-A1:1"), ("-A1:9", "-A1:1"), ("-A1:1,-A1:2", "-A1:3,-A1:3"), ("-A1:1,-A1:1", "-A1:2,-A1:3"), ("-A1:1", "")] {
        assert!(!refused(from, to).is_empty(), "{from} to {to}");
    }
    let mut safe = prj.clone();
    safe.put_function_value(12, "plc.signal_type", "F-DI");
    assert!(run(&mut safe, "-A1:1", "-A1:2", true, true).is_err(), "a safety input is no plain one");
    let mut released = prj.clone();
    released.pages[0].locked = true;
    assert!(run(&mut released, "-A1:1", "-A1:3", true, false).is_err());
}

/// A channel moves with all its points, to one with the same points in the same order.
#[test]
fn a_channel_moves_as_a_whole() {
    let mut prj = project();
    for id in [11, 12] {
        prj.put_function_value(id, "plc.channel_designation", "CH0");
    }
    assert!(run(&mut prj.clone(), "-A1:1", "-A1:3", true, false).is_err(), "one free point is no channel of two");
    let kept = |designation: &str, address: &str| CardPoint { designation: designation.into(), address: address.into(), channel: "CH1".into(), signal_range: "24 V DC".into(), ..Default::default() };
    prj.plc_cards.get_mut("-A2").unwrap().points = vec![kept("7", "I4.6"), kept("8", "I4.7")];
    run(&mut prj, "-A1:2", "-A2:8", true, false).unwrap();
    assert_eq!((&at(&prj, 11)[..3], &at(&prj, 12)[..3]), (&["-A2", "7", "I4.6"].map(String::from)[..], &["-A2", "8", "I4.7"].map(String::from)[..]));
    let all = places(&prj);
    let moved = all.iter().find(|p| p.symbol == Some(11)).unwrap();
    assert_eq!((moved.channel.as_str(), moved.data.signal_range.as_str()), ("CH1", "24 V DC"), "the channel data are those of the new point");
    assert_eq!(free(&prj), ["-A1:1 I0.0", "-A1:2 I0.1", "-A1:3 I0.2"]);
    // Alone, a point leaves its channel.
    run(&mut prj, "-A2:8", "-A1:3", false, false).unwrap();
    assert_eq!(at(&prj, 12)[2], "I0.2");
}

/// -A1:1 is fail-safe by its mark, -A2:1 by its signal type, all others are ordinary; -A2 keeps the fail-safe points 7 and 8.
fn with_safety() -> Project {
    let mut prj = project();
    prj.put_function_value(11, "plc.fail_safe", "true");
    prj.put_function_value(21, "plc.signal_type", "F-DI");
    let kept = |designation: &str| CardPoint { designation: designation.into(), signal_type: "F-DI".into(), ..Default::default() };
    prj.plc_cards.get_mut("-A2").unwrap().points = vec![kept("7"), kept("8")];
    prj
}

/// The symbols that are fail-safe, by their mark or their signal type.
fn fail_safe(prj: &Project) -> Vec<u64> {
    let mut ids: Vec<u64> = points(prj, &Netlist::default()).iter().filter(|p| p.fail_safe).map(|p| p.id).collect();
    ids.sort_unstable();
    ids
}

/// A fail-safe input or output never becomes an ordinary point, nor the other way round, and the refusal says why.
#[test]
fn a_fail_safe_point_goes_only_to_a_point_of_a_safety_card() {
    let prj = with_safety();
    for (from, to, swap) in [
        ("-A1:1", "-A1:3", false),                // alone to a free ordinary point
        ("-A1:1", "-A1:2", true),                 // exchanged with an ordinary one
        ("-A1:2", "-A1:1", true),                 // the ordinary one to it
        ("-A1:2", "-A2:7", false),                // an ordinary one to a free fail-safe point
        ("-A1:1,-A1:2", "-A2:7,-A2:8", false),    // a block with an ordinary point
        ("-A1:1,-A1:2", "-A1:2,-A1:3", false),    // a block moving up by one
        ("-A1:1,-A2:1", "-A2:1,-A1:3", false),
    ] {
        let mut moved = prj.clone();
        let why = run(&mut moved, from, to, false, swap).unwrap_err();
        assert!(why.contains("is fail-safe and"), "{from} to {to}: {why}");
    }
    let mut channel = prj.clone();
    for id in [11, 12] {
        channel.put_function_value(id, "plc.channel_designation", "CH0");
    }
    let kept = |designation: &str| CardPoint { designation: designation.into(), channel: "CH1".into(), ..Default::default() };
    channel.plc_cards.get_mut("-A2").unwrap().points = vec![kept("5"), kept("6")];
    assert!(run(&mut channel, "-A1:1", "-A2:5", true, false).unwrap_err().contains("is fail-safe and"), "a whole channel");
}

#[test]
fn fail_safe_points_stay_fail_safe_wherever_they_move() {
    let prj = with_safety();
    assert_eq!(fail_safe(&prj), [11, 21]);
    let mut moved = prj.clone();
    run(&mut moved, "-A1:1", "-A2:7", false, false).unwrap();
    assert_eq!((fail_safe(&moved), at(&moved, 11)[1].as_str()), (vec![11, 21], "7"));
    run(&mut moved, "-A2:7", "-A1:1", false, false).expect("the point it left is known as fail-safe");
    let mut swapped = prj.clone();
    run(&mut swapped, "-A1:1", "-A2:1", false, true).unwrap();
    assert_eq!(fail_safe(&swapped), [11, 21], "the partner of an exchange does not lose it");
    run(&mut swapped, "-A2:1", "-A1:1", false, true).unwrap();
    assert_eq!((fail_safe(&swapped), at(&swapped, 21)), (vec![11, 21], at(&prj, 21)));
    let mut block = prj.clone();
    run(&mut block, "-A1:1,-A2:1", "-A2:7,-A2:8", false, false).unwrap();
    assert_eq!(fail_safe(&block), [11, 21]);
}

/// Two fail-safe points on one channel are a pair (E-10-020): a point that leaves it alone, or changes with one of another
/// pair, is told.
#[test]
fn a_move_that_parts_a_safety_pair_is_told() {
    let mut prj = project();
    let kept = |designation: &str, channel: &str| CardPoint { designation: designation.into(), channel: channel.into(), signal_type: "F-DI".into(), ..Default::default() };
    prj.plc_cards.get_mut("-A1").unwrap().points = vec![kept("3", "F1"), kept("4", "F1")];
    for id in [11, 12] {
        prj.put_function_value(id, "plc.signal_type", "F-DI");
        prj.put_function_value(id, "plc.channel_designation", "F0");
    }
    let after = |from: &str, to: &str, channels: bool| {
        let mut moved = prj.clone();
        run(&mut moved, from, to, channels, true).unwrap();
        parted(&prj, &moved)
    };
    assert_eq!(after("-A1:1", "-A1:3", true), [""; 0], "the pair moves as a whole");
    assert_eq!(after("-A1:1", "-A1:2", false), [""; 0], "the two change places");
    assert_eq!(after("-A1:1", "-A1:3", false), ["-A1:F0"]);
}
