//! Blocks of a DXF drawing as symbols: each block that the drawing inserts becomes a
//! user symbol, each INSERT a placed symbol, and its attributes (ATTRIB) the device tag
//! and properties of that symbol, as a mapping says.

use super::pins::{Pins, Shown};
use super::*;
use crate::symbols::{FieldKind, Func, Prim};
use crate::model::symlib::{UserPin, UserSymbol};
use openecraft_i18n::tr_fmt;

/// What an attribute of a block reference sets.
#[derive(Clone, Debug, PartialEq)]
pub enum AttTarget {
    Tag,
    FunctionText,
    Label,
    /// Article number of the device.
    Part,
    Manufacturer,
    PartDescription,
    /// A property of the device, e.g. `device.technical`.
    Device(String),
}

/// Attribute names (upper case) and what they set. Attributes without an entry stay
/// texts on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct AttMap(pub Vec<(String, AttTarget)>);

impl Default for AttMap {
    fn default() -> Self {
        let rows: [(&[&str], AttTarget); 5] = [
            (&["TAG", "NAME", "DEVICE", "DESIGNATION", "BMK", "DT", "DT_NAME", "DEVICE_TAG", "KENNZEICHEN"], AttTarget::Tag),
            (&["DESC", "DESCRIPTION", "FUNCTION", "FUNCTION_TEXT", "FUNKTIONSTEXT"], AttTarget::FunctionText),
            (&["LABEL", "TERMINAL", "PIN"], AttTarget::Label),
            (&["PART", "PARTNO", "PART_NUMBER", "ARTICLE", "ORDER_NO"], AttTarget::Part),
            (&["RATING", "VALUE", "TECHNICAL", "DATA"], AttTarget::Device("device.technical".into())),
        ];
        AttMap(rows.into_iter().flat_map(|(names, t)| names.iter().map(move |n| (n.to_string(), t.clone()))).collect())
    }
}

impl AttMap {
    /// `NAME=tag,DESC=function_text,PN=part,RATING=device.technical`; `label` is the
    /// fourth target, any other `device.…` key a device property.
    pub fn parse(text: &str) -> Result<AttMap, String> {
        let mut rows = Vec::new();
        for item in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (name, target) = item.split_once('=').ok_or_else(|| tr_fmt!("Attribute mapping needs NAME=target, got {}", item))?;
            let target = match target.trim() {
                "tag" => AttTarget::Tag,
                "function_text" => AttTarget::FunctionText,
                "label" => AttTarget::Label,
                "part" => AttTarget::Part,
                key if key.starts_with("device.") => AttTarget::Device(key.to_string()),
                other => return Err(tr_fmt!("Unknown attribute target: {} (tag, function_text, label, part or device.<property>)", other)),
            };
            rows.push((name.trim().to_ascii_uppercase(), target));
        }
        Ok(AttMap(rows))
    }

    fn target(&self, name: &str) -> Option<AttTarget> {
        let upper = name.to_ascii_uppercase();
        self.0.iter().find(|(n, _)| *n == upper).map(|x| x.1.clone()).or_else(|| eplan(name))
    }
}

/// The attributes of a drawing EPLAN wrote have the numbers of its properties as names: `17_` and the property of a
/// function, `17_20193.<n>_` and that of its `n`-th part.
fn eplan(name: &str) -> Option<AttTarget> {
    let property = name.strip_prefix("17_")?;
    if let Some(part) = property.strip_prefix("20193.") {
        // One part of a device: with two their manufacturers would be mixed up.
        return match part.strip_prefix("1_")? {
            "22002" => Some(AttTarget::Part),
            "22222" => Some(AttTarget::Manufacturer),
            "22004" => Some(AttTarget::PartDescription),
            _ => None,
        };
    }
    match property {
        "20010" => Some(AttTarget::Tag),
        "20011" => Some(AttTarget::FunctionText),
        "20030" => Some(AttTarget::Label),
        _ => None,
    }
}

/// A block reference that becomes a placed symbol.
pub(super) struct Insert {
    pub ent: Entity,
    pub name: String,
    pub at: P,
    pub rot: u8,
    pub attrs: Vec<(AttTarget, String)>,
    /// The attributes the mapping does not name.
    pub free: Vec<Entity>,
    /// Designations of the connection points of the block.
    pub pins: Vec<String>,
}

/// Takes the references of blocks out of the entities. Scaled or mirrored references,
/// those not turned by quarter turns and anonymous blocks stay graphics.
pub(super) fn split(d: &Drawing, map: &AttMap) -> (Vec<Entity>, Vec<Insert>) {
    let (mut rest, mut inserts) = (Vec::new(), Vec::new());
    let mut k = 0;
    while k < d.entities.len() {
        let e = &d.entities[k];
        k += 1;
        let name = get(e, 2).unwrap_or_default();
        let turns = num(e, 50, 0.0) / 90.0;
        let fits = e[0].1 == "INSERT"
            && d.blocks.contains_key(name)
            && !crate::dxf::is_logic_block(name)
            && !name.starts_with('*')
            && num(e, 41, 1.0) == 1.0
            && num(e, 42, 1.0) == 1.0
            && (turns - turns.round()).abs() < 1e-3;
        if !fits {
            rest.push(e.clone());
            continue;
        }
        let (mut attrs, mut free) = (Vec::new(), Vec::new());
        while k < d.entities.len() && matches!(d.entities[k][0].1.as_str(), "ATTRIB" | "SEQEND") {
            let a = &d.entities[k];
            k += 1;
            match map.target(get(a, 2).unwrap_or_default()) {
                Some(t) if a[0].1 == "ATTRIB" => attrs.push((t, clean_text(get(a, 1).unwrap_or_default()))),
                None if a[0].1 == "ATTRIB" => free.push(a.clone()),
                _ => {}
            }
        }
        // DXF turns counter-clockwise (y up), the symbol quarter turns clockwise on a page.
        let rot = (4 - turns.round() as i32).rem_euclid(4) as u8;
        inserts.push(Insert { ent: e.clone(), name: name.to_string(), at: point(e, 10), rot, attrs, free, pins: Vec::new() });
    }
    (rest, inserts)
}

/// The blocks that are no devices. Where a drawing names its devices, those are the blocks without a tag at any reference:
/// frames, cross references, the ends of a potential.
pub(super) fn marks(inserts: &[Insert]) -> BTreeSet<String> {
    let has_tag = |i: &&Insert| i.attrs.iter().any(|(t, v)| *t == AttTarget::Tag && !v.trim().is_empty());
    let tagged: BTreeSet<&str> = inserts.iter().filter(has_tag).map(|i| i.name.as_str()).collect();
    inserts.iter().filter(|i| !tagged.is_empty() && !tagged.contains(i.name.as_str())).map(|i| i.name.clone()).collect()
}

/// The geometry of a block around its base point, in mm.
pub(super) fn geometry(d: &Drawing, name: &str) -> Vec<(String, Geo)> {
    let mut geo = Vec::new();
    let (ents, tf) = around_base(d, name);
    entities(d, ents, tf, 0, "0", &mut geo, &mut BTreeSet::new());
    geo
}

/// [`geometry`] with a closed polyline as one element.
pub(super) fn whole(d: &Drawing, name: &str) -> Vec<Geo> {
    let mut geo = Vec::new();
    let (ents, tf) = around_base(d, name);
    entities_looked(d, ents, tf, 0, "0", &mut geo, &mut BTreeSet::new());
    geo.into_iter().map(|g| g.1.plain()).collect()
}

fn around_base<'a>(d: &'a Drawing, name: &str) -> (&'a [Entity], Tf) {
    let (base, ents) = &d.blocks[name];
    let tf = Tf { at: p(-base.x, -base.y), ..Tf::ID }.then(&Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0)));
    (ents, tf)
}

/// The geometry of an attribute of a reference as if it were part of its block.
pub(super) fn attribute(d: &Drawing, ins: &Insert, a: &Entity) -> Vec<(String, Geo)> {
    let back = Tf { at: p(-ins.at.x, -ins.at.y), ..Tf::ID }.then(&Tf::new(d.unit, d.unit, f32::from(ins.rot) * 90.0, p(0.0, 0.0)));
    let mut geo = Vec::new();
    entities(d, std::slice::from_ref(a), back, 0, "0", &mut geo, &mut BTreeSet::new());
    geo
}

/// The symbol of a block: its geometry, `scale` as on the page; the height of a text (that of its capitals) is its size.
/// The texts at its connection points show the designations.
fn definition(d: &Drawing, name: &str, scale: f32, pins: Option<&Pins>) -> UserSymbol {
    let local = |q: P| p(q.x * scale, -q.y * scale);
    let mut prims: Vec<Prim> = geometry(d, name).into_iter().map(|(_, g)| symbol_prim(g, local, scale)).collect();
    let field = |i: usize, text: Prim| match text {
        Prim::Text { pos, size, anchor, angle, .. } => Prim::Field { kind: FieldKind::Pin(i), pos, size, anchor, angle },
        other => other,
    };
    for (i, shown) in pins.iter().flat_map(|p| p.shown.iter().enumerate()) {
        match shown {
            Shown::Text(k) => prims[*k] = field(i, prims[*k].clone()),
            Shown::Attribute(g) => prims.push(field(i, symbol_prim(g.clone(), local, scale))),
        }
    }
    let pins = pins.iter().flat_map(|p| p.at.iter().zip(&p.names)).map(|(&q, name)| UserPin { pos: local(q), label: name.clone(), ..Default::default() }).collect();
    UserSymbol {
        key: crate::symlib::dxf_keys::block_key(name),
        name: name.to_string(),
        library: "DXF".into(),
        func: Func::Main { mirror: false },
        show_tag: true,
        prims,
        pins,
        ..Default::default()
    }
}

/// Places the references as symbols with their attributes; returns how many.
pub(super) fn place(prj: &mut Project, at: usize, d: &Drawing, inserts: &[Insert], pins: &HashMap<String, Pins>, scale: f32, to_page: impl Fn(P) -> P) -> usize {
    let mut keys: HashMap<&str, String> = HashMap::new();
    let marks = marks(inserts);
    for ins in inserts {
        let key = match keys.get(ins.name.as_str()) {
            Some(k) => k.clone(),
            None => {
                let mut symbol = definition(d, &ins.name, scale, pins.get(&ins.name));
                if marks.contains(&ins.name) {
                    (symbol.func, symbol.show_tag) = (Func::Graphic, false);
                }
                let k = crate::ops::merge_symbol_definitions(prj, &[symbol]).remove(0);
                keys.insert(&ins.name, k.clone());
                k
            }
        };
        let mut s = SymbolInst { id: prj.new_id(), sym: key, pos: to_page(ins.at * d.unit), rot: ins.rot, ..Default::default() };
        if pins.get(&ins.name).is_some_and(|p| p.names != ins.pins) {
            s.pins.clone_from(&ins.pins);
        }
        let mut device: Vec<(String, String)> = Vec::new();
        let (mut part, mut manufacturer, mut description) = (None, String::new(), String::new());
        for (target, value) in ins.attrs.iter().filter(|(_, v)| !v.is_empty()) {
            match target {
                AttTarget::Tag => s.set_tag(value.clone()),
                AttTarget::FunctionText => s.function_text = value.clone(),
                AttTarget::Label => s.label = value.clone(),
                AttTarget::Part => part = Some(value.clone()),
                AttTarget::Manufacturer => manufacturer.clone_from(value),
                AttTarget::PartDescription => description.clone_from(value),
                AttTarget::Device(k) => device.push((k.clone(), value.clone())),
            }
        }
        if !s.tag.is_empty() {
            let dev = prj.devices.entry(s.tag.clone()).or_default();
            for (k, v) in device {
                dev.values.entry(k).or_insert(v);
            }
            if let Some(number) = part {
                if !manufacturer.is_empty() && !prj.parts.iter().any(|p| p.number == number) {
                    prj.parts.push(openecraft_core::parts::Part { number: number.clone(), order_number: number.clone(), manufacturer, description, ..Default::default() });
                }
                if !dev.parts.iter().any(|r| r.number == number) {
                    dev.parts.push(PartRef { number, ..Default::default() });
                }
            }
        }
        prj.pages[at].symbols.push(s);
    }
    inserts.len()
}