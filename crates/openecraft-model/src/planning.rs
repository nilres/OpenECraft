//! What a planning object is (the module `preplanning` of openecraft-core has the operations on it): its
//! place in the tree and in the structure, the device it was refined into and what that device
//! still lacks, and the planning that is completed.

use crate::model::preplanning::{PlannedDevice, PlanningKind, Segment};
use crate::model::Project;
use crate::structure::schemes::DeviceKind;
use crate::structure::Dt;
use std::collections::{BTreeSet, HashMap};

/// Separator of segment paths in the exchange files.
pub const PATH_SEP: char = '/';

pub fn segment(prj: &Project, id: u64) -> Option<&Segment> {
    prj.preplanning.segments.iter().find(|s| s.id == id)
}

/// The path of a segment from the top (`Plant/Area/Unit`).
pub fn path(prj: &Project, id: u64) -> String {
    let mut names = Vec::new();
    let mut at = id;
    for _ in 0..32 {
        let Some(s) = segment(prj, at) else { break };
        names.push(s.name.clone());
        // Parent 0 is the top level, also in a file with a segment of id 0.
        if s.parent == 0 {
            break;
        }
        at = s.parent;
    }
    names.reverse();
    names.join(&PATH_SEP.to_string())
}

/// Function and location of a segment, inherited from its parents where empty.
pub fn structure(prj: &Project, id: u64) -> (String, String) {
    let (mut function, mut location) = (String::new(), String::new());
    let mut at = id;
    for _ in 0..32 {
        let Some(s) = segment(prj, at) else { break };
        if function.is_empty() {
            function = s.function.clone();
        }
        if location.is_empty() {
            location = s.location.clone();
        }
        if s.parent == 0 {
            break;
        }
        at = s.parent;
    }
    (function, location)
}

/// The designation of a planned device with every aspect of its place, also those that do not identify it.
fn designation(prj: &Project, seg: u64, d: &PlannedDevice) -> String {
    let (function, location) = structure(prj, seg);
    Dt { function, location, ..Default::default() }.complete(&d.tag)
}

/// Complete device tag of a planned device (`=A1+L1-M1`).
pub fn full_tag(prj: &Project, seg: u64, d: &PlannedDevice) -> String {
    prj.structures.identity(DeviceKind::General, &designation(prj, seg, d))
}

/// The tag of the device a planned device was refined into, while that device exists: it
/// follows a rename of the device.
pub fn refined_tag<'a>(prj: &'a Project, d: &PlannedDevice) -> Option<&'a str> {
    (d.refined != 0).then(|| prj.names.tag_of(d.refined)).flatten()
}

/// Whether the device a planned device was refined into is gone.
pub fn gone(prj: &Project, d: &PlannedDevice) -> bool {
    d.refined != 0 && refined_tag(prj, d).is_none()
}

/// The planning values a refinement transfers to its device.
pub const TRANSFERRED: [&str; 2] = ["description", "part"];

/// FNV-1a hash of a value (stable across versions and platforms).
pub fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

pub fn planned_value<'a>(d: &'a PlannedDevice, property: &str) -> &'a str {
    match property {
        "description" => &d.description,
        _ => &d.part,
    }
}

/// The value of a transferred property of the device `tag`: its description, or its first part.
pub fn device_value(prj: &Project, tag: &str, property: &str) -> String {
    let Some(data) = prj.devices.get(tag) else { return String::new() };
    match property {
        "description" => data.description.clone(),
        _ => data.first_part().map(|p| p.number.clone()).unwrap_or_else(|| data.part.clone()),
    }
}

/// What [`refinement_diff`] proposes for the device of a refined planned device.
#[derive(Clone, Debug, PartialEq)]
pub enum Proposal {
    /// Set `property` of the device from `from` to the planned value `to`. `conflict`: the device's
    /// value was changed by hand since the last transfer; `apply_refinement_update` keeps it.
    Set { property: &'static str, from: String, to: String, conflict: bool },
    /// The device it was refined into is gone: reported, not made again.
    Gone,
}

/// The update the planned device `i` of segment `seg` proposes for its device (roadmap 2.28, the
/// query `refinement_diff`): a planning value changed since the last transfer is set where the
/// device still has the value of that transfer, and is a conflict where the device's value was
/// changed by hand. Writes nothing; empty for a planned device that is not refined.
pub fn refinement_diff(prj: &Project, seg: u64, i: usize) -> Vec<Proposal> {
    segment(prj, seg).and_then(|s| s.devices.get(i)).map(|d| proposals(prj, d)).unwrap_or_default()
}

/// [`refinement_diff`] of the planned device `d`.
pub fn proposals(prj: &Project, d: &PlannedDevice) -> Vec<Proposal> {
    if d.refined == 0 {
        return Vec::new();
    }
    let Some(tag) = refined_tag(prj, d) else { return vec![Proposal::Gone] };
    let mut out = Vec::new();
    for property in TRANSFERRED {
        let (planned, base) = (planned_value(d, property), d.hash.get(property).copied());
        let now = device_value(prj, tag, property);
        if base == Some(hash(planned)) || now == planned {
            continue;
        }
        // A link without the hash of this value (refined before 2.28 PR 3) cannot tell a value changed by hand.
        let conflict = base != Some(hash(&now));
        out.push(Proposal::Set { property, from: now, to: planned.to_string(), conflict });
    }
    out
}

/// The planning data that is completed: nothing in it is still to be made or transferred.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completed {
    /// Places of the planned devices: of the segment in the list, and in the segment.
    devices: BTreeSet<(usize, usize)>,
    /// Places of the segments all of whose content is completed.
    segments: BTreeSet<usize>,
    /// What they are, for a list: `Plant/Area: =A1-M1`, `Plant/Area`.
    pub names: Vec<String>,
}

/// The planning data within the structure `within` accepts that is completed: the planned devices refined
/// into a device that exists, with no planned value changed since that still has to go there, and the
/// containers and segments with content that is all completed. An empty segment is planned as it is and
/// stays, as does a planned device that was drawn without the link to it.
pub fn completed(prj: &Project, within: &dyn Fn(&Dt) -> bool) -> Completed {
    let segments = &prj.preplanning.segments;
    let mut out = Completed::default();
    for (si, s) in segments.iter().enumerate() {
        let mut open: Vec<usize> = (0..s.devices.len()).filter(|&i| within(&Dt::parse(&designation(prj, s.id, &s.devices[i])))).collect();
        let children = |d: &PlannedDevice| -> Vec<usize> { (0..s.devices.len()).filter(|&i| d.id != 0 && s.devices[i].parent == d.id).collect() };
        // From the innermost objects outwards, so that a container goes after what it holds.
        loop {
            let done: Vec<usize> = open
                .iter()
                .copied()
                .filter(|&i| {
                    let d = &s.devices[i];
                    let below = children(d);
                    let filled = d.refined == 0 && d.object == PlanningKind::Container && !below.is_empty();
                    below.iter().all(|&c| out.devices.contains(&(si, c))) && (filled || (d.refined != 0 && proposals(prj, d).is_empty()))
                })
                .collect();
            if done.is_empty() {
                break;
            }
            open.retain(|i| !done.contains(i));
            out.devices.extend(done.into_iter().map(|i| (si, i)));
        }
    }
    let mut below: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, s) in segments.iter().enumerate().filter(|(_, s)| s.parent != 0) {
        below.entry(s.parent).or_default().push(i);
    }
    loop {
        let done: Vec<usize> = (0..segments.len())
            .filter(|si| !out.segments.contains(si))
            .filter(|&si| {
                let s = &segments[si];
                let children = below.get(&s.id).map(Vec::as_slice).unwrap_or_default();
                let (function, location) = structure(prj, s.id);
                !(s.devices.is_empty() && children.is_empty())
                    && (0..s.devices.len()).all(|i| out.devices.contains(&(si, i)))
                    && children.iter().all(|c| out.segments.contains(c))
                    && within(&Dt { function, location, ..Default::default() })
            })
            .collect();
        if done.is_empty() {
            break;
        }
        out.segments.extend(done);
    }
    out.names = out.devices.iter().map(|&(si, i)| format!("{}: {}", path(prj, segments[si].id), full_tag(prj, segments[si].id, &segments[si].devices[i]))).collect();
    out.names.extend(out.segments.iter().map(|&si| path(prj, segments[si].id)));
    out
}

/// Removes what [`completed`] found in the same state of the project. The devices stay as they are.
pub fn remove_completed(prj: &mut Project, done: &Completed) {
    let mut si = 0;
    prj.preplanning.segments.retain_mut(|s| {
        let mut i = 0;
        s.devices.retain(|_| {
            i += 1;
            !done.devices.contains(&(si, i - 1))
        });
        si += 1;
        !done.segments.contains(&(si - 1))
    });
}
