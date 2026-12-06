//! Helpers of the tests of the typed commands: one step of a command, checked.

use crate::Plugins;
use openecraft_core::changes::{ChangeSet, Input};
use openecraft_core::engine::{Op, Origin as EngineOrigin};
use openecraft_core::history::History;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;

/// The ids of the pages and of what they hold, in order.
pub fn ids(prj: &Project) -> Vec<u64> {
    prj.pages.iter().flat_map(|pg| std::iter::once(pg.id).chain(pg.symbols.iter().map(|s| s.id)).chain(pg.wires.iter().map(|w| w.id)).chain(pg.texts.iter().map(|t| t.id))).collect()
}

/// Runs `name` on `prj` as a transaction and checks the step: the pages, device rows and parts not set whole (when `typed`),
/// undo restores the project and its ids exactly, redo makes the change again, and the
/// change set holds the keys of `touched` pages. Returns the project after the command.
pub fn step(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value, typed: bool, touched: &[u64]) -> Project {
    let mut work = prj.clone();
    let mut h = History::new(&work);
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
    (Plugins::new(Vec::<String>::new()), demo_project())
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
        Chain { plugins: Plugins::new(Vec::<String>::new()), prj, done: Vec::new() }
    }

    pub fn prepare(&mut self, name: &str, args: serde_json::Value) -> serde_json::Value {
        let command = self.plugins.command(name).unwrap().clone();
        self.plugins.run(&command, &mut self.prj, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    pub fn step(&mut self, name: &str, args: serde_json::Value) {
        self.prj = step(&self.plugins, &self.prj, name, args, true, &[]);
        self.done.push(name.into());
    }

    pub fn covers(&self, specs: &[crate::builtin::CtxSpec]) {
        self.covers_but(specs, &[]);
    }

    /// Like [`Chain::covers`], without the commands in `reads`: they only read the project and make no step.
    pub fn covers_but(&self, specs: &[crate::builtin::CtxSpec], reads: &[&str]) {
        for s in specs.iter().filter(|s| !reads.contains(&s.name)) {
            assert!(self.done.iter().any(|d| d == s.name), "{}: no typed step", s.name);
            assert!(crate::builtin::TYPED.contains(&s.name), "{}: not in TYPED", s.name);
        }
    }
}

/// The typed ops of the step of one command, and the project after it.
pub fn typed_ops(plugins: &Plugins, prj: &Project, name: &str, args: serde_json::Value) -> (Vec<openecraft_core::engine::TypedOp>, Project) {
    let mut work = prj.clone();
    let mut h = History::new(&work);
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
    plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap();
    ChangeSet::of_ops_in(&h.log().entries().last().unwrap().txn.ops, &work)
}
