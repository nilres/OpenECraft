//! Compares the symbols of a dumped source with those of a project: `compare_symbols <source.json> <symbols.json> <library>`.
use openecraft_core::symlib::UserSymbol;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |i: usize| std::fs::read_to_string(&args[i]).unwrap();
    let source: openecraft_import::model::Source = serde_json::from_str(&read(0)).unwrap();
    let expected: Vec<UserSymbol> = serde_json::from_str(&read(1)).unwrap();
    let expected: BTreeMap<_, _> = expected.into_iter().map(|s| (s.key.clone(), s)).collect();
    let got: Vec<UserSymbol> = source.definitions.values().map(|d| openecraft_import::symbols::symbol(d, &args[2])).collect();
    let (mut same, mut different, mut absent) = (0, 0, 0);
    for s in &got {
        match expected.get(&s.key) {
            None => absent += 1,
            Some(e) if e == s => same += 1,
            Some(e) => {
                different += 1;
                if different <= 2 {
                    let (a, b) = (format!("{e:?}"), format!("{s:?}"));
                    let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(0).saturating_sub(60);
                    println!("{}\n  py {}\n  rs {}", s.key, a.chars().skip(at).take(220).collect::<String>(), b.chars().skip(at).take(220).collect::<String>());
                }
            }
        }
    }
    println!("definitions {} same {same} different {different} absent {absent} expected {}", got.len(), expected.len());
}
