//! Terminal strips: the order of their terminals and the levels.

use super::functions::is_terminal;
use openecraft_import::sort::natural;
use super::{is_representation, r2, Import, LAYOUT};
use crate::project::Function;
use openecraft_import::model::{LossKind, Strip};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Levels a terminal block can have.
const LEVELS: i64 = 9;

/// What EPLAN sorts a terminal by: the place of its device and a code.
type Order = (Option<i64>, Option<i64>);

impl Import<'_> {
    pub(super) fn terminals(&mut self) {
        let project = self.project;
        let functions = || project.functions.iter().filter(|(_, f)| f.readable && !f.tag.is_empty() && !f.terminal.name.is_empty());
        let mut strips: BTreeMap<&str, BTreeMap<&str, Vec<&Function>>> = BTreeMap::new();
        for (_, f) in functions().filter(|(_, f)| is_terminal(f)) {
            strips.entry(&f.tag).or_default().entry(&f.terminal.name).or_default().push(f);
        }
        // Terminals that are only in the layout of the enclosure.
        for (id, f) in functions().filter(|(_, f)| f.definition.0 == Some(LAYOUT)) {
            let Some(&(sheet, i)) = self.placed.get(&format!("F{id}")) else { continue };
            let terminals = strips.entry(&f.tag).or_default();
            if terminals.get(f.terminal.name.as_str()).is_some_and(|t| t.iter().any(|f| is_terminal(f))) {
                continue;
            }
            terminals.entry(&f.terminal.name).or_default().push(f);
            self.out.pages[sheet].placements[i].label.clone_from(&f.terminal.name);
        }
        // Names of terminals on several levels.
        let mut with_levels = BTreeSet::new();
        for (tag, terminals) in strips.into_iter().filter(|s| !s.1.is_empty()) {
            let mut doubled = BTreeMap::<Option<i64>, usize>::new();
            for (name, all) in &terminals {
                doubled.clear();
                for f in all.iter().filter(|f| f.main && is_terminal(f) && !is_representation(f)) {
                    *doubled.entry(f.terminal.level).or_default() += 1;
                }
                if doubled.values().any(|&n| n > 1) {
                    self.find(LossKind::Different, "several terminals with one number in a strip", format!("{tag}:{name}"));
                }
            }
            let (names, stated) = in_order(&terminals);
            if !stated {
                self.find(LossKind::Ambiguous, "order of a terminal strip that is not clear, sorted by the numbers", tag);
            }
            let mut strip = Strip { terminals: names.iter().map(|n| n.to_string()).collect(), ..Default::default() };
            let levels = |name: &str| -> BTreeSet<i64> { terminals[name].iter().filter_map(|f| f.terminal.level).collect() };
            let single = |name: &str| levels(name).into_iter().next().filter(|_| levels(name).len() == 1);
            for (i, name) in names.iter().enumerate() {
                let all = levels(name);
                let last = all.last().copied().unwrap_or_default();
                if all.len() > 1 {
                    if last > 1 && all.iter().copied().eq(1..=last) && last <= LEVELS {
                        with_levels.insert((tag, *name));
                    } else if last > 1 {
                        self.find(LossKind::Ambiguous, "levels of a terminal that are not one after the other", format!("{tag}:{name}"));
                    }
                    continue;
                }
                if last < 2 {
                    continue;
                }
                let place = order(&terminals[name]).0;
                let below = i.checked_sub(1).and_then(|i| names.get(i)).filter(|n| single(n) == Some(last - 1) && order(&terminals[**n]).0 == place);
                match u8::try_from(last) {
                    Ok(level) if last <= LEVELS && below.is_some() => {
                        strip.levels.insert(name.to_string(), level);
                    }
                    _ => self.find(LossKind::Missing, "level of a terminal without the one below before it in the strip", format!("{tag}:{name}")),
                }
            }
            self.out.strips.insert(tag.to_string(), strip);
        }
        for (id, f) in functions() {
            let Some(level) = f.terminal.level.filter(|&l| l >= 2 && with_levels.contains(&(f.tag.as_str(), f.terminal.name.as_str()))) else { continue };
            self.terminal_keys.insert(id, format!("{}@{level}", f.terminal.name));
            if let Some(&(sheet, i)) = self.placed.get(&format!("F{id}")) {
                self.out.pages[sheet].placements[i].level = u8::try_from(level).ok();
            }
        }
    }
}

/// What is stored at the first function of a terminal that has something.
fn order(functions: &[&Function]) -> Order {
    functions.iter().map(|f| (f.terminal.position, f.terminal.order)).find(|o| *o != (None, None)).unwrap_or_default()
}

/// The terminals by place, code and number, and whether that is certain: what the program does with missing values
/// is not known, so there are two ways to read them.
pub(super) fn in_order<'a>(terminals: &BTreeMap<&'a str, Vec<&Function>>) -> (Vec<&'a str>, bool) {
    let mut names: Vec<&str> = terminals.keys().copied().collect();
    names.sort_by_cached_key(|n| natural(n));
    let orders: HashMap<&str, Order> = terminals.iter().map(|(n, f)| (*n, order(f))).collect();
    if orders.values().all(|o| *o == (None, None)) {
        return (names, true);
    }
    let without_place = orders.values().all(|o| o.0.is_none());
    let sorted = |missing: &dyn Fn(usize, &str) -> i64| {
        let mut keyed: Vec<_> = names.iter().enumerate().map(|(i, n)| {
            let (place, code) = orders[n];
            let instead = missing(i, n);
            ((if without_place { 0 } else { place.unwrap_or(instead) }, code.unwrap_or(instead), i), *n)
        }).collect();
        keyed.sort();
        keyed.into_iter().map(|k| k.1).collect::<Vec<_>>()
    };
    let by_number = sorted(&|_, n| n.parse().unwrap_or(1_000_000_000));
    let by_place = sorted(&|i, _| i as i64 + 1);
    if by_number == by_place { (by_number, true) } else { (names, false) }
}

/// Lengths are compared as they are written.
pub(super) fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| r2(v * 100.0) / 100.0)
}
