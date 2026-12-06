//! Assemblies of the panel layout (IEC 61439): each line-up of enclosures with the
//! ratings its manufacturer declares on its left enclosure ([`AssemblyRatings`]),
//! verified against the mains it is built into. The rated current InA against the
//! current that can flow in (its incoming protective devices, otherwise the protective
//! device upstream or the supply) and the rated currents of its incoming devices, the
//! outgoing circuits with the rated diversity factor against InA, the short-circuit
//! ratings Icw, Ipk and Icc against the short-circuit currents at the incoming
//! terminals and on its busbars.

use crate::electrical::circuits;
use crate::issue::{Issue, Severity};
use crate::model::panel::{AssemblyRatings, ItemKind};
use crate::model::Project;
use crate::netlist::{Connection, Netlist};
use crate::protection::Protection;
use crate::shortcircuit::{at_bars, faults, Bars};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// A line-up of enclosures (or one enclosure) as an assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    /// The enclosures from the left; the ratings are those of the first.
    pub enclosures: Vec<usize>,
    /// The names of the enclosures, "+A1, +A2".
    pub name: String,
    pub ratings: AssemblyRatings,
    /// The devices placed in it.
    pub devices: BTreeSet<String>,
}

/// The assemblies of the layout: its line-ups of cabinets and open mounting
/// assemblies, rooms left out.
pub fn assemblies(prj: &Project) -> Vec<Assembly> {
    let es = &prj.layout.enclosures;
    crate::panel::lineups(&prj.layout)
        .into_iter()
        .filter(|lu| lu.first().is_some_and(|&i| !es[i].is_room()))
        .map(|lu| Assembly {
            name: lu.iter().map(|&i| es[i].name.as_str()).collect::<Vec<_>>().join(", "),
            ratings: es[lu[0]].ratings.clone(),
            devices: lu.iter().flat_map(|&i| &es[i].items).filter(|it| it.kind == ItemKind::Device && !it.tag.is_empty()).map(|it| it.tag.clone()).collect(),
            enclosures: lu,
        })
        .collect()
}

/// The index of the enclosure whose ratings hold for the enclosure `ei`: the left one
/// of its line-up.
pub fn rated_enclosure(prj: &Project, ei: usize) -> usize {
    crate::panel::lineup_of(&prj.layout, ei).first().copied().unwrap_or(ei)
}

/// What an assembly is built into: its circuits and the short-circuit currents.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verification {
    /// The protective devices at the incoming terminals with their rated current, A:
    /// the top circuits of the assembly that feed others, when they feed more circuits
    /// than are fed beside them; none when its circuits are fed directly.
    pub incoming: Vec<(String, f32)>,
    /// What limits the current flowing in, with its rated current, A: the incoming
    /// protective devices, otherwise those upstream or the supply (empty name).
    pub inflow: Option<(Vec<String>, f32)>,
    /// The outgoing circuits with the rated current of their protective device, A.
    pub outgoing: Vec<(String, f32)>,
    /// The diversity factor of the outgoing circuits.
    pub diversity: f32,
    /// The current of the outgoing circuits with it, A.
    pub load: f32,
    /// The highest short-circuit current and its peak at the incoming terminals and
    /// on the busbars, A; `None`: no circuits of the mains in the assembly.
    pub ik: Option<(f32, f32)>,
    /// The short-circuit protective device at or upstream of the incoming terminals.
    pub scpd: Option<(String, Protection)>,
}

/// The verification data of each assembly of `list`.
pub fn verify(prj: &Project, nl: &Netlist, conns: &[Connection], list: &[Assembly]) -> Vec<Verification> {
    let cs = circuits(prj, nl);
    let fs = faults(prj, nl, conns);
    let s = &prj.electrical.supply;
    // The busbar systems of every assembly, with the short-circuit currents at them.
    let (mut bars, mut of) = (Vec::new(), Vec::new());
    for u in crate::panel::busbars::uses(prj, nl) {
        if let Some(k) = list.iter().position(|a| a.enclosures.contains(&u.enclosure)) {
            bars.push(Bars { place: list[k].name.clone(), part: u.part, nets: u.conductors, devices: u.devices, incoming: u.incoming });
            of.push(k);
        }
    }
    let at = at_bars(prj, nl, conns, &bars);
    list.iter()
        .enumerate()
        .map(|(k, a)| {
            let inside = |i: usize| a.devices.contains(&cs[i].device);
            let own: Vec<usize> = (0..cs.len()).filter(|&i| inside(i)).collect();
            let top: Vec<usize> = own.iter().copied().filter(|&i| cs[i].parent.is_none_or(|p| !inside(p))).collect();
            // The top circuit each one is fed through.
            let root = |mut i: usize| {
                for _ in 0..cs.len() {
                    match cs[i].parent.filter(|&p| inside(p)) {
                        Some(p) => i = p,
                        None => break,
                    }
                }
                i
            };
            let fed: Vec<usize> = top.iter().map(|&t| own.iter().filter(|&&j| j != t && root(j) == t).count()).collect();
            let beside = fed.iter().filter(|n| **n == 0).count();
            let incoming: Vec<usize> = if fed.iter().sum::<usize>() > beside { top.iter().zip(&fed).filter(|(_, n)| **n > 0).map(|(t, _)| *t).collect() } else { Vec::new() };
            let outgoing: Vec<usize> =
                own.iter().copied().filter(|&i| !incoming.contains(&i) && cs[i].parent.is_none_or(|p| !inside(p) || incoming.contains(&p))).collect();
            let mut parents: Vec<usize> = top.iter().filter_map(|&i| cs[i].parent).collect();
            parents.sort();
            parents.dedup();
            let inflow = if !incoming.is_empty() {
                Some((incoming.iter().map(|&i| cs[i].device.clone()).collect(), incoming.iter().map(|&i| cs[i].protection.rated).sum()))
            } else if !parents.is_empty() {
                Some((parents.iter().map(|&p| cs[p].device.clone()).collect(), parents.iter().map(|&p| cs[p].protection.rated).sum()))
            } else if !top.is_empty() && s.rated_current > 0.0 {
                Some((Vec::new(), s.rated_current))
            } else {
                None
            };
            let rated = |list: &[usize]| -> Vec<(String, f32)> { list.iter().map(|&i| (cs[i].device.clone(), cs[i].protection.rated)).collect() };
            let diversity = if a.ratings.diversity > 0.0 { a.ratings.diversity.min(1.0) } else { crate::loads::rated_diversity(outgoing.len()) };
            let max_by_rated = |list: &[usize]| list.iter().copied().max_by(|&x, &y| cs[x].protection.rated.total_cmp(&cs[y].protection.rated));
            let at_terminals: &[usize] = if incoming.is_empty() { &top } else { &incoming };
            let on_bars = of.iter().zip(&at).filter(|(o, _)| **o == k).filter_map(|(_, b)| b.as_ref()).map(|b| (b.ik_max, b.ip));
            Verification {
                incoming: rated(&incoming),
                inflow,
                load: outgoing.iter().fold(0.0, |sum, &i| sum + cs[i].protection.rated) * diversity,
                outgoing: rated(&outgoing),
                diversity,
                ik: at_terminals.iter().map(|&i| (fs[i].ik_max, fs[i].ip)).chain(on_bars).reduce(|x, y| (x.0.max(y.0), x.1.max(y.1))),
                scpd: max_by_rated(&incoming).or_else(|| max_by_rated(&parents)).map(|i| (cs[i].device.clone(), cs[i].protection.clone())),
            }
        })
        .collect()
}

fn amps(a: f32) -> String {
    format!("{a:.0}")
}

fn ka(a: f32) -> String {
    format!("{:.1}", a / 1000.0)
}

/// Where a message about the assembly points to: a symbol of an incoming device,
/// otherwise of any of its devices.
fn target(prj: &Project, a: &Assembly, v: &Verification) -> Option<(usize, u64)> {
    let find = |tag: &str| prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().find(|s| s.tag == tag).map(|s| (pi, s.id)));
    v.incoming.iter().find_map(|i| find(&i.0)).or_else(|| a.devices.iter().find_map(|d| find(d)))
}

/// Check messages: the declared ratings of each assembly against its mains.
pub fn problems(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Vec<Issue> {
    let list: Vec<Assembly> = assemblies(prj).into_iter().filter(|a| !a.ratings.is_default()).collect();
    if list.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (a, v) in list.iter().zip(verify(prj, nl, conns, &list)) {
        let r = &a.ratings;
        let at = target(prj, a, &v);
        if r.current > 0.0 {
            let incoming = v.incoming.iter().fold(0.0, |sum, i| sum + i.1);
            if !v.incoming.is_empty() && r.current > incoming + 0.5 {
                let tags: Vec<&str> = v.incoming.iter().map(|i| i.0.as_str()).collect();
                out.push(crate::issue!(
                    Severity::Warning,
                    at,
                    "{}: rated current of the assembly {} A above the rated current of its incoming devices {} ({} A)",
                    a.name,
                    amps(r.current),
                    tags.join(", "),
                    amps(incoming)
                ));
            }
            match &v.inflow {
                Some((tags, i)) if *i > r.current + 0.5 && tags.is_empty() => out.push(crate::issue!(
                    Severity::Warning,
                    at,
                    "{}: the supply delivers {} A, above the rated current of the assembly {} A, and no protective device limits it",
                    a.name,
                    amps(*i),
                    amps(r.current)
                )),
                Some((tags, i)) if *i > r.current + 0.5 => out.push(crate::issue!(
                    Severity::Warning,
                    at,
                    "{}: {} let {} A flow in, above the rated current of the assembly {} A",
                    a.name,
                    tags.join(", "),
                    amps(*i),
                    amps(r.current)
                )),
                _ => {}
            }
            if v.load > r.current + 0.5 {
                out.push(crate::issue!(
                    Severity::Warning,
                    at,
                    "{}: the {} outgoing circuits take {} A with the diversity factor {}, above the rated current of the assembly {} A",
                    a.name,
                    v.outgoing.len(),
                    amps(v.load),
                    format!("{}", v.diversity),
                    amps(r.current)
                ));
            }
        }
        let Some((ik, ip)) = v.ik else { continue };
        if r.icw <= 0.0 && r.icc <= 0.0 {
            out.push(crate::issue!(
                Severity::Info,
                at,
                "{}: neither a rated short-time withstand current (Icw) nor a rated conditional short-circuit current (Icc) is declared",
                a.name
            ));
        }
        if r.icw > 0.0 {
            let (icw, t) = (r.icw * 1000.0, r.icw_seconds());
            let withstands = icw * icw * t;
            match v.scpd.as_ref().and_then(|(tag, p)| Some((tag, p.energy(ik)?))) {
                Some((tag, e)) if e > withstands => out.push(crate::issue!(
                    Severity::Error,
                    at,
                    "{}: {} lets through {} A²s at {} kA, the assembly withstands {} A²s (Icw {} kA for {} s)",
                    a.name,
                    tag,
                    format!("{e:.0}"),
                    ka(ik),
                    format!("{withstands:.0}"),
                    ka(icw),
                    format!("{t}")
                )),
                None if ik > icw + 0.5 => out.push(crate::issue!(
                    Severity::Error,
                    at,
                    "{}: short-circuit current {} kA at the incoming terminals above the rated short-time withstand current of the assembly {} kA",
                    a.name,
                    ka(ik),
                    ka(icw)
                )),
                _ => {}
            }
        }
        if r.ipk > 0.0 && ip > r.ipk * 1000.0 + 0.5 {
            out.push(crate::issue!(
                Severity::Error,
                at,
                "{}: peak short-circuit current {} kA above the rated peak withstand current of the assembly {} kA",
                a.name,
                ka(ip),
                ka(r.ipk * 1000.0)
            ));
        }
        if r.icc > 0.0 {
            if ik > r.icc * 1000.0 + 0.5 {
                out.push(crate::issue!(
                    Severity::Error,
                    at,
                    "{}: short-circuit current {} kA at the incoming terminals above the rated conditional short-circuit current of the assembly {} kA",
                    a.name,
                    ka(ik),
                    ka(r.icc * 1000.0)
                ));
            }
            match &v.scpd {
                None => out.push(crate::issue!(
                    Severity::Warning,
                    at,
                    "{}: the rated conditional short-circuit current holds with a short-circuit protective device, but none is at or upstream of the incoming terminals",
                    a.name
                )),
                Some((tag, p)) if r.icc_protection > 0.0 && p.rated > r.icc_protection + 0.5 => out.push(crate::issue!(
                    Severity::Error,
                    at,
                    "{}: {} is rated {} A, the rated conditional short-circuit current of the assembly holds for protective devices up to {} A",
                    a.name,
                    tag,
                    amps(p.rated),
                    amps(r.icc_protection)
                )),
                _ => {}
            }
        }
    }
    out
}

/// The rating plate of each assembly (IEC 61439-2, 6.1) with what it is built into.
pub fn plate(prj: &Project, nl: &Netlist, conns: &[Connection]) -> crate::table::Table {
    use openecraft_i18n::tr_const;
    let mut t = crate::table::Table::with_widths(&[
        (tr_const!("Assembly"), 1.0),
        (tr_const!("Rated voltage (V)"), 0.6),
        (tr_const!("Frequency (Hz)"), 0.5),
        (tr_const!("InA (A)"), 0.5),
        (tr_const!("RDF"), 0.4),
        (tr_const!("Icw (kA)"), 0.6),
        (tr_const!("Ipk (kA)"), 0.5),
        (tr_const!("Icc (kA)"), 0.6),
        (tr_const!("Degree of protection"), 0.6),
        (tr_const!("Form of separation"), 0.6),
        (tr_const!("Incoming"), 1.0),
        (tr_const!("Outgoing circuits (A)"), 0.8),
        (tr_const!("Ik max (kA)"), 0.5),
        (tr_const!("ip (kA)"), 0.5),
    ]);
    let list = assemblies(prj);
    let dash = || "–".to_string();
    let num = |v: f32, f: &dyn Fn(f32) -> String| if v > 0.0 { f(v) } else { dash() };
    let s = &prj.electrical.supply;
    for (a, v) in list.iter().zip(verify(prj, nl, conns, &list)) {
        let r = &a.ratings;
        let icw = num(r.icw, &|x| tr_fmt!("{} for {} s", format!("{x}"), format!("{}", r.icw_seconds())));
        let icc = num(r.icc, &|x| if r.icc_protection > 0.0 { tr_fmt!("{} (protective device up to {} A)", format!("{x}"), amps(r.icc_protection)) } else { format!("{x}") });
        let incoming: Vec<String> = v.incoming.iter().map(|(tag, i)| format!("{tag} {} A", amps(*i))).collect();
        // The forms of separation of its sections (`crate::panel::separation`).
        let mut forms = Vec::new();
        for f in a.enclosures.iter().filter_map(|&ei| prj.layout.enclosures[ei].separation) {
            if !forms.contains(&f) {
                forms.push(f);
            }
        }
        let forms: Vec<String> = forms.into_iter().map(|f| f.title()).collect();
        let outgoing = if v.outgoing.is_empty() { dash() } else { tr_fmt!("{} × RDF {} = {}", amps(v.outgoing.iter().fold(0.0, |sum, o| sum + o.1)), format!("{}", v.diversity), amps(v.load)) };
        t.push(
            vec![
                a.name.clone(),
                num(s.voltage, &|x| format!("{x:.0}")),
                num(s.frequency, &|x| format!("{x:.0}")),
                num(r.current, &amps),
                if r.diversity > 0.0 { format!("{}", r.diversity) } else { tr("by table 101").to_string() },
                icw,
                num(r.ipk, &|x| format!("{x}")),
                icc,
                if r.ip.trim().is_empty() { dash() } else { r.ip.trim().to_string() },
                if forms.is_empty() { dash() } else { forms.join(", ") },
                if incoming.is_empty() { dash() } else { incoming.join(", ") },
                outgoing,
                v.ik.map(|x| ka(x.0)).unwrap_or_else(dash),
                v.ik.map(|x| ka(x.1)).unwrap_or_else(dash),
            ],
            None,
        );
    }
    t
}

#[cfg(test)]
mod tests;
