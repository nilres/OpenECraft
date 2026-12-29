//! Conductors in parallel: several cores, wires or cables between the same two connection points
//! carry the current together where they are alike (IEC 60364-4-43, 433.4).

use super::*;
use crate::netlist::ConnectionKey;

/// The conductors that share the current of a wire or cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Share {
    /// So many alike, itself among them.
    Alike(usize),
    /// Of different cross-sections or lengths: how the current divides is not known.
    Uneven,
}

/// The connections by their two ends.
pub(super) struct Parallel<'a> {
    prj: &'a Project,
    conns: &'a [Connection],
    ends: HashMap<ConnectionKey, Vec<usize>>,
    /// The connections over each wire; only where some are in parallel.
    over: HashMap<(usize, u64), Vec<usize>>,
}

impl<'a> Parallel<'a> {
    pub fn new(prj: &'a Project, conns: &'a [Connection]) -> Parallel<'a> {
        let mut ends: HashMap<ConnectionKey, Vec<usize>> = HashMap::new();
        for (i, k) in conns.iter().enumerate().filter(|(_, k)| k.joint.is_empty()) {
            ends.entry(k.key).or_default().push(i);
        }
        ends.retain(|_, on| on.len() > 1);
        let mut over: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
        if !ends.is_empty() {
            for (i, k) in conns.iter().enumerate() {
                k.wires.iter().for_each(|w| over.entry(*w).or_default().push(i));
            }
        }
        Parallel { prj, conns, ends, over }
    }

    fn length(&self, k: &Connection) -> Option<f32> {
        self.prj.cable(&k.cable).map(|c| c.length)
    }

    fn alike(&self, on: &[usize]) -> Share {
        let first = &self.conns[on[0]];
        let same = |k: &Connection| crate::production::cross_section_mm2(&k.cross_section) == crate::production::cross_section_mm2(&first.cross_section) && self.length(k) == self.length(first);
        if on.iter().all(|&i| same(&self.conns[i])) { Share::Alike(on.len()) } else { Share::Uneven }
    }

    /// The conductors in parallel with the wire, where all that runs over it is between the same two points.
    pub fn wire(&self, wire: (usize, u64)) -> Option<Share> {
        let key = self.conns[*self.over.get(&wire)?.first()?].key;
        self.over[&wire].iter().all(|&i| self.conns[i].key == key).then(|| self.ends.get(&key).map(|on| self.alike(on)))?
    }

    /// The cores in parallel with each core of the cable with the connections `on` but the protective conductor, its
    /// own or those of other cables. `None`: there is none.
    pub fn cable(&self, on: &[&Connection]) -> Option<Share> {
        if self.ends.is_empty() {
            return None;
        }
        let mut share: Option<Option<Share>> = None;
        for k in on.iter().filter(|k| !crate::potentials::is_protective(self.prj, &k.net)) {
            let here = self.ends.get(&k.key).map(|on| self.alike(on));
            match share {
                None => share = Some(here),
                Some(x) if x == here => {}
                Some(_) => return Some(Share::Uneven),
            }
        }
        share.flatten()
    }
}

/// The wire is part of a ring, or beside another way between the same points: how the current divides
/// is not known.
pub(super) fn in_a_ring(prj: &Project, net: &Net, wire: (usize, u64)) -> bool {
    crate::wirenum::cut(prj, net, wire).is_some_and(|sides| sides.iter().any(|(a, b)| a.iter().any(|p| b.contains(p))))
}
