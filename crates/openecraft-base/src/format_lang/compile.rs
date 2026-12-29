//! The compiled form of a format: a flat list of instructions for a small stack machine.
//! [`compile`] turns the tree into it once, folding the constant scalar work and computing a
//! `let` value once (into a slot, or into the program when it is constant); [`Program::run`]
//! runs it. Every node of the tree becomes the same ticks and charges the tree evaluator
//! makes (it shares its helpers), so an unfolded program takes exactly the steps the tree
//! takes and gives the same value; folding only takes steps away. The tree evaluator
//! (`evaluate`) stays as the oracle the tests compare with.
//!
//! Jumps are relative to the instruction after them, so a fragment of code keeps its meaning
//! wherever it is placed. Instructions never jump back: a program ends, and its cost
//! (`cost`) is the longest way through it.

use super::eval::{
    arithmetic, assemble, compare, equals, failure, grow, negate, order, weight_of, Eval, Fail, Item, Options, Outcome, Resolve, ResolveError, Step,
    DEFAULT_BUDGET,
};
use super::functions::find;
use super::parse::{Arg, Arm, Bin, Expr, Kind, Pattern, Seg, Un};
use super::rich;
use super::sets::{self, Node, Run};
use super::value::Value;
use openecraft_i18n::tr_fmt;
use std::cmp::Ordering;

/// A name of a path as written, for asking the model and for the cost.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PathStep {
    pub name: String,
    pub start: usize,
    pub indexed: bool,
}

/// A failure that is known when the program is made and happens when it is reached.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Raise {
    NamedValues(String),
    Count(String),
    SepOutside,
}

/// What a part of `sep(…)` is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Part {
    Text,
    Before,
    After,
    Bad,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Op {
    /// One step.
    Tick,
    /// A value known when compiling (a literal, a folded calculation, a constant `let`).
    Const(Value),
    /// The value of a `let` variable.
    Load(usize),
    Store(usize),
    /// A path with a filter or a function of sets: run by `sets`, with its expressions as code.
    Node(Box<Node<Vec<Op>>>),
    /// Reads a path; the indexes of the steps that have one are on the stack.
    Path(Box<[PathStep]>),
    /// Starts counting what a list or the values of a call hold (the first weight).
    Begin(usize),
    Grow,
    List(usize),
    Call(Box<str>, usize),
    /// `style` or `tab` with the names of its values.
    Parts(Box<str>, Box<[Option<String>]>),
    /// Pays for the value on the stack as a value the evaluator made.
    Take,
    Neg,
    Not,
    Arith(Bin),
    Compare(Bin),
    Xor,
    JoinText,
    ToBool,
    Between,
    In,
    Jump(usize),
    JumpIfNot(usize),
    JumpIfYes(usize),
    /// `and` / `or`: when the left value decides, its truth is the result and the right side is skipped.
    ShortCircuit(bool, usize),
    /// `coalesce` / `default`: a value that is not empty is the result and the rest is skipped.
    Keep(usize),
    PushEmpty,
    /// `on_error(value, fallback)`: the instructions of the value (this many), then of the
    /// fallback (this many); a failure of the value (not the budget) runs the fallback.
    OnError(usize, usize),
    Select,
    Raise(Raise),
    /// `match`: the pattern value / range / comparison against the scrutinee in a slot.
    TestEq(usize),
    TestRange(usize),
    TestCmp(Bin, usize),
    JoinBegin,
    SepStart,
    SepPart(Part),
    SepEnd,
    JoinValue,
    JoinEnd,
}

/// A format compiled: run it with [`Program::run`].
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub(super) ops: Vec<Op>,
    parts: bool,
    locals: usize,
    depth: usize,
    numeric_bool: bool,
    constants: bool,
}

impl Program {
    /// The levels of the syntax tree it was made from (what one run nests in the evaluator).
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Whether its value may be a text with parts ([`Value::Rich`]).
    pub fn gives_parts(&self) -> bool {
        self.parts
    }

    /// The number of instructions.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Runs the program with at most `budget` steps.
    pub fn run(&self, resolve: &mut dyn Resolve, budget: u64) -> Outcome {
        let options = Options { budget, numeric_bool: self.numeric_bool, constants: self.constants, lazy_if: true };
        let mut vm = Vm::new(Eval::new(resolve, &options), self.locals);
        let value = match vm.exec(&self.ops) {
            Ok(()) => vm.stack.pop().unwrap_or(Value::Empty),
            Err(f) => failure(f, budget),
        };
        Outcome { value, steps: vm.ev.steps.min(budget) }
    }
}

/// Compiles a parsed format. `options` say how comparisons and `if` behave
/// (`budget` has no meaning here); the program keeps them.
pub fn compile(expr: &Expr, options: &Options) -> Program {
    compile_with(expr, options, true)
}

/// [`compile`] with or without folding: an unfolded program takes the steps of the tree.
pub(super) fn compile_with(expr: &Expr, options: &Options, fold: bool) -> Program {
    let mut c = Compiler { options, fold, env: Vec::new(), used: 0, most: 0 };
    let ops = c.expr(expr);
    Program { ops, parts: rich::gives_parts(expr), locals: c.most, depth: super::depth(expr), numeric_bool: options.numeric_bool, constants: options.constants }
}

enum Bound {
    Slot(usize),
    Const(Value),
}

struct Compiler<'a> {
    options: &'a Options,
    fold: bool,
    env: Vec<(String, Bound)>,
    used: usize,
    most: usize,
}

fn scalar(v: &Value) -> bool {
    !matches!(v, Value::Text(_) | Value::List(_) | Value::Error(_))
}

/// The scalar value a fragment of code is, if it is just that.
fn constant(code: &[Op]) -> Option<&Value> {
    match code {
        [Op::Const(v)] => Some(v),
        _ => None,
    }
}

fn raise(code: &mut Vec<Op>, r: Raise) {
    code.push(Op::Tick);
    code.push(Op::Raise(r));
}

impl Compiler<'_> {
    fn expr(&mut self, e: &Expr) -> Vec<Op> {
        match &e.kind {
            Kind::Num(x) => vec![Op::Const(Value::Num(*x))],
            Kind::Quantity(x, u) => vec![Op::Const(Value::quantity(*x, u))],
            Kind::Text(t) => vec![Op::Const(Value::Text(t.clone()))],
            Kind::Bool(b) => vec![Op::Const(Value::Bool(*b))],
            Kind::Empty => vec![Op::Const(Value::Empty)],
            Kind::Path(segs) if !self.options.numeric_bool && sets::filters(segs) => self.node(e),
            Kind::Call(name, args) if !self.options.numeric_bool && sets::is_set_call(name, args) => self.node(e),
            Kind::Path(segs) => self.path(segs),
            Kind::List(items) => {
                let mut code = vec![Op::Tick, Op::Begin(1)];
                for i in items {
                    code.push(Op::Tick);
                    code.extend(self.expr(i));
                    code.push(Op::Grow);
                }
                code.push(Op::List(items.len()));
                code
            }
            Kind::Unary(un, x) => {
                let mut code = vec![Op::Tick];
                code.extend(self.expr(x));
                code.push(if *un == Un::Neg { Op::Neg } else { Op::Not });
                self.folded(code)
            }
            Kind::Binary(op, a, b) => self.binary(*op, a, b),
            Kind::Between(v, lo, hi) => {
                let mut code = vec![Op::Tick];
                for x in [v, lo, hi] {
                    code.extend(self.expr(x));
                }
                code.push(Op::Between);
                self.folded(code)
            }
            Kind::In(v, list) => {
                let mut code = vec![Op::Tick];
                code.extend(self.expr(v));
                code.extend(self.expr(list));
                code.push(Op::In);
                code
            }
            Kind::Call(name, args) => self.call(name, args),
            Kind::If(c, then, otherwise) => {
                let condition = self.expr(c);
                let (yes, no) = (self.expr(then), otherwise.as_ref().map_or_else(|| vec![Op::PushEmpty], |o| self.expr(o)));
                // A condition known beforehand leaves one branch.
                match constant(&condition).filter(|_| self.fold) {
                    Some(v) => if v.truth() { yes } else { no },
                    None => {
                        let mut out = vec![Op::Tick];
                        out.extend(branches(condition, yes, no));
                        out
                    }
                }
            }
            Kind::Let(name, value, body) => {
                let code = self.expr(value);
                let mut out = vec![Op::Tick];
                let bound = match constant(&code).filter(|_| self.fold) {
                    Some(v) => Bound::Const(v.clone()),
                    None => {
                        out.extend(code);
                        let slot = self.slot();
                        out.push(Op::Store(slot));
                        Bound::Slot(slot)
                    }
                };
                let slotted = matches!(bound, Bound::Slot(_));
                self.env.push((name.clone(), bound));
                out.extend(self.expr(body));
                self.env.pop();
                if slotted {
                    self.used -= 1;
                }
                out
            }
            Kind::Match(v, arms) => self.matching(v, arms),
        }
    }

    /// A path with a filter or a call of a function of sets, as one instruction that runs its
    /// expressions (compiled here) the way the tree evaluator runs them.
    fn node(&mut self, e: &Expr) -> Vec<Op> {
        let variables: Vec<String> = self.env.iter().map(|(n, _)| n.clone()).collect();
        let node = sets::build(e, &|n| variables.iter().any(|v| v == n), &mut |x| self.expr(x));
        vec![Op::Tick, Op::Node(Box::new(node))]
    }

    fn slot(&mut self) -> usize {
        self.used += 1;
        self.most = self.most.max(self.used);
        self.used - 1
    }

    fn path(&mut self, segs: &[Seg]) -> Vec<Op> {
        if let [s] = segs {
            if s.index.is_none() {
                match self.env.iter().rev().find(|(n, _)| *n == s.name) {
                    Some((_, Bound::Slot(i))) => return vec![Op::Load(*i)],
                    Some((_, Bound::Const(v))) => return vec![Op::Const(v.clone())],
                    None => {}
                }
            }
        }
        let mut code = vec![Op::Tick];
        let mut steps = Vec::with_capacity(segs.len());
        for s in segs {
            if let Some(i) = &s.index {
                code.extend(self.expr(i));
            }
            steps.push(PathStep { name: s.name.clone(), start: s.span.start, indexed: s.index.is_some() });
        }
        code.push(Op::Path(steps.into()));
        code
    }

    fn binary(&mut self, op: Bin, a: &Expr, b: &Expr) -> Vec<Op> {
        let (left, right) = (self.expr(a), self.expr(b));
        let mut code = vec![Op::Tick];
        code.extend(left);
        match op {
            Bin::Or | Bin::And => {
                code.push(Op::ShortCircuit(op == Bin::Or, right.len() + 1));
                code.extend(right);
                code.push(Op::ToBool);
            }
            _ => {
                code.extend(right);
                code.push(match op {
                    Bin::Xor => Op::Xor,
                    Bin::Eq | Bin::Ne | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => Op::Compare(op),
                    Bin::Join => Op::JoinText,
                    _ => Op::Arith(op),
                });
            }
        }
        if op == Bin::Join { code } else { self.folded(code) }
    }

    /// Replaces the code of a calculation by its value when all it works on is constant
    /// scalars and it gives a scalar without failing. Texts and lists are never folded, so
    /// that what they weigh is paid for at every run; a failing calculation stays, to fail
    /// when it is reached.
    fn folded(&mut self, code: Vec<Op>) -> Vec<Op> {
        if !self.fold {
            return code;
        }
        let pure = code.iter().all(|op| !matches!(op, Op::Path(_) | Op::Node(_) | Op::Load(_) | Op::Store(_)));
        let scalars = code.iter().all(|op| match op {
            Op::Const(v) => scalar(v),
            Op::Raise(_) | Op::List(_) | Op::JoinBegin | Op::JoinText => false,
            _ => true,
        });
        if !pure || !scalars {
            return code;
        }
        let options = Options { budget: DEFAULT_BUDGET, numeric_bool: self.options.numeric_bool, constants: self.options.constants, lazy_if: true };
        let mut names = NoNames;
        let mut vm = Vm::new(Eval::new(&mut names, &options), 0);
        match vm.exec(&code) {
            Ok(()) => match vm.stack.pop() {
                Some(v) if scalar(&v) && vm.stack.is_empty() => vec![Op::Const(v)],
                _ => code,
            },
            Err(_) => code,
        }
    }

    fn call(&mut self, name: &str, args: &[Arg]) -> Vec<Op> {
        let mut code = Vec::new();
        let parts = rich::takes_names(name) && !self.options.numeric_bool;
        if name != "sep" && !parts && args.iter().any(|a| a.name.is_some()) {
            raise(&mut code, Raise::NamedValues(name.to_string()));
            return code;
        }
        let wrong = |code: &mut Vec<Op>| raise(code, Raise::Count(name.to_string()));
        match name {
            "if" => {
                if args.len() != 3 {
                    wrong(&mut code);
                    return code;
                }
                let (c, yes, no) = (self.expr(&args[0].value), self.expr(&args[1].value), self.expr(&args[2].value));
                if self.options.lazy_if {
                    return match constant(&c).filter(|_| self.fold) {
                        Some(v) => if v.truth() { yes } else { no },
                        None => {
                            let mut out = vec![Op::Tick];
                            out.extend(branches(c, yes, no));
                            out
                        }
                    };
                }
                code.push(Op::Tick);
                for part in [c, yes, no] {
                    code.extend(part);
                }
                code.push(Op::Select);
            }
            "coalesce" => {
                code.push(Op::Tick);
                let mut keeps = Vec::new();
                for a in args {
                    code.extend(self.expr(&a.value));
                    keeps.push(code.len());
                    code.push(Op::Keep(0));
                }
                code.push(Op::PushEmpty);
                for at in keeps {
                    code[at] = Op::Keep(code.len() - at - 1);
                }
            }
            "default" => {
                if args.len() != 2 {
                    wrong(&mut code);
                    return code;
                }
                code.push(Op::Tick);
                code.extend(self.expr(&args[0].value));
                let otherwise = self.expr(&args[1].value);
                code.push(Op::Keep(otherwise.len()));
                code.extend(otherwise);
            }
            // Not in the template dialect, which has no such function.
            "on_error" if !self.options.numeric_bool => {
                if args.len() != 2 {
                    wrong(&mut code);
                    return code;
                }
                let (value, fallback) = (self.expr(&args[0].value), self.expr(&args[1].value));
                // A value known beforehand cannot fail.
                if constant(&value).is_some() && self.fold {
                    return value;
                }
                code.push(Op::Tick);
                code.push(Op::OnError(value.len(), fallback.len()));
                code.extend(value);
                code.extend(fallback);
            }
            "join" => {
                if args.is_empty() {
                    wrong(&mut code);
                    return code;
                }
                code.push(Op::Tick);
                code.extend(self.expr(&args[0].value));
                code.push(Op::JoinBegin);
                for a in &args[1..] {
                    code.push(Op::Tick);
                    match &a.value.kind {
                        Kind::Call(n, parts) if n == "sep" => {
                            code.push(Op::SepStart);
                            let mut text = false;
                            for p in parts {
                                code.extend(self.expr(&p.value));
                                code.push(Op::SepPart(match p.name.as_deref() {
                                    None if !text => {
                                        text = true;
                                        Part::Text
                                    }
                                    Some("before") => Part::Before,
                                    Some("after") => Part::After,
                                    _ => Part::Bad,
                                }));
                            }
                            code.push(Op::SepEnd);
                        }
                        _ => {
                            code.extend(self.expr(&a.value));
                            code.push(Op::JoinValue);
                        }
                    }
                }
                code.push(Op::JoinEnd);
                code.push(Op::Take);
            }
            "sep" => raise(&mut code, Raise::SepOutside),
            _ => {
                code.push(Op::Tick);
                code.push(Op::Begin(0));
                for a in args {
                    code.extend(self.expr(&a.value));
                    code.push(Op::Grow);
                }
                if parts {
                    code.push(Op::Parts(name.into(), args.iter().map(|a| a.name.clone()).collect()));
                    code.push(Op::Take);
                    return code;
                }
                code.push(Op::Call(name.into(), args.len()));
                code.push(Op::Take);
                // Only a call of a function of the table that takes plain values can be folded.
                if find(name).is_some() && name != "text" && !super::regex::is_regex(name) && !matches!(name, "replace" | "translation") {
                    return self.folded(code);
                }
            }
        }
        code
    }

    fn matching(&mut self, v: &Expr, arms: &[Arm]) -> Vec<Op> {
        let mut code = vec![Op::Tick];
        code.extend(self.expr(v));
        let slot = self.slot();
        code.push(Op::Store(slot));
        let mut ends = Vec::new();
        for arm in arms {
            let mut yes = Vec::new();
            for p in &arm.patterns {
                code.push(Op::Tick);
                match p {
                    Pattern::Any => {
                        yes.push(code.len());
                        code.push(Op::Jump(0));
                        continue;
                    }
                    Pattern::Value(e) => {
                        code.extend(self.expr(e));
                        code.push(Op::TestEq(slot));
                    }
                    Pattern::Range(lo, hi) => {
                        code.extend(self.expr(lo));
                        code.extend(self.expr(hi));
                        code.push(Op::TestRange(slot));
                    }
                    Pattern::Cmp(op, e) => {
                        code.extend(self.expr(e));
                        code.push(Op::TestCmp(*op, slot));
                    }
                }
                yes.push(code.len());
                code.push(Op::JumpIfYes(0));
            }
            let skip = code.len();
            code.push(Op::Jump(0));
            for at in yes {
                let skip = code.len() - at - 1;
                code[at] = if matches!(code[at], Op::Jump(_)) { Op::Jump(skip) } else { Op::JumpIfYes(skip) };
            }
            code.extend(self.expr(&arm.body));
            ends.push(code.len());
            code.push(Op::Jump(0));
            code[skip] = Op::Jump(code.len() - skip - 1);
        }
        code.push(Op::PushEmpty);
        for at in ends {
            code[at] = Op::Jump(code.len() - at - 1);
        }
        self.used -= 1;
        code
    }
}

/// `condition`, then `yes` or `no`.
fn branches(condition: Vec<Op>, yes: Vec<Op>, no: Vec<Op>) -> Vec<Op> {
    let mut code = condition;
    code.push(Op::JumpIfNot(yes.len() + 1));
    code.extend(yes);
    code.push(Op::Jump(no.len()));
    code.extend(no);
    code
}

/// A model without names, for folding.
struct NoNames;

impl Resolve for NoNames {
    fn path(&mut self, _: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }
}

struct JoinFrame {
    separator: Value,
    held: usize,
    items: Vec<Item>,
    /// The `sep(…)` being read: text, before, after.
    sep: (Option<Value>, usize, usize),
}

struct Vm<'a> {
    ev: Eval<'a>,
    stack: Vec<Value>,
    locals: Vec<Value>,
    held: Vec<usize>,
    joins: Vec<JoinFrame>,
}

impl<'a> Run<'a, Vec<Op>> for Vm<'a> {
    fn ev(&mut self) -> &mut Eval<'a> {
        &mut self.ev
    }

    fn run(&mut self, body: &Vec<Op>) -> Result<Value, Fail> {
        self.exec(body)?;
        Ok(self.pop())
    }
}

fn wrong_count(name: &str) -> Fail {
    Fail::Error(tr_fmt!("Wrong number of values for {}", name))
}

impl<'a> Vm<'a> {
    fn new(ev: Eval<'a>, locals: usize) -> Vm<'a> {
        Vm { ev, stack: Vec::new(), locals: vec![Value::Empty; locals], held: Vec::new(), joins: Vec::new() }
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or(Value::Empty)
    }

    fn pop_two(&mut self) -> (Value, Value) {
        let b = self.pop();
        (self.pop(), b)
    }

    fn top(&mut self) -> &mut JoinFrame {
        self.joins.last_mut().expect("a join frame")
    }

    fn node(&mut self, node: &Node<Vec<Op>>) -> Result<(), Fail> {
        let v = sets::value(self, node)?;
        self.stack.push(v);
        Ok(())
    }

    /// Calls a function with its `n` values from the stack (`style` and `tab` with their names).
    fn function(&mut self, name: &str, n: usize, names: Option<&[Option<String>]>) -> Result<(), Fail> {
        let values = self.stack.split_off(self.stack.len() - n);
        self.held.pop();
        let v = match names {
            Some(names) => rich::call(&mut self.ev, name, names, values)?,
            None => self.ev.apply(name, &values)?,
        };
        self.stack.push(v);
        Ok(())
    }

    fn exec(&mut self, ops: &[Op]) -> Result<(), Fail> {
        let mut ip = 0;
        while let Some(op) = ops.get(ip) {
            ip += 1;
            match op {
                Op::Tick => self.ev.tick()?,
                Op::Const(v) => {
                    self.ev.tick()?;
                    self.ev.charge(weight_of(v))?;
                    self.stack.push(v.clone());
                }
                Op::Load(i) => {
                    self.ev.tick()?;
                    self.ev.charge(weight_of(&self.locals[*i]))?;
                    self.stack.push(self.locals[*i].clone());
                }
                Op::Store(i) => self.locals[*i] = self.pop(),
                Op::Path(segs) => {
                    let mut indexes = self.stack.split_off(self.stack.len() - segs.iter().filter(|s| s.indexed).count()).into_iter();
                    let steps = segs.iter().map(|s| Step { name: s.name.clone(), index: if s.indexed { indexes.next() } else { None }, start: s.start }).collect();
                    let v = self.ev.resolve_steps(steps)?;
                    self.stack.push(v);
                }
                Op::Node(node) => self.node(node)?,
                Op::Begin(first) => self.held.push(*first),
                Op::Grow => {
                    let weight = weight_of(self.stack.last().unwrap_or(&Value::Empty));
                    grow(self.held.last_mut().expect("a count"), weight)?;
                }
                Op::List(n) => {
                    let items = self.stack.split_off(self.stack.len() - n);
                    self.held.pop();
                    let v = self.ev.take(Value::List(items))?;
                    self.stack.push(v);
                }
                Op::Call(name, n) => self.function(name, *n, None)?,
                Op::Parts(name, names) => self.function(name, names.len(), Some(names))?,
                Op::Take => {
                    let v = self.pop();
                    let v = self.ev.take(v)?;
                    self.stack.push(v);
                }
                Op::Neg => {
                    let v = negate(self.pop())?;
                    self.stack.push(v);
                }
                Op::Not => {
                    let v = self.pop();
                    let v = self.ev.not(&v);
                    self.stack.push(v);
                }
                Op::Arith(op) => {
                    let (l, r) = self.pop_two();
                    self.stack.push(arithmetic(*op, &l, &r)?);
                }
                Op::Compare(op) => {
                    let (l, r) = self.pop_two();
                    let v = self.ev.compare_values(*op, &l, &r)?;
                    self.stack.push(v);
                }
                Op::Xor => {
                    let (l, r) = self.pop_two();
                    let v = self.ev.boolean(l.truth() != r.truth());
                    self.stack.push(v);
                }
                Op::JoinText => {
                    let (l, r) = self.pop_two();
                    let v = self.ev.join_text(&l, &r)?;
                    self.stack.push(v);
                }
                Op::ToBool => {
                    let v = self.pop().truth();
                    let v = self.ev.boolean(v);
                    self.stack.push(v);
                }
                Op::Between => {
                    let hi = self.pop();
                    let (v, lo) = self.pop_two();
                    let r = self.ev.between(&v, &lo, &hi)?;
                    self.stack.push(r);
                }
                Op::In => {
                    let (v, list) = self.pop_two();
                    let r = self.ev.contains(&v, &list)?;
                    self.stack.push(r);
                }
                Op::Jump(n) => ip += n,
                Op::JumpIfNot(n) => {
                    if !self.pop().truth() {
                        ip += n;
                    }
                }
                Op::JumpIfYes(n) => {
                    if self.pop().truth() {
                        ip += n;
                    }
                }
                Op::ShortCircuit(or, n) => {
                    let t = self.pop().truth();
                    if t == *or {
                        let v = self.ev.boolean(t);
                        self.stack.push(v);
                        ip += n;
                    }
                }
                Op::Keep(n) => {
                    if self.stack.last().is_some_and(|v| !v.is_empty()) {
                        ip += n;
                    } else {
                        self.stack.pop();
                    }
                }
                Op::PushEmpty => self.stack.push(Value::Empty),
                Op::OnError(n, m) => ip += self.on_error(&ops[ip..ip + n], *m)?,
                Op::Select => {
                    let otherwise = self.pop();
                    let (condition, then) = self.pop_two();
                    self.stack.push(if condition.truth() { then } else { otherwise });
                }
                Op::Raise(r) => {
                    return Err(Fail::Error(match r {
                        Raise::NamedValues(name) => tr_fmt!("{} takes no named values", name),
                        Raise::Count(name) => tr_fmt!("Wrong number of values for {}", name),
                        Raise::SepOutside => tr_fmt!("{} belongs inside join", "sep"),
                    }))
                }
                Op::TestEq(slot) => {
                    let x = self.pop();
                    self.ev.work(&[&self.locals[*slot], &x])?;
                    self.stack.push(Value::Bool(equals(&self.locals[*slot], &x)));
                }
                Op::TestRange(slot) => {
                    let (lo, hi) = self.pop_two();
                    self.ev.work(&[&self.locals[*slot], &lo, &hi])?;
                    let v = &self.locals[*slot];
                    let inside = order(v, &lo)? != Ordering::Less && order(v, &hi)? != Ordering::Greater;
                    self.stack.push(Value::Bool(inside));
                }
                Op::TestCmp(op, slot) => {
                    let x = self.pop();
                    self.ev.work(&[&self.locals[*slot], &x])?;
                    self.stack.push(Value::Bool(compare(*op, &self.locals[*slot], &x)?));
                }
                Op::JoinBegin | Op::SepStart | Op::SepPart(_) | Op::SepEnd | Op::JoinValue | Op::JoinEnd => self.join_op(op)?,
            }
        }
        Ok(())
    }

    /// Runs the instructions of the value of an `on_error`; when they fail (not by the budget)
    /// the state is as it was before them and the fallback, of `fallback` instructions, runs
    /// next. Gives how many instructions to go on: past the value and the fallback when it
    /// worked, past the value when it did not.
    fn on_error(&mut self, value: &[Op], fallback: usize) -> Result<usize, Fail> {
        let (stack, held, joins) = (self.stack.len(), self.held.len(), self.joins.len());
        match self.exec(value) {
            Ok(()) => Ok(value.len() + fallback),
            Err(Fail::Error(_)) => {
                self.stack.truncate(stack);
                self.held.truncate(held);
                self.joins.truncate(joins);
                Ok(value.len())
            }
            Err(budget) => Err(budget),
        }
    }

    /// The instructions of `join(…)`: its separator, the values and the `sep(…)` among them.
    fn join_op(&mut self, op: &Op) -> Result<(), Fail> {
        match op {
            Op::JoinBegin => {
                let separator = rich::as_text(self.pop());
                let held = weight_of(&separator);
                self.joins.push(JoinFrame { separator, held, items: Vec::new(), sep: (None, 1, 1) });
            }
            Op::SepStart => self.top().sep = (None, 1, 1),
            Op::SepPart(part) => {
                let v = self.pop();
                match part {
                    Part::Text => self.top().sep.0 = Some(rich::as_text(v)),
                    Part::Before => self.top().sep.1 = v.num()?.max(0.0) as usize,
                    Part::After => self.top().sep.2 = v.num()?.max(0.0) as usize,
                    Part::Bad => return Err(wrong_count("sep")),
                }
            }
            Op::SepEnd => {
                let (text, before, after) = std::mem::take(&mut self.top().sep);
                let text = text.ok_or_else(|| wrong_count("sep"))?;
                let frame = self.top();
                grow(&mut frame.held, weight_of(&text) + 1)?;
                frame.items.push(Item::Separator { text, before, after });
            }
            Op::JoinValue => {
                let v = self.pop();
                let frame = self.top();
                let texts = match v {
                    Value::List(list) => list,
                    v => vec![v],
                };
                for v in texts {
                    let text = rich::as_text(v);
                    grow(&mut frame.held, weight_of(&text) + 1)?;
                    frame.items.push(Item::Value(text));
                }
            }
            _ => {
                let mut frame = self.joins.pop().expect("a join frame");
                grow(&mut frame.held, weight_of(&frame.separator).saturating_mul(frame.items.len()))?;
                self.stack.push(assemble(&frame.separator, &frame.items));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
