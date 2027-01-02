//! Components as devices and terminals.

use super::wires::Nets;
use super::{foot, r2, Scale, Writer, LINE};
use crate::analysis::geometry::Area;
use crate::analysis::{is_strip, Component, Content, Origin};
use crate::file::{File, Kind, Point};
use openecraft_core::symbols::ContactKind;
use openecraft_import::model::{Definition, Device, Function, Graphic, LossKind, Page, Pin, Placement, Values};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The strip of a terminal by its sheet and component, and whether the drawing names it.
pub(super) type Strips = HashMap<(usize, usize), (String, bool)>;

/// The symbol is a ground: all of one name are one potential.
fn is_ground(c: &Component) -> bool {
    let symbol = c.symbol.to_lowercase();
    c.designation.is_empty() && ["masse", "erde", "gnd", "ground"].iter().any(|g| symbol.strip_prefix(g).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')))
}

fn is_coil(c: &Component) -> bool {
    let symbol = c.symbol.to_lowercase();
    ["relais", "spule", "schütz", "schutz", "coil", "relay"].iter().any(|s| symbol.contains(s))
}

fn contact(c: &Component) -> Function {
    let symbol = c.symbol.to_lowercase();
    let word = |w: &str| symbol.split(|c: char| !c.is_alphanumeric() && c != '_').any(|s| s == w);
    Function::Contact(if symbol.contains("öffner") || symbol.contains("oeffner") || word("nc") {
        ContactKind::Nc
    } else if symbol.contains("wechsler") {
        ContactKind::Changeover
    } else {
        ContactKind::No
    })
}

/// The parent of a component on its sheet, by its number.
fn parent<'c, 'a>(content: &'c Content<'a>, c: &Component) -> Option<&'c Component<'a>> {
    content.components.iter().rev().find(|p| c.parent != 0 && c.parent != c.id && p.id == c.parent)
}

/// A child has the designation of its parent.
fn tag(content: &Content, c: &Component) -> String {
    parent(content, c).map(|p| &p.designation).filter(|d| !d.is_empty()).unwrap_or(&c.designation).clone()
}

/// Names a component in a report.
fn title<'c>(c: &'c Component) -> &'c str {
    if c.designation.is_empty() { &c.symbol } else { &c.designation }
}

impl Writer {
    /// Terminals side by side are a strip. Its name is the nearest text `X…` on the left or above.
    pub(super) fn strips(&mut self, file: &File, contents: &BTreeMap<usize, Content>) -> Strips {
        let mut strips = Strips::new();
        let mut unnamed = 0;
        for (&sheet, content) in contents {
            let mut terminals: Vec<(usize, &Component)> = content.components.iter().enumerate().filter(|c| c.1.is_terminal()).collect();
            terminals.sort_by(|(_, a), (_, b)| (a.middle().1 / 50.0).round_ties_even().total_cmp(&(b.middle().1 / 50.0).round_ties_even()).then(a.area.a.0.total_cmp(&b.area.a.0)));
            let mut rows: Vec<Vec<(usize, &Component)>> = Vec::new();
            for t in terminals.iter().copied() {
                match rows.last_mut() {
                    Some(row) if (t.1.middle().1 - row[row.len() - 1].1.middle().1).abs() <= 40.0 && t.1.area.a.0 - row[row.len() - 1].1.area.b.0 <= 25.0 => row.push(t),
                    _ => rows.push(vec![t]),
                }
            }
            let objects = &file.sheets[sheet].objects;
            let free = content.texts.iter().map(|&t| (objects[t].text.trim(), Area::of(&objects[t].points).middle()));
            let beside = terminals.iter().flat_map(|t| t.1.description.iter().map(|d| (d.as_str(), t.1.middle())));
            let names: Vec<(&str, Point)> = free.chain(beside).filter(|n| is_strip(n.0)).collect();
            for row in rows {
                let corner = (row[0].1.area.a.0, row.iter().map(|t| t.1.area.a.1).fold(f64::INFINITY, f64::min));
                let right = row[row.len() - 1].1.area.b.0;
                let near = names.iter().map(|n| ((n.1 .0 - corner.0).abs() + (n.1 .1 - corner.1).abs(), n)).filter(|(d, n)| n.1 .0 <= right + 20.0 && *d < 400.0);
                let name = match near.min_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some((_, n)) => (format!("-{}", n.0.trim_start_matches('-')), true),
                    None => {
                        // No strip of the drawing has a question mark in its name.
                        unnamed += 1;
                        let name = format!("-X?{unnamed}");
                        self.find(LossKind::Different, "terminals without the name of a strip, named by the importer", format!("{}: {name}", sheet + 1));
                        (name, false)
                    }
                };
                let numbers = self.numbers.entry(name.0.clone()).or_default();
                numbers.extend(row.iter().map(|t| t.1.designation.clone()).filter(|d| !d.is_empty()));
                strips.extend(row.iter().map(|t| ((sheet, t.0), name.clone())));
            }
        }
        strips
    }

    pub(super) fn count_devices(&mut self, contents: &BTreeMap<usize, Content>) {
        for content in contents.values() {
            for c in content.components.iter().filter(|c| !c.pins.is_empty() && !c.is_terminal() && !is_ground(c)) {
                *self.shared.entry(tag(content, c)).or_default() += 1;
            }
        }
        self.shared.remove("");
    }

    pub(super) fn devices(&mut self, page: &mut Page, content: &mut Content, sheet: usize, scale: Scale, strips: &Strips, nets: &mut Nets) {
        let functions = functions(content);
        let tags: Vec<String> = content.components.iter().map(|c| tag(content, c)).collect();
        for (i, c) in content.components.iter_mut().enumerate().filter(|c| c.1.is_device()) {
            let (function, tag) = (functions[i], &tags[i]);
            let place = |c: &Component| format!("{}: {}", sheet + 1, title(c));
            // By their place, a coil and its contact would both have a point `1`: one point of the device to the program.
            if function != Function::Terminal && self.shared.get(tag).is_some_and(|&n| n > 1) && c.pins.iter().any(|p| p.by_place) {
                c.pins.iter_mut().filter(|p| p.by_place).for_each(|p| p.name.clear());
                self.find(LossKind::Ambiguous, "connection points without a name at one of several symbols of a device, left empty", place(c));
            }
            let mut bridges = Vec::new();
            if function == Function::Terminal {
                // Each level is a potential of its own.
                for (k, pin) in c.pins.iter().enumerate() {
                    if let Some(first) = c.pins.iter().position(|p| p.level == pin.level).filter(|&f| f != k) {
                        bridges.push((first, k));
                        nets.join((sheet, c.pins[first].net), (sheet, pin.net));
                    }
                }
                bridges.sort_unstable();
            }
            if function == Function::Potential {
                c.pins.iter().for_each(|p| nets.name((sheet, p.net), &format!("\0{}", c.symbol)));
            }
            let at = scale.at(c.middle());
            let relative = |p: Point| (r2(scale.at(p).0 - at.0), r2(scale.at(p).1 - at.1));
            let graphics = self.graphics(c, scale, relative, || format!("{}: {}", sheet + 1, title(c)));
            let key = self.definition(Definition {
                name: [&c.symbol, &c.designation].into_iter().find(|n| !n.is_empty()).map_or("Component".into(), |n| n.clone()),
                function,
                graphics,
                pins: c.pins.iter().map(|p| Pin { name: p.name.clone(), at: relative(p.at), port: None }).collect(),
                bridges,
                source: Values::from([("splan".into(), json!({ "symbol": c.symbol }))]),
                ..Default::default()
            });
            let mut placement = Placement { id: format!("{}:{i}", sheet + 1), definition: key, at, ..Default::default() };
            match function {
                Function::Potential => {
                    placement.label = c.symbol.clone();
                    self.find(LossKind::Note, "ground symbols, one potential for each name", place(c));
                }
                Function::Graphic => {}
                Function::Terminal => self.terminal(&mut placement, c, &strips[&(sheet, i)], sheet),
                _ => {
                    placement.tag = tag.clone();
                    placement.function_text = c.value.clone();
                    if tag.is_empty() {
                        self.find(LossKind::Ambiguous, "device without a designation", place(c));
                    } else if matches!(function, Function::Main | Function::Coil) {
                        let description = [&c.value].into_iter().chain(&c.description).filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ");
                        if !description.is_empty() && !self.out.devices.contains_key(tag) {
                            self.out.devices.insert(tag.clone(), Device { description, ..Default::default() });
                        }
                    }
                }
            }
            if !c.extra.is_empty() {
                placement.source.insert("splan.extra".into(), c.extra.join(" | ").into());
            }
            page.placements.push(placement);
        }
    }

    fn terminal(&mut self, placement: &mut Placement, c: &Component, strip: &(String, bool), sheet: usize) {
        let (name, named) = strip;
        placement.tag = name.clone();
        placement.label = c.designation.clone();
        let mut added = if *named { Vec::new() } else { vec!["tag"] };
        if c.designation.is_empty() {
            // The next number free on all sheets: two terminals of one number would join their nets.
            let numbers = self.numbers.entry(name.clone()).or_default();
            placement.label = (1..).map(|n: usize| n.to_string()).find(|n| !numbers.contains(n)).unwrap_or_default();
            numbers.insert(placement.label.clone());
            added.push("terminal");
            self.find(LossKind::Different, "terminal without a number, numbered by the importer", format!("{}: {name}:{}", sheet + 1, placement.label));
        }
        if !added.is_empty() {
            placement.source.insert("import.added".into(), added.join(",").into());
        }
        let terminals = &mut self.out.strips.entry(name.clone()).or_default().terminals;
        if !terminals.contains(&placement.label) {
            terminals.push(placement.label.clone());
        }
    }

    fn graphics(&mut self, c: &Component, scale: Scale, at: impl Fn(Point) -> Point, place: impl Fn() -> String) -> Vec<Graphic> {
        let path = |points: &[Point], closed, filled| Graphic::Path { points: points.iter().map(|&p| at(p)).collect(), closed, filled, dashed: false, width: LINE, color: None };
        // The page shows the image itself.
        if c.origin == Origin::Image {
            return vec![path(&c.object.points, true, false)];
        }
        let mut graphics = Vec::new();
        for k in c.object.walk() {
            match k.kind {
                Kind::Line | Kind::Bezier if k.points.len() >= 2 => graphics.push(path(&k.points, false, false)),
                Kind::Polygon | Kind::Rectangle | Kind::Ellipse if k.points.len() >= 2 => {
                    // An arrow or a diode; a large area would hide what is on it.
                    let filled = k.kind == Kind::Polygon && k.fill[..3] != [255; 3] && k.points.len() <= 8;
                    graphics.push(path(&k.points, true, filled));
                }
                Kind::Dot => graphics.push(Graphic::Circle { center: at(k.points[0]), radius: 0.5, filled: true, color: None }),
                Kind::Text | Kind::TextBlock | Kind::Contact if !k.text.trim().is_empty() => {
                    graphics.push(Graphic::Text { at: at(foot(k)), text: k.text.trim().into(), size: scale.text(k), angle: k.angle, anchor: None, color: None });
                }
                Kind::Image => {
                    if let Some(data) = self.png(&k.bitmap, &place) {
                        self.images += 1;
                        let corners = [0, 1, 2, 3].map(|i| at(k.points[i]));
                        graphics.push(Graphic::Image { name: format!("splan_{}.png", self.images), data, corners });
                    }
                }
                _ => {}
            }
        }
        graphics
    }
}

/// What each component is. Several with one designation are one device: its main function is the coil, else the first.
fn functions(content: &Content) -> Vec<Function> {
    let parents: HashSet<u32> = content.components.iter().filter_map(|c| parent(content, c)).map(|p| p.id).collect();
    let mut main: HashMap<&str, (usize, usize)> = HashMap::new();
    for (i, c) in content.components.iter().enumerate() {
        if !c.designation.is_empty() && !c.pins.is_empty() && parent(content, c).is_none() && !parents.contains(&c.id) && !c.is_terminal() && c.origin != Origin::Image {
            let entry = main.entry(&c.designation).or_insert((i, 0));
            entry.1 += 1;
            if is_coil(c) && !is_coil(&content.components[entry.0]) {
                entry.0 = i;
            }
        }
    }
    let function = |(i, c): (usize, &Component)| {
        if is_ground(c) && !c.pins.is_empty() {
            Function::Potential
        } else if c.pins.is_empty() && c.designation.is_empty() {
            Function::Graphic
        } else if c.is_terminal() {
            Function::Terminal
        } else if parent(content, c).is_some() {
            contact(c)
        } else if c.id != 0 && parents.contains(&c.id) {
            Function::Coil
        } else {
            match main.get(c.designation.as_str()) {
                Some(&(first, n)) if n > 1 && first == i => Function::Coil,
                Some(&(_, n)) if n > 1 => contact(c),
                _ => Function::Main,
            }
        }
    };
    content.components.iter().enumerate().map(function).collect()
}
