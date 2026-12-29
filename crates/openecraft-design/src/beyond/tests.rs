use super::*;
use crate::geom::p;
use crate::model::{SymbolInst, Wire};
use crate::netlist::Netlist;

struct Drawing(Project);

impl Drawing {
    fn sym(&mut self, key: &str, x: f32, y: f32, tag: &str, label: &str) {
        let def = self.0.symbol(key).unwrap();
        let id = self.0.new_id();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        self.0.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), label: label.into(), pins, ..Default::default() });
    }

    fn wire(&mut self, a: (f32, f32), b: (f32, f32)) -> u64 {
        let id = self.0.new_id();
        self.0.pages[0].wires.push(Wire { id, a: p(a.0, a.1), b: p(b.0, b.1), ..Default::default() });
        id
    }

    /// The tags beyond each wire of the net behind -F1 (its pin 2 at the bottom).
    fn beyond(&self) -> HashMap<u64, Option<Vec<String>>> {
        let nl = Netlist::build(&self.0, true);
        let sym = self.0.pages[0].symbols.iter().position(|s| s.tag == "-F1").unwrap();
        let s = &self.0.pages[0].symbols[sym];
        let pin = s.pins.iter().position(|x| x == "2").unwrap();
        let net = &nl.nets[nl.pin_net[&(s.id, pin)]];
        let tag = |p: PinRef| {
            let s = &self.0.pages[p.page].symbols[p.sym];
            if s.sym == "lamp" { vec![s.tag.clone()] } else { Vec::new() }
        };
        let add = |a: &mut Vec<String>, b: &Vec<String>| {
            a.extend(b.iter().cloned());
            a.sort();
            a.dedup();
        };
        Paths::new(&self.0, &Joints::new(&self.0), net).beyond(PinRef { page: 0, sym, pin }, tag, add).into_iter().map(|(w, v)| (w.1, v)).collect()
    }
}

fn some(tags: &[&str]) -> Option<Vec<String>> {
    Some(tags.iter().map(|t| t.to_string()).collect())
}

/// -F1 at the top, its load side at (100, 104); lamps -P1 to -P3 below at 100, 140 and 180.
fn drawing() -> Drawing {
    let mut d = Drawing(Project::default());
    d.sym("cb1", 100.0, 100.0, "-F1", "");
    for (i, x) in [100.0, 140.0, 180.0].into_iter().enumerate() {
        d.sym("lamp", x, 140.0, &format!("-P{}", i + 1), "");
    }
    d
}

#[test]
fn a_trunk_leads_to_all_and_a_branch_to_its_own() {
    let mut d = drawing();
    let trunk = d.wire((100.0, 104.0), (100.0, 136.0));
    // One wire along the lamps, met in the middle by the branch to -P2.
    let bar = d.wire((100.0, 110.0), (180.0, 110.0));
    let (p2, p3) = (d.wire((140.0, 110.0), (140.0, 136.0)), d.wire((180.0, 110.0), (180.0, 136.0)));
    let b = d.beyond();
    assert_eq!((&b[&trunk], &b[&bar]), (&some(&["-P1", "-P2", "-P3"]), &some(&["-P2", "-P3"])));
    assert_eq!((&b[&p2], &b[&p3]), (&some(&["-P2"]), &some(&["-P3"])));
}

#[test]
fn a_ring_has_no_far_side() {
    let mut d = drawing();
    let trunk = d.wire((100.0, 104.0), (100.0, 110.0));
    let ring = [d.wire((100.0, 110.0), (140.0, 110.0)), d.wire((140.0, 110.0), (140.0, 120.0)), d.wire((140.0, 120.0), (100.0, 120.0)), d.wire((100.0, 120.0), (100.0, 110.0))];
    let out = d.wire((140.0, 120.0), (140.0, 136.0));
    let b = d.beyond();
    assert_eq!((&b[&trunk], &b[&out]), (&some(&["-P2"]), &some(&["-P2"])));
    assert!(ring.iter().all(|w| b[w].is_none()));
}

#[test]
fn terminals_and_potential_points_lead_on() {
    let mut d = drawing();
    d.sym("term", 100.0, 120.0, "-X1", "1");
    let before = d.wire((100.0, 104.0), (100.0, 116.0));
    let after = d.wire((100.0, 124.0), (100.0, 136.0));
    let b = d.beyond();
    assert_eq!((&b[&before], &b[&after]), (&some(&["-P1"]), &some(&["-P1"])));
}

/// What hangs at another point of a busbar lies beyond the wire that feeds the bar.
#[test]
fn the_points_of_a_busbar_lead_on() {
    let mut d = drawing();
    d.sym("busbar_point_2", 100.0, 114.0, "-W1", "");
    d.sym("busbar_point", 140.0, 114.0, "-W1", "");
    let feed = d.wire((100.0, 104.0), (100.0, 110.0));
    let (p1, p2) = (d.wire((100.0, 118.0), (100.0, 136.0)), d.wire((140.0, 118.0), (140.0, 136.0)));
    let b = d.beyond();
    assert_eq!((&b[&feed], &b[&p1], &b[&p2]), (&some(&["-P1", "-P2"]), &some(&["-P1"]), &some(&["-P2"])));
}

/// 400 branches on one net: one pass, not one for each wire.
#[test]
fn many_branches_take_one_pass() {
    let mut d = Drawing(Project::default());
    d.sym("cb1", 100.0, 100.0, "-F1", "");
    d.wire((100.0, 104.0), (100.0, 110.0));
    for i in 0..400 {
        let x = 100.0 + 10.0 * i as f32;
        d.wire((x, 110.0), (x + 10.0, 110.0));
        d.wire((x + 10.0, 110.0), (x + 10.0, 136.0));
        d.sym("lamp", x + 10.0, 140.0, &format!("-P{i}"), "");
    }
    let nl = Netlist::build(&d.0, true);
    let s = &d.0.pages[0].symbols[0];
    let pin = s.pins.iter().position(|x| x == "2").unwrap();
    let (net, joints) = (&nl.nets[nl.pin_net[&(s.id, pin)]], Joints::new(&d.0));
    let start = std::time::Instant::now();
    let count = Paths::new(&d.0, &joints, net).beyond(PinRef { page: 0, sym: 0, pin }, |p| usize::from(p.sym != 0), |a, b| *a += b);
    assert_eq!(count.values().filter(|v| **v == Some(1)).count(), 401, "the branches and the last piece");
    assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_millis(300)), "{:?}", start.elapsed());
}
