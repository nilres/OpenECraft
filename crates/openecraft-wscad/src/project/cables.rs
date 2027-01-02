//! Cables with their cores and shields.

use super::*;

impl Reader<'_> {
    pub(super) fn cables(&mut self) -> Result<(), String> {
        let mut centers: Vec<&Center> = self.centers.list.iter().collect();
        centers.sort_by_key(|c| c.id);
        let own = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
        let mut by_center: BTreeMap<i64, Cable> = centers.iter().filter(|c| c.kind == CABLE).map(|c| {
            let prop = |n: i64| self.property(c.id, n).to_owned();
            let tag = own(&c.tag).unwrap_or_else(|| format!("-W?{}", c.id));
            (c.id, Cable { tag, part: c.part.clone(), manufacturer: prop(MANUFACTURER), length: prop(CABLE_LENGTH), color_code: prop(CABLE_COLOR_CODE), ..Cable::default() })
        }).collect();
        for c in centers.iter().filter(|c| c.kind == CORE) {
            let Some(cable) = by_center.get_mut(&c.parent) else { continue };
            let prop = |n: i64| self.property(c.id, n);
            let index = prop(CORE_INDEX).trim();
            // The name as the cable plan of the program shows it: what is printed on the core, else its number.
            let printed = print_of(prop(CORE_COLOR));
            let name = own(&printed).or_else(|| own(index)).unwrap_or_else(|| if c.position != 0 { c.position.to_string() } else { format!("A{}", c.id) });
            let same = cable.cores.iter().filter(|x| x.name.split('#').next() == Some(&name)).count();
            cable.cores.push(Core {
                id: c.id,
                position: digits(index).unwrap_or(c.position),
                name: if same > 0 { format!("{name}#{}", same + 1) } else { name },
                color: if printed.is_empty() { color(prop(CORE_COLOR)) } else { String::new() },
                text: prop(CORE_TEXT).into(),
            });
            if cable.kind.is_empty() {
                cable.kind = prop(DESIGNATION).replace("\\n", " ").replace('\n', " ");
            }
        }
        // Several cables of one tag: the same one shown again where it has the same part and other cores; else one of
        // its own, or its cores would be counted to the wrong cable.
        let mut tag_of: HashMap<i64, String> = HashMap::new();
        let mut cables: BTreeMap<String, Cable> = BTreeMap::new();
        let mut renamed = Vec::new();
        for (id, mut c) in by_center {
            if let Some(first) = cables.get_mut(&c.tag) {
                if !c.part.is_empty() && c.part == first.part && !c.cores.is_empty() && !c.cores.iter().any(|a| first.cores.iter().any(|b| a.name == b.name)) {
                    first.cores.append(&mut c.cores);
                    tag_of.insert(id, c.tag);
                    continue;
                }
                let free = (2..).map(|n| format!("{}?{n}", c.tag)).find(|t| !cables.contains_key(t)).unwrap();
                renamed.push(format!("{} -> {free}", c.tag));
                c.tag = free;
            }
            tag_of.insert(id, c.tag.clone());
            cables.insert(c.tag.clone(), c);
        }
        for c in cables.values_mut() {
            c.cores.sort_by_key(|a| (if a.position == 0 { 9999 } else { a.position }, a.id));
        }
        for s in self.symbols.list.iter().filter(|s| s.kind == CORE) {
            let Some(center) = self.centers.get(s.center) else { continue };
            let Some(tag) = tag_of.get(&center.parent) else { continue };
            if let Some(core) = cables[tag].cores.iter().find(|a| a.id == center.id) {
                self.core_of.insert(s.id, (tag.clone(), core.name.clone(), core.color.clone()));
            }
        }
        for place in renamed {
            self.find("several cables of one tag", place);
        }
        self.shields(&tag_of, &mut cables)?;
        self.p.cables = cables;
        Ok(())
    }

    /// Where a shield is connected: what its symbols are connected with, each at the end of the cable with the same
    /// tag, else at the only one in the same location.
    fn shields(&mut self, tag_of: &HashMap<i64, String>, cables: &mut BTreeMap<String, Cable>) -> Result<(), String> {
        let mut shields: BTreeMap<&String, BTreeSet<i64>> = BTreeMap::new();
        for s in self.symbols.list.iter().filter(|s| s.kind == SHIELD) {
            if let Some(tag) = self.centers.get(s.center).filter(|c| c.kind == SHIELD).and_then(|c| tag_of.get(&c.parent)) {
                shields.entry(tag).or_default().insert(s.id);
            }
        }
        if shields.is_empty() {
            return Ok(());
        }
        let tag = |id: i64| self.symbols.get(id).map_or("", |s| s.tag.as_str());
        let location = |tag: &str| {
            let rest = tag.split_once('+')?.1;
            Some(rest.split(['=', '+', '-']).next().unwrap_or("").trim().to_owned()).filter(|l| !l.is_empty())
        };
        let mut beside: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        let mut pairs: HashMap<String, BTreeSet<Option<(String, String)>>> = HashMap::new();
        for r in rows(&self.table("Connection")?) {
            let [a, b] = ["SymbolID1", "SymbolID2"].map(|n| r.int(n).unwrap_or(0));
            beside.entry(a).or_default().insert(b);
            beside.entry(b).or_default().insert(a);
            if let Some((cable, ..)) = r.int("CableID").and_then(|c| self.core_of.get(&c)) {
                let end = |id: i64| Some(tag(id)).filter(|t| !t.is_empty() && !matches!(self.symbols.get(id).map(|s| s.kind), Some(ARROW | 7 | 8)));
                pairs.entry(cable.clone()).or_default().insert(end(a).zip(end(b)).map(|(a, b)| (a.to_owned(), b.to_owned())));
            }
        }
        for (cable_tag, own) in shields {
            let cable = cables.get_mut(cable_tag).unwrap();
            cable.shielded = true;
            let partners: BTreeSet<String> = own.iter().flat_map(|s| beside.get(s).into_iter().flatten()).filter(|n| !own.contains(n) && self.symbols.get(**n).is_some_and(|s| s.kind != SHIELD)).map(|&n| if tag(n).is_empty() { format!("?{n}") } else { tag(n).to_owned() }).collect();
            if partners.is_empty() {
                cable.shield_ends = Some("none");
                continue;
            }
            let none = BTreeSet::new();
            let pairs = pairs.get(cable_tag).unwrap_or(&none);
            let devices: BTreeSet<&String> = pairs.iter().flatten().flat_map(|(a, b)| [a, b]).collect();
            let at: BTreeSet<Option<&String>> = partners.iter().map(|p| {
                devices.get(p).copied().or_else(|| {
                    let here = location(p)?;
                    let mut same = devices.iter().copied().filter(|d| location(d).as_ref() == Some(&here));
                    same.next().filter(|_| same.next().is_none())
                })
            }).collect();
            let connected = |d: &String| at.contains(&Some(d));
            let one = at.iter().next().copied().flatten().filter(|_| at.len() == 1 && devices.len() == 2);
            if at.contains(&None) || pairs.contains(&None) {
                cable.shield_note = "its connections belong to no end of the cable".into();
            } else if pairs.iter().flatten().any(|(a, b)| connected(a) && connected(b)) {
                cable.shield_ends = Some("both");
            } else if let Some(end) = one.filter(|e| pairs.iter().flatten().all(|(a, b)| a == *e || b == *e)) {
                cable.shield_ends = Some("first");
                cable.ends = devices.iter().find(|d| **d != end).map(|other| (end.clone(), (*other).clone()));
            } else {
                cable.shield_note = if devices.len() > 2 { "more than two devices at its cores" } else { "connected at no clear end" }.into();
            }
        }
        Ok(())
    }
}
