//! How the pages of a configuration follow its values (roadmap 2.24 PR 5): a page that no longer fits changes in place
//! ([`macro_boxes::change`]), one whose component is gone is deleted with the data only it used. A page that was changed
//! by hand, is released or is held by another user stays as it is and is listed with the reason.

use super::*;
use crate::macro_boxes::by_hand::{self, Row};
use crate::line;
use std::collections::{BTreeMap, HashMap};

/// How a run on a copy of the project ended.
pub(super) enum Attempt {
    Done(Run),
    /// The page (id) turned out not to follow after something of it was written: the run starts again without it.
    Stays(u64, String),
}

/// Why a page does not follow.
enum Refused {
    /// Nothing was written.
    Stays(String),
    /// Nothing was written, and another page that follows may take the reason away: a tag it still has.
    Later(String),
    /// Something was written.
    Undo(String),
    /// The component fails.
    Fails(String),
}

/// What a run goes by.
pub(super) struct Rules<'a> {
    pub id: u64,
    /// The project before the run, with the cores its wires show in their fields ([`line::show_cores`]).
    pub was: &'a Project,
    /// The cores the project itself does not have in these fields.
    pub shown: &'a HashMap<u64, (String, String)>,
    /// The pages (ids) another user has locked.
    pub held: &'a BTreeSet<u64>,
    /// Pages that are left as they are, with the reason.
    pub stays: &'a BTreeMap<u64, String>,
}

impl Rules<'_> {
    /// Why the page `id` of the project may not be changed, whatever is on it.
    fn closed(&self, prj: &Project, id: u64) -> Option<String> {
        let released = Refusal::of(prj, [id]);
        if !prj.pages.iter().any(|p| p.id == id) {
            return Some(tr("A project option switches the page off").into());
        }
        if !released.is_empty() {
            return Some(released.message());
        }
        if self.held.contains(&id) {
            return Some(tr("Another user has locked the page").into());
        }
        self.stays.get(&id).cloned()
    }

    /// The pages other than `id` that may not be changed and were.
    fn broken(&self, prj: &Project, id: u64) -> Option<String> {
        let closed: Vec<&Page> = self.was.pages.iter().filter(|p| p.id != id && (p.locked || self.held.contains(&p.id))).collect();
        let changed: Vec<u64> = closed.into_iter().filter(|p| prj.pages.iter().find(|x| x.id == p.id) != Some(*p)).map(|p| p.id).collect();
        let released = Refusal::of(prj, changed.iter().copied());
        if released.is_empty() { (!changed.is_empty()).then(|| tr("Another user has locked a page it would change too").into()) } else { Some(released.message()) }
    }
}

/// Runs the configuration of `rules` on `prj`: deletes, changes and inserts pages, in this order, so that the tags of
/// what goes are free for what comes.
pub(super) fn attempt(prj: &mut Project, rules: &Rules) -> Result<Attempt, String> {
    let id = rules.id;
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let tree = instances::tree(prj, &i)?;
    let mut run = Run { errors: tree.iter().filter_map(|n| if let State::Failed(e) = &n.state { Some((n.path.clone(), e.clone())) } else { None }).collect(), ..Default::default() };
    let (mut open, mut going) = (Vec::new(), Vec::new());
    for (made, node) in outdated(prj, &i, &tree) {
        match node.map(|n| (n, drawing(prj, n))) {
            Some((_, Err(e))) => run.errors.push((made.path, e)),
            Some((n, Ok(m))) => open.push((made, n, m)),
            None => going.push(made),
        }
    }
    let mut stays: Vec<(Made, String)> = Vec::new();
    delete_pages(prj, rules, going, &mut run, &mut stays);
    let mut by_hand: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    while !open.is_empty() {
        let before = open.len();
        let mut later = Vec::new();
        let mut reasons = Vec::new();
        for (made, node, m) in open {
            match follow(prj, rules, made.id, node, &m) {
                Ok(rows) => {
                    by_hand.insert(made.id, rows);
                    run.changed.push(made);
                }
                Err(Refused::Stays(reason)) => stays.push((made, reason)),
                Err(Refused::Undo(reason)) => return Ok(Attempt::Stays(made.id, reason)),
                Err(Refused::Fails(e)) => run.errors.push((made.path, e)),
                Err(Refused::Later(reason)) => {
                    reasons.push((made.clone(), reason));
                    later.push((made, node, m));
                }
            }
        }
        if later.len() == before {
            stays.extend(reasons);
            break;
        }
        open = later;
    }
    let at: BTreeMap<&str, usize> = tree.iter().enumerate().map(|(n, node)| (node.path.as_str(), n)).collect();
    let rank = |made: &Made| at.get(made.path.as_str()).copied().unwrap_or(tree.len());
    run.changed.sort_by_key(rank);
    insert_missing(prj, &i, &tree, &mut run);
    leave_a_page(prj);
    prj.sync_device_ids();
    // The cores go onto the rows as in the step of an edit. The fingerprints are those of what the wires show then: they
    // are compared with that later.
    line::follow_drawn(prj, rules.was, rules.shown);
    let cores = line::show_cores(prj);
    by_hand.extend(run.inserted.iter().map(|made| (made.id, BTreeSet::new())));
    by_hand.extend(sharing(prj, rules, &by_hand));
    // Data that was there before and that no page had as generated is the user's, also when a new page has the device.
    let generated: BTreeSet<u64> = rules.was.pages.iter().flat_map(|p| by_hand::rows(rules.was, p)).filter(|r| !r.by_hand).map(|r| r.id).collect();
    for p in &prj.pages {
        if let Some(rows) = by_hand.get_mut(&p.id) {
            rows.extend(by_hand::rows(prj, p).into_iter().filter(|r| !generated.contains(&r.id) && by_hand::has_data(rules.was, r)).map(|r| r.id));
        }
    }
    for n in 0..prj.pages.len() {
        if let Some(rows) = by_hand.get(&prj.pages[n].id) {
            by_hand::note_generated(prj, n, rows);
        }
    }
    stays.sort_by_key(|(made, _)| rank(made));
    run.conflicts = stays;
    line::hide_cores(prj, &cores);
    Ok(Attempt::Done(run))
}

/// The other generated pages with a device or cable of the pages `written`: its data may have changed with them, which is
/// no change by hand. Each with what was changed by hand before the run.
fn sharing(prj: &Project, rules: &Rules, written: &BTreeMap<u64, BTreeSet<u64>>) -> BTreeMap<u64, BTreeSet<u64>> {
    let of = |p: &Page| -> BTreeSet<(bool, String)> { by_hand::rows(prj, p).into_iter().map(|r| (r.cable, r.tag)).collect() };
    let tags: BTreeSet<(bool, String)> = prj.pages.iter().filter(|p| written.contains_key(&p.id)).flat_map(of).collect();
    let others = prj.pages.iter().filter(|p| p.generated_box().is_some_and(|b| b.drawn != 0) && !written.contains_key(&p.id));
    others
        .filter_map(|p| {
            let was = rules.was.pages.iter().find(|w| w.id == p.id)?;
            if rules.closed(prj, p.id).is_some() || by_hand::is_changed(rules.was, was) || of(p).is_disjoint(&tags) {
                return None;
            }
            let rows: BTreeSet<u64> = by_hand::rows(rules.was, was).into_iter().filter(|r| r.by_hand).map(|r| r.id).collect();
            by_hand::rows(prj, p).iter().any(|r| r.by_hand && !rows.contains(&r.id)).then_some((p.id, rows))
        })
        .collect()
}

/// Deletes the pages `going`, whose component is gone, and the data of the devices and cables nothing else uses.
fn delete_pages(prj: &mut Project, rules: &Rules, going: Vec<Made>, run: &mut Run, stays: &mut Vec<(Made, String)>) {
    for made in going {
        let reason = rules.closed(prj, made.id).or_else(|| {
            let page = prj.pages.iter().find(|p| p.id == made.id)?;
            if by_hand::is_changed(prj, page) {
                return Some(tr("The page was changed by hand").into());
            }
            by_hand::has_own(prj, page).then(|| tr("The page has something that was not generated").into())
        });
        match reason {
            Some(reason) => stays.push((made, reason)),
            None => run.deleted.push(made),
        }
    }
    let ids: BTreeSet<u64> = run.deleted.iter().map(|m| m.id).collect();
    run.kept_devices = take_pages(prj, &ids);
}

/// Takes the pages `ids` out of the project with the data only they used, and gives the devices and cables whose data
/// was changed by hand and stays.
pub(super) fn take_pages(prj: &mut Project, ids: &BTreeSet<u64>) -> Vec<String> {
    if ids.is_empty() {
        return Vec::new();
    }
    let (gone, left): (Vec<Page>, Vec<Page>) = std::mem::take(&mut prj.pages).into_iter().partition(|p| ids.contains(&p.id));
    prj.pages = left.into();
    for p in &gone {
        prj.integration.page_links.remove(&p.id);
    }
    by_hand::drop_data(prj, &gone)
}

/// Gives the page `id` what the component `node` gives now, the drawing of `m`: the values and the macro in place, then
/// the structure identifiers nobody changed. Gives the devices and cables whose data was changed by hand.
fn follow(prj: &mut Project, rules: &Rules, id: u64, node: &Node, m: &Macro) -> Result<BTreeSet<u64>, Refused> {
    if let Some(reason) = rules.closed(prj, id) {
        return Err(Refused::Stays(reason));
    }
    let placed = m.placed(prj, &node.given).map_err(Refused::Fails)?;
    let new = structure(prj, node, &placed).map_err(Refused::Fails)?;
    let Some(at) = prj.pages.iter().position(|p| p.id == id) else { return Err(Refused::Stays(String::new())) };
    let page = &prj.pages[at];
    let Some(b) = page.generated_box().cloned().filter(|_| !by_hand::is_changed(prj, page)) else {
        return Err(Refused::Stays(tr("The page was changed by hand").into()));
    };
    let had = former(prj, &b);
    let dt = {
        // What was generated before; the drawing alone gives what the component does not.
        let drawn = had.as_ref().and_then(|h| h.placed(prj, &b.values).ok()).unwrap_or_else(|| placed.clone());
        let was = structure_of(prj, &b.structure, &drawn).unwrap_or_default();
        let mut dt = Dt::of_page(page);
        for aspect in Aspect::ALL.into_iter().filter(|a| crate::structure::clean_aspect(was.get(*a)) == Dt::of_page(page).get(*a)) {
            *dt.get_mut(aspect) = new.get(aspect).to_string();
        }
        dt
    };
    if let Some(reason) = tags_block(prj, rules, at, &dt) {
        return Err(Refused::Later(reason));
    }
    // As it was before the run: another page of the same device can have followed already.
    let (rows, others): (Vec<Row>, Vec<Row>) = rules.was.pages.iter().filter(|p| p.id == id).flat_map(|p| by_hand::rows(rules.was, p)).partition(|r| r.by_hand);
    let now = record(node, m, rules.id);
    if (&b.name, &b.variant, &b.values, b.source) != (&now.name, &now.variant, &now.values, now.source) {
        redraw(prj, at, &b, had.as_ref(), m, &now, &placed)?;
        if let Some(r) = rows.iter().find(|r| by_hand::data_of(prj, r) != by_hand::data_of(rules.was, r)) {
            return Err(Refused::Undo(tr_fmt!("The data of {} was changed by hand and would change", r.tag)));
        }
        // A core can carry a connection of another page, which nothing of the drawing tells.
        let own: Vec<u64> = rules.was.pages.iter().filter(|p| p.id == id).flat_map(|p| &p.symbols).map(|s| s.id).collect();
        let mut gone = others.iter().filter(|r| r.cable && !prj.cables.iter().any(|c| c.id == r.id)).filter_map(|r| rules.was.cables.iter().find(|c| c.id == r.id));
        if let Some(c) = gone.find(|c| by_hand::carries(prj, c, &own)) {
            return Err(Refused::Undo(tr_fmt!("The data of {} was changed by hand and would change", c.tag)));
        }
        // New devices came with the drawing.
        if let Some(reason) = tags_block(prj, rules, at, &dt) {
            return Err(Refused::Undo(reason));
        }
    }
    if dt != Dt::of_page(&prj.pages[at]) {
        ops::set_page_structure(prj, at, &dt, true);
    }
    if let Some(reason) = rules.broken(prj, id) {
        return Err(Refused::Undo(reason));
    }
    if let Some(x) = prj.pages[at].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        *x = MacroBox { id: b.id, items: std::mem::take(&mut x.items), children: std::mem::take(&mut x.children), ..now };
    }
    Ok(rows.into_iter().map(|r| r.id).collect())
}

/// Changes the drawing of the page `at` from that of the box `b` to that of `m` with the values of `now`.
fn redraw(prj: &mut Project, at: usize, b: &MacroBox, had: Option<&Macro>, m: &Macro, now: &MacroBox, placed: &Placed) -> Result<(), Refused> {
    let definitions = prj.property_db.clone();
    macros::import_properties(prj, m, false);
    if macro_boxes::live_items(&prj.pages[at], b).is_empty() {
        // Nothing is there to change: the drawing was empty.
        let own: BTreeSet<u64> = ops::all_ids(&prj.pages[at]).into_iter().collect();
        let here = Dt::of_page(&prj.pages[at]);
        macros::fill_page(prj, at, &placed.clip, &here, &placed.page_description);
        let page = &mut prj.pages[at];
        let items: Vec<u64> = ops::all_ids(page).into_iter().filter(|id| !own.contains(id)).collect();
        let children = macro_boxes::children_of_page(page, &items, placed);
        if let Some(x) = page.macro_boxes.iter_mut().find(|x| x.id == b.id) {
            (x.items, x.children) = (items, children);
        }
        return Ok(());
    }
    // A page of a configuration is generated without automatic connections.
    let plain = |m: &Macro| Macro { autoconnect: false, ..m.clone() };
    if let Err(e) = macro_boxes::change(prj, at, b.id, had.map(plain).as_ref(), &plain(m), &now.values) {
        prj.property_db = definitions;
        return Err(Refused::Stays(e));
    }
    prj.pages[at].description.clone_from(&placed.page_description);
    Ok(())
}

/// The macro the box `b` was generated from, if the project still has it as it was, in whatever standard: also when its
/// standards give another one of the name by now.
fn former(prj: &Project, b: &MacroBox) -> Option<Macro> {
    let same = |m: &Macro| macro_boxes::of_page(m, &b.values, MadeBy::default()).source == b.source;
    macro_boxes::versions(prj, &b.name).into_iter().filter_map(|m| m.with_variant(&b.variant)).find(same)
}

/// Why the devices of the page `at` cannot move along into the structure `dt`: a tag is taken, or a released or held
/// page has a function of one of them.
fn tags_block(prj: &Project, rules: &Rules, at: usize, dt: &Dt) -> Option<String> {
    let old = Dt::of_page(&prj.pages[at]);
    if old == *dt {
        return None;
    }
    let tags: BTreeSet<&str> = prj.pages[at].symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect();
    tags.into_iter().find_map(|tag| {
        let moved = dt.complete(&old.relative(tag));
        if moved == tag {
            return None;
        }
        let held = || prj.pages.iter().any(|p| rules.held.contains(&p.id) && p.symbols.iter().any(|s| s.tag == tag));
        ops::rename_problem(prj, tag, &moved).or_else(|| held().then(|| tr("Another user has locked a page it would change too").into()))
    })
}

#[cfg(test)]
mod tests;
