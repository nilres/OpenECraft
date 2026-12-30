//! The tree evaluator of the format language: values, units, the core functions, a step
//! counter and `Error` values. Base knows no model: names and paths are asked of a
//! [`Resolve`]. Mathematics is `libm`, so results have the same bits everywhere.

use super::functions::{find, free, function, Function};
use super::parse::{Arg, Arm, Bin, Expr, Kind, Pattern, Seg, Un};
use super::{rich, sets};
use super::value::{number_text, Value};
use openecraft_i18n::tr_fmt;
use std::cmp::Ordering;

/// The steps a format may take unless its caller says otherwise.
pub const DEFAULT_BUDGET: u64 = 10_000;

/// The most a value may weigh: a text counts its bytes, a list one and what it holds. The
/// step budget bounds the number of steps, this bounds the memory a step can use (`let b = a & a`
/// doubles a text per line). A longer value is an `Error`.
pub const MAX_SIZE: usize = 100_000;

/// How much weight (see [`MAX_SIZE`]) a step pays for: copying, comparing or making a value
/// of this weight costs a step more, so that memory and time stay in proportion to the
/// budget whatever the values are. A number, a boolean or a short text costs nothing extra.
pub(super) const WEIGHT_PER_STEP: usize = 100;

/// One step of a path with its evaluated index: `connection_points[2]` is
/// `Step { name: "connection_points", index: Some(Num(2)) }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub index: Option<Value>,
    /// Where the name starts in the text (bytes), so that a model that bound a name to
    /// what it stands for can find the binding of this very place.
    pub start: usize,
}

/// A place the model navigated to inside a set (a function, a connection point): a handle
/// only the model that gave it can read, valid for the one evaluation that got it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Elem(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum ResolveError {
    /// No such name; the evaluator says so in its own words (and tries the constants).
    Unknown,
    /// The name exists but its value cannot be read.
    Message(String),
}

/// What the model gives a format. Core implements it over the properties of an object;
/// the template dialect over its parameters. A resolver records what it was asked.
pub trait Resolve {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError>;

    /// Called before every [`Resolve::path`] with the steps taken so far, for a model that
    /// runs evaluations of its own while it resolves a path and shares the budget with them.
    fn progress(&mut self, _steps: u64) {}

    /// The steps the evaluations of the last [`Resolve::path`] took, paid by this one; the
    /// resolver forgets them.
    fn spent(&mut self) -> u64 {
        0
    }

    /// The elements the names lead to from an element (`None`: from the object the format
    /// belongs to), when they lead to objects: `connection_points[kind = "PE"]` asks for
    /// `connection_points`. `Ok(None)` when the names end in a property, not in objects
    /// (a model without sets always says so). Every element the model visits on the way is
    /// paid through [`Resolve::spent`], one step each.
    fn members(&mut self, _from: Option<Elem>, _steps: &[Step]) -> Result<Option<Vec<Elem>>, ResolveError> {
        Ok(None)
    }

    /// The value the names lead to from an element, as [`Resolve::path`] gives it from the
    /// object of the format; a set on the way gives a list. No names: the element itself, as
    /// the text that names it.
    fn value_at(&mut self, _at: Elem, _steps: &[Step]) -> Result<Value, ResolveError> {
        Err(ResolveError::Unknown)
    }

    /// Whether the names [`Resolve::members`] is asked for are the target of a link: a relation
    /// then wins over a property of the same name (`page` is the page, not its name).
    fn linking(&mut self, _on: bool) {}

    /// The element as the model writes it down, for a link that leads to it; `None`: a link
    /// cannot lead there.
    fn reference(&mut self, _at: Elem) -> Option<String> {
        None
    }

    /// The text a replacement table of the model gives a key (`replace(value, "table")`):
    /// the project's table of that name, then the library's, as the model says (a table
    /// may fall back to the next level). `Ok(None)`: the table has no entry for the key;
    /// `Unknown`: there is no such table. A model without tables says so.
    fn replacement(&mut self, _table: &str, _key: &str) -> Result<Option<String>, ResolveError> {
        Err(ResolveError::Unknown)
    }

    /// The translation the model has of a text into a language (`translation(value, "de")`); `None`: it has
    /// none, as a model without a dictionary always says.
    fn translation(&mut self, _text: &str, _language: &str) -> Option<String> {
        None
    }
}

pub struct Options {
    /// The most steps one evaluation takes: one per node and per element of a list or a
    /// `join`. A format over it gives an `Error` value.
    pub budget: u64,
    /// Comparisons and logic give 1 and 0 instead of true and false (the template dialect).
    pub numeric_bool: bool,
    /// `pi` and `e` are constants when the model has no such name (a format).
    pub constants: bool,
    /// `if(c, a, b)` evaluates only the branch it takes (a format); otherwise all three
    /// values are evaluated, as templates always did.
    pub lazy_if: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { budget: DEFAULT_BUDGET, numeric_bool: false, constants: true, lazy_if: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The result, or `Value::Error` with a translated message.
    pub value: Value,
    pub steps: u64,
}

/// Evaluates a parsed format by walking its tree. Formats run compiled (`compile`); this
/// evaluator is the oracle the tests compare the compiled programs with.
pub fn evaluate(expr: &Expr, resolve: &mut dyn Resolve, options: &Options) -> Outcome {
    let mut ev = Eval::new(resolve, options);
    let value = ev.eval(expr).unwrap_or_else(|f| failure(f, options.budget));
    Outcome { value, steps: ev.steps.min(options.budget) }
}

/// The error value of a failed evaluation (the budget message in the words of the budget).
pub(super) fn failure(fail: Fail, budget: u64) -> Value {
    match fail {
        Fail::Error(m) => Value::Error(m),
        Fail::Budget => Value::Error(tr_fmt!("The format needs more than {} steps", budget)),
    }
}

pub(super) enum Fail {
    Error(String),
    Budget,
}

impl From<String> for Fail {
    fn from(m: String) -> Fail {
        Fail::Error(m)
    }
}

pub(super) type Res = Result<Value, Fail>;

pub(super) struct Eval<'a> {
    pub(super) resolve: &'a mut dyn Resolve,
    pub(super) options: &'a Options,
    pub(super) steps: u64,
    scope: Vec<(String, Value)>,
    /// The element a filter or `map` runs for: names are read there first.
    pub(super) elem: Option<Elem>,
}

impl<'a> Eval<'a> {
    pub(super) fn new(resolve: &'a mut dyn Resolve, options: &'a Options) -> Eval<'a> {
        Eval { resolve, options, steps: 0, scope: Vec::new(), elem: None }
    }
}

impl Eval<'_> {
    pub(super) fn tick(&mut self) -> Result<(), Fail> {
        self.steps += 1;
        if self.steps > self.options.budget { Err(Fail::Budget) } else { Ok(()) }
    }

    /// Pays for steps another evaluation took.
    pub(super) fn charge_steps(&mut self, steps: u64) -> Result<(), Fail> {
        self.steps = self.steps.saturating_add(steps);
        if self.steps > self.options.budget { Err(Fail::Budget) } else { Ok(()) }
    }

    /// Pays for handling a value of `weight`.
    pub(super) fn charge(&mut self, weight: usize) -> Result<(), Fail> {
        self.steps = self.steps.saturating_add((weight / WEIGHT_PER_STEP) as u64);
        if self.steps > self.options.budget { Err(Fail::Budget) } else { Ok(()) }
    }

    /// Pays for looking at (comparing, turning into text) these values.
    pub(super) fn work(&mut self, values: &[&Value]) -> Result<(), Fail> {
        let weight = values.iter().fold(0usize, |sum, v| sum.saturating_add(weight_of(v)));
        self.charge(weight)
    }

    /// A value the evaluator made or got from the model: not longer than [`MAX_SIZE`], and
    /// paid for by its weight.
    pub(super) fn take(&mut self, v: Value) -> Res {
        let weight = match weight(&v, MAX_SIZE) {
            Ok(left) => MAX_SIZE - left,
            Err(()) => return Err(too_long()),
        };
        self.charge(weight)?;
        Ok(v)
    }

    /// Calls a function of the library with its values: pays what the call costs, then runs it.
    pub(super) fn apply(&mut self, name: &str, values: &[Value]) -> Res {
        // The template dialect (`numeric_bool`) has the functions it always had.
        let known = if self.options.numeric_bool { CORE.iter().find(|f| f.name == name) } else { find(name) };
        let Some(f) = known else {
            return Err(Fail::Error(tr_fmt!("Unknown function {} in the formula", name)));
        };
        if values.len() < f.least || f.most.is_some_and(|m| values.len() > m) {
            return Err(Fail::Error(tr_fmt!("Wrong number of values for {}", name)));
        }
        self.charge_steps((f.cost)(values))?;
        if let Some(done) = super::regex::call(self, name, values).or_else(|| super::replace::call(self, name, values)).or_else(|| super::translation::call(self, name, values)) {
            return done;
        }
        Ok((f.code)(values)?)
    }

    pub(super) fn boolean(&self, b: bool) -> Value {
        if self.options.numeric_bool { Value::Num(f64::from(u8::from(b))) } else { Value::Bool(b) }
    }

    pub(super) fn eval(&mut self, e: &Expr) -> Res {
        self.tick()?;
        match &e.kind {
            Kind::Num(x) => Ok(Value::Num(*x)),
            Kind::Quantity(x, u) => Ok(Value::quantity(*x, u)),
            Kind::Text(t) => {
                self.charge(t.len())?;
                Ok(Value::Text(t.clone()))
            }
            Kind::Bool(b) => Ok(Value::Bool(*b)),
            Kind::Empty => Ok(Value::Empty),
            Kind::Path(segs) if !self.options.numeric_bool && sets::filters(segs) => {
                let node = sets::tree_node(e, &|n| self.is_variable(n));
                sets::value(self, &node)
            }
            Kind::Call(name, args) if !self.options.numeric_bool && sets::is_set_call(name, args) => {
                let node = sets::tree_node(e, &|n| self.is_variable(n));
                sets::value(self, &node)
            }
            Kind::Path(segs) => self.path(segs),
            Kind::List(items) => {
                let mut v = Vec::with_capacity(items.len());
                let mut held = 1;
                for i in items {
                    self.tick()?;
                    let item = self.eval(i)?;
                    grow(&mut held, weight_of(&item))?;
                    v.push(item);
                }
                self.take(Value::List(v))
            }
            Kind::Unary(Un::Neg, x) => Ok(negate(self.eval(x)?)?),
            Kind::Unary(Un::Not, x) => {
                let v = self.eval(x)?;
                Ok(self.not(&v))
            }
            Kind::Binary(op, a, b) => self.binary(*op, a, b),
            Kind::Between(v, lo, hi) => {
                let (v, lo, hi) = (self.eval(v)?, self.eval(lo)?, self.eval(hi)?);
                self.between(&v, &lo, &hi)
            }
            Kind::In(v, list) => {
                let (v, list) = (self.eval(v)?, self.eval(list)?);
                self.contains(&v, &list)
            }
            Kind::Call(name, args) => self.call(name, args),
            Kind::If(c, then, otherwise) => {
                if self.eval(c)?.truth() {
                    self.eval(then)
                } else {
                    otherwise.as_ref().map_or(Ok(Value::Empty), |o| self.eval(o))
                }
            }
            Kind::Let(name, value, body) => {
                let v = self.eval(value)?;
                self.scope.push((name.clone(), v));
                let r = self.eval(body);
                self.scope.pop();
                r
            }
            Kind::Match(v, arms) => self.matching(v, arms),
        }
    }

    fn path(&mut self, segs: &[Seg]) -> Res {
        if let [s] = segs {
            if s.index.is_none() {
                if let Some(at) = self.scope.iter().rposition(|(n, _)| *n == s.name) {
                    self.charge(weight_of(&self.scope[at].1))?;
                    return Ok(self.scope[at].1.clone());
                }
            }
        }
        let mut steps = Vec::with_capacity(segs.len());
        for s in segs {
            let index = match &s.index {
                Some(i) => Some(self.eval(i)?),
                None => None,
            };
            steps.push(Step { name: s.name.clone(), index, start: s.span.start });
        }
        self.resolve_steps(steps)
    }

    /// Asks the model for the path of these evaluated steps and pays for what it spent.
    pub(super) fn resolve_steps(&mut self, steps: Vec<Step>) -> Res {
        self.resolve.progress(self.steps);
        let found = match self.elem {
            // Inside a filter the names of the element come first; what it has no name for is read as everywhere.
            Some(at) => match self.resolve.value_at(at, &steps) {
                Err(ResolveError::Unknown) => self.resolve.path(&steps),
                other => other,
            },
            None => self.resolve.path(&steps),
        };
        let extra = self.resolve.spent();
        self.charge_steps(extra)?;
        match found {
            Ok(Value::Error(m)) | Err(ResolveError::Message(m)) => Err(Fail::Error(m)),
            Ok(v) => self.take(v),
            Err(ResolveError::Unknown) => match steps.as_slice() {
                [Step { name, index: None, .. }] if name == "pi" && self.options.constants => Ok(Value::Num(std::f64::consts::PI)),
                [Step { name, index: None, .. }] if name == "e" && self.options.constants => Ok(Value::Num(std::f64::consts::E)),
                _ => {
                    let dotted = steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
                    Err(Fail::Error(tr_fmt!("Unknown name {} in the formula", dotted)))
                }
            },
        }
    }

    /// Asks the model for the elements the names lead to (see [`Resolve::members`]) and pays
    /// for the elements it visited. `None`: no objects there, the names are a property or unknown.
    pub(super) fn members(&mut self, from: Option<Elem>, steps: &[Step]) -> Result<Option<Vec<Elem>>, Fail> {
        self.resolve.progress(self.steps);
        let found = self.resolve.members(from, steps);
        let extra = self.resolve.spent();
        self.charge_steps(extra)?;
        match found {
            Ok(found) => Ok(found),
            Err(ResolveError::Unknown) => Ok(None),
            Err(ResolveError::Message(m)) => Err(Fail::Error(m)),
        }
    }

    /// Asks the model for the value the names lead to from an element.
    pub(super) fn value_at(&mut self, at: Elem, steps: &[Step]) -> Res {
        self.resolve.progress(self.steps);
        let found = self.resolve.value_at(at, steps);
        let extra = self.resolve.spent();
        self.charge_steps(extra)?;
        match found {
            Ok(Value::Error(m)) | Err(ResolveError::Message(m)) => Err(Fail::Error(m)),
            Ok(v) => self.take(v),
            Err(ResolveError::Unknown) => {
                let dotted = steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(".");
                Err(Fail::Error(tr_fmt!("Unknown name {} in the formula", dotted)))
            }
        }
    }

    /// Whether a name is a `let` variable in scope.
    pub(super) fn is_variable(&self, name: &str) -> bool {
        self.scope.iter().any(|(n, _)| n == name)
    }

    pub(super) fn not(&mut self, v: &Value) -> Value {
        self.boolean(!v.truth())
    }

    pub(super) fn between(&mut self, v: &Value, lo: &Value, hi: &Value) -> Res {
        self.work(&[v, lo, hi])?;
        let inside = order(v, lo)? != Ordering::Less && order(v, hi)? != Ordering::Greater;
        Ok(self.boolean(inside))
    }

    pub(super) fn contains(&mut self, v: &Value, list: &Value) -> Res {
        let candidates = if let Value::List(items) = list { items.len() } else { 1 };
        self.charge(weight_of(list).saturating_add(candidates.saturating_mul(weight_of(v))))?;
        let found = match list {
            Value::List(items) => items.iter().any(|i| equals(v, i)),
            other => equals(v, other),
        };
        Ok(self.boolean(found))
    }

    pub(super) fn compare_values(&mut self, op: Bin, l: &Value, r: &Value) -> Res {
        self.work(&[l, r])?;
        let holds = compare(op, l, r)?;
        Ok(self.boolean(holds))
    }

    pub(super) fn join_text(&mut self, l: &Value, r: &Value) -> Res {
        self.take(rich::concat(vec![l.clone(), r.clone()]))
    }

    fn binary(&mut self, op: Bin, a: &Expr, b: &Expr) -> Res {
        match op {
            Bin::Or | Bin::And => {
                let left = self.eval(a)?.truth();
                if left == (op == Bin::Or) {
                    return Ok(self.boolean(left));
                }
                let right = self.eval(b)?.truth();
                Ok(self.boolean(right))
            }
            Bin::Xor => {
                let (l, r) = (self.eval(a)?.truth(), self.eval(b)?.truth());
                Ok(self.boolean(l != r))
            }
            Bin::Eq | Bin::Ne | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => {
                let (l, r) = (self.eval(a)?, self.eval(b)?);
                self.compare_values(op, &l, &r)
            }
            Bin::Join => {
                let (l, r) = (self.eval(a)?, self.eval(b)?);
                self.join_text(&l, &r)
            }
            _ => {
                let (l, r) = (self.eval(a)?, self.eval(b)?);
                Ok(arithmetic(op, &l, &r)?)
            }
        }
    }

    fn matching(&mut self, scrutinee: &Expr, arms: &[Arm]) -> Res {
        let v = self.eval(scrutinee)?;
        for arm in arms {
            for p in &arm.patterns {
                if self.matches(p, &v)? {
                    return self.eval(&arm.body);
                }
            }
        }
        Ok(Value::Empty)
    }

    fn matches(&mut self, pattern: &Pattern, v: &Value) -> Result<bool, Fail> {
        self.tick()?;
        Ok(match pattern {
            Pattern::Any => true,
            Pattern::Value(e) => {
                let x = self.eval(e)?;
                self.work(&[v, &x])?;
                equals(v, &x)
            }
            Pattern::Range(lo, hi) => {
                let (lo, hi) = (self.eval(lo)?, self.eval(hi)?);
                self.work(&[v, &lo, &hi])?;
                order(v, &lo)? != Ordering::Less && order(v, &hi)? != Ordering::Greater
            }
            Pattern::Cmp(op, e) => {
                let x = self.eval(e)?;
                self.work(&[v, &x])?;
                compare(*op, v, &x)?
            }
        })
    }

    fn call(&mut self, name: &str, args: &[Arg]) -> Res {
        let value = self.call_unsized(name, args)?;
        // These hand on a value that was paid for when it was made.
        if matches!(name, "if" | "coalesce" | "default") || (name == "on_error" && !self.options.numeric_bool) { Ok(value) } else { self.take(value) }
    }

    fn call_unsized(&mut self, name: &str, args: &[Arg]) -> Res {
        if name != "sep" && !(rich::takes_names(name) && !self.options.numeric_bool) && args.iter().any(|a| a.name.is_some()) {
            return Err(Fail::Error(tr_fmt!("{} takes no named values", name)));
        }
        match name {
            "if" => {
                arity(name, args.len() == 3)?;
                if self.options.lazy_if {
                    let branch = if self.eval(&args[0].value)?.truth() { 1 } else { 2 };
                    return self.eval(&args[branch].value);
                }
                let (condition, then) = (self.eval(&args[0].value)?, self.eval(&args[1].value)?);
                let otherwise = self.eval(&args[2].value)?;
                Ok(if condition.truth() { then } else { otherwise })
            }
            "coalesce" => {
                for a in args {
                    let v = self.eval(&a.value)?;
                    if !v.is_empty() {
                        return Ok(v);
                    }
                }
                Ok(Value::Empty)
            }
            "default" => {
                arity(name, args.len() == 2)?;
                let v = self.eval(&args[0].value)?;
                if v.is_empty() { self.eval(&args[1].value) } else { Ok(v) }
            }
            "on_error" if !self.options.numeric_bool => {
                arity(name, args.len() == 2)?;
                // Only a failed calculation is caught: the budget is not.
                match self.eval(&args[0].value) {
                    Err(Fail::Error(_)) => self.eval(&args[1].value),
                    other => other,
                }
            }
            "join" => self.join(args),
            "sep" => Err(Fail::Error(tr_fmt!("{} belongs inside join", name))),
            _ => {
                let mut values = Vec::with_capacity(args.len());
                let mut held = 0;
                for a in args {
                    let v = self.eval(&a.value)?;
                    grow(&mut held, weight_of(&v))?;
                    values.push(v);
                }
                if rich::takes_names(name) && !self.options.numeric_bool {
                    let names: Vec<_> = args.iter().map(|a| a.name.clone()).collect();
                    return rich::call(self, name, &names, values);
                }
                self.apply(name, &values)
            }
        }
    }

    /// `join(separator, values…)`: the values that are shown, with the separator between
    /// them. A `sep(text, before: n, after: m)` among the values replaces the separator
    /// there when one of the `n` values before it and one of the `m` after it (default
    /// 1 each) is shown; otherwise it does nothing and the plain separator stays.
    fn join(&mut self, args: &[Arg]) -> Res {
        arity("join", !args.is_empty())?;
        let separator = rich::as_text(self.eval(&args[0].value)?);
        let mut held = weight_of(&separator);
        let mut items = Vec::new();
        for a in &args[1..] {
            self.tick()?;
            match &a.value.kind {
                Kind::Call(name, parts) if name == "sep" => {
                    let item = self.separator(parts)?;
                    if let Item::Separator { text, .. } = &item {
                        grow(&mut held, weight_of(text) + 1)?;
                    }
                    items.push(item);
                }
                _ => match self.eval(&a.value)? {
                    Value::List(list) => {
                        for v in list {
                            let text = rich::as_text(v);
                            grow(&mut held, weight_of(&text) + 1)?;
                            items.push(Item::Value(text));
                        }
                    }
                    v => {
                        let text = rich::as_text(v);
                        grow(&mut held, weight_of(&text) + 1)?;
                        items.push(Item::Value(text));
                    }
                },
            }
        }
        // The separator may stand between any two of the values.
        grow(&mut held, weight_of(&separator).saturating_mul(items.len()))?;
        Ok(assemble(&separator, &items))
    }

    fn separator(&mut self, parts: &[Arg]) -> Result<Item, Fail> {
        let mut text = None;
        let (mut before, mut after) = (1usize, 1usize);
        for p in parts {
            let v = self.eval(&p.value)?;
            match p.name.as_deref() {
                None if text.is_none() => text = Some(rich::as_text(v)),
                Some("before") => before = v.num()?.max(0.0) as usize,
                Some("after") => after = v.num()?.max(0.0) as usize,
                _ => return Err(Fail::Error(tr_fmt!("Wrong number of values for {}", "sep"))),
            }
        }
        let text = text.ok_or_else(|| Fail::Error(tr_fmt!("Wrong number of values for {}", "sep")))?;
        Ok(Item::Separator { text, before, after })
    }
}

/// The texts of a `join` ([`rich::as_text`]).
pub(super) enum Item {
    Value(Value),
    Separator { text: Value, before: usize, after: usize },
}

pub(super) fn assemble(default: &Value, items: &[Item]) -> Value {
    let shown = |i: &Item| matches!(i, Item::Value(t) if !t.is_empty());
    let mut out: Vec<Value> = Vec::new();
    let (mut replaced, mut pending) = (false, Vec::new());
    for (at, item) in items.iter().enumerate() {
        match item {
            Item::Value(t) if !t.is_empty() => {
                if !out.is_empty() {
                    if replaced {
                        out.append(&mut pending);
                    } else {
                        out.push(default.clone());
                    }
                }
                out.push(t.clone());
                replaced = false;
                pending.clear();
            }
            Item::Value(_) => {}
            Item::Separator { text, before, after } => {
                let values = |it: &mut dyn Iterator<Item = &Item>, n: usize| {
                    it.filter(|i| matches!(i, Item::Value(_))).take(n).any(shown)
                };
                let before_shown = values(&mut items[..at].iter().rev(), *before);
                let after_shown = values(&mut items[at + 1..].iter(), *after);
                if before_shown && after_shown {
                    replaced = true;
                    pending.push(text.clone());
                }
            }
        }
    }
    rich::concat(out)
}

/// The weight of a value (see [`MAX_SIZE`]); counting stops once it is over the limit.
/// Returns what is left of `left`.
fn weight(v: &Value, mut left: usize) -> Result<usize, ()> {
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        let w = match v {
            Value::Text(t) | Value::Error(t) => t.len(),
            Value::Rich(r) => r.weight(),
            Value::List(items) => {
                stack.extend(items);
                1
            }
            _ => 1,
        };
        left = left.checked_sub(w).ok_or(())?;
    }
    Ok(left)
}

/// The whole weight of a value.
pub(super) fn weight_of(v: &Value) -> usize {
    match v {
        Value::Text(t) | Value::Error(t) => t.len(),
        Value::Rich(r) => r.weight(),
        Value::List(_) => weight(v, usize::MAX).map_or(usize::MAX, |left| usize::MAX - left),
        _ => 1,
    }
}

pub(super) fn too_long() -> Fail {
    Fail::Error(tr_fmt!("The value is longer than {} characters", MAX_SIZE))
}

/// Adds `weight` to what is held at once while a list, the values of a call or a join are
/// collected, and stops as soon as it is over the limit.
pub(super) fn grow(held: &mut usize, weight: usize) -> Result<(), Fail> {
    *held = held.saturating_add(weight);
    if *held > MAX_SIZE { Err(too_long()) } else { Ok(()) }
}

pub(super) fn arity(name: &str, ok: bool) -> Result<(), Fail> {
    if ok { Ok(()) } else { Err(Fail::Error(tr_fmt!("Wrong number of values for {}", name))) }
}

pub(super) fn mixed(a: &Value, b: &Value) -> String {
    tr_fmt!("Cannot calculate with {} and {}", a.text(), b.text())
}

pub(super) fn finite(x: f64) -> Result<f64, String> {
    if x.is_finite() { Ok(x) } else { Err(tr_fmt!("The calculation has no finite result")) }
}

pub(super) fn negate(v: Value) -> Result<Value, String> {
    match v {
        // A temperature is negated in its own unit: -5 degC is not minus its kelvin.
        Value::Quantity { si, group, unit } if unit.offset != 0.0 => {
            Ok(Value::Quantity { si: finite(unit.to_si(-unit.from_si(si)))?, group, unit })
        }
        Value::Quantity { si, group, unit } => Ok(Value::Quantity { si: -si, group, unit }),
        other => Ok(Value::Num(-other.num()?)),
    }
}

/// Two quantities are equal when they differ by no more than the rounding of converting
/// them: `700 mA` is `0.7 A`.
pub(super) fn close(x: f64, y: f64) -> bool {
    x == y || (x - y).abs() <= 1e-12 * x.abs().max(y.abs())
}

/// Whether two values are equal: numbers by value, quantities by value (a quantity only to
/// one of its group, up to rounding), empty to anything with nothing to show, anything
/// else by its text.
pub(super) fn equals(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Bool(_), Value::Num(_)) | (Value::Num(_), Value::Bool(_)) => a.num() == b.num(),
        (Value::Quantity { si: x, group: g, .. }, Value::Quantity { si: y, group: h, .. }) => g == h && close(*x, *y),
        (Value::Date(x), Value::Date(y)) => x == y,
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equals(p, q)),
        (Value::Empty, o) | (o, Value::Empty) => o.is_empty(),
        _ => a.text() == b.text(),
    }
}

/// The order of two values: quantities of one group, dates, numbers (texts that read as
/// numbers are numbers).
pub(super) fn order(a: &Value, b: &Value) -> Result<Ordering, String> {
    let (x, y) = match (a, b) {
        (Value::Quantity { si: x, group: g, .. }, Value::Quantity { si: y, group: h, .. }) if g == h => {
            if close(*x, *y) {
                return Ok(Ordering::Equal);
            }
            (*x, *y)
        }
        (Value::Quantity { .. }, _) | (_, Value::Quantity { .. }) => return Err(mixed(a, b)),
        (Value::Date(x), Value::Date(y)) => return Ok(x.cmp(y)),
        _ => (a.num()?, b.num()?),
    };
    Ok(x.partial_cmp(&y).unwrap_or(Ordering::Equal))
}

pub(super) fn compare(op: Bin, a: &Value, b: &Value) -> Result<bool, String> {
    Ok(match op {
        Bin::Eq => equals(a, b),
        Bin::Ne => !equals(a, b),
        Bin::Lt => order(a, b)? == Ordering::Less,
        Bin::Le => order(a, b)? != Ordering::Greater,
        Bin::Gt => order(a, b)? == Ordering::Greater,
        _ => order(a, b)? != Ordering::Less,
    })
}

fn calculate(op: Bin, x: f64, y: f64) -> Result<f64, String> {
    let zero = || tr_fmt!("Division by zero in the formula");
    finite(match op {
        Bin::Add => x + y,
        Bin::Sub => x - y,
        Bin::Mul => x * y,
        Bin::Div if y == 0.0 => return Err(zero()),
        Bin::Div => x / y,
        Bin::Mod | Bin::Rem | Bin::IDiv if y == 0.0 => return Err(zero()),
        Bin::Mod => x - y * libm::floor(x / y),
        Bin::Rem => libm::fmod(x, y),
        Bin::IDiv => libm::floor(x / y),
        _ => libm::pow(x, y),
    })
}

/// `+ - * / mod rem div ^` on numbers and quantities: a quantity keeps the unit of its
/// first operand; the ratio of two quantities of a group is a number. A unit with an offset
/// (a temperature) calculates with its own number: `20 degC + 5 degC` is `25 degC`, `10 degC * 2`
/// is `20 degC`; the second value of a sum is a difference.
pub(super) fn arithmetic(op: Bin, a: &Value, b: &Value) -> Result<Value, String> {
    match (a, b) {
        (Value::Quantity { si: x, group: g, unit }, Value::Quantity { si: y, group: h, unit: other }) if g == h => {
            let offset = unit.offset != 0.0 || other.offset != 0.0;
            match op {
                Bin::Add | Bin::Sub if offset => {
                    let delta = if other.offset != 0.0 { other.from_si(*y) * other.factor } else { *y };
                    let si = finite(if op == Bin::Add { x + delta } else { x - delta })?;
                    Ok(Value::Quantity { si, group: *g, unit })
                }
                Bin::Add | Bin::Sub | Bin::Mod | Bin::Rem if !offset => {
                    Ok(Value::Quantity { si: calculate(op, *x, *y)?, group: *g, unit })
                }
                Bin::Div if offset => Ok(Value::Num(calculate(op, unit.from_si(*x), other.from_si(*y))?)),
                Bin::Div => Ok(Value::Num(calculate(op, *x, *y)?)),
                _ => Err(mixed(a, b)),
            }
        }
        (Value::Quantity { si, group, unit }, other) if matches!(op, Bin::Mul | Bin::Div) => {
            if unit.offset != 0.0 {
                let n = calculate(op, unit.from_si(*si), other.num()?)?;
                return Ok(Value::Quantity { si: finite(unit.to_si(n))?, group: *group, unit });
            }
            Ok(Value::Quantity { si: calculate(op, *si, other.num()?)?, group: *group, unit })
        }
        (other, Value::Quantity { si, group, unit }) if op == Bin::Mul => {
            if unit.offset != 0.0 {
                let n = calculate(op, other.num()?, unit.from_si(*si))?;
                return Ok(Value::Quantity { si: finite(unit.to_si(n))?, group: *group, unit });
            }
            Ok(Value::Quantity { si: calculate(op, other.num()?, *si)?, group: *group, unit })
        }
        (Value::Quantity { .. }, _) | (_, Value::Quantity { .. }) => Err(mixed(a, b)),
        _ => Ok(Value::Num(calculate(op, a.num()?, b.num()?)?)),
    }
}

/// Applies `f` to the number of a value, to the number in its own unit for a quantity.
pub(super) fn map_number(v: &Value, f: impl Fn(f64) -> f64) -> Result<Value, String> {
    match v {
        Value::Quantity { si, group, unit } => {
            Ok(Value::Quantity { si: finite(unit.to_si(f(unit.from_si(*si))))?, group: *group, unit })
        }
        other => Ok(Value::Num(finite(f(other.num()?))?)),
    }
}

/// The functions of the core: name, fewest and most values (`None`: any number), cost and
/// code. The other functions of the library are in `functions`; a registry can refuse a
/// name that is taken (roadmap 2.12).
pub(super) const CORE: &[Function] = &[
    function("text", 1, Some(1), free, |a| Ok(Value::Text(a[0].text()))),
    function("is_empty", 1, Some(1), free, |a| Ok(Value::Bool(a[0].is_empty()))),
    // Marks a condition the user of a view types the value of (`openecraft_view::quick_inputs`).
    function("quick_input", 1, Some(1), free, |a| Ok(a[0].clone())),
    function("hide_if", 2, Some(2), free, |a| Ok(if a[1].truth() { Value::Empty } else { a[0].clone() })),
    function("abs", 1, Some(1), free, |a| map_number(&a[0], libm::fabs)),
    function("ceil", 1, Some(1), free, |a| map_number(&a[0], libm::ceil)),
    function("floor", 1, Some(1), free, |a| map_number(&a[0], libm::floor)),
    function("sqrt", 1, Some(1), free, |a| Ok(Value::Num(finite(libm::sqrt(a[0].num()?))?))),
    function("round", 1, Some(2), free, round),
    function("min", 1, None, free, |a| extreme(a, true)),
    function("max", 1, None, free, |a| extreme(a, false)),
    function("step", 3, None, free, step),
];

/// The functions that take their values as expressions and evaluate what they need.
pub const LAZY_FUNCTIONS: &[&str] = &[
    "coalesce", "default", "if", "join", "on_error", "sep", "filter", "map", "sort", "distinct", "first", "last", "nth", "any", "all", "none", "link", "style", "tab",
];

/// `round(x, digits)`: half away from zero, in the unit of a quantity.
fn round(args: &[Value]) -> Result<Value, String> {
    let digits = if args.len() == 2 { args[1].num()? } else { 0.0 };
    let f = libm::pow(10.0, libm::trunc(digits));
    map_number(&args[0], |x| libm::round(x * f) / f)
}

/// `min` and `max`: of the values, or of the items of the lists among them (a set); of
/// nothing the result is empty.
fn extreme(args: &[Value], least: bool) -> Result<Value, String> {
    let flat = sets::flatten(args);
    let Some(first) = flat.first() else { return Ok(Value::Empty) };
    let mut best = *first;
    for &a in &flat[1..] {
        let o = order(a, best)?;
        if (least && o == Ordering::Less) || (!least && o == Ordering::Greater) {
            best = a;
        }
    }
    if matches!(best, Value::Quantity { .. } | Value::Date(_)) { Ok(best.clone()) } else { Ok(Value::Num(best.num()?)) }
}

/// `step(x, limit, value, …, otherwise)`: the value of the first limit that `x` does not
/// exceed; a last single value is the otherwise.
fn step(args: &[Value]) -> Result<Value, String> {
    let x = &args[0];
    let pairs = &args[1..];
    for p in pairs.chunks(2).filter(|p| p.len() == 2) {
        if order(x, &p[0])? != Ordering::Greater {
            return Ok(p[1].clone());
        }
    }
    match pairs.len() % 2 {
        1 => Ok(pairs[pairs.len() - 1].clone()),
        _ => Err(tr_fmt!("{} is above the last step", number_text(x.num()?))),
    }
}

#[cfg(test)]
mod tests;
