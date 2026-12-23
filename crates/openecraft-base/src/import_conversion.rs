//! The conversions of import schemes (roadmap 3.22): a dialect of the format language (`format_lang`) that reads
//! the one name `value`, the text of a column of the file, trimmed: `upper(trim(value))`, `"-" & value`,
//! `regex_replace(value, "^=A1", "")`. An empty value stays empty, the conversion is not asked.
//!
//! The conversions of 3.22 PR 4a were steps separated by `|` (`trim|upper|prefix:-`); [`Conversion::parse`] still
//! reads them and [`upgrade`] converts them into the expression that gives the same values.
//!
//! An import converts every cell of a file, so the expressions [`upgrade`] writes (and the same ones written by
//! hand) run as plain string code ([`Fast`]): a step of the evaluator costs several times the string operation.
//! Every other expression, and a text that grows near the size limit of the language, goes to the evaluator.

use crate::format_lang::{self, Bin, Expr, Kind, Options, Program, Resolve, ResolveError, Step, Value};
use openecraft_i18n::tr_fmt;

/// The name a conversion reads.
pub const VALUE: &str = "value";

/// A conversion, read ([`Conversion::parse`]); none: the value as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Conversion(Option<(Program, Option<Vec<Fast>>)>);

/// A step of an expression [`upgrade`] writes, run as string code, in the order the value passes them.
#[derive(Clone, Debug, PartialEq)]
enum Fast {
    Trim,
    Upper,
    Lower,
    /// `regex_replace(value, <old escaped>, <new>)`: every `old` replaced.
    Replace(String, String),
    /// `if [is_empty(value) or] starts_with(value, "X") { value } else { "X" & value }`; `true`: an empty value
    /// stays.
    Prefix(String, bool),
    /// The mirror form with `ends_with` and `value & "X"`.
    Suffix(String, bool),
    /// `if starts_with(value, "X") { part(value, n) } else { value }`: the first `n - 1` characters dropped.
    Strip(String, usize),
}

/// Texts longer than this are converted by the evaluator, which knows the size limit of the language.
const FAST_MOST: usize = format_lang::MAX_SIZE / 4;

/// Whether `e` is the name `value` alone.
fn is_value(e: &Expr) -> bool {
    matches!(&e.kind, Kind::Path(segs) if segs.len() == 1 && segs[0].name == VALUE && segs[0].index.is_none())
}

/// The text of a literal.
fn text_of(e: &Expr) -> Option<&str> {
    match &e.kind {
        Kind::Text(t) => Some(t),
        _ => None,
    }
}

/// The values of a call of `name` without named values.
fn call<'a>(e: &'a Expr, name: &str) -> Option<Vec<&'a Expr>> {
    match &e.kind {
        Kind::Call(n, args) if n == name && args.iter().all(|a| a.name.is_none()) => Some(args.iter().map(|a| &a.value).collect()),
        _ => None,
    }
}

/// `f(value, "X")` with a literal `X`.
fn test_of<'a>(e: &'a Expr, name: &str) -> Option<&'a str> {
    match call(e, name)?.as_slice() {
        [v, x] if is_value(v) => text_of(x),
        _ => None,
    }
}

/// The text a pattern of `regex_replace` matches when it is a text with its special characters escaped, as
/// [`upgrade`] writes it; none for any other pattern.
fn literal_pattern(p: &str) -> Option<String> {
    const SPECIAL: &str = "\\.+*?()|[]{}^$";
    let mut out = String::new();
    let mut chars = p.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().filter(|n| SPECIAL.contains(*n))?),
            c if SPECIAL.contains(c) => return None,
            c => out.push(c),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The text a replacement of `regex_replace` writes when its only `$` are doubled; none otherwise.
fn literal_replacement(r: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = r.chars();
    while let Some(c) = chars.next() {
        if c == '$' && chars.next() != Some('$') {
            return None;
        }
        out.push(c);
    }
    Some(out)
}

/// The two sides of `a & b`.
fn joined(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        Kind::Binary(Bin::Join, a, b) => Some((a, b)),
        _ => None,
    }
}

/// The steps of a branch on `value`: the prefix, suffix and strip forms of [`upgrade`].
fn branch(e: &Expr) -> Option<Fast> {
    let Kind::If(cond, then, Some(otherwise)) = &e.kind else { return None };
    let (unless_empty, test) = match &cond.kind {
        Kind::Binary(Bin::Or, a, b) => match call(a, "is_empty")?.as_slice() {
            [v] if is_value(v) => (true, &**b),
            _ => return None,
        },
        _ => (false, &**cond),
    };
    if let Some(x) = test_of(test, "starts_with") {
        if is_value(then) {
            let (a, b) = joined(otherwise)?;
            return (text_of(a) == Some(x) && is_value(b)).then(|| Fast::Prefix(x.to_string(), unless_empty));
        }
        if unless_empty || !is_value(otherwise) {
            return None;
        }
        let part = call(then, "part")?;
        let [v, n] = part.as_slice() else { return None };
        let Kind::Num(n) = n.kind else { return None };
        return (is_value(v) && n.fract() == 0.0 && (1.0..=1e6).contains(&n)).then(|| Fast::Strip(x.to_string(), n as usize - 1));
    }
    let x = test_of(test, "ends_with")?;
    let (a, b) = joined(otherwise)?;
    (is_value(then) && is_value(a) && text_of(b) == Some(x)).then(|| Fast::Suffix(x.to_string(), unless_empty))
}

/// The steps of `e` that end in `out`, the first first: `value`, `trim`, `upper`, `lower` and `regex_replace`
/// around it, or a branch.
fn chain(e: &Expr, out: &mut Vec<Fast>) -> Option<()> {
    if is_value(e) {
        return Some(());
    }
    if let Some(f) = branch(e) {
        out.push(f);
        return Some(());
    }
    let Kind::Call(name, _) = &e.kind else { return None };
    let args = call(e, name)?;
    match (name.as_str(), args.as_slice()) {
        ("trim" | "upper" | "lower", [inner]) => {
            chain(inner, out)?;
            out.push(match name.as_str() {
                "trim" => Fast::Trim,
                "upper" => Fast::Upper,
                _ => Fast::Lower,
            });
        }
        ("regex_replace", [inner, pattern, replacement]) => {
            let old = literal_pattern(text_of(pattern)?)?;
            let new = literal_replacement(text_of(replacement)?)?;
            chain(inner, out)?;
            out.push(Fast::Replace(old, new));
        }
        _ => return None,
    }
    Some(())
}

/// The steps of a whole conversion: `let value = …` and its rest, or a chain.
fn fast(e: &Expr) -> Option<Vec<Fast>> {
    let mut out = Vec::new();
    let mut e = e;
    while let Kind::Let(name, value, rest) = &e.kind {
        if name != VALUE {
            return None;
        }
        chain(value, &mut out)?;
        e = rest;
    }
    chain(e, &mut out)?;
    Some(out)
}

/// The value through the steps; none when a text grows near the size limit (the evaluator decides then).
fn run_fast(steps: &[Fast], value: &str) -> Option<String> {
    let mut v = value.to_string();
    for step in steps {
        v = match step {
            Fast::Trim => v.trim().to_string(),
            Fast::Upper => v.to_uppercase(),
            Fast::Lower => v.to_lowercase(),
            Fast::Replace(..) if v.is_empty() => continue,
            Fast::Replace(old, new) => v.replace(old.as_str(), new),
            Fast::Prefix(x, unless_empty) if v.starts_with(x.as_str()) || (*unless_empty && v.is_empty()) => continue,
            Fast::Prefix(x, _) => format!("{x}{v}"),
            Fast::Suffix(x, unless_empty) if v.ends_with(x.as_str()) || (*unless_empty && v.is_empty()) => continue,
            Fast::Suffix(x, _) => format!("{v}{x}"),
            Fast::Strip(x, skip) if v.starts_with(x.as_str()) => v.chars().skip(*skip).collect(),
            Fast::Strip(..) => continue,
        };
        if v.len() > FAST_MOST {
            return None;
        }
    }
    Some(v)
}

/// The value a conversion is asked for.
struct Input<'a>(&'a str);

impl Resolve for Input<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        match steps {
            [Step { name, index: None, .. }] if name == VALUE => Ok(Value::Text(self.0.to_string())),
            _ => Err(ResolveError::Unknown),
        }
    }
}

impl Conversion {
    /// Reads a conversion, an expression or steps of 3.22 PR 4a ([`upgrade`]); blank: none. The reason when it is
    /// not one.
    pub fn parse(s: &str) -> Result<Conversion, String> {
        if s.trim().is_empty() {
            return Ok(Conversion(None));
        }
        let upgraded = upgrade(s);
        let expr = format_lang::parse(upgraded.as_deref().unwrap_or(s)).map_err(|e| e.message)?;
        if let Some(unknown) = format_lang::names(&expr).into_iter().find(|n| n != VALUE) {
            return Err(tr_fmt!("Unknown field {} in the format", unknown));
        }
        let steps = fast(&expr);
        Ok(Conversion(Some((format_lang::compile(&expr, &Options::default()), steps))))
    }

    /// The value converted; the reason when the expression fails on it.
    pub fn apply(&self, value: &str) -> Result<String, String> {
        let value = value.trim();
        let Some((program, steps)) = &self.0 else { return Ok(value.to_string()) };
        if value.is_empty() {
            return Ok(String::new());
        }
        if let Some(v) = steps.as_deref().filter(|_| value.len() <= FAST_MOST).and_then(|s| run_fast(s, value)) {
            return Ok(v);
        }
        self.evaluate(program, value)
    }

    /// Whether the conversion runs as string code ([`Fast`]).
    pub fn is_fast(&self) -> bool {
        self.0.as_ref().is_some_and(|(_, steps)| steps.is_some())
    }

    /// The value converted by the evaluator.
    fn evaluate(&self, program: &Program, value: &str) -> Result<String, String> {
        match program.run(&mut Input(value), format_lang::DEFAULT_BUDGET).value {
            Value::Error(e) => Err(e),
            Value::Text(t) => Ok(t),
            v => Ok(v.text()),
        }
    }
}

/// A text literal of the format language.
fn literal(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t"))
}

/// A pattern of `regex_replace` that matches `s` as it is.
fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The expression of conversion steps of 3.22 PR 4a, separated by `|` (`trim`, `upper`, `lower`, `prefix:<text>` and
/// `suffix:<text>`, added unless the value has it already, `strip:<text>`, removed from the start,
/// `replace:<old>=<new>`), that gives the same values (`trim|upper|prefix:-` gives
/// `let value = upper(trim(value)) if starts_with(value, "-") { value } else { "-" & value }`); none for a text that
/// is not such steps, or that reads as an expression of `value` already.
pub fn upgrade(s: &str) -> Option<String> {
    let steps: Vec<&str> = s.split('|').map(str::trim).filter(|s| !s.is_empty()).collect();
    if steps.is_empty() {
        return None;
    }
    let mut parsed = Vec::with_capacity(steps.len());
    for step in &steps {
        let (name, arg) = step.split_once(':').unwrap_or((step, ""));
        let name = name.trim();
        match name {
            "trim" | "upper" | "lower" | "prefix" | "suffix" | "strip" => {}
            "replace" if arg.split_once('=').is_some_and(|(old, _)| !old.is_empty()) => {}
            _ => return None,
        }
        parsed.push((name, arg));
    }
    if format_lang::parse(s).is_ok_and(|e| format_lang::names(&e).iter().all(|n| n == VALUE)) {
        return None;
    }
    let mut lets: Vec<String> = Vec::new();
    let mut cur = VALUE.to_string();
    // Whether `cur` is an `if`, which a following step reads through a `let`.
    let mut branched = false;
    // Whether a step may have emptied the value: the old steps left an empty value as it was.
    let mut emptied = false;
    for (name, arg) in parsed {
        if matches!(name, "prefix" | "suffix" | "strip") && arg.is_empty() {
            continue;
        }
        if branched || (cur != VALUE && matches!(name, "prefix" | "suffix" | "strip")) {
            lets.push(format!("let {VALUE} = {cur}"));
            cur = VALUE.to_string();
        }
        branched = matches!(name, "prefix" | "suffix" | "strip");
        let text = literal(arg);
        let unless_empty = if emptied { format!("is_empty({VALUE}) or ") } else { String::new() };
        cur = match name {
            "trim" | "upper" | "lower" => format!("{name}({cur})"),
            "prefix" => format!("if {unless_empty}starts_with({VALUE}, {text}) {{ {VALUE} }} else {{ {text} & {VALUE} }}"),
            "suffix" => format!("if {unless_empty}ends_with({VALUE}, {text}) {{ {VALUE} }} else {{ {VALUE} & {text} }}"),
            "strip" => {
                emptied = true;
                format!("if starts_with({VALUE}, {text}) {{ part({VALUE}, {}) }} else {{ {VALUE} }}", arg.chars().count() + 1)
            }
            _ => {
                emptied = true;
                let (old, new) = arg.split_once('=').unwrap_or_default();
                format!("regex_replace({cur}, {}, {})", literal(&regex_escape(old)), literal(&new.replace('$', "$$")))
            }
        };
    }
    lets.push(cur);
    Some(lets.join(" "))
}

#[cfg(test)]
mod tests;
