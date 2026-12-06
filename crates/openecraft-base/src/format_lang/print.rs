//! The text of a syntax tree. Stable: printing what was printed gives the same text, and
//! parsing it gives the same tree. Comments and the layout of the original text are not
//! kept; the printer is for new formats and the visual editor.

use super::parse::{Arg, Arm, Bin, Expr, Kind, Pattern, Un};
use super::value::number_text;

/// How tightly an expression binds, for the parentheses it needs as an operand.
const NOT: u8 = 4;
const CMP: u8 = 5;
const NEG: u8 = 9;
const ATOM: u8 = 11;

/// The text of `expr`, `let` lines and nested blocks on their own lines (two spaces per level).
pub fn print(expr: &Expr) -> String {
    let mut out = String::new();
    block(expr, 0, &mut out);
    out
}

fn pad(indent: usize, out: &mut String) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

/// `let` lines followed by the closing expression.
fn block(e: &Expr, indent: usize, out: &mut String) {
    if let Kind::Let(name, value, body) = &e.kind {
        out.push_str("let ");
        out.push_str(name);
        out.push_str(" = ");
        expr(value, 0, indent, out);
        out.push('\n');
        pad(indent, out);
        block(body, indent, out);
    } else {
        expr(e, 0, indent, out);
    }
}

pub(super) fn level(e: &Expr) -> u8 {
    match &e.kind {
        Kind::Binary(op, ..) => op.level(),
        Kind::Unary(Un::Not, _) => NOT,
        Kind::Unary(Un::Neg, _) => NEG,
        Kind::Between(..) | Kind::In(..) => CMP,
        _ => ATOM,
    }
}

/// `e` as an operand that needs a binding of at least `min`.
fn expr(e: &Expr, min: u8, indent: usize, out: &mut String) {
    let own = level(e);
    if own < min {
        out.push('(');
        expr(e, 0, indent, out);
        out.push(')');
        return;
    }
    match &e.kind {
        Kind::Num(x) => out.push_str(&number(*x)),
        Kind::Quantity(x, u) => {
            out.push_str(&number(*x));
            out.push(' ');
            out.push_str(u.symbol);
        }
        Kind::Text(t) => text(t, out),
        Kind::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Kind::Empty => out.push_str("empty"),
        Kind::Path(segs) => {
            for (i, s) in segs.iter().enumerate() {
                if i > 0 {
                    out.push('.');
                }
                out.push_str(&s.name);
                if let Some(index) = &s.index {
                    out.push('[');
                    expr(index, 0, indent, out);
                    out.push(']');
                }
            }
        }
        Kind::List(items) => {
            out.push('[');
            separated(items.iter(), indent, out);
            out.push(']');
        }
        Kind::Unary(Un::Neg, x) => {
            out.push('-');
            let at = out.len();
            expr(x, NEG, indent, out);
            // `--` starts a comment.
            if out[at..].starts_with('-') {
                out.insert(at, ' ');
            }
        }
        Kind::Unary(Un::Not, x) => {
            out.push_str("not ");
            expr(x, NOT, indent, out);
        }
        Kind::Binary(op, a, b) => binary(*op, a, b, indent, out),
        Kind::Between(v, lo, hi) => {
            expr(v, 6, indent, out);
            out.push_str(" between ");
            expr(lo, 6, indent, out);
            out.push_str(" and ");
            expr(hi, 6, indent, out);
        }
        Kind::In(v, list) => {
            expr(v, 6, indent, out);
            out.push_str(" in ");
            expr(list, 6, indent, out);
        }
        Kind::Call(name, args) => call(name, args, indent, out),
        Kind::If(c, then, otherwise) => if_chain(c, then, otherwise.as_deref(), indent, out),
        Kind::Let(..) => braces(e, indent, out),
        Kind::Match(v, arms) => match_arms(v, arms, indent, out),
    }
}

fn separated<'a>(items: impl Iterator<Item = &'a Expr>, indent: usize, out: &mut String) {
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        expr(item, 0, indent, out);
    }
}

fn binary(op: Bin, a: &Expr, b: &Expr, indent: usize, out: &mut String) {
    let own = op.level();
    match op {
        // Powers bind to the right and take a minus in the exponent: `2 ^ -1`.
        Bin::Pow => {
            expr(a, ATOM, indent, out);
            out.push_str(" ^ ");
            expr(b, NEG, indent, out);
        }
        // Comparisons do not chain: both sides are joins or tighter.
        Bin::Eq | Bin::Ne | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => {
            expr(a, 6, indent, out);
            out.push(' ');
            out.push_str(op.text());
            out.push(' ');
            expr(b, 6, indent, out);
        }
        _ => {
            expr(a, own, indent, out);
            out.push(' ');
            out.push_str(op.text());
            out.push(' ');
            expr(b, own + 1, indent, out);
        }
    }
}

fn call(name: &str, args: &[Arg], indent: usize, out: &mut String) {
    out.push_str(name);
    out.push('(');
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        if let Some(n) = &a.name {
            out.push_str(n);
            out.push_str(": ");
        }
        expr(&a.value, 0, indent, out);
    }
    out.push(')');
}

/// A block between braces: on one line when it is one expression, else with its lets.
fn braces(e: &Expr, indent: usize, out: &mut String) {
    if matches!(e.kind, Kind::Let(..)) {
        out.push_str("{\n");
        pad(indent + 1, out);
        block(e, indent + 1, out);
        out.push('\n');
        pad(indent, out);
        out.push('}');
    } else {
        out.push_str("{ ");
        expr(e, 0, indent, out);
        out.push_str(" }");
    }
}

fn if_chain(c: &Expr, then: &Expr, otherwise: Option<&Expr>, indent: usize, out: &mut String) {
    out.push_str("if ");
    expr(c, 0, indent, out);
    out.push(' ');
    braces(then, indent, out);
    if let Some(o) = otherwise {
        out.push_str(" else ");
        match &o.kind {
            Kind::If(c, t, e) => if_chain(c, t, e.as_deref(), indent, out),
            _ => braces(o, indent, out),
        }
    }
}

fn match_arms(v: &Expr, arms: &[Arm], indent: usize, out: &mut String) {
    out.push_str("match ");
    expr(v, 0, indent, out);
    out.push_str(" {\n");
    for arm in arms {
        pad(indent + 1, out);
        for (i, p) in arm.patterns.iter().enumerate() {
            if i > 0 {
                out.push_str(" or ");
            }
            pattern(p, indent + 1, out);
        }
        out.push_str(" => ");
        if matches!(arm.body.kind, Kind::Let(..)) {
            braces(&arm.body, indent + 1, out);
        } else {
            expr(&arm.body, 0, indent + 1, out);
        }
        out.push_str(",\n");
    }
    pad(indent, out);
    out.push('}');
}

fn pattern(p: &Pattern, indent: usize, out: &mut String) {
    match p {
        Pattern::Any => out.push('_'),
        Pattern::Value(e) => expr(e, 6, indent, out),
        Pattern::Range(lo, hi) => {
            expr(lo, 6, indent, out);
            out.push_str(" .. ");
            expr(hi, 6, indent, out);
        }
        Pattern::Cmp(op, e) => {
            out.push_str(op.text());
            out.push(' ');
            expr(e, 6, indent, out);
        }
    }
}

fn number(x: f64) -> String {
    // The shortest text that reads back as the same number; never an exponent.
    let s = format!("{x}");
    if s.contains(['e', 'E']) || s.contains("inf") || s.contains("NaN") { number_text(x) } else { s }
}

fn text(t: &str, out: &mut String) {
    out.push('"');
    for c in t.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests;
