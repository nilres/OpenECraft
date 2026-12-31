//! The terminal diagram, strip by strip: after a change of device tags only the strips that show one of them are made again.

use super::diagrams::{terminal_extras, ByPin, Phases, Wired};
use super::kept::State;
use super::{address_at, addresses_by_net, Table};
use openecraft_core::cable_ends::Shown;
use openecraft_core::frame;
use openecraft_core::model::{natural_cmp, Project, StripReport, SymbolInst};
use openecraft_core::netlist::{as_drawn, opened_terminals, Connection, Netlist, PinRef};
use openecraft_core::plc;
use openecraft_core::report_queries::Reader;
use openecraft_core::strips::{self, ElementKind};
use openecraft_core::symbols::Func;
use openecraft_i18n::{tr, tr_const};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A row and where it leads.
type Row = (Vec<String>, Option<(usize, u64)>);

/// The rows of a strip with where each leads, and what they show beside the strip itself.
struct StripRows {
    strip: String,
    rows: Vec<Row>,
    /// The nets with the terminal sides apart whose connection points are named.
    nets: HashSet<usize>,
    /// The nets whose phase is the conductor of a terminal and whose PLC addresses are its own.
    fed: HashSet<usize>,
    /// The symbols (page, place) at the other end of a connection.
    ends: HashSet<(usize, usize)>,
}

/// The terminal diagram with what it was made from, for the next one.
struct Diagram {
    state: State,
    by_pin: ByPin,
    phases: Phases,
    addresses: Addresses,
    strips: Vec<StripRows>,
}

/// The PLC addresses by net ([`addresses_by_net`]).
type Addresses = HashMap<usize, String>;

/// What the rows of all strips show beside the strips.
struct Shows<'a> {
    wired: Wired<'a>,
    phases: &'a Phases,
    addresses: &'a Addresses,
}

/// The terminal diagram of the reader's project, from the one before where only device tags changed.
pub(super) fn terminal_diagram_kept(rd: &Reader) -> Table {
    const NAME: &str = "terminal_diagram";
    let before = rd.take_kept::<Diagram>(NAME).and_then(|mut d| d.follow(rd).then_some(d));
    let diagram = before.unwrap_or_else(|| Diagram::new(State::read(rd)));
    let table = table(&diagram.strips);
    rd.keep(NAME, diagram);
    table
}

pub(super) fn terminal_diagram(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Table {
    let nl = &*as_drawn(prj, nl);
    let (by_pin, phases, addresses) = (ByPin::new(conns), Phases::new(prj, nl), addresses_by_net(prj, nl));
    table(&strip_rows(prj, (nl, open), &Shows { wired: Wired { conns, by_pin: &by_pin }, phases: &phases, addresses: &addresses }, strips::strip_tags(prj)))
}

/// Whether the rows of a strip follow from what [`State::follow`] and [`StripRows`] know of: the nets of the state have
/// every terminal closed, a piece of a terminal brings the nets of another place, and a cable that shows the devices behind
/// its plugs names some that are not at its ends.
fn followed(prj: &Project) -> bool {
    opened_terminals(prj).next().is_none() && !prj.cables.iter().any(|c| c.connected_devices) && !prj.pages.iter().any(|p| p.symbols.iter().any(SymbolInst::is_piece))
}

impl Diagram {
    fn new(state: State) -> Diagram {
        let State { prj, netlist, open, connections, .. } = &state;
        let nl = as_drawn(prj, netlist);
        let (by_pin, phases, addresses) = (ByPin::new(connections), Phases::new(prj, &nl), addresses_by_net(prj, &nl));
        let made = || strip_rows(prj, (&nl, open), &Shows { wired: Wired { conns: connections, by_pin: &by_pin }, phases: &phases, addresses: &addresses }, strips::strip_tags(prj));
        let strips = frame::with_column_offsets(prj, made);
        drop(nl);
        Diagram { state, by_pin, phases, addresses, strips }
    }

    /// Goes on to the project of now; `false` when it has to be made anew.
    fn follow(&mut self, rd: &Reader) -> bool {
        let Some(changed) = self.state.follow(rd) else { return false };
        if changed.tags.is_empty() {
            return true;
        }
        let State { prj, netlist, open, connections, .. } = &self.state;
        if !followed(prj) {
            return false;
        }
        let (nets, mut fed) = (changed.nets(open), self.phases.follow(prj, netlist, &changed));
        let table = prj.symbol_table();
        if changed.symbols.iter().any(|&(page, sym)| plc::is_plc(&table, &prj.pages[page].symbols[sym])) {
            let before = std::mem::replace(&mut self.addresses, addresses_by_net(prj, netlist));
            fed.extend(before.keys().chain(self.addresses.keys()).filter(|n| before.get(n) != self.addresses.get(n)));
        }
        self.strips.retain(|s| !changed.tags.contains(&s.strip));
        let shows = |s: &StripRows| !s.nets.is_disjoint(&nets) || !s.fed.is_disjoint(&fed) || !s.ends.is_disjoint(&changed.named);
        // The strips with a changed tag that there are now, as `strips::strip_tags` finds them.
        let mut again: BTreeSet<String> = changed.tags.iter().filter(|t| prj.strips.contains_key(t.as_str())).cloned().collect();
        let symbols = changed.symbols.iter().map(|&(page, sym)| &prj.pages[page].symbols[sym]);
        again.extend(symbols.filter(|s| changed.tags.contains(&s.tag) && prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal)).map(|s| s.tag.clone()));
        again.extend(self.strips.iter().filter(|s| shows(s)).map(|s| s.strip.clone()));
        if again.is_empty() {
            return true;
        }
        self.strips.retain(|s| !again.contains(&s.strip));
        let shows = Shows { wired: Wired { conns: connections, by_pin: &self.by_pin }, phases: &self.phases, addresses: &self.addresses };
        let made = frame::with_column_offsets(prj, || strip_rows(prj, (netlist, open), &shows, again.into_iter().collect()));
        self.strips.extend(made);
        self.strips.sort_by(|a, b| natural_cmp(&a.strip, &b.strip));
        true
    }
}

/// The columns of a row.
const COLUMNS: usize = 15;

fn table(strips: &[StripRows]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Strip"), 0.8),
        (tr_const!("Terminal"), 0.7),
        (tr_const!("Level"), 0.4),
        (tr_const!("Jumper"), 0.5),
        (tr_const!("External (top)"), 3.0),
        (tr_const!("Internal (bottom)"), 3.0),
        (tr_const!("Potential"), 1.0),
        (tr_const!("Location"), 0.8),
        (tr_const!("Function text"), 1.6),
        (tr_const!("Jumper kind"), 0.8),
        (tr_const!("Conductor kind"), 0.5),
        (tr_const!("External wired"), 2.0),
        (tr_const!("Internal wired"), 2.0),
        (tr_const!("PLC address"), 0.8),
        (tr_const!("Terminal type"), 0.8),
    ]);
    t.other_tag_columns = vec![0, 4, 5, 11, 12];
    for (row, target) in strips.iter().flat_map(|s| &s.rows) {
        t.push(row.clone(), *target);
    }
    t
}

/// The rows of the strips `tags` this report lists, in their order. The pages, the nets and the connections are gone through once, not for
/// every strip and terminal.
fn strip_rows(prj: &Project, (nl, open): (&Netlist, &Netlist), Shows { wired, phases, addresses }: &Shows, mut tags: Vec<String>) -> Vec<StripRows> {
    tags.retain(|strip| prj.strip_listed(strip, StripReport::TerminalDiagram));
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let shown = Shown::new(prj, wired.conns);
    let mut targets = strips::NetTargets::showing(prj, open, &shown);
    let mut out = Vec::with_capacity(tags.len());
    for strip in tags {
        #[cfg(test)]
        super::kept::MADE.with(|m| m.set((m.get().0 + 1, m.get().1)));
        let mut read = StripRows { rows: Vec::new(), nets: HashSet::new(), fed: HashSet::new(), ends: HashSet::new(), strip };
        read.note(prj, nl, open, wired);
        let strip = &read.strip;
        let mut push = |row: Vec<String>, target| read.rows.push((row, target));
        let mut rows = strips::rows_of(strip, nl, &mut targets);
        let strip_jumpers = strips::strip_jumpers(prj, strip);
        // In the order of the strip on the rail, with its end brackets and end plates.
        for e in strips::strip_layout(prj, strip) {
            let accessory = |title: &str| {
                let mut v = vec![strip.clone(), title.to_string(), String::new(), String::new(), e.part.clone()];
                v.resize(COLUMNS, String::new());
                v
            };
            match &e.kind {
                ElementKind::Terminal(_) | ElementKind::Spare(_) => {
                    // Every level of a multi-level block, the bottom level first.
                    for label in e.designations() {
                        let Some(i) = rows.iter().position(|r| r.terminal.as_ref().map_or(r.label.as_str(), |t| t.key.as_str()) == label) else { continue };
                        let r = rows.remove(i);
                        let target = r.terminal.as_ref().map(|t| (t.page, t.id));
                        let jumper = if r.jumper > 0 { r.jumper.to_string() } else { String::new() };
                        let level = if e.levels.is_empty() { String::new() } else { r.level.to_string() };
                        let name = r.terminal.as_ref().map_or(r.label.clone(), |t| t.key.clone());
                        let phase = r.terminal.as_ref().and_then(|t| nl.pin_net.get(&(t.id, 0))).and_then(|n| phases.by_net.get(n)).map(String::as_str);
                        let [kind, conductor, ext_wired, int_wired] = terminal_extras(prj, &shown, wired, strip, &r, &strip_jumpers, phase);
                        let address = target.map(|(_, id)| address_at(addresses, nl, id)).unwrap_or_default();
                        let symbol = r.terminal.as_ref().map(|t| &prj.pages[t.page].symbols[t.sym]);
                        let open_mark = symbol.is_some_and(|s| s.opened).then(|| tr("(open)"));
                        let function_text = [r.function_text.as_str(), open_mark.unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
                        let terminal_type = symbol.map(|s| tr(strips::terminal_type(prj, s)).to_string()).unwrap_or_default();
                        push(vec![strip.clone(), name, level, jumper, r.external, r.internal, r.potential, r.location, function_text, kind, conductor, ext_wired, int_wired, address, terminal_type], target);
                    }
                }
                ElementKind::EndBracket => push(accessory(tr("End bracket")), None),
                ElementKind::EndPlate => push(accessory(tr("End plate")), None),
                ElementKind::Accessory(_) => push(accessory(tr("Accessory")), None),
            }
        }
        // Jumpers: part, length and the teeth to break off.
        for j in strip_jumpers {
            let level = if j.level > 1 { j.level.to_string() } else { String::new() };
            let mut row = vec![strip.clone(), strips::jumper_kind_title(j.kind).into(), level, j.number.to_string(), j.part.clone(), j.length_text(), String::new(), j.broken_text(), j.span_text()];
            row.resize(COLUMNS, String::new());
            push(row, None);
        }
        out.push(read);
    }
    out
}

impl StripRows {
    /// Notes the nets and the symbols the rows of the terminals name: those at every connection point of them.
    fn note(&mut self, prj: &Project, nl: &Netlist, open: &Netlist, wired: &Wired) {
        for t in strips::terminals(prj, &self.strip) {
            let points = prj.symbol(&prj.pages[t.page].symbols[t.sym].sym).map_or(0, |d| d.pins.len()).max(2);
            let pins: Vec<PinRef> = (0..points).map(|pin| PinRef { page: t.page, sym: t.sym, pin }).collect();
            self.nets.extend(pins.iter().filter_map(|p| open.pin_net.get(&(t.id, p.pin))));
            self.fed.extend(nl.pin_net.get(&(t.id, 0)));
            self.ends.extend(wired.at(&pins).into_iter().flat_map(|c| [c.a, c.b]).map(|p| (p.page, p.sym)));
        }
    }
}
