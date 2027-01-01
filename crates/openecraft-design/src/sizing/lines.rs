//! The voltage drop from the supply to a load, added over the cables that lie in series. Where several ways lead to
//! the load (star-delta, two supplies) the one with the highest drop counts, never their sum. A transformer, a power
//! supply and a converter are the load of the cables in front of them: behind them it starts anew.

use super::draws::{Core, Draw, Found, Open, Search};
use super::*;

/// The highest voltage drop from the supply to a load at the end of a cable, over several cables or over protective
/// devices.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub load: String,
    pub volts: f32,
    /// Of the voltage of the load.
    pub percent: f32,
    /// What the cable itself has of it.
    pub own: f32,
    /// The cables in front of it, from the supply on.
    pub before: Vec<String>,
}

/// By load the voltage drop of a cable on the conductors to it (%) and the voltage of the load.
type Shares<'a> = BTreeMap<&'a str, (f32, f32)>;

/// What a cable adds to the lines over it.
pub(super) struct Leg<'a> {
    /// Its place in the list of the cables.
    pub place: usize,
    pub tag: &'a str,
    entered: HashSet<(PinRef, PinRef)>,
    crossed: HashSet<(PinRef, PinRef)>,
    /// Without the loads known only by an upper limit.
    known: Shares<'a>,
    most: Shares<'a>,
    /// Loads behind protective devices are among them.
    past: bool,
}

impl<'a> Leg<'a> {
    /// The cable `tag` with the connections `on` and the loads `found` behind it, or those behind its protective devices
    /// too; `part`: the voltage drop (%) of a current of a load. None where it is not known which side feeds it.
    pub fn of(prj: &Project, search: &Search<'a>, (place, tag): (usize, &'a str), on: &[&'a Connection], found: &Found<'a>, part: &dyn Fn(&Draw<'a>, f32) -> f32) -> Option<Leg<'a>> {
        let behind = found.open.iter().any(|o| o.0 == Open::Behind).then(|| search.behind_devices(tag, on));
        let (past, found) = (behind.is_some(), behind.as_ref().unwrap_or(found));
        // Behind protective devices on three phases the loads are taken to be spread over them.
        let evenly = past && search.on_three_phases(on);
        if found.undirected || !found.against.is_empty() {
            return None;
        }
        let shares = |bound: bool| {
            let draws = found.draws.iter().filter(|d| bound || !d.bound).cloned().collect();
            shares(prj, &Found { draws, ahead: found.ahead.clone(), ..Default::default() }, past, evenly, part)
        };
        Some(Leg { place, tag, entered: found.entered.clone(), crossed: found.crossed.clone(), known: shares(false), most: shares(true), past })
    }
}

/// Behind protective devices the loads count together with the diversity factor and with no more than the device in
/// front of the cable lets through, as in the load calculation; each at least with its own current.
fn shares<'a>(prj: &Project, found: &Found<'a>, past: bool, evenly: bool, part: &dyn Fn(&Draw<'a>, f32) -> f32) -> Shares<'a> {
    let mut out = Shares::new();
    for core in found.draws.iter().flat_map(|d| d.cores.iter().copied()).collect::<BTreeSet<Core>>() {
        let counted = found.counted(core, part);
        let current: f32 = counted.iter().map(|x| x.1).sum();
        let ahead = found.ahead.get(&core).copied().unwrap_or(f32::INFINITY);
        let together = if past && counted.len() > 1 { crate::electrical::diversity(&prj.electrical, counted.len()).min(ahead / current) } else { 1.0 };
        // The neutral of three phases loaded alike carries nothing back.
        let one_way = |d: &Draw| if evenly && d.cores.len() == 1 { 0.5 } else { 1.0 };
        let sum: f32 = counted.iter().map(|(d, i)| part(d, *i) * one_way(d)).sum::<f32>() * together;
        for d in found.draws.iter().filter(|d| d.cores.contains(&core)) {
            let Some(volts) = d.voltage else { continue };
            let percent = part(d, d.current.min(ahead)).max(sum);
            if percent > out.get(d.tag).map_or(0.0, |x| x.0) {
                out.insert(d.tag, (percent, volts));
            }
        }
    }
    out
}

struct Lines<'a> {
    legs: Vec<Leg<'a>>,
    /// The legs in front of each.
    before: Vec<BTreeSet<usize>>,
}

/// The sum up to and with a leg and the one before it; None while it is being added.
type Sums = HashMap<usize, Option<(f32, Option<usize>)>>;

impl<'a> Lines<'a> {
    fn new(legs: Vec<Leg<'a>>) -> Lines<'a> {
        let mut entered: HashMap<(PinRef, PinRef), Vec<usize>> = HashMap::new();
        legs.iter().enumerate().for_each(|(i, leg)| leg.entered.iter().for_each(|at| entered.entry(*at).or_default().push(i)));
        let mut before = vec![BTreeSet::new(); legs.len()];
        for (i, leg) in legs.iter().enumerate() {
            for &behind in leg.crossed.iter().filter_map(|at| entered.get(at)).flatten().filter(|b| **b != i) {
                before[behind].insert(i);
            }
        }
        // Each in front of the other: two supplies of one line, not a series.
        let both: Vec<(usize, usize)> = before.iter().enumerate().flat_map(|(i, on)| on.iter().map(move |b| (i, *b))).filter(|(i, b)| before[*b].contains(i)).collect();
        both.into_iter().for_each(|(i, b)| _ = before[i].remove(&b));
        Lines { legs, before }
    }

    fn sum(&self, leg: usize, of: &BTreeMap<usize, (f32, f32)>, sums: &mut Sums) -> Option<f32> {
        if let Some(known) = sums.get(&leg) {
            return known.map(|x| x.0);
        }
        sums.insert(leg, None);
        let mut highest = (0.0, None);
        for &b in self.before[leg].iter().filter(|b| of.contains_key(b)) {
            if let Some(sum) = self.sum(b, of, sums).filter(|s| *s > highest.0) {
                highest = (sum, Some(b));
            }
        }
        let sum = highest.0 + of[&leg].0;
        sums.insert(leg, Some((sum, highest.1)));
        Some(sum)
    }

    /// The line of each load, by its last leg; of several loads at one the highest. `most`: with what loads draw at most.
    fn highest(&self, most: bool) -> BTreeMap<usize, Line> {
        let mut loads: BTreeMap<&str, BTreeMap<usize, (f32, f32)>> = BTreeMap::new();
        for (i, leg) in self.legs.iter().enumerate() {
            let shares = if most { &leg.most } else { &leg.known };
            shares.iter().for_each(|(load, share)| _ = loads.entry(load).or_default().insert(i, *share));
        }
        let mut out: BTreeMap<usize, Line> = BTreeMap::new();
        for (load, of) in loads {
            let mut sums = Sums::new();
            let ends = of.keys().filter_map(|&leg| Some((leg, self.sum(leg, &of, &mut sums)?)));
            let Some((last, percent)) = ends.reduce(|a, b| if b.1 > a.1 { b } else { a }) else { continue };
            if out.get(&last).is_some_and(|l| l.percent >= percent) {
                continue;
            }
            let ahead = |leg: usize| sums.get(&leg).copied().flatten().and_then(|x| x.1);
            let mut before: Vec<String> = std::iter::successors(ahead(last), |leg| ahead(*leg)).map(|leg| self.legs[leg].tag.to_string()).collect();
            before.reverse();
            let (own, volts) = of[&last];
            out.insert(last, Line { load: load.into(), volts: volts * percent / 100.0, percent, own, before });
        }
        out
    }
}

/// Gives the last cable of each line its voltage drop from the supply on.
pub(super) fn tell(legs: Vec<Leg>, limit: f32, out: &mut [CableDrop]) {
    let lines = Lines::new(legs);
    for (leg, line) in lines.highest(false) {
        let leg = &lines.legs[leg];
        if leg.past || !line.before.is_empty() {
            out[leg.place].line = Some(line);
        }
    }
    // What the loads draw at most is enough to pass, not to fail.
    for (leg, line) in lines.highest(true) {
        let d = &mut out[lines.legs[leg].place];
        let told = d.unstated.is_some() || d.source.is_some() || d.line.as_ref().is_some_and(|l| l.percent > limit);
        if line.percent > limit && !line.before.is_empty() && !told {
            d.line_at_most = Some((line, limit));
        }
    }
}
