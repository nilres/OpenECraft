//! The report types of roadmap F14.1 that list what a project holds: its parts per device,
//! plugs, companies, symbols, forms, plot frames, options, placed macros and its own data.

use openecraft_core::bill::{self, Scope};
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::panel::RoutedWire;
use openecraft_core::parts::Part;
use openecraft_core::production::Ends;
use openecraft_core::properties::{self, Object};
use openecraft_core::table::Table;
use openecraft_core::{forms, frame, macro_boxes, macros, options, plc, plc_hw, plugs};
use openecraft_i18n::{tr, tr_const};
use std::collections::{BTreeMap, BTreeSet};

/// A line of the parts list: a part where it is used.
struct Used {
    tag: String,
    /// The assembly that holds the component; empty for a part of the device itself.
    within: String,
    part: String,
    quantity: f32,
    target: Option<(usize, u64)>,
}

/// Every part of the bill of materials at the place it is used, each assembly followed by its
/// components: the lines the bill of materials sums.
fn used_parts(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Vec<Used> {
    let target = |tag: &str| {
        let dev = idx.devices.get(tag)?;
        let loc = dev.mains.first().or(dev.others.first()).or(dev.auxs.first()).or(dev.overviews.first())?;
        Some((loc.page, loc.sym_id))
    };
    let mut out: Vec<Used> = bill::bill_of_parts(prj, idx, Scope::Project)
        .into_iter()
        .map(|r| Used { target: target(&r.tag), within: r.within.last().cloned().unwrap_or_default(), tag: r.tag, part: r.part, quantity: r.quantity })
        .collect();
    for (part, quantity, used) in super::loose_material(prj, idx, wiring, ends, conns) {
        let tag = used.join(", ");
        let components = openecraft_core::parts::assembly_rows(prj, &part, quantity);
        let target = used.first().and_then(|t| target(t));
        out.push(Used { tag: tag.clone(), within: String::new(), part, quantity, target });
        out.extend(components.into_iter().map(|(path, part, quantity)| Used { tag: tag.clone(), within: path.last().cloned().unwrap_or_default(), part, quantity, target }));
    }
    out
}

/// Stands for a part whose data is not in the project.
fn missing_part() -> Part {
    Part { description: tr("(part not in project – synchronize parts)").into(), ..Default::default() }
}

/// A quantity as shown; that of metered cable without a length is not known.
fn amount(quantity: f32) -> String {
    if quantity == 0.0 {
        return "?".into();
    }
    if quantity.fract() == 0.0 { format!("{quantity:.0}") } else { format!("{quantity:.2}") }
}

/// The parts list: a row per part of every device, nothing summed.
pub(super) fn parts_list(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Qty"), 0.5),
        (tr_const!("Unit"), 0.5),
        (tr_const!("Part number"), 1.8),
        (tr_const!("Type number"), 1.4),
        (tr_const!("Manufacturer"), 1.0),
        (tr_const!("Order number"), 1.4),
        (tr_const!("Supplier"), 1.0),
        (tr_const!("Description"), 2.8),
        (tr_const!("Assembly"), 1.4),
    ]);
    t.other_tag_columns = vec![0];
    t.device_link_columns = vec![0];
    let missing = missing_part();
    for u in used_parts(prj, idx, wiring, ends, conns) {
        let found = openecraft_core::parts::find_part(prj, None, &u.part);
        let p = found.as_deref().unwrap_or(&missing);
        t.push(vec![u.tag, amount(u.quantity), p.quantity_unit.clone(), u.part, p.type_number.clone(), p.manufacturer.clone(), p.order_number.clone(), p.supplier.clone(), p.description.clone(), u.within], u.target);
    }
    t
}

/// The manufacturers, then the suppliers, of the parts used, each with its part numbers; the parts
/// that name none come last with an empty name.
pub(super) fn companies(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Role"), 0.8),
        (tr_const!("Company"), 1.6),
        (tr_const!("Parts"), 0.5),
        (tr_const!("Part numbers"), 5.0),
    ]);
    let used: BTreeSet<String> = used_parts(prj, idx, wiring, ends, conns).into_iter().map(|u| u.part).collect();
    let used: Vec<_> = used.iter().map(|n| (n, openecraft_core::parts::find_part(prj, None, n))).collect();
    for (role, supplier) in [(tr("Manufacturer"), false), (tr("Supplier"), true)] {
        let of = |p: &Part| if supplier { p.supplier.trim().to_string() } else { p.manufacturer.trim().to_string() };
        let mut by_name: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (number, part) in &used {
            by_name.entry(part.as_deref().map(of).unwrap_or_default()).or_default().push(number);
        }
        let mut names: Vec<&str> = by_name.keys().map(String::as_str).collect();
        names.sort_by(|a, b| a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b)));
        for name in names {
            let numbers = &by_name[name];
            t.push(vec![role.into(), name.into(), numbers.len().to_string(), numbers.join(", ")], None);
        }
    }
    t
}

/// The plugs with their pins, how many are connected, their counterpart, parts and pages.
pub(super) fn plug_overview(prj: &Project, nl: &Netlist, open: &Netlist) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Plug"), 0.8),
        (tr_const!("Description"), 1.8),
        (tr_const!("Pins"), 0.5),
        (tr_const!("Connected"), 0.6),
        (tr_const!("Unused"), 0.5),
        (tr_const!("Counterpart"), 0.8),
        (tr_const!("Parts"), 1.6),
        (tr_const!("Pages"), 1.0),
    ]);
    t.other_tag_columns = vec![0, 5];
    for (plug, rows) in plugs::all_rows(prj, &openecraft_core::netlist::as_drawn(prj, nl), open) {
        let connected = rows.iter().filter(|r| !r.socket.is_empty() || !r.pin.is_empty()).count();
        let unused = rows.iter().filter(|r| r.pins.is_empty()).count();
        let pages: BTreeSet<usize> = rows.iter().flat_map(|r| &r.pins).map(|p| p.page).collect();
        let data = prj.devices.get(&plug);
        let parts: Vec<String> = data.iter().flat_map(|d| &d.parts).map(|r| if r.count > 1 { format!("{}× {}", r.count, r.number) } else { r.number.clone() }).collect();
        let target = rows.iter().find_map(|r| r.pins.first()).map(|p| (p.page, p.id));
        t.push(
            vec![
                plug.clone(),
                data.map(|d| d.description.clone()).unwrap_or_default(),
                rows.len().to_string(),
                connected.to_string(),
                unused.to_string(),
                plugs::counterpart(prj, &plug).unwrap_or_default(),
                parts.join(", "),
                page_names(prj, &pages),
            ],
            target,
        );
    }
    t
}

/// A part over all its uses.
#[derive(Default)]
struct Whole {
    quantity: f32,
    tags: Vec<String>,
    target: Option<(usize, u64)>,
}

/// The assemblies among the parts of the project, each with its number in the project and below it its components at
/// any depth: how many one assembly has and how many the project needs with it.
pub(super) fn assembly_overview(prj: &Project, idx: &Index, wiring: &[RoutedWire], ends: &Ends, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Assembly part"), 1.8),
        (tr_const!("Nesting level"), 0.6),
        (tr_const!("Part number"), 1.8),
        (tr_const!("Qty per assembly"), 0.7),
        (tr_const!("Total quantity"), 0.7),
        (tr_const!("Description"), 2.8),
        (tr_const!("Manufacturer"), 1.0),
        (tr_const!("Order number"), 1.4),
        (tr_const!("Devices"), 1.8),
    ]);
    t.other_tag_columns = vec![8];
    let missing = missing_part();
    let mut used: BTreeMap<String, Whole> = BTreeMap::new();
    for u in used_parts(prj, idx, wiring, ends, conns).into_iter().filter(|u| u.within.is_empty()) {
        let e = used.entry(u.part).or_default();
        e.quantity += u.quantity;
        if !u.tag.is_empty() && !e.tags.contains(&u.tag) {
            e.tags.push(u.tag);
        }
        e.target = e.target.or(u.target);
    }
    for (assembly, Whole { quantity: total, tags, target }) in used {
        let components = openecraft_core::parts::assembly_rows(prj, &assembly, 1.0);
        if components.is_empty() {
            continue;
        }
        let mut row = |level: usize, number: &str, one: String, all: f32, devices: String| {
            let part = openecraft_core::parts::find_part(prj, None, number);
            let p = part.as_deref().unwrap_or(&missing);
            t.push(vec![assembly.clone(), level.to_string(), number.into(), one, amount(all), p.description.clone(), p.manufacturer.clone(), p.order_number.clone(), devices], target);
        };
        row(0, &assembly, String::new(), total, tags.join(", "));
        for (within, number, one) in components {
            row(within.len(), &number, amount(one), one * total, String::new());
        }
    }
    t
}

/// The PLC cards by station, rack and slot: what they are, how many of their points are drawn and the bytes they take
/// in the process image (none for a Rockwell station, whose addresses count from the slot).
pub(super) fn plc_card_overview(prj: &Project, idx: &Index) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Station"), 1.0),
        (tr_const!("Rack"), 0.6),
        (tr_const!("Slot"), 0.5),
        (tr_const!("Role"), 1.0),
        (tr_const!("Part number"), 1.6),
        (tr_const!("Description"), 2.4),
        (tr_const!("Inputs used"), 0.6),
        (tr_const!("Outputs used"), 0.6),
        (tr_const!("Input bytes"), 0.8),
        (tr_const!("Output bytes"), 0.8),
        (tr_const!("Page"), 1.0),
    ]);
    t.other_tag_columns = vec![0];
    let mut rows: Vec<(String, plc_hw::Module)> = plc::cards(prj).iter().map(|card| (plc_hw::station_of(prj, card).map(|s| s.name.clone()).unwrap_or_default(), plc_hw::card_module(prj, card))).collect();
    // Cards of no station last.
    rows.sort_by(|(a, m), (b, n)| a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b)).then_with(|| (m.rack, m.slot).cmp(&(n.rack, n.slot))).then_with(|| natural_cmp(&m.card, &n.card)));
    for (station, m) in rows {
        let data = prj.plc_cards.get(&m.card);
        let number = openecraft_core::parts::main_part(prj, None, &m.card).unwrap_or_default();
        let part = openecraft_core::parts::find_part(prj, None, number);
        let own = data.map(|d| d.description.clone()).filter(|d| !d.is_empty());
        let description = own.or_else(|| part.map(|p| p.description.clone())).or_else(|| m.description.as_ref().map(|d| d.name.clone())).unwrap_or_default();
        let bytes = |input: bool| {
            if plc_hw::scheme_of(prj, &m.card) == openecraft_core::model::plc_hw::Scheme::Rockwell {
                return String::new();
            }
            let of = |a: &openecraft_core::model::plc_hw::AddressArea| {
                let (first, last) = (a.bits().start / 8, a.bits().end.saturating_sub(1) / 8);
                if first == last { first.to_string() } else { format!("{first}-{last}") }
            };
            m.areas.iter().filter(|a| a.input() == input).map(of).collect::<Vec<_>>().join(", ")
        };
        let loc = idx.devices.get(&m.card).and_then(|e| [&e.mains, &e.others, &e.boxes, &e.overviews, &e.auxs].into_iter().find_map(|l| l.first()));
        t.push(
            vec![
                m.card.clone(),
                station,
                data.map(|d| prj.plc.card_rack(d).to_string()).unwrap_or_default(),
                data.map(|d| d.slot.clone()).unwrap_or_default(),
                data.map(|d| plc_hw::roles(d).into_iter().map(tr).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
                number.into(),
                description,
                m.inputs_used.to_string(),
                m.outputs_used.to_string(),
                bytes(true),
                bytes(false),
                loc.map(|l| l.reference(prj)).unwrap_or_default(),
            ],
            loc.map(|l| (l.page, l.sym_id)),
        );
    }
    t
}

fn page_names(prj: &Project, pages: &BTreeSet<usize>) -> String {
    pages.iter().map(|&i| prj.pages[i].name.as_str()).collect::<Vec<_>>().join(", ")
}

/// The symbols drawn on the pages with how often and where; a key no library has is listed without a name.
pub(super) fn symbol_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Symbol"), 2.0),
        (tr_const!("Key"), 1.4),
        (tr_const!("Category"), 1.2),
        (tr_const!("Library"), 0.8),
        (tr_const!("Count"), 0.5),
        (tr_const!("Pages"), 2.4),
    ]);
    /// How often a symbol is placed, its pages and its first placement.
    type Use = (usize, BTreeSet<usize>, (usize, u64));
    let mut used: BTreeMap<&str, Use> = BTreeMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in &pg.symbols {
            let u = used.entry(s.sym.as_str()).or_insert_with(|| (0, BTreeSet::new(), (pi, s.id)));
            u.0 += 1;
            u.1.insert(pi);
        }
    }
    let own: BTreeSet<&str> = prj.symbols.iter().map(|u| u.key.as_str()).collect();
    let mut rows: Vec<_> = used
        .into_iter()
        .map(|(key, u)| {
            let def = prj.symbol(key);
            let (name, category) = def.map(|d| (tr(d.name).to_string(), d.category.title())).unwrap_or_default();
            (name, key, category, u)
        })
        .collect();
    rows.sort_by(|a, b| a.2.cmp(b.2).then_with(|| natural_cmp(&a.0, &b.0)).then_with(|| a.1.cmp(b.1)));
    for (name, key, category, (count, pages, first)) in rows {
        let library = if own.contains(key) { tr("Project") } else { tr("Built-in") };
        t.push(vec![name, key.into(), category.into(), library.into(), count.to_string(), page_names(prj, &pages)], Some(first));
    }
    t
}

/// The forms of the project and those its pages use: title blocks, report forms and schemes and report
/// definitions, each with the pages drawn with it.
pub(super) fn forms_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Type"), 1.0),
        (tr_const!("Name"), 1.6),
        (tr_const!("Report"), 1.6),
        (tr_const!("Title"), 1.8),
        (tr_const!("Drawn"), 0.6),
        (tr_const!("Pages"), 2.4),
    ]);
    let mut push = |kind: &str, name: &str, report: String, title: &str, drawn: bool, pages: &BTreeSet<usize>| {
        let drawn = if drawn { tr("Yes") } else { tr("No") };
        t.push(vec![kind.into(), name.into(), report, title.into(), drawn.into(), page_names(prj, pages)], pages.first().map(|p| (*p, 0)));
    };
    let none = BTreeSet::new();
    let mut blocks: BTreeMap<String, BTreeSet<usize>> = prj.resolved_items("title_block", |s| s.title_block).into_iter().map(|f| (f.name.clone(), BTreeSet::new())).collect();
    let mut by_scheme: BTreeMap<(ReportId, &str), BTreeSet<usize>> = BTreeMap::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        blocks.entry(forms::title_block_name(prj, i)).or_default().insert(i);
        if let PageKind::Report(id) = pg.kind {
            // A scheme that is gone draws the form of the report.
            let scheme = pg.report.as_ref().map(|r| r.scheme.as_str()).filter(|s| prj.library_report_scheme(id, s).is_some()).unwrap_or_default();
            by_scheme.entry((id, scheme)).or_default().insert(i);
        }
    }
    for (name, pages) in &blocks {
        push(tr("Title block"), name, String::new(), "", true, pages);
    }
    let reports: BTreeSet<ReportId> = ReportKind::ALL.into_iter().map(ReportId::from).filter(|id| prj.library_report_form(*id).is_some()).chain(by_scheme.keys().filter(|k| k.1.is_empty()).map(|k| k.0)).collect();
    for id in reports {
        let form = prj.library_report_form(id);
        let title = form.map(|f| f.title.as_str()).unwrap_or_default();
        push(tr("Report form"), "", report_title(prj, id), title, form.is_some_and(|f| f.layout.is_some()), by_scheme.get(&(id, "")).unwrap_or(&none));
    }
    for s in forms::schemes(prj) {
        push(tr("Report scheme"), &s.name, report_title(prj, s.kind), &s.form.title, s.form.layout.is_some(), by_scheme.get(&(s.kind, s.name.as_str())).unwrap_or(&none));
    }
    for d in forms::report_definitions(prj) {
        let id = ReportId::new(&d.name);
        let pages: BTreeSet<usize> = by_scheme.iter().filter(|(k, _)| k.0 == id).flat_map(|(_, p)| p).copied().collect();
        push(tr("Report definition"), &d.name, String::new(), &d.title, false, &pages);
    }
    t
}

/// The title of a report, also of one the project defines.
fn report_title(prj: &Project, id: ReportId) -> String {
    match prj.library_report_definition(id.as_str()) {
        Some(d) if id.builtin().is_none() && !d.title.is_empty() => d.title.clone(),
        _ => id.title(),
    }
}

/// The plot frames of the project and those its pages use, with their size, path areas and pages.
pub(super) fn frame_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Plot frame"), 1.6),
        (tr_const!("Format"), 2.0),
        (tr_const!("Columns"), 0.6),
        (tr_const!("Rows"), 0.6),
        (tr_const!("Column numbering"), 1.2),
        (tr_const!("Title block"), 1.0),
        (tr_const!("Pages"), 2.4),
    ]);
    let mut used: BTreeMap<String, BTreeSet<usize>> = prj.resolved_items("plot_frame", |s| s.plot_frame).into_iter().map(|f| (f.name.clone(), BTreeSet::new())).collect();
    for i in 0..prj.pages.len() {
        used.entry(frame::page_frame_name(prj, i).to_string()).or_default().insert(i);
    }
    for (name, pages) in used {
        let f = frame::find(prj, &name);
        let row = vec![frame::display_name(&name), f.summary(), f.column_count().to_string(), f.row_count().to_string(), f.column_numbering.title(), f.title_block.clone(), page_names(prj, &pages)];
        t.push(row, pages.first().map(|p| (*p, 0)));
    }
    t
}

/// The project options with their condition, whether they are switched on and what belongs to them.
pub(super) fn options_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Option"), 1.2),
        (tr_const!("Description"), 2.4),
        (tr_const!("Condition"), 1.8),
        (tr_const!("Active"), 0.6),
        (tr_const!("Pages"), 0.5),
        (tr_const!("Elements"), 0.6),
    ]);
    for o in &prj.model_options.options {
        let pages = options::page_count(prj, o);
        let active = if o.active { tr("Yes") } else { tr("No") };
        // Its first page, else the page of its first element; none while it is switched off.
        let target = prj.pages.iter().enumerate().find_map(|(i, pg)| if o.members.contains(&pg.id) { Some((i, 0)) } else { options::item_ids(pg).into_iter().find(|id| o.members.contains(id)).map(|id| (i, id)) });
        t.push(vec![o.name.clone(), o.description.clone(), o.condition.clone(), active.into(), pages.to_string(), (o.members.len() - pages).to_string()], target);
    }
    t
}

/// The window macros placed on the pages with the values of their placeholders. The value set is known only of a macro
/// with parameters, which the project keeps: the first one the values given are those of.
pub(super) fn placed_macros(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Macro"), 1.6),
        (tr_const!("Description"), 2.0),
        (tr_const!("Variant"), 0.8),
        (tr_const!("Version"), 0.8),
        (tr_const!("Value set"), 1.2),
        (tr_const!("Values"), 2.4),
        (tr_const!("Page"), 0.8),
    ]);
    let mut boxes = macro_boxes::all(prj);
    boxes.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    for (page, b) in boxes {
        let kept = macros::kept(prj, &b.name);
        let set = kept.and_then(|m| m.value_sets.iter().find(|preset| !preset.values.is_empty() && preset.values == b.values)).map(|preset| preset.name.clone());
        let values = b.values.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        // A box placed by an older version does not hold it.
        let description = if b.description.is_empty() { kept.map(|m| m.description.clone()).unwrap_or_default() } else { b.description.clone() };
        let item = macro_boxes::live_items(&prj.pages[page], b).first().copied().unwrap_or(0);
        t.push(vec![b.name.clone(), description, b.variant.clone(), b.data.version.clone(), set.unwrap_or_default(), values, prj.pages[page].name.clone()], Some((page, item)));
    }
    t
}

/// The properties of the project that have a value, in the order of their definitions, and its free ones by name. No settings.
pub(super) fn title_page(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[(tr_const!("Property"), 1.2), (tr_const!("Value"), 2.4)]);
    for (key, def) in properties::keys_of(prj, &Object::Project, true, true).into_iter().filter(|(_, d)| !d.setting) {
        let value = properties::display(prj, &Object::Project, &key);
        if !value.trim().is_empty() {
            t.push(vec![def.title_of(&key), value], None);
        }
    }
    for (name, value) in prj.info.properties.iter().filter(|(k, v)| !v.trim().is_empty() && properties::def(prj, k).is_none()) {
        t.push(vec![name.clone(), value.clone()], None);
    }
    t
}

#[cfg(test)]
mod tests;
