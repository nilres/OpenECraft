//! Functional safety (ISO 13849-1): safety functions made of subsystems (input, logic,
//! output), each with its devices, category, diagnostic coverage and common cause
//! measures. The performance level of a subsystem follows from the simplified
//! procedure (figure 5: category, DCavg, MTTFd of a channel); the PL of the function
//! from the combination of its subsystems (table 11), or from the sum of their PFHd
//! where every subsystem has one. Devices with a certified PL or PFHd (`PL: e`,
//! `PFHd: 2.5E-9`) count with that; others with their `MTTFd` (years) or `B10d`
//! (cycles) and the operations per year of the subsystem. Two channels of different
//! devices are symmetrised (annex D, D.2); the DCavg comes from the `DC` (%) of the
//! devices when the subsystem has none (annex E); devices that reach their T10d
//! within the mission time must be replaced in time. A result that lacks data (a category,
//! the second channel of a redundant subsystem, reliability data, the diagnostic coverage,
//! the measures against common cause failure) is not verified, which is an error.

use openecraft_i18n::{tr, tr_const};
use crate::model::*;
use crate::issue::{Issue, IssueText, Severity, Verdict};
pub use crate::model::safety::{Category, Pl, SafetyFunction, Subsystem};

/// Band of a value: 0 none / too low, 1 low, 2 medium, 3 high.
fn band(v: f32, limits: [f32; 3]) -> usize {
    // A weighted mean of 99 % is 98.99999 in f32.
    limits.iter().filter(|l| v >= **l * (1.0 - 1e-5)).count()
}

/// Number of a reliability value ("150 a", "2.5E-9", "2,5E-9", "1 000 000", "1.300.000").
/// `None` for a unit other than `units` and for a text before the number (a bound as `> 100 a` is one).
fn quantity(text: &str, units: &[&str]) -> Option<f32> {
    let t = text.trim().trim_start_matches(['>', '≥', '=', ' ']);
    if !t.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // The unit starts at the first letter or sign that is no part of the number.
    let number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '_' | '-' | '+');
    let at = t.char_indices().find(|&(i, c)| !(number(c) || (matches!(c, 'e' | 'E') && t[i + 1..].trim_start_matches(['+', '-']).starts_with(|c: char| c.is_ascii_digit())))).map_or(t.len(), |x| x.0);
    let unit = t[at..].trim().to_lowercase();
    (unit.is_empty() || units.contains(&unit.as_str())).then(|| parse_number(&t[..at]))?
}

const YEARS: &[&str] = &["a", "y", "yr", "yrs", "year", "years", "jahr", "jahre", "an", "ans", "año", "años"];
const CYCLES: &[&str] = &["cycles", "operations", "schaltspiele", "cycles de manoeuvre", "manoeuvres", "ciclos", "maniobras"];
// The superscript minus is only read, never shown: the bundled fonts lack it.
const PER_HOUR: &[&str] = &["1/h", "/h", "h-1", "h^-1", "h\u{207b}\u{b9}", "per hour"];

fn parse_number(text: &str) -> Option<f32> {
    // Blanks between groups of thousands go.
    let chars: Vec<char> = text.chars().collect();
    let group = |i: usize| chars.len() >= i + 3 && chars[i..i + 3].iter().all(char::is_ascii_digit) && chars.get(i + 3).is_none_or(|c| !c.is_ascii_digit());
    let t: String = chars
        .iter()
        .enumerate()
        .filter(|&(i, c)| !(matches!(c, ' ' | '_') && i > 0 && chars[i - 1].is_ascii_digit() && group(i + 1)))
        .map(|(_, c)| *c)
        .collect();
    let start = t.find(|c: char| c.is_ascii_digit())?;
    let num: String = t[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | 'e' | 'E' | '-' | '+')).collect();
    let num = num.trim_end_matches(['e', 'E', '-', '+', '.', ',']);
    // One separator is the decimal one; the same one again and again groups thousands.
    let num = if num.matches(',').count() > 1 { num.replace(',', "") } else { num.replace(',', ".") };
    if num.matches('.').count() > 1 { thousands(&num) } else { Some(num) }?.parse().ok()
}

/// "1.300.000" without its separators; `None` unless every group after the first has three digits.
fn thousands(num: &str) -> Option<String> {
    let mut groups = num.split('.');
    let first = groups.next().is_some_and(|g| (1..=3).contains(&g.len()));
    (first && groups.all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()))).then(|| num.replace('.', ""))
}

/// Mission time of ISO 13849-1, years.
pub const MISSION_TIME: f32 = 20.0;

/// Reliability data of a device.
#[derive(Clone, Debug, Default, PartialEq)]
struct DeviceData {
    pl: Option<Pl>,
    pfh: Option<f32>,
    mttfd: Option<f32>,
    b10d: Option<f32>,
    /// Diagnostic coverage, %.
    dc: Option<f32>,
    /// An invented part gives some of it.
    invented: Option<String>,
}

fn device_data(prj: &Project, tag: &str) -> DeviceData {
    let mut d = DeviceData::default();
    for p in crate::sizing::device_parts(prj, tag) {
        let stated = ["PL", "PFHd", "MTTFd", "B10d", "DC"].iter().any(|k| p.tech_value(k).is_some());
        if stated && crate::parts::is_invented(&p.number) {
            d.invented.get_or_insert_with(|| p.number.clone());
        }
        d.pl = d.pl.or_else(|| p.tech_value("PL").and_then(Pl::parse));
        d.pfh = d.pfh.or_else(|| p.tech_value("PFHd").and_then(|v| quantity(v, PER_HOUR)));
        d.mttfd = d.mttfd.or_else(|| p.tech_value("MTTFd").and_then(|v| quantity(v, YEARS)));
        d.b10d = d.b10d.or_else(|| p.tech_value("B10d").and_then(|v| quantity(v, CYCLES)));
        d.dc = d.dc.or_else(|| p.tech_value("DC").and_then(|v| quantity(v, &["%"])));
    }
    d
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubsystemResult {
    pub name: String,
    /// MTTFd of a channel (capped, symmetrised for two channels), years.
    pub mttfd: Option<f32>,
    /// DCavg used, %.
    pub dc: f32,
    /// PFHd of the subsystem: the sum of its devices' when all have one.
    pub pfh: Option<f32>,
    pub pl: Option<Pl>,
    /// The levels in series it is made of: one per certified device and one of the others together.
    pub elements: Vec<Pl>,
    /// The sum of the PFHd its devices state, also when not all do.
    pub pfh_known: f32,
    /// Category 3 with at least a medium DCavg and a high MTTFd: d by the simplified procedure, perhaps e by a
    /// PFHd calculated in detail.
    pub perhaps_e: bool,
    /// Requirements of the category that are not met.
    pub problems: Vec<IssueText>,
    /// The data the PL needs and nobody gave.
    pub missing: Vec<IssueText>,
    /// Hints that do not lower the PL (replacement before the T10d, a missing DC counted as 0 %).
    pub notes: Vec<IssueText>,
}

impl SubsystemResult {
    pub fn verdict(&self) -> Verdict {
        Verdict::of(!self.problems.is_empty(), !self.missing.is_empty() || self.pl.is_none())
    }

    /// The PL as shown: "Not verified" where data for it is missing.
    pub fn pl_text(&self) -> String {
        shown_pl(self.pl, self.verdict())
    }
}

fn shown_pl(pl: Option<Pl>, verdict: Verdict) -> String {
    if pl.is_none() && verdict == Verdict::NotVerified { verdict.title().into() } else { pl_text(pl) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    pub function: String,
    pub required: Pl,
    pub achieved: Option<Pl>,
    /// PFHd of the function: the sum of its subsystems' when all have one.
    pub pfh: Option<f32>,
    pub subsystems: Vec<SubsystemResult>,
}

impl Evaluation {
    /// The highest PL the function can still reach: `achieved`, else the lowest PL of the subsystems known.
    fn at_most(&self) -> Option<Pl> {
        self.achieved.or_else(|| self.subsystems.iter().filter_map(|s| s.pl).min())
    }

    /// Every subsystem has a PL, but their combination is below PL a.
    fn below_every_pl(&self) -> bool {
        self.achieved.is_none() && !self.subsystems.is_empty() && self.subsystems.iter().all(|s| s.pl.is_some())
    }

    pub fn verdict(&self) -> Verdict {
        let any = |v: Verdict| self.subsystems.iter().any(|s| s.verdict() == v);
        let failed = any(Verdict::Fail) || self.below_every_pl() || self.at_most().is_some_and(|a| a < self.required);
        Verdict::of(failed, any(Verdict::NotVerified) || self.achieved.is_none())
    }

    pub fn is_met(&self) -> bool {
        self.verdict() == Verdict::Pass
    }

    /// The PL reached as shown: "Not verified" where data for it is missing.
    pub fn pl_text(&self) -> String {
        shown_pl(self.achieved, self.verdict())
    }

    /// The missing data of every subsystem.
    pub fn missing(&self) -> Vec<&IssueText> {
        self.subsystems.iter().flat_map(|s| &s.missing).collect()
    }
}

/// PL of the simplified procedure (figure 5) by category, DCavg and MTTFd band. Category 3 with a medium DCavg and
/// a high MTTFd is d: INRS NS 315 (January 2014), annex 1, has e for category 4 only; in IFA Report 2/2017e,
/// figure 6.10, that bar reaches from d into e, so e needs a PFHd calculated in detail (annex K, SISTEMA). The text
/// of the standard itself was not read and its 2023 edition not compared.
fn figure5(cat: Category, dc: usize, mttfd: usize) -> Option<Pl> {
    use Pl::*;
    let row: [Option<Pl>; 3] = match (cat, dc) {
        (Category::B, _) => [Some(A), Some(B), Some(B)],
        (Category::One, _) => [None, None, Some(C)],
        (Category::Two, 1) => [Some(A), Some(B), Some(C)],
        (Category::Two, _) => [Some(B), Some(C), Some(D)],
        (Category::Three, 1) => [Some(B), Some(C), Some(D)],
        (Category::Three, _) => [Some(C), Some(D), Some(D)],
        (Category::Four, _) => [None, None, Some(E)],
    };
    row[mttfd.checked_sub(1)?]
}

/// Sums over the devices of a channel without certified data.
#[derive(Clone, Copy, Debug, Default)]
struct Channel {
    /// Σ 1 / MTTFd.
    inv: f32,
    /// Σ DC / MTTFd.
    dc: f32,
    /// A device states its DC.
    has_dc: bool,
    computed: bool,
}

/// MTTFd of two channels as one (annex D, equation D.2).
pub fn symmetrise(c1: f32, c2: f32) -> f32 {
    2.0 / 3.0 * (c1 + c2 - 1.0 / (1.0 / c1 + 1.0 / c2))
}

fn evaluate_subsystem(prj: &Project, s: &Subsystem) -> SubsystemResult {
    let mut r = SubsystemResult { name: s.name.clone(), mttfd: None, dc: s.dc, pfh: None, pl: None, elements: Vec::new(), pfh_known: 0.0, perhaps_e: false, problems: Vec::new(), missing: Vec::new(), notes: Vec::new() };
    if s.devices.is_empty() {
        r.missing.push(IssueText::new(tr_const!("Subsystem {} has no devices"), &[&s.name]));
        return r;
    }
    if s.category.is_some_and(|c| c <= Category::Two) && (!s.channel2.is_empty() || s.identical) {
        r.missing.push(IssueText::new(tr_const!("{}: category {} has one channel, but a second channel is given"), &[&s.name, &s.category.map_or("–", Category::title)]));
    }
    for tag in s.channel2.iter().filter(|t| s.devices.iter().any(|d| d.as_str() == t.as_str())) {
        r.missing.push(IssueText::new(tr_const!("{}: {} is in both channels: a device installed twice is stated with Identical"), &[&s.name, &tag.as_str()]));
    }
    let contradiction = !r.missing.is_empty();
    let mut pfh = Some(0.0);
    let mut channels = Vec::new();
    let mut without_dc = Vec::new();
    for devices in [&s.devices, &s.channel2].into_iter().filter(|d| !d.is_empty()) {
        let mut ch = Channel::default();
        for tag in devices {
            let tag = tag.as_str();
            if !prj.devices.contains_key(tag) && !prj.pages.iter().any(|p| p.symbols.iter().any(|x| x.tag == tag)) {
                r.missing.push(IssueText::new(tr_const!("Device {} does not exist"), &[&tag]));
                continue;
            }
            let d = device_data(prj, tag);
            if let Some(part) = &d.invented {
                r.notes.push(IssueText::new(tr_const!("{}: calculated with the example values of the invented part {}"), &[&tag, part]));
            }
            pfh = pfh.zip(d.pfh).map(|(a, b)| a + b);
            if let Some(pl) = d.pl.or_else(|| d.pfh.and_then(Pl::of_pfh)) {
                r.elements.push(pl);
                r.pfh_known += d.pfh.unwrap_or(0.0);
                continue;
            }
            ch.computed = true;
            let mttfd = match (d.mttfd, d.b10d) {
                (Some(m), _) if m > 0.0 => Some(m),
                (_, Some(b)) if s.operations > 0.0 => {
                    let t10d = b / s.operations;
                    if t10d < MISSION_TIME {
                        r.notes.push(IssueText::new(tr_const!("{}: replace {} after {} years (T10d)"), &[&s.name, &tag, &format!("{t10d:.1}")]));
                    }
                    Some(b / (0.1 * s.operations))
                }
                (_, Some(_)) => {
                    r.missing.push(IssueText::new(tr_const!("{}: operations per year needed for the B10d of {}"), &[&s.name, &tag]));
                    None
                }
                _ if s.mttfd > 0.0 => None,
                _ => {
                    r.missing.push(IssueText::new(tr_const!("{} has no MTTFd, B10d, PL or PFHd"), &[&tag]));
                    None
                }
            };
            if let Some(m) = mttfd {
                ch.inv += 1.0 / m;
                ch.dc += d.dc.unwrap_or(0.0) / m;
                match d.dc {
                    Some(_) => ch.has_dc = true,
                    None => without_dc.push(tag),
                }
            }
        }
        channels.push(ch);
    }
    let computed = channels.iter().any(|c| c.computed);
    // The devices lack data already: nothing to calculate with.
    let no_devices = contradiction || !r.missing.is_empty();
    let has_dc = s.dc > 0.0 || channels.iter().any(|c| c.has_dc);
    if computed {
        match s.category {
            None => r.missing.push(IssueText::new(tr_const!("{}: category missing"), &[&s.name])),
            Some(category) => {
                if category >= Category::Three && s.channel2.is_empty() && !s.identical {
                    r.missing.push(IssueText::new(tr_const!("{}: second channel missing: name its devices or state that it is identical (devices installed twice)"), &[&s.name]));
                }
                if category >= Category::Two && !has_dc {
                    r.missing.push(IssueText::new(tr_const!("{}: diagnostic coverage (DC) missing"), &[&s.name]));
                }
                if category >= Category::Two && !s.ccf {
                    r.missing.push(IssueText::new(tr_const!("{}: category {} needs measures against common cause failure"), &[&s.name, &category.title()]));
                }
            }
        }
    }
    if no_devices {
        return r;
    }
    r.pfh = pfh;
    if let (true, Some(category)) = (computed, s.category) {
        let cap = if category == Category::Four { 2500.0 } else { 100.0 };
        let channel = |c: &Channel| match (s.mttfd > 0.0 && c.computed, c.inv > 0.0) {
            (true, _) => s.mttfd.min(cap),
            (_, true) => (1.0 / c.inv).min(cap),
            _ => cap,
        };
        let mttfd = match channels.as_slice() {
            [a, b] => symmetrise(channel(a), channel(b)),
            _ => channel(&channels[0]),
        };
        r.mttfd = Some(mttfd);
        let inv: f32 = channels.iter().map(|c| c.inv).sum();
        if s.dc <= 0.0 && inv > 0.0 {
            r.dc = channels.iter().map(|c| c.dc).sum::<f32>() / inv;
        }
        let m = band(mttfd, [3.0, 10.0, 30.0]);
        let dc = band(r.dc, [60.0, 90.0, 99.0]);
        if category >= Category::Two && s.dc <= 0.0 && has_dc {
            for tag in without_dc {
                r.notes.push(IssueText::new(tr_const!("{}: {} states no DC, 0 % assumed"), &[&s.name, &tag]));
            }
        }
        if m == 0 {
            r.problems.push(IssueText::new(tr_const!("{}: MTTFd {} years is below 3 years"), &[&s.name, &format!("{mttfd:.1}")]));
        }
        match category {
            Category::One if m < 3 => r.problems.push(IssueText::new(tr_const!("{}: category 1 needs a high MTTFd"), &[&s.name])),
            Category::Two | Category::Three if has_dc && dc == 0 => r.problems.push(IssueText::new(tr_const!("{}: category {} needs a DCavg of at least 60 %"), &[&s.name, &category.title()])),
            Category::Four if (has_dc && dc < 3) || m < 3 => r.problems.push(IssueText::new(tr_const!("{}: category 4 needs a high DCavg and MTTFd"), &[&s.name])),
            _ => {}
        }
        let figure = if r.problems.is_empty() && r.missing.is_empty() { figure5(category, dc, m) } else { None };
        r.perhaps_e = figure.is_some() && category == Category::Three && dc >= 2 && m == 3;
        r.elements.extend(figure);
    }
    if r.problems.is_empty() && r.missing.is_empty() {
        r.pl = series(&r.elements, r.pfh, r.pfh_known);
        if r.pl.is_none() {
            r.problems.push(IssueText::new(tr_const!("{}: its devices together reach no performance level"), &[&s.name]));
        }
    }
    r
}

/// PL of the series of subsystems (table 11).
pub fn combine(pls: &[Pl]) -> Option<Pl> {
    let low = *pls.iter().min()?;
    let n = pls.iter().filter(|p| **p == low).count();
    let max_n = match low {
        Pl::A | Pl::D | Pl::E => 3,
        Pl::B | Pl::C => 2,
    };
    if n > max_n {
        low.lower()
    } else {
        Some(low)
    }
}

/// PL of elements in series: the sum of their PFHd where all have one (`pfh`), at most the lowest PL; else table 11,
/// at most what the PFHd known (`known`) leave.
fn series(elements: &[Pl], pfh: Option<f32>, known: f32) -> Option<Pl> {
    let low = *elements.iter().min()?;
    Some(Pl::of_pfh(pfh.unwrap_or(known))?.min(if pfh.is_some() { low } else { combine(elements)? }))
}

pub fn evaluate(prj: &Project, f: &SafetyFunction) -> Evaluation {
    let subsystems: Vec<SubsystemResult> = f.subsystems.iter().map(|s| evaluate_subsystem(prj, s)).collect();
    let pfh: Option<f32> = subsystems.iter().map(|s| s.pfh).sum::<Option<f32>>().filter(|_| !subsystems.is_empty());
    // Every device counts, not every subsystem: a subsystem may hold several in series.
    let elements: Vec<Pl> = subsystems.iter().flat_map(|s| s.elements.iter().copied()).collect();
    let known = subsystems.iter().map(|s| s.pfh_known).sum();
    let achieved = subsystems.iter().all(|s| s.pl.is_some()).then(|| series(&elements, pfh, known)).flatten();
    Evaluation { function: f.name.clone(), required: f.required, achieved, pfh, subsystems }
}

/// Check messages of the safety functions: a requirement missed and a result that cannot be verified are errors.
pub fn problems(prj: &Project) -> Vec<Issue> {
    prj.electrical.safety.iter().flat_map(|f| problems_of(prj, f)).collect()
}

/// The [`problems`] of one safety function.
pub fn problems_of(prj: &Project, f: &SafetyFunction) -> Vec<Issue> {
    let mut out = Vec::new();
    let e = evaluate(prj, f);
    for s in &e.subsystems {
        // Told apart by the text in every language alike, so that an acceptance survives a change of it.
        let by = |p: &IssueText| format!("{}|{}", f.name, p.stable());
        for p in &s.problems {
            out.push(crate::issue!(Severity::Error, None, "Safety function {}: {}", f.name, p.text()).discriminated(by(p)));
        }
        for p in &s.missing {
            out.push(crate::issue!(Severity::Error, None, "Safety function {} not verified: {}", f.name, p.text()).discriminated(by(p)));
        }
        for p in &s.notes {
            out.push(crate::issue!(Severity::Info, None, "Safety function {}: {}", f.name, p.text()).discriminated(by(p)));
        }
    }
    let required = f.required.title();
    let perhaps_e: Vec<&str> = e.subsystems.iter().filter(|s| s.perhaps_e).map(|s| s.name.as_str()).collect();
    match (e.achieved, e.at_most()) {
        (Some(Pl::D), _) if f.required == Pl::E && !perhaps_e.is_empty() => out.push(crate::issue!(Severity::Error, None, "Safety function {} reaches PL d by the simplified procedure, PL e is required; a PFHd calculated in detail (annex K, SISTEMA) may show e for {}: enter it at the parts of the devices", f.name, perhaps_e.join(", "))),
        (Some(a), _) if a < f.required => out.push(crate::issue!(Severity::Error, None, "Safety function {} reaches PL {}, PL {} is required", f.name, a.title(), required)),
        (None, _) if e.below_every_pl() => out.push(crate::issue!(Severity::Error, None, "Safety function {} reaches no performance level, PL {} is required", f.name, required)),
        (None, Some(a)) if a < f.required => out.push(crate::issue!(Severity::Error, None, "Safety function {} reaches PL {} at most, PL {} is required", f.name, a.title(), required)),
        (None, None) if f.subsystems.is_empty() => out.push(crate::issue!(Severity::Error, None, "Safety function {} has no subsystems", f.name)),
        _ => {}
    }
    out
}

/// Text of a PL with its SIL, e.g. "d (SIL 2)".
pub fn pl_text(pl: Option<Pl>) -> String {
    match pl {
        Some(p) => match p.sil() {
            Some(s) => format!("{} (SIL {s})", p.title()),
            None => p.title().to_string(),
        },
        None => tr("not reached").to_string(),
    }
}

#[cfg(test)]
mod tests;
