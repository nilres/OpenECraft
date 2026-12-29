//! What was changed by hand on the page of a configuration since it was generated (roadmap 2.24, decision 11): its box
//! holds fingerprints of what was generated, of the drawing as a whole and of the data of each device and cable. Left
//! out are ids, device and cable tags, wire numbers, the numbers of terminals and plug pins, the addresses of PLC
//! points and whatever else numbering writes, so that numbering is no change by hand.

use super::change::numbered;
use super::{hash, MacroBox};
use crate::model::properties::ValueMap;
use crate::model::connection::ConnectionKey;
use crate::model::{Cable, Page, Project, SymbolInst};
use crate::structure::tag_fields::{self, Kind};
use crate::{ops, placements, properties};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The data of a device or a cable that the items of a generated page name.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub tag: String,
    pub cable: bool,
    /// The hidden id of the device, or that of the cable; it stays when the tag changes.
    pub id: u64,
    print: u64,
    /// Whether it was changed since the page was generated.
    pub by_hand: bool,
}

/// Notes in the box of the generated page `page_i` what it has now as generated. The devices and cables `by_hand`
/// (their ids, [`Row::id`]) go on being changed by hand.
pub fn note_generated(prj: &mut Project, page_i: usize, by_hand: &BTreeSet<u64>) {
    let Some(b) = prj.pages[page_i].generated_box().cloned() else { return };
    let page = &prj.pages[page_i];
    let drawn = fingerprint(prj, page, &b);
    let rows = rows(prj, page).into_iter().map(|r| if by_hand.contains(&r.id) { 0 } else { r.print }).collect();
    if let Some(x) = prj.pages[page_i].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        (x.drawn, x.rows) = (drawn, rows);
    }
}

/// Whether something that was generated on `page` was changed or deleted since. A page without a note counts as
/// changed.
pub fn is_changed(prj: &Project, page: &Page) -> bool {
    page.generated_box().is_none_or(|b| b.drawn == 0 || b.drawn != fingerprint(prj, page, b))
}

/// Whether the user put something on the generated `page`: an item, a reference drawing, a property of the page, or a
/// comment or markup of a review.
pub fn has_own(prj: &Project, page: &Page) -> bool {
    let generated: BTreeSet<u64> = page.generated_box().map(|b| b.items.iter().copied().collect()).unwrap_or_default();
    ops::all_ids(page).iter().any(|id| !generated.contains(id))
        || page.conn_defs.iter().any(|c| c.planned().is_some())
        || !page.switched_off_items().is_empty()
        || !page.graphics().ref_drawings().is_empty()
        || !texts(prj, page.id, &page.values.to_map(), &[]).is_empty()
        || prj.review.comments.iter().any(|c| c.page == page.id && !c.deleted)
        || prj.review.markups.iter().any(|m| m.page == page.id && !m.deleted)
}

/// The devices and cables the generated items of `page` name, in the order of the items. Which of them were changed can
/// only be told while the drawing is as it was generated; otherwise all of them count as changed.
pub fn rows(prj: &Project, page: &Page) -> Vec<Row> {
    let Some(b) = page.generated_box() else { return Vec::new() };
    let items = Items::of(page, b);
    let known = b.drawn != 0 && b.drawn == fingerprint(prj, page, b);
    let mut out: Vec<Row> = Vec::new();
    for (tag, cable) in items.devices.iter().map(|t| (*t, false)).chain(items.cables.iter().map(|t| (*t, true))) {
        let id = if cable { prj.cable(tag).map(|c| c.id) } else { prj.device_id(tag) };
        let print = hash(&data(prj, tag, cable, Some(&items)).to_string());
        let by_hand = !known || b.rows.get(out.len()) != Some(&print);
        out.push(Row { tag: tag.into(), cable, id: id.unwrap_or_default(), print, by_hand });
    }
    out
}

/// The data of the device or cable `row` as it is in `prj`, whatever its tag is there, to tell whether something changed
/// it.
pub fn data_of(prj: &Project, row: &Row) -> Value {
    let tag = match (row.id, row.cable) {
        (0, _) => Some(row.tag.as_str()),
        (id, true) => prj.cables.iter().find(|c| c.id == id).map(|c| c.tag.as_str()),
        (id, false) => prj.names.tag_of(id),
    };
    data(prj, tag.unwrap_or_default(), row.cable, None)
}

/// Whether the device or cable `row` had data in `prj`.
pub fn has_data(prj: &Project, row: &Row) -> bool {
    data_of(prj, row) != data(prj, "", row.cable, None)
}

/// Takes the data of the devices and cables away that were only on the pages `gone`, which are out of the project
/// already: what a page, the cabinet layout, a cable or anything else in the project still names stays, and so does what
/// was changed by hand. Gives the tags of the latter.
pub fn drop_data(prj: &mut Project, gone: &[Page]) -> Vec<String> {
    let mut open: Vec<Row> = Vec::new();
    for row in gone.iter().flat_map(|page| rows(prj, page)) {
        match open.iter_mut().find(|r| (&r.tag, r.cable) == (&row.tag, row.cable)) {
            Some(r) => r.by_hand |= row.by_hand,
            None => open.push(row),
        }
    }
    let mut kept = BTreeSet::new();
    // What goes can be the last to name another one.
    loop {
        let mut going = std::mem::take(&mut open);
        // What stays counts among those that name others.
        loop {
            let named = named_beside(prj, &going);
            let before = going.len();
            let (rest, unused): (Vec<Row>, Vec<Row>) = going.into_iter().partition(|r| named.contains(&r.tag));
            let (own, go): (Vec<Row>, Vec<Row>) = unused.into_iter().partition(|r| r.by_hand && has_data(prj, r));
            open.extend(rest);
            // The values of a device without a row of its own are kept by its name alone, which goes with the page.
            for r in own.iter().filter(|r| !r.cable) {
                prj.devices.entry(r.tag.clone()).or_default();
            }
            kept.extend(own.into_iter().map(|r| r.tag));
            going = go;
            if going.len() == before {
                break;
            }
        }
        for r in &going {
            if r.cable {
                prj.cables.retain(|c| c.tag != r.tag);
            } else {
                prj.devices.remove(&r.tag);
                prj.strips.remove(&r.tag);
                prj.plugs.remove(&r.tag);
                prj.plc_cards.remove(&r.tag);
            }
        }
        prj.sync_device_ids();
        if going.is_empty() || open.is_empty() {
            return kept.into_iter().collect();
        }
    }
}

/// Whether a core of `cable` is given to a connection that is in `prj`, apart from those between the symbols `own`: a
/// command can give a core to one whose wires do not name the cable.
pub fn carries(prj: &Project, cable: &Cable, own: &[u64]) -> bool {
    let ends = |k: ConnectionKey| k.ends().map(|(symbol, _)| symbol);
    let keys = cable.core_rows.iter().filter_map(|r| r.connection).filter(|k| !ends(*k).iter().all(|id| own.contains(id)));
    keys.into_iter().any(|k| ends(k).iter().all(|id| placements::every(prj).any(|s| s.id == *id)))
}

/// The tags the project names apart from the rows of `rows` themselves.
fn named_beside(prj: &mut Project, rows: &[Row]) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    let (cables, devices): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| r.cable);
    let mine = |t: &str| cables.iter().any(|r| r.tag == t);
    // The rows step aside for the walk, which passes them too.
    let all = std::mem::take(&mut prj.cables);
    prj.cables = all.iter().filter(|c| !mine(&c.tag)).cloned().collect();
    let aside: Vec<_> = devices.iter().map(|r| (&r.tag, prj.names.remove(&r.tag), prj.devices.remove_with_id(&r.tag), prj.strips.remove_with_id(&r.tag), prj.plugs.remove_with_id(&r.tag), prj.plc_cards.remove_with_id(&r.tag))).collect();
    tag_fields::visit(prj, &mut |kind, text| {
        let tag = match kind {
            Kind::Device | Kind::Cable | Kind::Place | Kind::Route => text.as_str(),
            Kind::Pin => crate::model::device_ref::point_tag(text),
            _ => return,
        };
        if rows.iter().any(|r| r.tag == tag) {
            named.insert(tag.to_string());
        }
    });
    prj.cables = all;
    let line = |c: &Cable| prj.harnesses.iter().any(|h| h.lines.contains(&c.id));
    let carrying = prj.cables.iter().filter(|c| mine(&c.tag) && (carries(prj, c, &[]) || line(c))).map(|c| c.tag.clone());
    named.extend(carrying);
    for (tag, name, device, strip, plug, card) in aside {
        name.map(|id| prj.names.insert(tag.clone(), id));
        device.map(|(id, row)| prj.devices.insert_with_id(tag.clone(), id, row));
        strip.map(|(id, row)| prj.strips.insert_with_id(tag.clone(), id, row));
        plug.map(|(id, row)| prj.plugs.insert_with_id(tag.clone(), id, row));
        card.map(|(id, row)| prj.plc_cards.insert_with_id(tag.clone(), id, row));
    }
    named
}

/// The generated items of a page by their places in it, which stand for their ids, and the tags they name in the order
/// they come.
struct Items<'a> {
    at: HashMap<u64, usize>,
    devices: Vec<&'a str>,
    cables: Vec<&'a str>,
}

impl<'a> Items<'a> {
    fn of(page: &'a Page, b: &MacroBox) -> Items<'a> {
        let own: BTreeSet<u64> = b.items.iter().copied().collect();
        let at: HashMap<u64, usize> = ops::all_ids(page).into_iter().filter(|id| own.contains(id)).enumerate().map(|(i, id)| (id, i + 1)).collect();
        let mut r = Items { at, devices: Vec::new(), cables: Vec::new() };
        for s in page.symbols.iter().filter(|s| own.contains(&s.id)) {
            if !s.is_cable_symbol() && !s.tag.is_empty() && !r.devices.contains(&s.tag.as_str()) {
                r.devices.push(&s.tag);
            }
        }
        let symbols = page.symbols.iter().map(|x| (x.id, x.values.cable()));
        let wires = page.wires.iter().map(|x| (x.id, x.cable.as_str()));
        let points = page.conn_defs.iter().filter(|x| !x.hidden).map(|x| (x.id, x.cable.as_str()));
        let lines = page.cable_defs.iter().map(|x| (x.id, x.cable.as_str()));
        for (id, tag) in symbols.chain(wires).chain(points).chain(lines) {
            if own.contains(&id) && !tag.is_empty() && !r.cables.contains(&tag) {
                r.cables.push(tag);
            }
        }
        r
    }

    /// What stands for the item `id`: its place, 0 for none, -1 for one that is not among them.
    fn item(&self, id: u64) -> Value {
        if id == 0 { json!(0) } else { self.at.get(&id).map_or(json!(-1), |i| json!(i)) }
    }
}

/// What stands for the tag `tag`: its place in `tags`, from 1.
fn nth(tags: &[&str], tag: &str) -> Value {
    json!(tags.iter().position(|t| *t == tag).map_or(0, |i| i + 1))
}

/// The generated items of `page` without what numbering writes, and the description of the page.
fn fingerprint(prj: &Project, page: &Page, b: &MacroBox) -> u64 {
    let items = Items::of(page, b);
    let on = |id: u64| items.at.contains_key(&id);
    let symbols = prj.symbol_table();
    let mut out = vec![json!(page.description)];
    for s in page.symbols.iter().filter(|s| on(s.id)) {
        let mut v = fields(s, &["id", "tag", "function", "block", "auxiliary", "point_ids", "point_max", "sort_key", "template", "values"]);
        if let Some(d) = symbols.get(&s.sym) {
            if numbered(s, &d, &s.label) {
                v.remove("label");
            }
            // Opening a file writes the designations of the symbol where the macro had none.
            let own = |(i, pin): (usize, &String)| (!pin.is_empty() && d.pins.get(i).is_none_or(|x| *pin != *x.label)).then(|| json!([i, pin]));
            v.insert("pins".into(), s.pins.iter().enumerate().filter_map(own).collect());
        }
        v.insert("device".into(), if s.is_cable_symbol() { json!(0) } else { nth(&items.devices, &s.tag) });
        v.insert("cable".into(), nth(&items.cables, s.values.cable()));
        v.insert("function".into(), items.item(s.function));
        v.insert("block".into(), items.item(s.block));
        v.insert("values".into(), json!(own_texts(prj, s)));
        out.push(v.into());
    }
    for w in page.wires.iter().filter(|w| on(w.id)) {
        let mut v = fields(w, &["id", "cable", "number", "number_fixed"]);
        v.insert("cable".into(), nth(&items.cables, &w.cable));
        out.push(v.into());
    }
    for c in &page.conn_defs {
        // A number typed for a wire is a change by hand, whatever point has it; so is anything else but a number there.
        let more = [&c.color, &c.cross_section, &c.class, &c.cable, &c.core, &c.description].iter().any(|t| !t.is_empty());
        let typed = c.hidden && (c.fixed || more) && on(c.line);
        if typed || (!c.hidden && on(c.id)) {
            // One that is drawn is told by its place, one that is not by its line.
            let mut v = fields(c, if typed { &["id", "t", "cable", "pos", "line"] } else { &["id", "t", "cable", "line"] });
            if !c.fixed {
                v.remove("number");
            }
            if typed {
                v.insert("line".into(), items.item(c.line));
            }
            v.insert("cable".into(), nth(&items.cables, &c.cable));
            out.push(v.into());
        }
    }
    for c in page.cable_defs.iter().filter(|c| on(c.id)) {
        let mut v = fields(c, &["id", "cable"]);
        v.insert("cable".into(), nth(&items.cables, &c.cable));
        out.push(v.into());
    }
    let mut plain = |id: u64, v: Map<String, Value>| {
        if on(id) {
            out.push(v.into());
        }
    };
    let id = &["id"];
    page.texts.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.junctions.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.structure_boxes.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.regions.iter().for_each(|x| plain(x.id, fields(x, id)));
    let g = page.graphics();
    g.shapes().iter().for_each(|x| plain(x.id, fields(x, id)));
    g.dimensions().iter().for_each(|x| plain(x.id, fields(x, id)));
    g.images().iter().for_each(|x| plain(x.id, fields(x, id)));
    hash(&Value::from(out).to_string())
}

/// The property values of the symbol `s` but its cable.
fn own_texts(prj: &Project, s: &SymbolInst) -> BTreeMap<String, String> {
    texts(prj, s.id, &s.values.to_map(), &["function.cable"])
}

/// The property values of an object as [`properties::own`] reads them, whether they are in its map or in rows.
fn texts(prj: &Project, id: u64, map: &BTreeMap<String, String>, skip: &[&str]) -> BTreeMap<String, String> {
    let keys: BTreeSet<String> = map.entries().into_iter().chain(properties::row_texts(prj, id)).map(|(k, _)| k).filter(|k| !skip.contains(&k.as_str())).collect();
    keys.into_iter().filter_map(|k| properties::own(prj, id, map, &k).map(|t| t.into_owned()).map(|t| (k, t))).collect()
}

/// The data of the device or cable `tag`; with `items` without what is an id or a number that numbering gives.
fn data(prj: &Project, tag: &str, cable: bool, items: Option<&Items>) -> Value {
    if cable {
        let c = prj.cable(tag).cloned().unwrap_or_default();
        // The connections of the cores follow its wires, or see [`carries`].
        let mut v = fields(&c, &["id", "tag", "core_rows", "shields", "values"]);
        let core = |id: &u64| c.core_rows.iter().find(|r| r.id == *id).map(|r| r.name.clone());
        v.insert("shields".into(), c.shields.iter().map(|s| json!([s.name, s.extent, s.ends, s.cores.iter().map(core).collect::<Vec<_>>()])).collect());
        let spare: BTreeSet<&str> = c.core_rows.iter().filter(|r| r.spare).map(|r| r.name.as_str()).collect();
        v.insert("spare".into(), json!(spare));
        let own: BTreeSet<_> = c.core_rows.iter().filter(|r| !(r.color.is_empty() && r.cross_section.is_empty())).map(|r| (&r.name, &r.color, &r.cross_section)).collect();
        v.insert("cores_own".into(), json!(own));
        v.insert("values".into(), json!(texts(prj, c.id, &c.values, &[])));
        return v.into();
    }
    let device = prj.devices.get(tag).cloned().unwrap_or_default();
    let mut v = fields(&device, &["parts", "values"]);
    let part = |p| {
        let mut part = fields(p, &["id"]);
        let of = part.remove("accessory_of").is_some();
        part.insert("accessory".into(), json!(of));
        // The plug pins it is on are designations, which numbering writes.
        let on = part.remove("pins").and_then(|p| p.as_array().map(Vec::len)).unwrap_or_default();
        part.insert("on_pins".into(), json!(on));
        Value::from(part)
    };
    v.insert("parts".into(), device.parts.iter().map(part).collect());
    v.insert("values".into(), json!(texts(prj, prj.device_id(tag).unwrap_or_default(), &device.values, &["device.material_owner"])));
    let strip = prj.strips.get(tag).cloned().unwrap_or_default();
    let mut links: Vec<String> = Vec::new();
    for l in &strip.links {
        let ends = match items {
            Some(items) if !items.at.contains_key(&l.a.symbol) && !items.at.contains_key(&l.b.symbol) => continue,
            Some(items) => [(items.item(l.a.symbol), l.a.point), (items.item(l.b.symbol), l.b.point)],
            None => [(json!(l.a.symbol), l.a.point), (json!(l.b.symbol), l.b.point)],
        };
        links.push(json!([ends, l.kind]).to_string());
    }
    links.sort();
    let mut s = fields(&strip, &["links"]);
    s.insert("links".into(), json!(links));
    v.insert("strip".into(), s.into());
    v.insert("mate".into(), json!(prj.plugs.get(tag).is_some_and(|p| p.mate.is_some())));
    // The plug as defined, with its pins by what they are.
    let defined = crate::model::plugs::definition(prj, tag).map(|d| {
        let mut plug = fields(d, &["pins"]);
        let mut pins: Vec<String> = d.pins.values().map(|k| json!(k).to_string()).collect();
        pins.sort();
        plug.insert("pins".into(), json!(pins));
        plug
    });
    v.insert("plug".into(), json!(defined));
    let card = prj.plc_cards.get(tag).cloned().unwrap_or_default();
    let mut c = fields(&card, &["start_byte", "output_byte", "areas", "rack_id", "station_id", "sort_key"]);
    c.insert("placed".into(), json!([card.rack != 0, card.station != 0]));
    v.insert("card".into(), c.into());
    v.into()
}

/// The stored fields of `x` but those of `skip`.
fn fields<T: Serialize>(x: &T, skip: &[&str]) -> Map<String, Value> {
    match serde_json::to_value(x) {
        Ok(Value::Object(mut v)) => {
            v.retain(|k, _| !skip.contains(&k.as_str()));
            v
        }
        _ => Map::new(),
    }
}
