//! What a format of wire numbers reads of the project (roadmap F25.6): the place of a connection, its values, its
//! potential and the devices at its ends.

use super::counting::together;
use super::plan::is_plc_point;
use super::{connections_in_order, kind_code, points_in, potential_of, wires_of, Plan, Start};
use crate::frame;
use crate::model::connection::{values_of, Index};
use crate::model::designation_schemes::{GroupBy, NumberGroup};
use crate::model::potentials::PotentialDef;
use crate::model::properties::ObjectClass;
use crate::model::{NumberScheme, Project, WireNumbering};
use crate::netlist::{chained_pins, ends::orient, source_of, Net, Netlist, PinRef};
use crate::properties::{self, Object};
use crate::schema::path::{hop_classes, naming};
use crate::symbols::Func;
use openecraft_base::format_lang::{Resolve, ResolveError, Step, Value};
use openecraft_base::tag_format::wire::{WireFormat, NAMES};
use openecraft_i18n::tr_fmt;
use openecraft_model::block_format::Reader;
use std::borrow::Cow;
use std::collections::HashMap;

/// What a format reads of a connection, behind `connection.`.
const CONNECTION: [&str; 9] = ["color", "cross_section", "wire_type", "part", "class", "layer", "cable", "core", "group"];
/// What it reads of the definition of the potential, behind `potential.`.
const POTENTIAL: [&str; 9] = ["name", "kind", "voltage", "frequency", "color", "cross_section", "wire_type", "part", "description"];
/// What it reads of a connection point at an end besides the properties of its function.
const END: [&str; 5] = ["tag", "pin", "page", "column", "row"];

/// Why the formats and the options of the counters cannot number the connections of `prj`.
pub fn check(prj: &Project, numbering: &WireNumbering) -> Result<(), String> {
    numbering.check_counters()?;
    let rest = numbering.rest();
    for group in numbering.groups.iter().chain([&rest]).filter(|g| g.scheme == NumberScheme::Expression) {
        for path in WireFormat::parse(&group.format)?.paths() {
            if !known(prj, path)? {
                return Err(tr_fmt!("Unknown field {} in the format", path.join(".")));
            }
        }
    }
    Ok(())
}

fn known(prj: &Project, path: &[String]) -> Result<bool, String> {
    let property = |classes: &[ObjectClass], names: &[String]| -> Result<bool, String> { Ok(naming(prj, classes, names)?.is_some()) };
    let [root, names @ ..] = path else { return Ok(false) };
    match (root.as_str(), names) {
        (_, []) => Ok(true),
        ("connection", [value]) => Ok(CONNECTION.contains(&value.as_str())),
        ("potential", [value]) => Ok(POTENTIAL.contains(&value.as_str())),
        ("connection" | "potential", _) => Ok(false),
        ("page", names) => property(&[ObjectClass::Page], names),
        (_, [value]) if END.contains(&value.as_str()) => Ok(true),
        (_, [page, names @ ..]) if page == "page" => property(&[ObjectClass::Page], names),
        (_, names) => property(&hop_classes("function").unwrap_or_default(), names),
    }
}

/// Of each unit whether its number is the text of a format without a counter, which all with the same text share. One whose
/// expression gives no text is counted instead.
pub fn same_text(prj: &Project, bridged: &Netlist, units: &[Cow<Net>], plan: &Plan) -> Vec<bool> {
    let same: Vec<bool> = plan.groups().iter().map(NumberGroup::same_text).collect();
    let formats: Vec<Option<WireFormat>> = plan.groups().iter().zip(&same).map(|(g, same)| WireFormat::parse(&g.format).ok().filter(|_| *same && g.scheme == NumberScheme::Expression)).collect();
    let mut texts: HashMap<usize, bool> = HashMap::new();
    if formats.iter().any(Option::is_some) {
        let mut reading = Reading::new(prj, bridged);
        for st in connections_in_order(prj, units).iter().filter(|st| plan.kept(st.net) && !units[st.net].fluid) {
            let Some(format) = &formats[plan.group_index(st.net)] else { continue };
            // The first of those that carry one number gives it.
            texts.entry(together(plan, st.net)).or_insert_with(|| !format.fill(&mut reading.place(&units[st.net], st, plan.group(st.net))).head.is_empty());
        }
    }
    (0..units.len()).map(|u| same[plan.group_index(u)] && texts.get(&together(plan, u)).copied().unwrap_or(true)).collect()
}

/// The values of [`NAMES`] for the connection that starts at `st`.
pub(super) fn basics(prj: &Project, bridged: &Netlist, net: &Net, st: &Start) -> [String; NAMES.len()] {
    let pot = potential_of(prj, net, bridged).filter(|p| p.named);
    let def = pot.and_then(|p| prj.potentials.iter().find(|d| d.name == p.name));
    let w = wires_of(prj, net);
    let color = w.iter().map(|w| w.color.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.color.as_str())).unwrap_or("");
    let cs = w.iter().map(|w| w.cross_section.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.cross_section.as_str())).unwrap_or("");
    [
        prj.pages[st.page].name.clone(),
        st.shown_col.to_string(),
        st.row.clone(),
        pot.map(|p| p.name.clone()).unwrap_or_default(),
        def.map(|d| kind_code(d.kind)).unwrap_or("").to_string(),
        color.to_string(),
        cs.replace(' ', ""),
    ]
}

/// The source of a connection and its target, the last connection point of a longer one; none where it has none.
pub(super) fn ends(prj: &Project, net: &Net) -> [Option<PinRef>; 2] {
    let pins = chained_pins(prj, net);
    match pins[..] {
        [] => [None, None],
        [one] => [Some(one), None],
        [a, b] => {
            let pair = if (a.page, a.sym, a.pin) <= (b.page, b.sym, b.pin) { [a, b] } else { [b, a] };
            let source = source_of(prj, net, pair);
            [Some(source), Some(if source == a { b } else { a })]
        }
        [a, .., b] => orient(prj, [a, b], false).map(Some),
    }
}

/// The project as the formats of one run read it.
pub(super) struct Reading<'a> {
    prj: &'a Project,
    bridged: &'a Netlist,
    index: Index<'a>,
    offsets: Vec<usize>,
    /// The properties of pages read before, by page and names: a page is looked up once, not for each connection on it.
    pages: HashMap<(usize, String), Result<Value, ResolveError>>,
    /// The devices and functions are found without a search through the pages.
    _kept: properties::KeptDeviceSymbols<'a>,
}

impl<'a> Reading<'a> {
    pub fn new(prj: &'a Project, bridged: &'a Netlist) -> Reading<'a> {
        Reading { prj, bridged, index: Index::all(prj), offsets: frame::column_offsets(prj), pages: HashMap::new(), _kept: properties::keep_device_symbols(prj) }
    }

    /// The connection `net` of `group` that starts at `st`, for a format.
    pub fn place<'r>(&'r mut self, net: &'r Net, st: &'r Start, group: &'r NumberGroup) -> Place<'r, 'a> {
        Place { reading: self, net, st, group, basics: None, ends: None }
    }

    fn page(&mut self, page: usize, steps: &[Step]) -> Result<Value, ResolveError> {
        let prj = self.prj;
        let names: Vec<String> = steps.iter().map(|s| format!("{}{}", s.name, s.index.as_ref().map(|i| format!("[{}]", i.text())).unwrap_or_default())).collect();
        let read = || Reader::new(prj, &Object::Page(prj.pages[page].id), &[]).path(steps);
        self.pages.entry((page, names.join("."))).or_insert_with(read).clone()
    }
}

pub(super) struct Place<'r, 'a> {
    reading: &'r mut Reading<'a>,
    net: &'r Net,
    st: &'r Start,
    group: &'r NumberGroup,
    basics: Option<[String; NAMES.len()]>,
    ends: Option<[Option<PinRef>; 2]>,
}

impl Place<'_, '_> {
    fn basic(&mut self, name: &str) -> Option<String> {
        let at = NAMES.iter().position(|n| *n == name)?;
        let (prj, bridged) = (self.reading.prj, self.reading.bridged);
        Some(self.basics.get_or_insert_with(|| basics(prj, bridged, self.net, self.st))[at].clone())
    }

    fn end(&mut self, name: &str) -> Option<PinRef> {
        let prj = self.reading.prj;
        let [source, target] = *self.ends.get_or_insert_with(|| ends(prj, self.net));
        if name == "target" {
            return target;
        }
        if name == "source" {
            return source;
        }
        let symbol = |p: &PinRef| &prj.pages[p.page].symbols[p.sym];
        let pins = chained_pins(prj, self.net);
        let own = match self.group.by {
            GroupBy::Plc => pins.into_iter().find(|p| is_plc_point(prj, symbol(p))),
            GroupBy::Device => {
                let tag = self.group.device.as_ref().and_then(|d| d.tag(prj));
                pins.into_iter().find(|p| Some(symbol(p).tag.as_str()) == tag)
            }
            GroupBy::General | GroupBy::Property => None,
        };
        own.or(source)
    }

    fn connection(&mut self, name: &str) -> Option<String> {
        let v = values_of(&points_in(self.reading.prj, &self.reading.index, self.net));
        let value = match name {
            "color" => v.color,
            "cross_section" => return Some(v.cross_section.text.replace(' ', "")).filter(|t| !t.is_empty()).or_else(|| self.basic(name)),
            "wire_type" => v.wire_type,
            "part" => v.part,
            "class" => v.class,
            "layer" => v.layer,
            "cable" => v.cable,
            "core" => v.core,
            "group" => v.group,
            _ => return None,
        };
        Some(value.text).filter(|t| !t.is_empty()).or_else(|| self.basic(name)).or(Some(String::new()))
    }

    fn potential(&mut self, name: &str) -> Option<String> {
        let potential = self.basic("potential")?;
        let def = self.reading.prj.potentials.iter().find(|d| d.name == potential);
        let text = |f: fn(&PotentialDef) -> &String| def.map(|d| f(d).clone()).unwrap_or_default();
        Some(match name {
            "name" => potential,
            "kind" => return self.basic("kind"),
            "voltage" => text(|d| &d.voltage),
            "frequency" => def.filter(|d| d.frequency != 0.0).map(|d| d.frequency.to_string()).unwrap_or_default(),
            "color" => text(|d| &d.color),
            "cross_section" => text(|d| &d.cross_section).replace(' ', ""),
            "wire_type" => text(|d| &d.wire_type),
            "part" => text(|d| &d.part),
            "description" => text(|d| &d.description),
            _ => return None,
        })
    }

    /// What `steps` name at the connection point `pin`.
    fn at_end(&mut self, pin: PinRef, steps: &[Step]) -> Result<Value, ResolveError> {
        let prj = self.reading.prj;
        let s = &prj.pages[pin.page].symbols[pin.sym];
        let text = |t: String| Ok(Value::Text(t));
        match steps {
            [Step { name, index: None, .. }] if END.contains(&name.as_str()) => {
                let at = pin.world(prj).unwrap_or(s.pos);
                match name.as_str() {
                    "tag" => text(s.tag.clone()),
                    "pin" => text(pin_text(prj, pin)),
                    "page" => text(prj.pages[pin.page].name.clone()),
                    "column" => text((frame::page_frame(prj, pin.page).column_index(at) + 1 + self.reading.offsets[pin.page]).to_string()),
                    _ => text(frame::page_frame(prj, pin.page).row_of(at)),
                }
            }
            [first, rest @ ..] if first.name == "page" && first.index.is_none() => self.reading.page(pin.page, rest),
            _ => Reader::new(prj, &Object::Function(s.id), &[]).path(steps),
        }
    }
}

/// The designation of a connection point without its device: of a terminal, a plug pin or a PLC address that one.
fn pin_text(prj: &Project, pin: PinRef) -> String {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    let own = prj.symbol(&s.sym).is_some_and(|d| match d.func {
        Func::Terminal | Func::Plug(_) => true,
        Func::Plc => d.plc_channel.is_none() && d.plc_channels.is_empty(),
        _ => false,
    });
    s.pins.get(pin.pin).filter(|p| !own && !p.is_empty()).unwrap_or(&s.label).clone()
}

impl Resolve for Place<'_, '_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        let text = |t: Option<String>| t.map(Value::Text).ok_or(ResolveError::Unknown);
        match steps {
            [Step { name, index: None, .. }] => text(self.basic(name)),
            [root, rest @ ..] => match (root.name.as_str(), rest) {
                ("page", _) => self.reading.page(self.st.page, rest),
                ("connection", [Step { name, index: None, .. }]) => text(self.connection(name)),
                ("potential", [Step { name, index: None, .. }]) => text(self.potential(name)),
                ("source" | "target" | "object", _) => match self.end(&root.name) {
                    Some(pin) => self.at_end(pin, rest),
                    None => Ok(Value::Empty),
                },
                _ => Err(ResolveError::Unknown),
            },
            [] => Err(ResolveError::Unknown),
        }
    }

    fn replacement(&mut self, table: &str, key: &str) -> Result<Option<String>, ResolveError> {
        Reader::new(self.reading.prj, &Object::Project, &[]).replacement(table, key)
    }
}
