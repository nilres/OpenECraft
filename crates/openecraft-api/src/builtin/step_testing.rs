//! Helpers of the tests of the typed commands: one step of a command, checked.

use crate::Plugins;
use openecraft_core::changes::{ChangeSet, Input};
use openecraft_core::engine::{Op, Origin as EngineOrigin};
use openecraft_core::history::History;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::sample::demo_project;

/// The ids of the pages and of what they hold, in order.
pub fn ids(prj: &Project) -> Vec<u64> {
    prj.pages.iter().flat_map(|pg| std::iter::once(pg.id).chain(pg.symbols.iter().map(|s| s.id)).chain(pg.wires.iter().map(|w| w.id)).chain(pg.texts.iter().map(|t| t.id))).collect()
}

/// Runs `name` on `prj` as a transaction and checks the step: the pages, device rows and parts not set whole (when `typed`),
/// undo restores the project and its ids exactly, redo makes the change again, and the
/// change set holds the keys of `touched` pages. Returns the project after the command.
pub fn step(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value, typed: bool, touched: &[u64]) -> Project {
    on_released_pages(plugins, prj, name, &args);
    let mut work = prj.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    let command = plugins.command(name).unwrap();
    plugins.run_txn(command, &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_ne!(&work, prj, "{name} changed nothing");
    let entry = h.log().entries().last().unwrap();
    assert_eq!(entry.txn.command, name);
    if typed {
        assert!(entry.txn.ops.iter().all(|o| matches!(o, Op::Typed(t) if !t.is_whole_objects())), "{name} set the objects whole: {:?}", entry.txn.ops);
    }
    let set = ChangeSet::of_ops_in(&entry.txn.ops, &work);
    for &id in touched {
        assert!(set.contains(Input::Page(id)), "{name}: no key for page {id} in {set:?}");
    }
    let after = work.clone();
    h.undo(&mut work);
    assert_eq!(&work, prj, "{name}: undo");
    assert_eq!(ids(&work), ids(prj), "{name}: undo keeps the ids");
    h.redo(&mut work);
    assert_eq!(work, after, "{name}: redo");
    assert_eq!(ids(&work), ids(&after), "{name}: redo keeps the ids");
    after
}

pub fn setup() -> (Plugins, Project) {
    (super::testing::signing(), demo_project())
}

/// A project taken from step to step: [`Chain::step`] checks one command as [`step`] does and
/// goes on with its result, [`Chain::prepare`] only runs a command to set things up, and
/// [`Chain::covers`] fails for a command of `specs` no step ran.
pub struct Chain {
    pub plugins: Plugins,
    pub prj: Project,
    done: Vec<String>,
}

impl Chain {
    pub fn new(mut prj: Project) -> Chain {
        prj.normalize();
        Chain { plugins: super::testing::signing(), prj, done: Vec::new() }
    }

    pub fn prepare(&mut self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let command = self.plugins.command(name).unwrap().clone();
        self.plugins.run(&command, &mut self.prj, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    pub fn step(&mut self, name: &str, args: serde_json::Value) {
        self.prj = step(&self.plugins, &self.prj, name, args, true, &[]);
        self.done.push(name.into());
    }

    /// The commands of `specs` that only read ([`crate::builtin::effect`] `Read`) are those of `reads`, in
    /// order, and each command of `reads` (also one of another table) runs on the project so far without a
    /// step and without a change.
    pub fn reads(&self, specs: &[crate::builtin::CtxSpec], reads: &[(&str, serde_json::Value)]) {
        let read: Vec<&str> = specs.iter().map(|s| s.name).filter(|n| crate::builtin::effect(n) == crate::Effect::Read).collect();
        let listed: Vec<&str> = reads.iter().map(|(n, _)| *n).filter(|n| specs.iter().any(|s| s.name == *n)).collect();
        assert_eq!(read, listed, "the reads of the area");
        for (name, args) in reads {
            let (r, work, steps) = attempt(&self.plugins, &self.prj, name, args.clone());
            r.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(steps == 0 && work == self.prj, "{name} made a step");
        }
    }

    /// Every command of `specs` is in `TYPED`, and each that changes the project made a typed step
    /// (the commands that only read, [`crate::builtin::effect`] `Read`, make none).
    pub fn covers(&self, specs: &[crate::builtin::CtxSpec]) {
        for s in specs {
            assert!(crate::builtin::TYPED.contains(&s.name), "{}: not in TYPED", s.name);
            if crate::builtin::effect(s.name) == crate::Effect::Change {
                assert!(self.done.iter().any(|d| d == s.name), "{}: no typed step", s.name);
            }
        }
    }
}

/// Runs `name` on a copy of `prj` as a transaction: its result, the project after it and the steps it made.
pub fn attempt(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> (Result<serde_json::Value, String>, Project, usize) {
    let mut work = prj.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    let r = plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).map(|(v, _)| v);
    let steps = h.log().entries().len();
    (r, work, steps)
}

/// Runs `name`, a command that only reads, as a transaction on `prj`: it has a context body, makes no step and changes
/// nothing; gives its answer.
pub fn read(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    assert!(plugins.command(name).unwrap().ctx.is_some(), "{name} has no context body");
    assert_eq!(crate::builtin::effect(name), crate::Effect::Read, "{name} is no read");
    let (r, work, steps) = attempt(plugins, prj, name, args);
    assert!(steps == 0 && &work == prj, "{name} made a step or changed the project");
    r
}

/// Runs `name` as a transaction on `prj`, which must fail: the project is as it was and no step is recorded. Gives the error.
pub fn refused(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> String {
    let (r, work, steps) = attempt(plugins, prj, name, args.clone());
    let err = r.expect_err(&format!("{name} {args} did not fail"));
    assert!(steps == 0 && &work == prj, "{name} {args}: a failing call changed the project or made a step");
    err
}

/// The typed ops of the step of one command, and the project after it.
pub fn typed_ops(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> (Vec<openecraft_core::engine::TypedOp>, Project) {
    let mut work = prj.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let ops = h.log().entries().last().unwrap().txn.ops.iter().filter_map(|o| if let Op::Typed(t) = o { Some(t.clone()) } else { None }).collect();
    (ops, work)
}

/// Checks that the devices whose tag differs after the step of `name` were renamed by one id-keyed op each (the
/// id stays in `names`, no delete and create of their ids), and that undo and redo restore the same ids.
/// Returns how many devices were renamed.
pub fn assert_renames_by_id(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> usize {
    use openecraft_core::engine::TypedOp;
    let (ops, after) = typed_ops(plugins, prj, name, args.clone());
    let moved: Vec<(u64, &String, &String)> = prj
        .names
        .iter()
        .filter_map(|(tag, id)| after.names.iter().find(|(_, x)| *x == id).filter(|(t, _)| *t != tag).map(|(t, _)| (*id, tag, t)))
        .collect();
    for (id, before, now) in &moved {
        let n = ops.iter().filter(|o| matches!(o, TypedOp::RenameDevice { id: i, before: b, after: a } if i == id && b == *before && a == *now)).count();
        assert_eq!(n, 1, "{name}: device {before} -> {now} is {n} rename ops in {ops:?}");
        assert!(!ops.iter().any(|o| matches!(o, TypedOp::DeviceId { tag, .. } if tag == *before || tag == *now)), "{name}: the id of {before} was set apart from its rename");
    }
    let renames = ops.iter().filter(|o| matches!(o, TypedOp::RenameDevice { .. })).count();
    assert_eq!(renames, moved.len(), "{name}: renames without a moved id");
    let mut work = prj.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap();
    assert_eq!(work, after);
    h.undo(&mut work);
    assert!(&work == prj && work.names == prj.names && work.device_tables_agree(), "{name}: undo restores the ids");
    h.redo(&mut work);
    assert!(work == after && work.names == after.names && work.device_tables_agree(), "{name}: redo restores the ids");
    renames
}

/// The inputs a command's step changes.
pub fn changes(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> ChangeSet {
    let mut work = prj.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap();
    ChangeSet::of_ops_in(&h.log().entries().last().unwrap().txn.ops, &work)
}

/// The commands that may change how a released page is drawn, on purpose, and why.
const REDRAWS: [(&str, &str); 18] = [
    ("generate_from_specification", "a new project in the place of the open one"),
    ("generate_meter_cabinet", "a new project in the place of the open one"),
    ("define_page_type", "a definition of the whole project"),
    ("set_cross_references", "a setting of the whole project"),
    ("set_structure_aspects", "the aspects in the full name of the pages, a setting of the whole project"),
    ("set_stamp", "a setting of the whole project"),
    ("set_default_frame", "a setting of the whole project"),
    ("set_default_title_block", "a setting of the whole project"),
    ("delete_title_block", "a library of the whole project"),
    ("set_revision_marking", "the marks of the revisions"),
    ("delete_revision", "the revision in the title block"),
    ("add_accessory", "the contact image, a reference to the contacts of the part"),
    ("replace_part", "the contact image, a reference to the contacts of the part"),
    ("set_device_part_quantity", "the contact image, a reference to the contacts of the part"),
    ("couple_plugs", "a reference to another device"),
    ("uncouple_plugs", "a reference to another device"),
    ("link_fluid_device", "a reference to another device"),
    ("sync_electro_fluid", "a reference to another device"),
];

/// Runs `name` on `prj` with every page released: the pages are drawn as before or the command is one of [`REDRAWS`], and
/// what it was allowed to do is undone and done again. One refused for them does its work with the next revision.
pub fn on_released_pages(plugins: &Plugins, prj: &Project, name: &str, args: &serde_json::Value) {
    let mut was = prj.clone();
    was.pages.iter_mut().for_each(|pg| pg.locked = true);
    let mut work = was.clone();
    let mut h = History::new(&work);
    h.program.person = "Kim".into();
    let command = plugins.command(name).unwrap();
    let ran = plugins.run_txn(command, &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap());
    if let Err(e) = &ran {
        assert!(work == was && h.log().entries().is_empty(), "{name}: refused on released pages, but it changed the project");
        if !e.contains(crate::START_REVISION) {
            return;
        }
        let mut args = args.clone();
        args[crate::START_REVISION] = true.into();
        plugins.run_txn(command, &mut h, &mut work, EngineOrigin::Editor, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name} with the next revision: {e}"));
    } else if !REDRAWS.iter().any(|(n, _)| *n == name) {
        assert_draws_the_same(&was, &work, name);
    }
    if h.log().entries().is_empty() {
        return;
    }
    let after = work.clone();
    assert_eq!(h.undo(&mut work), None, "{name}: undo on released pages");
    assert!(work == was, "{name}: undo on released pages restores the project");
    assert_eq!(h.redo(&mut work), None, "{name}: redo on released pages");
    assert!(work == after, "{name}: redo on released pages makes the change again");
}

/// The pages of `was` are drawn in `now` as they were. Not looked at: pages that draw the panel layout, which follow it, and
/// pages whose number in the project changed, as others came, went or moved (it is in every title block).
fn assert_draws_the_same(was: &Project, now: &Project, name: &str) {
    use openecraft_core::analysis::Analysis;
    if was.pages.iter().map(|pg| pg.id).ne(now.pages.iter().map(|pg| pg.id)) {
        return;
    }
    let (before, after) = (Analysis::build(was), Analysis::build(now));
    for (i, pg) in was.pages.iter().enumerate().filter(|(_, pg)| !matches!(pg.kind, PageKind::Mounting(_) | PageKind::Drilling(_) | PageKind::Model(_))) {
        let (a, b) = (openecraft_core::svg::page_svg_with(was, &before, i), openecraft_core::svg::page_svg_with(now, &after, i));
        let differs = a.split('<').zip(b.split('<')).find(|(x, y)| x != y);
        assert!(a == b, "{name} changed how the released page {} is drawn: {differs:?}", pg.name);
    }
}
