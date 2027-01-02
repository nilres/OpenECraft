//! The connections, the pairs of arrows and the nets they make.

use super::*;

/// The kind of a potential by its name.
fn potential_kind(name: &str) -> &'static str {
    let n = name.trim().to_uppercase();
    let line = || {
        let rest = n.strip_prefix('L')?;
        let rest = rest.strip_prefix(['1', '2', '3']).unwrap_or(rest);
        Some(!rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    match n.as_str() {
        "SL" => "Pe",
        "24V" | "P24" => "DcPlus",
        "0V" | "GND" => "DcMinus",
        _ if n.starts_with("PE") => "Pe",
        _ if n.starts_with("L+") || n.starts_with('+') => "DcPlus",
        _ if n.starts_with("L-") || n.starts_with('M') => "DcMinus",
        _ if line() == Some(true) => "L",
        _ if n.starts_with('N') => "N",
        _ => "Other",
    }
}

/// Where an arrow leads to: function, location, page and column.
fn target(reference: &str, page: &Page) -> Option<((String, String, String), String)> {
    let (structure, place) = reference.trim_start().split_once('/')?;
    let (function, location) = structure.split_once('+').map_or((structure, None), |(f, l)| (f, Some(l)));
    let function = match function.strip_prefix('=') {
        Some(f) => f,
        None if function.is_empty() => &page.function,
        None => return None,
    };
    let (number, column) = place.split_once('.').filter(|(n, _)| !n.is_empty())?;
    let column = column.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    Some(((function.trim().into(), location.unwrap_or(&page.location).trim().into(), number.trim().into()), column))
}

impl Reader<'_> {
    pub(super) fn connections(&mut self) -> Result<(), String> {
        const JUMPER: Option<i64> = Some(8);
        let table = self.table("Connection")?;
        let mut arrows = HashSet::new();
        for r in rows(&table) {
            let [a, b, pin_a, pin_b, page, id] = ["SymbolID1", "SymbolID2", "Pin1", "Pin2", "PageID", "Index"].map(|n| r.int(n).unwrap_or(0));
            let kinds = (r.int("PinType1"), r.int("PinType2"));
            for (from, kind, to) in [(a, kinds.0, b), (b, kinds.1, a)] {
                let terminal = self.p.functions.get(from).is_some_and(|f| f.duty == Duty::Terminal);
                if kind == JUMPER && terminal && self.p.functions.get(to).is_some_and(|f| f.kind == ARROW) {
                    self.jumper_arrows.push((from, to));
                    arrows.insert((from, to));
                }
            }
            if pin_a < 1 || pin_b < 1 {
                // Which point is meant is not in the source.
                self.find("connection without a point", format!("{id}: {} – {}", self.p.functions.get(a).map_or("", |f| &f.tag), self.p.functions.get(b).map_or("", |f| &f.tag)));
                continue;
            }
            let text = |n: &str| r.text(n).trim().to_owned();
            let mut c = Connection {
                id,
                page,
                a: (a, pin_a as usize - 1),
                b: (b, pin_b as usize - 1),
                color: color(&r.text("Colorcode")),
                cross_section: text("Dimension"),
                potential: text("Potential"),
                number: text("WireName"),
                kind: text("WireType"),
                jumper: kinds == (JUMPER, JUMPER),
                jumper_at_arrow: arrows.contains(&(a, b)) || arrows.contains(&(b, a)),
                ..Connection::default()
            };
            if let Some(core) = r.int("CableID").filter(|&c| c != 0) {
                match self.core_of.get(&core) {
                    Some((cable, name, shown)) => {
                        (c.cable, c.core) = (cable.clone(), name.clone());
                        if c.color.is_empty() {
                            c.color = shown.clone();
                        }
                    }
                    None => self.find("connection with an unknown core", id.to_string()),
                }
            }
            if !c.potential.is_empty() {
                self.p.potentials.entry(c.potential.clone()).or_insert_with(|| potential_kind(&c.potential));
            }
            self.p.connections.push(c);
        }
        self.arrow_potentials();
        Ok(())
    }

    /// The project names a net after its arrows and gives it this potential: of the kind the connections at all arrows
    /// of this name have, where it is one.
    fn arrow_potentials(&mut self) {
        let mut names: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for c in self.p.connections.iter().filter(|c| !c.potential.is_empty()) {
            for (id, _) in [c.a, c.b] {
                let name = self.p.functions.get(id).filter(|f| f.kind == ARROW).map_or("", |f| f.wire_name.trim());
                if !name.is_empty() {
                    names.entry(name.to_owned()).or_default().insert(&c.potential);
                }
            }
        }
        let kinds: Vec<(String, &str)> = names.into_iter().filter(|(_, p)| p.len() == 1).map(|(n, p)| (n, potential_kind(p.first().unwrap()))).collect();
        for (name, kind) in kinds {
            self.p.potentials.entry(name).or_insert(kind);
        }
    }

    /// Pairs the arrows that refer to each other: the same name, and each names the page of the other. Several between
    /// the same pages are told apart by the column. Never by their order; others stay alone.
    pub(super) fn references(&mut self) {
        /// The names of the columns are above this line.
        const HEAD: f64 = 15.0;
        struct Arrow {
            id: i64,
            name: String,
            on: (String, String, String),
            column: Option<String>,
            to: Option<((String, String, String), String)>,
        }
        let mut columns: HashMap<i64, Vec<(f64, String)>> = HashMap::new();
        for p in &self.p.pages {
            let mut names: Vec<(f64, String)> = p.frame.iter().filter_map(|s| match s {
                Shape::Text(t) if t.at.1 < HEAD => Some((t.at.0, t.text.trim().to_owned())).filter(|(_, t)| digits(t).is_some()),
                _ => None,
            }).collect();
            names.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if names.len() > 3 {
                columns.insert(p.id, names);
            }
        }
        let pages: HashMap<i64, &Page> = self.p.pages.iter().map(|p| (p.id, p)).collect();
        let arrows: Vec<Arrow> = self.p.functions.iter().filter(|f| f.duty == Duty::Reference && !f.pins.is_empty()).filter_map(|f| {
            let page = pages.get(&f.page)?;
            let column = columns.get(&f.page).and_then(|c| c.iter().reduce(|a, b| if (b.0 - f.at.0).abs() < (a.0 - f.at.0).abs() { b } else { a }));
            Some(Arrow { id: f.id, name: f.wire_name.trim().into(), on: (page.function.clone(), page.location.clone(), page.number.clone()), column: column.map(|c| c.1.clone()), to: target(&f.cross_reference, page) })
        }).collect();
        let mut places: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, a) in arrows.iter().enumerate() {
            places.entry((&a.name, &a.on)).or_default().push(i);
        }
        let candidates: Vec<Vec<usize>> = arrows.iter().enumerate().map(|(i, a)| {
            let Some((to, column)) = a.to.as_ref().filter(|_| !a.name.is_empty()) else { return Vec::new() };
            let mut found: Vec<usize> = places.get(&(&a.name, to)).into_iter().flatten().copied().filter(|&j| j != i && arrows[j].to.as_ref().is_some_and(|t| t.0 == a.on)).collect();
            if found.len() > 1 {
                found.retain(|&j| arrows[j].column.as_ref() == Some(column) && a.column == arrows[j].to.as_ref().map(|t| t.1.clone()));
            }
            found
        }).collect();
        let (mut pairs, mut alone) = (Vec::new(), Vec::new());
        for (i, a) in arrows.iter().enumerate() {
            match candidates[i][..] {
                [j] if candidates[j] == [i] => if i < j { pairs.push((a.id, arrows[j].id)) },
                _ => alone.push(format!("{} ({})", a.name, a.on.2)),
            }
        }
        self.p.references = pairs;
        for place in alone {
            self.find("arrow without a partner", place);
        }
    }

    /// The nets of the source: its connections, the pairs of arrows, and all points of a terminal.
    pub(super) fn nets(&mut self) {
        let mut nets = Union::default();
        for c in &self.p.connections {
            nets.join(c.a, c.b);
        }
        for &(a, b) in &self.p.references {
            nets.join((a, 0), (b, 0));
        }
        for f in self.p.functions.iter() {
            if f.duty == Duty::Terminal {
                (1..f.pins.len()).for_each(|i| nets.join((f.id, 0), (f.id, i)));
            }
            f.bridges.iter().for_each(|&(i, j)| nets.join((f.id, i), (f.id, j)));
        }
        self.p.nets = nets;
    }
}
