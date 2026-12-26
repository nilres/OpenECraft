//! Lists of values: a definition whose format counts something (`each point in …`,
//! `format_lang::entries`) has a value for every part of every entry, `user.io[2].address`,
//! `user.wiring[4, 2].device` or `user.wiring["14", 2].device`. Nothing of them is stored:
//! an entry is computed when it is read, and what is counted is found once for all entries
//! read while [`keep`] lives.

use super::{at_counted, describe, failed, Computed, Dep, Read, Reader};
use crate::format_lang::{self, At, Clause, FormatError, ListFormat, Value};
use crate::model::properties::{Binding, PropDef};
use crate::model::Project;
use crate::properties::Object;
use crate::schema::path::Node;
use openecraft_i18n::tr_fmt;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// The most entries a list has at one object.
pub const MAX_ENTRIES: usize = 10_000;

/// How many parsed lists are kept; the cache starts over when it is full.
const CACHE_SIZE: usize = 128;

/// What one `each` counts at one place.
#[derive(Clone, Debug, Default)]
struct Counted {
    nodes: Vec<Node>,
    /// How each is called in a key: the name its `key` gives, when it is the first of that name, else its position.
    at: Vec<At>,
    /// Why it could not be counted.
    error: Option<String>,
    reads: Vec<Read>,
    deps: Vec<Dep>,
    steps: u64,
}

struct Kept {
    project: *const Project,
    sets: HashMap<String, Rc<Counted>>,
}

thread_local! {
    static PARSED: RefCell<HashMap<String, Rc<ListFormat>>> = RefCell::new(HashMap::new());
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
    static SETS: Cell<usize> = const { Cell::new(0) };
    static VALUES: Cell<usize> = const { Cell::new(0) };
}

/// How often something was counted and how many values of entries were computed on this thread.
pub fn computed() -> (usize, usize) {
    (SETS.with(Cell::get), VALUES.with(Cell::get))
}

/// Keeps what the lists count while it lives ([`keep`]).
#[must_use]
pub struct KeptLists<'a> {
    before: Option<Kept>,
    again: bool,
    _project: std::marker::PhantomData<&'a Project>,
}

impl Drop for KeptLists<'_> {
    fn drop(&mut self) {
        if !self.again {
            let before = self.before.take();
            KEPT.with(|k| *k.borrow_mut() = before);
        }
    }
}

/// Until the result is dropped, what a list counts at an object is found once for all its
/// entries (on this thread); it borrows the project, which cannot change meanwhile.
pub fn keep(prj: &Project) -> KeptLists<'_> {
    let again = KEPT.with(|k| k.borrow().as_ref().is_some_and(|k| std::ptr::eq(k.project, prj)));
    let before = if again { None } else { KEPT.with(|k| k.borrow_mut().replace(Kept { project: prj, sets: HashMap::new() })) };
    KeptLists { before, again, _project: std::marker::PhantomData }
}

/// The parsed definition of a list.
pub fn parsed(text: &str) -> Result<Rc<ListFormat>, FormatError> {
    if let Some(l) = PARSED.with(|c| c.borrow().get(text).cloned()) {
        return Ok(l);
    }
    let list = Rc::new(format_lang::parse_list(text)?);
    PARSED.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_SIZE {
            c.clear();
        }
        c.insert(text.to_string(), list.clone());
    });
    Ok(list)
}

/// The list a definition is, if it is one that can be read.
pub fn list_of(d: &PropDef) -> Option<Rc<ListFormat>> {
    d.is_list().then(|| parsed(&d.format.text).ok()).flatten()
}

/// The entry and the part a key of a value of the list names; `None` for a key it does not have.
pub fn entry_of<'k>(d: &PropDef, list: &ListFormat, key: &'k str) -> Option<(Vec<At>, &'k str)> {
    let (at, part) = format_lang::split_entry(key.strip_prefix(d.key.as_str())?)?;
    (at.len() == list.levels.len() && list.part(part).is_some()).then_some((at, part))
}

/// What the `each` number `at.len()` counts where the ones before it stand at `at`.
fn counted(prj: &Project, obj: &Object, list: &ListFormat, text: &str, bindings: &[Binding], at: &[Node]) -> Rc<Counted> {
    let key = format!("{:x} {obj:?} {at:?}", super::cache_key(text, bindings));
    if let Some(found) = KEPT.with(|k| k.borrow().as_ref().filter(|k| std::ptr::eq(k.project, prj)).and_then(|k| k.sets.get(&key).cloned())) {
        return found;
    }
    let found = Rc::new(count(prj, obj, list, bindings, at));
    KEPT.with(|k| {
        if let Some(k) = k.borrow_mut().as_mut().filter(|k| std::ptr::eq(k.project, prj)) {
            k.sets.insert(key, found.clone());
        }
    });
    found
}

fn count(prj: &Project, obj: &Object, list: &ListFormat, bindings: &[Binding], at: &[Node]) -> Counted {
    SETS.with(|n| n.set(n.get() + 1));
    let level = &list.levels[at.len()];
    let mut out = Counted::default();
    let at_clause = at_counted(&level.set, at);
    let mut reader = Reader { counted: &at_clause, ..Reader::new(prj, obj, bindings) };
    let members = super::enter(None, format_lang::depth(&level.set.expr)).and_then(|(_guard, budget)| format_lang::members(&level.set.expr, &mut reader, budget));
    out.nodes = match members {
        Ok(Some(found)) => found.iter().filter_map(|e| reader.nodes.get(e.0 as usize).cloned()).collect(),
        Ok(None) => {
            out.error = Some(tr_fmt!("{} does not lead to a set of objects", level.set.text.trim()));
            Vec::new()
        }
        Err(e) => {
            out.error = Some(e);
            Vec::new()
        }
    };
    (out.reads, out.deps, out.steps) = (reader.reads, reader.deps, reader.pending);
    if out.nodes.len() > MAX_ENTRIES {
        out.error = Some(tr_fmt!("The list has more than {} entries", MAX_ENTRIES));
        out.nodes.clear();
    }
    for i in 0..out.nodes.len() {
        let mut name = At::Number(i + 1);
        if let Some(key) = &level.key {
            let nodes: Vec<Node> = at.iter().chain([&out.nodes[i]]).cloned().collect();
            let c = value(prj, obj, key, bindings, &nodes, None);
            if let Value::Error(e) = &c.value {
                out.error.get_or_insert(e.clone());
            }
            let text = At::Name(c.value.text());
            absorb(&mut out.reads, &mut out.deps, &mut out.steps, &c.reads, &c.deps, c.steps);
            if text != At::Name(String::new()) && !out.at.contains(&text) {
                name = text;
            }
        }
        out.at.push(name);
    }
    out
}

fn absorb(reads: &mut Vec<Read>, deps: &mut Vec<Dep>, steps: &mut u64, more_reads: &[Read], more_deps: &[Dep], more_steps: u64) {
    for r in more_reads {
        if !reads.contains(r) {
            reads.push(r.clone());
        }
    }
    for d in more_deps {
        if !deps.contains(d) {
            deps.push(d.clone());
        }
    }
    *steps = steps.saturating_add(more_steps);
}

/// The value of an expression of the list with its `each` at `nodes`.
fn value(prj: &Project, obj: &Object, clause: &Clause, bindings: &[Binding], nodes: &[Node], key: Option<&str>) -> Computed {
    match super::program(&clause.text, bindings) {
        Ok(p) => super::run_counted(prj, obj, key, &p, bindings, &at_counted(clause, nodes)),
        Err(e) => failed(describe(&clause.text, &e)),
    }
}

/// The value of one part of one entry; nothing where the list has no such entry.
pub(super) fn compute(prj: &Project, obj: &Object, d: &PropDef, key: &str) -> Computed {
    let list = match parsed(&d.format.text) {
        Ok(l) => l,
        Err(e) => return failed(describe(&d.format.text, &e)),
    };
    let Some((at, part)) = entry_of(d, &list, key) else { return failed(tr_fmt!("Unknown property: {}", key)) };
    let mut out = Computed { value: Value::Empty, steps: 0, reads: Vec::new(), deps: vec![Dep::Classes(obj.clone())] };
    let mut nodes: Vec<Node> = Vec::new();
    for place in &at {
        let set = counted(prj, obj, &list, &d.format.text, &d.format.bindings, &nodes);
        absorb(&mut out.reads, &mut out.deps, &mut out.steps, &set.reads, &set.deps, set.steps);
        if let Some(e) = &set.error {
            out.value = Value::Error(e.clone());
            return out;
        }
        let i = match place {
            At::Number(n) => Some(n - 1),
            name => set.at.iter().position(|x| x == name),
        };
        match i.and_then(|i| set.nodes.get(i)) {
            Some(n) => nodes.push(n.clone()),
            None => return out,
        }
    }
    let Some(clause) = list.part(part) else { return out };
    VALUES.with(|n| n.set(n.get() + 1));
    let c = value(prj, obj, clause, &d.format.bindings, &nodes, Some(key));
    absorb(&mut out.reads, &mut out.deps, &mut out.steps, &c.reads, &c.deps, c.steps);
    out.value = c.value;
    out
}

/// The entries the list has at an object, in their order, or why they cannot be counted.
pub fn entries(prj: &Project, obj: &Object, d: &PropDef) -> Result<Vec<Vec<At>>, String> {
    let list = parsed(&d.format.text).map_err(|e| describe(&d.format.text, &e))?;
    let _kept = keep(prj);
    let mut open: Vec<(Vec<At>, Vec<Node>)> = vec![Default::default()];
    for _ in &list.levels {
        let mut next = Vec::new();
        for (at, nodes) in open {
            let set = counted(prj, obj, &list, &d.format.text, &d.format.bindings, &nodes);
            if let Some(e) = &set.error {
                return Err(e.clone());
            }
            for (a, n) in set.at.iter().zip(&set.nodes) {
                next.push((at.iter().chain([a]).cloned().collect(), nodes.iter().chain([n]).cloned().collect()));
            }
            if next.len() > MAX_ENTRIES {
                return Err(tr_fmt!("The list has more than {} entries", MAX_ENTRIES));
            }
        }
        open = next;
    }
    Ok(open.into_iter().map(|(at, _)| at).collect())
}

/// The keys of the values the list has at an object, entry by entry. One that cannot be
/// counted has its first, which says why.
pub fn keys(prj: &Project, obj: &Object, d: &PropDef) -> Vec<String> {
    let Some(list) = list_of(d) else { return Vec::new() };
    let found = entries(prj, obj, d).unwrap_or_else(|_| vec![vec![At::Number(1); list.levels.len()]]);
    found.iter().flat_map(|at| list.parts.iter().map(move |(part, _)| format!("{}{}", d.key, format_lang::entry_text(at, part)))).collect()
}

/// A list that belongs to no property evaluated at an object: a line for every value.
pub(super) fn listing(prj: &Project, obj: &Object, text: &str) -> Result<Computed, FormatError> {
    parsed(text)?;
    let d = PropDef { format: crate::model::properties::FormatDef { text: text.into(), ..Default::default() }, ..Default::default() };
    let _kept = keep(prj);
    let mut out = Computed { value: Value::Empty, steps: 0, reads: Vec::new(), deps: Vec::new() };
    let mut lines = Vec::new();
    for key in keys(prj, obj, &d) {
        let c = compute(prj, obj, &d, &key);
        absorb(&mut out.reads, &mut out.deps, &mut out.steps, &c.reads, &c.deps, c.steps);
        if matches!(c.value, Value::Error(_)) {
            out.value = c.value;
            return Ok(out);
        }
        lines.push(format!("{key} {}", c.value.text()));
    }
    out.value = Value::Text(lines.join("\n"));
    Ok(out)
}
