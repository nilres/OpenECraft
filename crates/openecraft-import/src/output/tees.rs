//! Which way the tee junctions of a sheet lead, from the connections the source names.
//!
//! A tee says which arm its wires come from and in which order they go to the others; the program reads the connections
//! of a sheet from that. For each group of junctions that hang together the variants are looked for with which exactly
//! the connections of the source come out. A group without such variants keeps the usual one.

use super::junctions::{direction, opposite, DIRECTIONS};
use crate::union::Union;
use super::path::inside;
use super::{key, mm, At, Writer};
use crate::model::{Function, Node};
use openecraft_core::model::{Junction, JunctionKind, TeeDir};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The usual variant first: it stays where others lead to the same.
const VARIANTS: [u8; 4] = [3, 4, 1, 2];
/// Up to so many tees all variants are tried together, with more one after the other.
const ALL_TOGETHER: usize = 6;

type Pair = (usize, usize);

fn pair(a: usize, b: usize) -> Pair {
    (a.min(b), a.max(b))
}

/// The arms beside the stem.
fn sides(stem: TeeDir) -> (TeeDir, TeeDir) {
    match stem {
        TeeDir::Up | TeeDir::Down => (TeeDir::Left, TeeDir::Right),
        TeeDir::Left | TeeDir::Right => (TeeDir::Up, TeeDir::Down),
    }
}

fn arms(j: &Junction) -> Vec<TeeDir> {
    if j.kind == JunctionKind::Tee {
        let (a, b) = sides(j.dir);
        return vec![j.dir, a, b];
    }
    vec![TeeDir::Up, TeeDir::Down, TeeDir::Left, TeeDir::Right]
}

/// The arms a junction joins, from one to the other.
fn links(j: &Junction, variant: u8) -> Vec<(TeeDir, TeeDir)> {
    if j.kind == JunctionKind::Tee {
        let (stem, (a, b)) = (j.dir, sides(j.dir));
        return match variant {
            1 => vec![(a, b), (a, stem)],
            2 => vec![(b, a), (b, stem)],
            4 => vec![(stem, b), (stem, a)],
            _ => vec![(stem, a), (stem, b)],
        };
    }
    let line = if matches!(j.dir, TeeDir::Up | TeeDir::Down) { TeeDir::Up } else { TeeDir::Left };
    let (other, (a, b)) = (opposite(line), sides(line));
    if variant == 1 { vec![(line, other), (line, b), (other, a)] } else { vec![(line, other), (line, a), (other, b)] }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Spot {
    Arm(usize, TeeDir),
    At(At),
}

/// The junctions of a sheet with what their arms lead to.
struct Traced<'a> {
    tees: &'a [Junction],
    variants: Vec<u8>,
    /// The piece of wire an arm is on.
    piece: HashMap<(usize, TeeDir), usize>,
    arms: HashMap<usize, Vec<(usize, TeeDir)>>,
    /// Connection points on a piece, from the top left.
    pins: HashMap<usize, Vec<usize>>,
}

impl Traced<'_> {
    /// The connection points behind an arm.
    fn beyond(&self, tee: usize, arm: TeeDir, path: &mut Vec<usize>, out: &mut Vec<usize>) {
        let Some(piece) = self.piece.get(&(tee, arm)) else { return };
        if let Some(pins) = self.pins.get(piece) {
            out.push(pins[0]);
            return;
        }
        for &(next, entry) in &self.arms[piece] {
            if next == tee || path.contains(&next) {
                continue;
            }
            path.push(next);
            for (a, b) in links(&self.tees[next], self.variants[next]) {
                if a == entry {
                    self.beyond(next, b, path, out);
                } else if b == entry {
                    self.beyond(next, a, path, out);
                }
            }
            path.pop();
        }
    }

    /// How many connections of a group are missing or too many with the variants set.
    fn wrong(&self, group: &[usize], chained: &BTreeSet<Pair>, wanted: &BTreeSet<Pair>, known: &HashSet<usize>) -> usize {
        let mut found = chained.clone();
        for &tee in group {
            for (a, b) in links(&self.tees[tee], self.variants[tee]) {
                let mut ends = [Vec::new(), Vec::new()];
                for (arm, out) in [a, b].into_iter().zip(&mut ends) {
                    self.beyond(tee, arm, &mut vec![tee], out);
                }
                found.extend(ends[0].iter().flat_map(|&x| ends[1].iter().map(move |&y| pair(x, y))).filter(|(x, y)| x != y));
            }
        }
        found.retain(|(x, y)| known.contains(x) && known.contains(y));
        found.symmetric_difference(wanted).count()
    }

    /// Sets the tees `free` to the variants with which the connections of the group come out, or most of them; says how
    /// many are wrong then.
    fn solve(&mut self, free: &[usize], wrong: impl Fn(&Self) -> usize) -> usize {
        if free.len() <= ALL_TOGETHER {
            let mut best = (usize::MAX, self.variants.clone());
            for mut n in 0..VARIANTS.len().pow(free.len() as u32) {
                for &tee in free.iter().rev() {
                    self.variants[tee] = VARIANTS[n % VARIANTS.len()];
                    n /= VARIANTS.len();
                }
                let now = wrong(self);
                if now < best.0 {
                    best = (now, self.variants.clone());
                }
                if now == 0 {
                    break;
                }
            }
            self.variants = best.1;
            return best.0;
        }
        for &tee in free {
            self.variants[tee] = VARIANTS[0];
        }
        let mut best = wrong(self);
        for _ in 0..4 {
            let before = best;
            for &tee in free {
                let mut kept = self.variants[tee];
                for v in VARIANTS {
                    self.variants[tee] = v;
                    let now = wrong(self);
                    if now < best {
                        (best, kept) = (now, v);
                    }
                }
                self.variants[tee] = kept;
            }
            if best == 0 || best == before {
                break;
            }
        }
        best
    }
}

impl Writer<'_> {
    /// `drawn`: the connections the source draws.
    pub(super) fn choose_tees(&mut self, number: usize, drawn: &[(Node, Node)]) {
        let mut nodes: Vec<(At, Node)> = self.pins.iter().filter_map(|n| self.pin_at.get(n).filter(|(page, _)| *page == number).map(|(_, q)| (*q, n.clone()))).collect();
        nodes.sort_by_cached_key(|(q, n)| (q.1, q.0, format!("('{}', {})", n.0, n.1)));
        let occupied: HashSet<At> = nodes.iter().map(|(q, _)| *q).collect();
        // Without a variant it is a point its wires gave no kind.
        let is_tee = |j: &Junction| j.variant != 0 && matches!(j.kind, JunctionKind::Tee | JunctionKind::Crossing);
        let page = &self.pages[number];
        let places: Vec<usize> = (0..page.junctions.len()).filter(|&i| is_tee(&page.junctions[i]) && !occupied.contains(&key(page.junctions[i].pos))).collect();
        let tees: Vec<Junction> = places.iter().map(|&i| page.junctions[i].clone()).collect();
        let mut confirmed: HashSet<At> = HashSet::new();
        if !tees.is_empty() {
            let mut traced = self.traced(number, &tees, &nodes);
            let numbers: HashMap<&Node, usize> = nodes.iter().enumerate().map(|(i, (_, n))| (n, i)).collect();
            let wanted: BTreeSet<Pair> = drawn.iter().filter_map(|(a, b)| Some(pair(*numbers.get(a)?, *numbers.get(b)?))).collect();
            for group in groups(&traced) {
                let pieces: BTreeSet<usize> = group.iter().flat_map(|&i| DIRECTIONS.map(|d| (i, d))).filter_map(|arm| traced.piece.get(&arm).copied()).collect();
                let chains: Vec<&Vec<usize>> = pieces.iter().filter_map(|p| traced.pins.get(p)).collect();
                let pins: HashSet<usize> = chains.iter().copied().flatten().copied().collect();
                let wanted: BTreeSet<Pair> = wanted.iter().copied().filter(|(a, b)| pins.contains(a) && pins.contains(b)).collect();
                if wanted.is_empty() {
                    self.count("tees without a connection of the source");
                    continue;
                }
                let known: HashSet<usize> = wanted.iter().flat_map(|&(a, b)| [a, b]).collect();
                // Where a wire goes from a named point, no connection of the source says.
                let named = |p: &usize| self.definition(&nodes[*p].1 .0).is_some_and(|d| matches!(d.function, Function::Potential | Function::Interruption));
                if pins.difference(&known).any(named) {
                    self.count("tees at a named point without a connection");
                    continue;
                }
                let chained: BTreeSet<Pair> = chains.iter().flat_map(|c| c.windows(2).map(|p| pair(p[0], p[1]))).collect();
                let free: Vec<usize> = group.iter().copied().filter(|&i| tees[i].kind == JunctionKind::Tee).collect();
                let before = traced.variants.clone();
                let usual = traced.wrong(&group, &chained, &wanted, &known);
                let left = traced.solve(&free, |t| t.wrong(&group, &chained, &wanted, &known));
                if left == 0 {
                    confirmed.extend(group.iter().map(|&i| key(tees[i].pos)));
                } else {
                    if left >= usual {
                        traced.variants = before;
                    }
                    self.count("tees that fit no variant");
                }
            }
            for (&place, variant) in places.iter().zip(&traced.variants) {
                self.pages[number].junctions[place].variant = *variant;
            }
        }
        // Without its junction the ends of the wires meet at the place all the same.
        if self.src.confirmed_tees_only && !tees.is_empty() {
            self.pages[number].junctions.retain(|j| !is_tee(j) || confirmed.contains(&key(j.pos)));
        } else if self.src.confirmed_tees_only {
            self.pages[number].junctions.retain(|j| !is_tee(j));
        }
    }

    fn traced<'t>(&self, number: usize, tees: &'t [Junction], nodes: &[(At, Node)]) -> Traced<'t> {
        let at: HashMap<At, usize> = tees.iter().enumerate().map(|(i, j)| (key(j.pos), i)).collect();
        let lines: Vec<(At, At)> = self.pages[number].wires.iter().map(|w| (key(w.a), key(w.b))).collect();
        let spot = |q: At, to: At| match (at.get(&q), direction(q, to)) {
            (Some(&i), Some(d)) if arms(&tees[i]).contains(&d) => Spot::Arm(i, d),
            _ => Spot::At(q),
        };
        let mut joined = Union::default();
        for &(a, b) in &lines {
            let mut cuts = vec![a, b];
            cuts.extend(at.keys().copied().chain(lines.iter().flat_map(|l| [l.0, l.1])).filter(|&q| inside(q, a, b)));
            let along = |q: At| (mm(q.0) - mm(a.0)) * (mm(b.0) - mm(a.0)) + (mm(q.1) - mm(a.1)) * (mm(b.1) - mm(a.1));
            cuts.sort_by(|&x, &y| along(x).total_cmp(&along(y)));
            cuts.dedup();
            for c in cuts.windows(2) {
                joined.join(spot(c[0], c[1]), spot(c[1], c[0]));
            }
        }
        let mut pins: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, (q, _)) in nodes.iter().enumerate() {
            if joined.knows(&Spot::At(*q)) {
                pins.entry(joined.root(Spot::At(*q))).or_default().push(i);
            }
        }
        let mut traced = Traced { tees, variants: tees.iter().map(|j| j.variant).collect(), piece: HashMap::new(), arms: HashMap::new(), pins };
        for (i, j) in tees.iter().enumerate() {
            for d in arms(j) {
                if joined.knows(&Spot::Arm(i, d)) {
                    let piece = joined.root(Spot::Arm(i, d));
                    traced.piece.insert((i, d), piece);
                    traced.arms.entry(piece).or_default().push((i, d));
                }
            }
        }
        traced
    }
}

/// The junctions that hang together by wires without a connection point.
fn groups(traced: &Traced) -> Vec<Vec<usize>> {
    let mut joined = Union::default();
    for (piece, arms) in &traced.arms {
        if !traced.pins.contains_key(piece) {
            for p in arms.windows(2) {
                joined.join(p[0].0, p[1].0);
            }
        }
    }
    let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut first: HashMap<usize, usize> = HashMap::new();
    for i in 0..traced.tees.len() {
        let root = joined.root(i);
        out.entry(*first.entry(root).or_insert(i)).or_default().push(i);
    }
    out.into_values().collect()
}
