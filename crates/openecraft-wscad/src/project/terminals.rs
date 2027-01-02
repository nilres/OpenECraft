//! Terminals in their order, their levels and jumpers.
//!
//! The database holds no place of a terminal in its strip. Where a panel page shows all terminals of a strip in one
//! row, their places there are the order; else the order in which the database holds them.

use openecraft_parts::NaturalKey;
use super::*;

/// A place on a panel page: page, row, and x to 0.1 mm.
type Place = (i64, i64, i64);

fn place(t: &PanelTerminal) -> Place {
    (t.page, t.at.1.round_ties_even() as i64, (t.at.0 * 10.0).round_ties_even() as i64)
}

fn level(f: &Function) -> i64 {
    digits(&f.level).unwrap_or(0)
}

impl Reader<'_> {
    pub(super) fn panel_terminals(&mut self) {
        let panels: HashSet<i64> = self.p.pages.iter().filter(|p| p.kind == PageKind::Panel).map(|p| p.id).collect();
        let terminals = || self.symbols.list.iter().filter(|s| s.kind == TERMINAL);
        let in_diagram: HashSet<i64> = terminals().filter(|s| !panels.contains(&s.page)).map(|s| s.center).collect();
        self.p.panel_terminals = terminals().filter(|s| panels.contains(&s.page) && !s.own.trim().is_empty()).map(|s| PanelTerminal {
            tag: s.tag.clone(),
            number: self.property(s.center, TERMINAL_NUMBER).trim().into(),
            page: s.page,
            at: (s.at.0.unwrap_or(0.0), s.at.1.unwrap_or(0.0)),
            in_diagram: in_diagram.contains(&s.center),
            symbol: s.id,
            level: digits(self.property(s.center, LEVEL).trim()).unwrap_or(0),
            center: s.center,
        }).collect();
    }

    pub(super) fn terminals(&mut self) {
        let mut places: HashMap<i64, Place> = HashMap::new();
        for t in &self.p.panel_terminals {
            places.entry(t.center).or_insert_with(|| place(t));
        }
        let mut strips: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        for f in self.p.functions.iter().filter(|f| f.duty == Duty::Terminal && !f.tag.is_empty()) {
            strips.entry(f.tag.clone()).or_default().push(f.id);
        }
        for (tag, mut ids) in strips {
            let rows: HashSet<Option<(i64, i64)>> = ids.iter().map(|&id| places.get(&self.center_of(id)).map(|p| (p.0, p.1))).collect();
            let in_panel = rows.len() == 1 && !rows.contains(&None);
            ids.sort_by_key(|&id| {
                let center = self.center_of(id);
                let (x, l) = if in_panel { (places[&center].2, level(self.p.functions.get(id).unwrap())) } else { (0, 0) };
                (x, l, center, id)
            });
            if !in_panel && ids.len() > 1 {
                self.find("order of a strip from the database", tag.clone());
            }
            let mut strip = Strip { terminals: ids.iter().map(|&id| (self.p.functions.get(id).unwrap().terminal.clone(), id)).collect(), ..Strip::default() };
            self.levels(&mut strip, &ids, in_panel.then_some(&places));
            self.p.strips.insert(tag, strip);
        }
    }

    /// A terminal on level L stands on the one before it. This is so where that one is on level L−1 and, with the
    /// panel, at the same place. Else the level stays open.
    fn levels(&mut self, strip: &mut Strip, ids: &[i64], places: Option<&HashMap<i64, Place>>) {
        struct Terminal {
            center: i64,
            number: String,
            level: i64,
            ids: Vec<i64>,
        }
        let mut terminals: Vec<Terminal> = Vec::new();
        for &id in ids {
            let center = self.center_of(id);
            match terminals.iter_mut().find(|t| t.center == center) {
                Some(t) => t.ids.push(id),
                None => {
                    let f = self.p.functions.get(id).unwrap();
                    terminals.push(Terminal { center, number: f.terminal.clone(), level: level(f), ids: vec![id] });
                }
            }
        }
        let mut stands: BTreeMap<NaturalKey, (String, Vec<usize>)> = BTreeMap::new();
        for (i, t) in terminals.iter().enumerate() {
            stands.entry(natural(&t.number)).or_insert_with(|| (t.number.clone(), Vec::new())).1.push(i + 1);
        }
        for (number, at) in stands.into_values().filter(|s| s.1.len() > 1) {
            strip.repeated.insert(number.clone());
            if at[at.len() - 1] - at[0] != at.len() - 1 {
                strip.scattered.push((number, at));
            }
        }
        strip.sequence = terminals.iter().map(|t| (t.number.clone(), t.ids.clone())).collect();
        for (i, t) in terminals.iter().enumerate().filter(|(_, t)| t.level > 1) {
            let before = i.checked_sub(1).map(|i| &terminals[i]).filter(|b| b.level.max(1) == t.level - 1);
            let why = match before {
                None => format!("no terminal of level {} before it", t.level - 1),
                Some(b) if places.is_some_and(|p| p[&t.center].2 != p[&b.center].2) => format!("not at the place of the terminal before it ({}) in the panel", b.number),
                Some(b) => {
                    for &id in &t.ids {
                        strip.levels.insert(id, t.level);
                        strip.before.insert(id, b.ids[0]);
                        if strip.repeated.contains(&t.number) {
                            self.p.functions.get_mut(id).unwrap().level_in_name = Some(t.level);
                        }
                    }
                    continue;
                }
            };
            strip.open_levels.push((t.number.clone(), t.level, why));
        }
    }

    /// The base of a terminal whose level is open, as the wiring of the panel names it: an end holds the symbol of
    /// the base and the number of the terminal. Only where every end of the project is that of its symbol or of an
    /// upper level of the same strip, else the number means something else.
    pub(super) fn levels_from_wiring(&mut self) {
        let mut named: HashMap<(String, String), HashSet<i64>> = HashMap::new();
        let mut own: HashMap<(String, i64), String> = HashMap::new();
        for (id, number) in &self.terminal_ends {
            let f = self.p.functions.get(*id).unwrap();
            named.entry((f.tag.clone(), number.clone())).or_default().insert(self.center_of(*id));
            own.insert((f.tag.clone(), self.center_of(*id)), f.terminal.clone());
        }
        let functions = &self.p.functions;
        let level = |id: i64| functions.get(id).map_or(1, level).max(1);
        type Numbers = HashMap<String, BTreeMap<i64, Vec<i64>>>;
        let strips: BTreeMap<String, Numbers> = self.p.strips.iter().map(|(tag, s)| {
            let mut numbers = Numbers::new();
            for (number, id) in &s.terminals {
                numbers.entry(number.clone()).or_default().entry(self.center_of(*id)).or_default().push(*id);
            }
            (tag.clone(), numbers)
        }).collect();
        for ((tag, number), centers) in &named {
            let upper = strips.get(tag).and_then(|s| s.get(number)).is_some_and(|n| n.values().flatten().any(|&id| level(id) > 1));
            if !upper && centers.iter().any(|&c| own[&(tag.clone(), c)] != *number) {
                return;
            }
        }
        let mut found = Vec::new();
        for (tag, strip) in &self.p.strips {
            let numbers = &strips[tag];
            let base = |number: &str| -> Option<i64> {
                let centers = named.get(&(tag.clone(), number.to_owned())).filter(|c| c.len() == 1)?;
                numbers.get(number).filter(|n| n.len() == 1)?;
                let c = *centers.iter().next()?;
                let below = &own[&(tag.clone(), c)];
                let stands = numbers.get(below).filter(|n| n.len() == 1 && below != number)?;
                stands.get(&c)?.first().copied().filter(|&id| level(id) == 1)
            };
            let mut blocks: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
            let mut settled = HashSet::new();
            for (number, l, _) in &strip.open_levels {
                if let Some(b) = base(number) {
                    blocks.extend(numbers[number].values().flatten().map(|&id| (id, (*l, b))));
                    settled.insert(number.clone());
                }
            }
            if blocks.is_empty() || self.p.panel_terminals.iter().any(|t| t.tag == *tag && !t.in_diagram && t.level > 1) {
                continue;
            }
            let number: HashMap<i64, &String> = strip.terminals.iter().map(|(n, id)| (*id, n)).collect();
            let mut known: Vec<(i64, i64)> = strip.levels.iter().filter(|(id, _)| !strip.repeated.contains(number[id])).map(|(&id, &l)| (l, id)).collect();
            known.sort_unstable();
            for &(l, id) in &known {
                let before = strip.before[&id];
                let b = blocks.get(&before).map_or(before, |b| b.1);
                blocks.insert(id, (l, b));
            }
            let contradicts = known.iter().any(|(_, id)| base(number[id]).is_some_and(|b| b != blocks[id].1))
                || blocks.values().any(|(_, b)| blocks.contains_key(b))
                || distinct(blocks.iter().map(|(&id, &(l, b))| (b, l, self.center_of(id)))) != distinct(blocks.values().copied());
            if !contradicts {
                found.push((tag.clone(), blocks, known, settled));
            }
        }
        for (tag, blocks, known, settled) in found {
            let strip = self.p.strips.get_mut(&tag).unwrap();
            for (_, id) in known {
                strip.levels.remove(&id);
            }
            strip.open_levels.retain(|o| !settled.contains(&o.0));
            strip.blocks = blocks;
        }
    }

    /// Jumpers of a strip: connections between jumper points, straight or over arrows. Terminals at one arrow, or at
    /// two that refer to each other, are joined.
    pub(super) fn jumpers(&mut self) {
        let mut joined: Union<i64> = Union::default();
        for c in self.p.connections.iter().filter(|c| c.jumper) {
            joined.join(c.a.0, c.b.0);
        }
        let mut arrows: Vec<(i64, BTreeSet<i64>)> = Vec::new();
        for &(terminal, arrow) in &self.jumper_arrows {
            match arrows.iter_mut().find(|a| a.0 == arrow) {
                Some(a) => _ = a.1.insert(terminal),
                None => arrows.push((arrow, [terminal].into())),
            }
        }
        for (arrow, terminals) in &arrows {
            let first = *terminals.first().unwrap();
            for &t in terminals {
                joined.join(first, t);
            }
            let partners = self.p.references.iter().filter_map(|&(a, b)| if a == *arrow { Some(b) } else { (b == *arrow).then_some(a) });
            let others: Vec<i64> = partners.flat_map(|p| arrows.iter().filter(move |a| a.0 == p)).flat_map(|a| a.1.iter().copied()).collect();
            for &t in &others {
                joined.join(first, t);
            }
            if others.is_empty() && terminals.len() == 1 {
                let f = self.p.functions.get(first).unwrap();
                let place = format!("{}:{}", f.tag, f.terminal);
                self.find("jumper to an arrow without a partner", place);
            }
        }
        for set in joined.sets() {
            let mut tags: BTreeMap<String, Vec<(String, i64)>> = BTreeMap::new();
            for f in set.iter().filter_map(|&id| self.p.functions.get(id)) {
                tags.entry(f.tag.clone()).or_default().push((terminal_key(f), f.id));
            }
            if tags.len() > 1 {
                self.find("jumper between strips", tags.keys().cloned().collect::<Vec<_>>().join(", "));
            }
            for (tag, members) in tags {
                let Some(strip) = self.p.strips.get_mut(&tag) else { continue };
                let mut names: Vec<String> = members.iter().map(|m| m.0.clone()).collect();
                names.sort_by_key(|n| natural(n));
                names.dedup();
                if names.len() > 1 {
                    let mut ids: Vec<i64> = members.iter().map(|m| m.1).collect();
                    ids.sort_unstable();
                    strip.jumpers.push(names.clone());
                    strip.jumper_members.push((names.clone(), ids));
                }
                // A jumper by name joins one terminal of each name: these are joined by their symbols.
                let place = |id: i64| strip.terminals.iter().position(|t| t.1 == id).unwrap_or(strip.terminals.len());
                for name in names {
                    let mut same: Vec<i64> = members.iter().filter(|m| m.0 == name).map(|m| m.1).collect();
                    if same.len() > 1 {
                        same.sort_by_key(|&id| (place(id), id));
                        strip.jumper_symbols.push(same);
                    }
                }
            }
        }
    }

    /// Keeps the jumpers the project can hold without joining separate nets: it knows a jumper by the names of its
    /// terminals, one jumper for each name.
    pub(super) fn check_jumpers(&mut self) {
        let mut named: HashMap<(String, String), Vec<i64>> = HashMap::new();
        for f in self.p.functions.iter().filter(|f| f.duty == Duty::Terminal && !f.terminal.is_empty()) {
            named.entry((f.tag.clone(), terminal_key(f))).or_default().push(f.id);
        }
        let mut lost = Vec::new();
        for (tag, strip) in &mut self.p.strips {
            let terminals = |n: &String| named.get(&(tag.clone(), n.clone())).map_or(&[][..], Vec::as_slice);
            let nets = |names: &[String]| {
                let nodes = names.iter().flat_map(terminals).flat_map(|&id| (0..self.p.functions.get(id).map_or(1, |f| f.pins.len().max(1))).map(move |i| (id, i)));
                distinct(nodes.map(|n| self.p.nets.find(&n).ok_or(n)))
            };
            let mut together: Union<usize> = Union::default();
            for i in 0..strip.jumpers.len() {
                together.root(i);
                for j in 0..i {
                    if strip.jumpers[i].iter().any(|n| strip.jumpers[j].contains(n)) {
                        together.join(i, j);
                    }
                }
            }
            let mut kept = Vec::new();
            for set in together.sets() {
                let mut names: Vec<String> = set.iter().flat_map(|&i| strip.jumpers[i].clone()).collect();
                names.sort_by_key(|n| natural(n));
                names.dedup();
                let ambiguous = set.len() > 1 || names.iter().any(|n| terminals(n).len() > 1);
                if ambiguous && nets(&names) > 1 {
                    lost.extend(set.iter().map(|&i| format!("{tag}: {}", strip.jumpers[i].join(", "))));
                } else {
                    kept.push(names);
                }
            }
            strip.jumpers = kept;
        }
        for place in lost {
            self.find("jumper whose names stand for several terminals", place);
        }
    }
}
