//! The cells of the tables that may not change ([`ReadOnly::cell`]), and a file read into a table without them.

use super::*;
use crate::model::connection::number_pages;
use crate::netlist::Netlist;
use crate::tables::{Row, TableKind};
use crate::{panel, strips, wirenum};

impl ReadOnly {
    /// Why the cell of `row` in the column `column` of the table `kind` may not change; `open`: the connections of `prj`.
    /// A cell is told when every other value of it is refused: some values reach more than the cell shows (the strip or
    /// cable something goes to, the level in the key of a terminal), which is refused when they are entered.
    pub fn cell(&self, prj: &Project, open: &Netlist, kind: TableKind, row: &Row, column: usize) -> Option<&str> {
        let symbol = |id: u64| {
            let page = prj.pages.get(row.target?.0)?;
            page.symbols.iter().find(|s| s.id == id).map(|s| (page.id, s))
        };
        match (kind, column) {
            (TableKind::Devices, 0) => self.name(&row.key),
            (TableKind::Devices, 1) => symbol(row.target?.1).and_then(|(page, s)| self.texts(page, s)),
            (TableKind::Devices, _) => self.device(&row.key),
            (TableKind::Cables, 0) => self.cable_name(row.cells.first()?),
            (TableKind::Cables, _) => self.cable(row.cells.first()?),
            (TableKind::Pages, _) => self.page(row.key.parse().ok()?),
            (TableKind::Parts, _) => self.parts(),
            (TableKind::Inspection | TableKind::InspectionData, _) => self.inspection(),
            // A terminal goes to another strip with the right on both, on whatever page it is.
            (TableKind::Terminals, 0) => self.symbols(row.cells.first()?),
            (TableKind::Terminals | TableKind::Plugs, _) => symbol(row.key.parse().ok()?).and_then(|(page, s)| self.texts(page, s)),
            (TableKind::Plc, 8) if !row.key.contains(':') => symbol(row.key.parse().ok()?).and_then(|(page, s)| self.symbol_rows(page, s)),
            (TableKind::Plc, _) => match row.key.split_once(':') {
                Some((id, index)) => self.plc_point(prj, id.parse().ok()?, Some(index.parse().ok()?)),
                None => self.plc_point(prj, row.key.parse().ok()?, None),
            },
            // The number of a hose is where that of a connection is, all else on its wires.
            (TableKind::Hoses, _) => self.connection(prj, open, row.key.parse().ok()?, if column == 3 { 3 } else { 0 }),
            (TableKind::Connections, _) => self.connection(prj, open, row.key.parse().ok()?, column),
        }
    }

    /// Why the cell may not get the value `value` ([`ReadOnly::cell`], and what the value reaches).
    pub fn entry(&self, prj: &Project, open: &Netlist, kind: TableKind, row: &Row, column: usize, value: &str) -> Option<&str> {
        self.cell(prj, open, kind, row, column).or_else(|| match (kind, column) {
            // A strip is in the section of the page it is first drawn on, one the project does not have yet in that of this page.
            (TableKind::Terminals, 0) => self.symbols(value).or_else(|| {
                let at = row.target?.0;
                let first = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == value)).filter(|_| !value.is_empty());
                let moved = first.is_some_and(|first| at < first && !self.beyond.contains(&prj.pages[at].id));
                if moved { self.device(value) } else { self.page(prj.pages[at].id).filter(|_| first.is_none()) }
            }),
            (TableKind::Terminals, 1) => {
                let (now, next) = (strips::parse_key(&row.cells[1]).1, strips::parse_key(value).1);
                let page = || self.page(prj.pages[row.target?.0].id);
                let layout = || self.layout().filter(|_| now.is_some() != next.is_some() && panel::follows_blocks(prj, &row.cells[0]));
                if now == next { None } else { page().or_else(layout) }
            }
            (TableKind::Connections, 6) if value.is_empty() => self.uncabled(prj, &wirenum::unit_of_wire(prj, open, row.key.parse().ok()?)?),
            (TableKind::Connections, 6) => self.lines(value),
            (TableKind::Connections, 7) => self.core_named(prj, &wirenum::unit_of_wire(prj, open, row.key.parse().ok()?)?, value),
            _ => None,
        })
    }

    /// [`ReadOnly::cell`] of the connection with the wire `id`.
    fn connection(&self, prj: &Project, open: &Netlist, id: u64, column: usize) -> Option<&str> {
        let shut = |page: usize| self.page(prj.pages[page].id);
        let whole = open.net_of_wire(id)?;
        if self.cables.is_empty() && self.lines.is_empty() && whole.wires.iter().all(|w| shut(w.0).is_none()) {
            return None;
        }
        let net = wirenum::unit_of_wire(prj, open, id)?;
        match column {
            3 => number_pages(prj, &net.wires).into_iter().find_map(shut),
            6 | 7 => self.core(prj, &net, column == 7),
            _ => net.wires.iter().find_map(|w| shut(w.0)),
        }
    }

    /// Why the cable of the connection `net`, or its core (`core`), may not change. The cable is on the wires and their
    /// definition points, the core on the row of the cable, or on the wire where the cable has no such core.
    fn core(&self, prj: &Project, net: &crate::netlist::Net, core: bool) -> Option<&str> {
        let (wires, points) = cabled(prj, net);
        // Every core of the project is looked at: sorted, as a hash per core is felt in a large table.
        let mut pins: Vec<(u64, usize)> = net.pins.iter().map(|p| (prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
        pins.sort_unstable();
        let carries = |c: &Cable| c.core_rows.iter().any(|r| r.connection.is_some_and(|k| k.ends().iter().all(|e| pins.binary_search(e).is_ok())));
        let rows: Vec<&str> = prj.cables.iter().filter(|c| carries(c)).map(|c| c.tag.as_str()).collect();
        let items = || wires.iter().chain(&points);
        let bare = |items: &[(u64, &str)]| items.iter().filter(|i| i.1.is_empty()).find_map(|i| self.page(i.0));
        let row = rows.iter().find_map(|c| self.cable(c));
        if core {
            let kept = row.or_else(|| bare(&wires)).or_else(|| points.iter().find_map(|i| self.page(i.0)));
            // Neither the wire nor a row of the cable takes one: a cable that is kept, or without cores.
            let listed = |tag: &str| prj.cable(tag).is_some_and(|c| !c.core_list().is_empty());
            let data = || wires.iter().filter(|i| rows.is_empty() && (self.cable(i.1).is_some() || !listed(i.1))).find_map(|i| self.page(i.0));
            return kept.or_else(data);
        }
        let kept = row.or_else(|| items().filter(|i| !i.1.is_empty()).find_map(|i| self.lines(i.1)));
        let other = || bare(&wires).or_else(|| bare(&points));
        // Taking the cable off passes over the wires without one, and is refused on a page that is read only.
        let clears = !rows.is_empty() || items().any(|i| !i.1.is_empty());
        // Without a cable that may be drawn, nothing is left to enter.
        let shown = |tag: &str| items().any(|i| i.1 == tag);
        let none = || prj.cables.iter().find(|c| !shown(&c.tag)).filter(|_| prj.cables.iter().all(|c| shown(&c.tag) || self.lines(&c.tag).is_some()));
        kept.or_else(|| other().or_else(|| self.lines(&none()?.tag)).filter(|_| !clears || self.uncabled(prj, net).is_some()))
    }

    /// Why the core of the connection `net` may not become `value`: a free core of the cable goes onto its row, any other
    /// name, and that of a wire that connects nothing, onto the wire.
    fn core_named(&self, prj: &Project, net: &crate::netlist::Net, value: &str) -> Option<&str> {
        let free = |c: &Cable| net.pins.len() > 1 && c.core_list().iter().any(|n| n == value) && c.core_row(value).is_none_or(|r| r.connection.is_none());
        cabled(prj, net).0.iter().filter(|_| !value.is_empty()).find_map(|(page, cable)| if prj.cable(cable).is_some_and(free) { self.cable(cable) } else { self.page(*page) })
    }

    /// Why the cable of the connection `net` may not be taken off: a wire on a page that is read only keeps one.
    fn uncabled(&self, prj: &Project, net: &crate::netlist::Net) -> Option<&str> {
        let (wires, points) = cabled(prj, net);
        wires.iter().chain(&points).filter(|i| !i.1.is_empty()).find_map(|i| self.page(i.0))
    }
}

/// The page and the cable of each wire of `net`, and of the points on them that give a value.
type Cabled<'a> = Vec<(u64, &'a str)>;

fn cabled<'a>(prj: &'a Project, net: &crate::netlist::Net) -> (Cabled<'a>, Cabled<'a>) {
    let (mut wires, mut points) = (Vec::new(), Vec::new());
    for &(pi, id) in &net.wires {
        let page = &prj.pages[pi];
        let Some(w) = page.wires.iter().find(|w| w.id == id) else { continue };
        wires.push((page.id, w.cable.as_str()));
        points.extend(page.conn_defs.iter().filter(|c| c.line == id && !c.hidden && c.lies_on(w)).map(|c| (page.id, c.cable.as_str())));
    }
    (wires, points)
}
