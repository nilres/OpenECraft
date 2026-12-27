//! Which ids the pages of a project hold, kept between the steps of a session: a step on what a few pages hold, as
//! every frame of a drag makes one, then searches those pages alone ([`Project::apply_step_on`]).

use std::sync::{Arc, Weak};

use crate::model::{Page, Project};

use super::object::{objects_on, TypedOp};
use super::op::{is_id_counter, on_page, Op};

/// The ids on each page as last read. A page is read again when it changed, which its address tells: the weak
/// reference keeps the address taken and makes a write to the page move it ([`Arc::make_mut`]).
#[derive(Default)]
pub struct PageIds(Vec<Read>);

struct Read {
    of: Weak<Page>,
    page: u64,
    /// The ids of the page and what it holds, sorted.
    ids: Box<[u64]>,
    /// The ids of the drawing are left out: it was on disk.
    partial: bool,
}

impl Read {
    fn new(page: &Arc<Page>) -> Read {
        let mut ids = vec![page.id];
        let partial = !objects_on(page, |_, id| ids.push(id));
        ids.sort_unstable();
        Read { of: Arc::downgrade(page), page: page.id, ids: ids.into(), partial }
    }

    /// Whether the page read, `page`, may hold one of `ids`.
    fn may_hold(&self, page: &Page, ids: &[u64]) -> bool {
        let (first, last) = (self.ids[0], self.ids[self.ids.len() - 1]);
        ids.iter().any(|id| (first <= *id && *id <= last && self.ids.binary_search(id).is_ok()) || (self.partial && page.may_hold_drawn(*id)))
    }
}

impl PageIds {
    /// The indices of the pages the ops of a step name, when the step does the same on these pages alone as on all of
    /// `prj`: every op changes what a page holds (or is the counter of ids), and no other page holds an id they name.
    pub(super) fn pages_of_step(&mut self, prj: &Project, ops: &[Op]) -> Option<Vec<usize>> {
        let (mut named, mut ids) = (Vec::new(), Vec::new());
        for op in ops.iter().filter(|op| !is_id_counter(op)) {
            let Op::Typed(t) = op else { return None };
            if !on_page(op) {
                return None;
            }
            ids.extend(t.objects());
            match t {
                TypedOp::Create { at, .. } | TypedOp::Delete { at, .. } => named.push(at.parent),
                TypedOp::SetProp { page, .. } | TypedOp::Update { page, .. } => named.push(*page),
                TypedOp::Move { from, to, .. } => named.extend([from.parent, to.parent]),
                TypedOp::Reorder { parent, .. } => named.push(*parent),
                _ => return None,
            }
        }
        for list in [&mut named, &mut ids] {
            list.sort_unstable();
            list.dedup();
        }
        if named.is_empty() {
            return None;
        }
        self.read(prj);
        let mut on = Vec::new();
        for (i, read) in self.0.iter().enumerate() {
            if named.binary_search(&read.page).is_ok() {
                on.push(i);
            } else if read.may_hold(&prj.pages[i], &ids) {
                return None;
            }
        }
        // A page of the step that is missing (the project is none: an op on the page itself names it) or there twice.
        (on.len() == named.len() && on.iter().all(|i| on.iter().filter(|j| self.0[**j].page == self.0[*i].page).count() == 1)).then_some(on)
    }

    fn read(&mut self, prj: &Project) {
        let pages = prj.pages.as_arcs();
        self.0.truncate(pages.len());
        for (i, page) in pages.iter().enumerate() {
            match self.0.get_mut(i) {
                // A drawing is loaded without a write to its page.
                Some(read) if std::ptr::eq(read.of.as_ptr(), Arc::as_ptr(page)) && read.partial == page.unloaded().is_some() => {}
                Some(read) => *read = Read::new(page),
                None => self.0.push(Read::new(page)),
            }
        }
    }
}

#[cfg(test)]
mod tests;
