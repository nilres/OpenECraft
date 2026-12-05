//! The syntax tree of the format language and its parser (recursive descent). Errors
//! carry the span of the token where the text stops making sense.

use super::lex::{lex_with, Dialect, FormatError, Span, Tok, Token, KEYWORDS};
use crate::units::Unit;
use openecraft_i18n::tr_fmt;

/// The deepest nesting of expressions (parentheses, calls, operators in a chain) that
/// the parser accepts, so that no text can exhaust the stack of the evaluator.
pub const MAX_DEPTH: usize = 64;

/// The deepest nesting of a template formula. Templates have always had formulas of 70
/// terms and more, so the limit is higher than a format's; it still fits one megabyte of
/// stack in a debug build (a test).
pub const TEMPLATE_MAX_DEPTH: usize = 80;

/// An expression with the place of its text. Two expressions are equal when their trees
/// are, whatever their places.
#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: Kind,
    pub span: Span,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Expr) -> bool {
        self.kind == other.kind
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Num(f64),
    /// A number with a unit as written: `10 A`.
    Quantity(f64, &'static Unit),
    Text(String),
    Bool(bool),
    Empty,
    /// A name or a path of names with optional `[index]`: `rated_current`, `device.part.name`.
    Path(Vec<Seg>),
    List(Vec<Expr>),
    Unary(Un, Box<Expr>),
    Binary(Bin, Box<Expr>, Box<Expr>),
    /// `value between low and high` (inclusive).
    Between(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `value in list`
    In(Box<Expr>, Box<Expr>),
    Call(String, Vec<Arg>),
    /// `if condition { then } else { otherwise }`; without `else` the value is empty.
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    /// `let name = value` and the rest of the block.
    Let(String, Box<Expr>, Box<Expr>),
    Match(Box<Expr>, Vec<Arm>),
}

/// One step of a path.
#[derive(Clone, Debug)]
pub struct Seg {
    pub name: String,
    pub index: Option<Box<Expr>>,
    /// The place of the name alone, for renaming a property in the text of a format.
    pub span: Span,
}

impl PartialEq for Seg {
    fn eq(&self, other: &Seg) -> bool {
        self.name == other.name && self.index == other.index
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    /// `before` of `sep(" - ", before: 2)`.
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    /// Alternatives joined by `or`.
    pub patterns: Vec<Pattern>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    /// `_`
    Any,
    /// A value that the scrutinee equals.
    Value(Expr),
    /// `low .. high`, inclusive.
    Range(Expr, Expr),
    /// `< 50 V`, `>= 3`: a comparison with the value of the pattern.
    Cmp(Bin, Expr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Un {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    Or,
    Xor,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `&`: the texts of both, joined.
    Join,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Rem,
    /// `div`: integer division rounding down.
    IDiv,
    Pow,
}

impl Bin {
    /// How tightly the operator binds (higher binds tighter) and the text of the operator.
    pub fn level(self) -> u8 {
        match self {
            Bin::Or => 1,
            Bin::Xor => 2,
            Bin::And => 3,
            Bin::Eq | Bin::Ne | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => 5,
            Bin::Join => 6,
            Bin::Add | Bin::Sub => 7,
            Bin::Mul | Bin::Div | Bin::Mod | Bin::Rem | Bin::IDiv => 8,
            Bin::Pow => 10,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Bin::Or => "or",
            Bin::Xor => "xor",
            Bin::And => "and",
            Bin::Eq => "=",
            Bin::Ne => "<>",
            Bin::Lt => "<",
            Bin::Le => "<=",
            Bin::Gt => ">",
            Bin::Ge => ">=",
            Bin::Join => "&",
            Bin::Add => "+",
            Bin::Sub => "-",
            Bin::Mul => "*",
            Bin::Div => "/",
            Bin::Mod => "mod",
            Bin::Rem => "rem",
            Bin::IDiv => "div",
            Bin::Pow => "^",
        }
    }
}

/// Parses a format: `let` lines and an expression.
pub fn parse(source: &str) -> Result<Expr, FormatError> {
    parse_dialect(source, Dialect::Format)
}

/// Parses a text in a dialect. The tree it returns is at most [`MAX_DEPTH`] levels deep
/// ([`TEMPLATE_MAX_DEPTH`] for a template),
/// so that evaluating, printing and dropping it need a small stack.
pub fn parse_dialect(source: &str, dialect: Dialect) -> Result<Expr, FormatError> {
    let tokens = lex_with(source, dialect)?;
    let words = dialect == Dialect::Format;
    let max_depth = if words { MAX_DEPTH } else { TEMPLATE_MAX_DEPTH };
    let mut p = Parser { tokens, at: 0, depth: 0, end: source.len(), words, max_depth };
    let e = p.block()?;
    if let Some(t) = p.tokens.get(p.at) {
        return Err(p.unexpected_at(t.clone()));
    }
    match too_deep(&e, max_depth) {
        Some(span) => Err(FormatError::new(span, tr_fmt!("The formula is nested too deeply"))),
        None => {
            if words {
                super::regex::check_literals(&e)?;
            }
            Ok(e)
        }
    }
}

/// The place of the first expression deeper than `max` in the tree (counted without
/// recursion): operator chains in nested parentheses add up in the tree where the
/// parser's own depth does not see them.
fn too_deep(root: &Expr, max: usize) -> Option<Span> {
    let mut stack = vec![(root, 1usize)];
    let mut kids = Vec::new();
    while let Some((e, depth)) = stack.pop() {
        if depth > max {
            return Some(e.span);
        }
        kids.clear();
        children(e, &mut kids);
        stack.extend(kids.iter().map(|k| (*k, depth + 1)));
    }
    None
}

/// The expressions directly below `e`.
pub(super) fn children<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match &e.kind {
        Kind::Num(_) | Kind::Quantity(..) | Kind::Text(_) | Kind::Bool(_) | Kind::Empty => {}
        Kind::Path(segs) => out.extend(segs.iter().filter_map(|s| s.index.as_deref())),
        Kind::List(items) => out.extend(items),
        Kind::Unary(_, x) => out.push(x),
        Kind::Binary(_, a, b) | Kind::In(a, b) | Kind::Let(_, a, b) => out.extend([&**a, &**b]),
        Kind::Between(a, b, c) => out.extend([&**a, &**b, &**c]),
        Kind::Call(_, args) => out.extend(args.iter().map(|a| &a.value)),
        Kind::If(c, t, o) => {
            out.extend([&**c, &**t]);
            out.extend(o.as_deref());
        }
        Kind::Match(v, arms) => {
            out.push(v);
            for arm in arms {
                out.push(&arm.body);
                for p in &arm.patterns {
                    match p {
                        Pattern::Any => {}
                        Pattern::Value(x) | Pattern::Cmp(_, x) => out.push(x),
                        Pattern::Range(a, b) => out.extend([a, b]),
                    }
                }
            }
        }
    }
}

type Res<T> = Result<T, FormatError>;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    end: usize,
    /// The keywords and their operators are read (a format); templates have none.
    words: bool,
    max_depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at).map(|t| &t.tok)
    }

    fn peek_at(&self, ahead: usize) -> Option<&Tok> {
        self.tokens.get(self.at + ahead).map(|t| &t.tok)
    }

    fn span(&self) -> Span {
        self.tokens.get(self.at).map_or(Span { start: self.end, end: self.end }, |t| t.span)
    }

    fn last_span(&self) -> Span {
        self.at.checked_sub(1).and_then(|i| self.tokens.get(i)).map_or(Span::default(), |t| t.span)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if *o == op)
    }

    fn is_word(&self, word: &str) -> bool {
        self.words && matches!(self.peek(), Some(Tok::Name(n)) if n == word)
    }

    fn eat_op(&mut self, op: &str) -> bool {
        let hit = self.is_op(op);
        self.at += usize::from(hit);
        hit
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let hit = self.is_word(word);
        self.at += usize::from(hit);
        hit
    }

    fn expect_op(&mut self, op: &str) -> Res<()> {
        if self.eat_op(op) { Ok(()) } else { Err(self.unexpected()) }
    }

    fn unexpected(&self) -> FormatError {
        match self.tokens.get(self.at) {
            Some(t) => self.unexpected_at(t.clone()),
            None => FormatError::new(self.span(), tr_fmt!("The formula ends too early")),
        }
    }

    fn unexpected_at(&self, t: Token) -> FormatError {
        FormatError::new(t.span, tr_fmt!("Syntax error in the formula at {}", t.tok.describe()))
    }

    fn enter(&mut self) -> Res<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(FormatError::new(self.span(), tr_fmt!("The formula is nested too deeply")));
        }
        Ok(())
    }

    /// `let` lines and the expression that closes a block. Every `let` is a level of the
    /// tree, so it counts as nesting (the lines are read in a loop, not by recursion).
    fn block(&mut self) -> Res<Expr> {
        let depth = self.depth;
        let mut lets = Vec::new();
        while self.is_word("let") {
            let start = self.span();
            self.at += 1;
            self.enter()?;
            let name = self.name()?;
            self.expect_op("=")?;
            let value = self.expr()?;
            lets.push((name, value, start));
        }
        let mut body = self.expr()?;
        self.depth = depth;
        for (name, value, start) in lets.into_iter().rev() {
            let span = start.to(body.span);
            body = Expr { kind: Kind::Let(name, Box::new(value), Box::new(body)), span };
        }
        Ok(body)
    }

    /// A name that is not a keyword.
    fn name(&mut self) -> Res<String> {
        match self.peek() {
            Some(Tok::Name(n)) if !self.words || !KEYWORDS.contains(&n.as_str()) => {
                let n = n.clone();
                self.at += 1;
                Ok(n)
            }
            _ => Err(self.unexpected()),
        }
    }

    pub fn expr(&mut self) -> Res<Expr> {
        self.enter()?;
        let e = self.tier(Bin::Or.level());
        self.depth -= 1;
        e
    }

    /// The binary operator at the cursor.
    fn operator(&self) -> Option<Bin> {
        Some(match self.peek()? {
            Tok::Op(o) => match *o {
                "=" => Bin::Eq,
                "<>" | "!=" => Bin::Ne,
                "<" => Bin::Lt,
                "<=" => Bin::Le,
                ">" => Bin::Gt,
                ">=" => Bin::Ge,
                "&" => Bin::Join,
                "+" => Bin::Add,
                "-" => Bin::Sub,
                "*" => Bin::Mul,
                "/" => Bin::Div,
                _ => return None,
            },
            Tok::Name(n) if self.words => match n.as_str() {
                "or" => Bin::Or,
                "xor" => Bin::Xor,
                "and" => Bin::And,
                "mod" => Bin::Mod,
                "rem" => Bin::Rem,
                "div" => Bin::IDiv,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// An expression whose operators all bind at `min` or tighter (see [`Bin::level`];
    /// precedence climbing, one frame per nesting). `not` is level 4, the comparisons with
    /// `in` and `between` level 5: they do not chain, `a < b < c` is no format.
    fn tier(&mut self, min: u8) -> Res<Expr> {
        let mut left = if min <= 4 && self.is_word("not") {
            let start = self.span();
            self.at += 1;
            self.enter()?;
            let operand = self.tier(4);
            self.depth -= 1;
            let operand = operand?;
            Expr { span: start.to(operand.span), kind: Kind::Unary(Un::Not, Box::new(operand)) }
        } else {
            self.unary()?
        };
        let (mut chain, mut compared) = (0, false);
        loop {
            let word = if self.is_word("in") {
                Some("in")
            } else if self.is_word("between") {
                Some("between")
            } else {
                None
            };
            let op = self.operator();
            let level = if word.is_some() { 5 } else { op.map_or(0, Bin::level) };
            if level == 0 || level < min || (level == 5 && compared) {
                return Ok(left);
            }
            chain += 1;
            if self.depth + chain > self.max_depth {
                return Err(FormatError::new(self.span(), tr_fmt!("The formula is nested too deeply")));
            }
            self.at += 1;
            let join = Bin::Join.level();
            let start = left.span;
            let kind = match (word, op) {
                (Some("in"), _) => Kind::In(Box::new(left), Box::new(self.tier(join)?)),
                (Some(_), _) => {
                    let low = self.tier(join)?;
                    if !self.eat_word("and") {
                        return Err(self.unexpected());
                    }
                    Kind::Between(Box::new(left), Box::new(low), Box::new(self.tier(join)?))
                }
                (None, Some(op)) if level == 5 => Kind::Binary(op, Box::new(left), Box::new(self.tier(join)?)),
                (None, Some(op)) => Kind::Binary(op, Box::new(left), Box::new(self.tier(level + 1)?)),
                (None, None) => return Ok(left),
            };
            compared |= level == 5;
            left = Expr { span: start.to(self.last_span()), kind };
        }
    }

    /// `-x`, then `x ^ y` (powers bind tighter than a minus: `-2 ^ 2` is -4).
    fn unary(&mut self) -> Res<Expr> {
        if self.is_op("-") {
            let start = self.span();
            self.at += 1;
            self.enter()?;
            let operand = self.unary();
            self.depth -= 1;
            let operand = operand?;
            return Ok(Expr { span: start.to(operand.span), kind: Kind::Unary(Un::Neg, Box::new(operand)) });
        }
        let base = self.atom()?;
        if self.eat_op("^") {
            self.enter()?;
            let exponent = self.unary();
            self.depth -= 1;
            let exponent = exponent?;
            return Ok(Expr { span: base.span.to(exponent.span), kind: Kind::Binary(Bin::Pow, Box::new(base), Box::new(exponent)) });
        }
        Ok(base)
    }

    fn atom(&mut self) -> Res<Expr> {
        let Some(token) = self.tokens.get(self.at).cloned() else { return Err(self.unexpected()) };
        let span = token.span;
        let literal = |kind| Ok(Expr { kind, span });
        match token.tok {
            Tok::Num(x) => {
                self.at += 1;
                literal(Kind::Num(x))
            }
            Tok::Quantity(x, u) => {
                self.at += 1;
                literal(Kind::Quantity(x, u))
            }
            Tok::Text(t) => {
                self.at += 1;
                literal(Kind::Text(t))
            }
            Tok::Op("(") => {
                self.at += 1;
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(Expr { kind: e.kind, span: span.to(self.last_span()) })
            }
            Tok::Op("[") => {
                self.at += 1;
                let items = self.list("]")?;
                Ok(Expr { kind: Kind::List(items), span: span.to(self.last_span()) })
            }
            Tok::Op("{") => {
                self.at += 1;
                let e = self.block()?;
                self.expect_op("}")?;
                Ok(Expr { kind: e.kind, span: span.to(self.last_span()) })
            }
            Tok::Name(n) => self.word(&n, span),
            Tok::Op(_) => Err(self.unexpected()),
        }
    }

    /// Items separated by commas up to the closing `close` (a trailing comma is fine).
    fn list(&mut self, close: &str) -> Res<Vec<Expr>> {
        let mut items = Vec::new();
        while !self.eat_op(close) {
            items.push(self.expr()?);
            if !self.eat_op(",") {
                self.expect_op(close)?;
                break;
            }
        }
        Ok(items)
    }

    fn word(&mut self, n: &str, span: Span) -> Res<Expr> {
        if self.words {
            match n {
                "true" | "false" | "empty" => {
                    self.at += 1;
                    let kind = if n == "empty" { Kind::Empty } else { Kind::Bool(n == "true") };
                    return Ok(Expr { kind, span });
                }
                "if" => return self.if_expr(),
                "match" => return self.match_expr(),
                _ if KEYWORDS.contains(&n) => return Err(self.unexpected()),
                _ => {}
            }
        }
        if matches!(self.peek_at(1), Some(Tok::Op("("))) { self.call(n, span) } else { self.path() }
    }

    fn call(&mut self, name: &str, start: Span) -> Res<Expr> {
        self.at += 2;
        let mut args = Vec::new();
        while !self.eat_op(")") {
            let named = match (self.peek(), self.peek_at(1)) {
                (Some(Tok::Name(n)), Some(Tok::Op(":"))) => Some(n.clone()),
                _ => None,
            };
            if named.is_some() {
                self.at += 2;
            }
            args.push(Arg { name: named, value: self.expr()? });
            if !self.eat_op(",") {
                self.expect_op(")")?;
                break;
            }
            // A trailing comma is a mistake in a template, as it always was.
            if !self.words && self.is_op(")") {
                return Err(self.unexpected());
            }
        }
        Ok(Expr { kind: Kind::Call(name.to_string(), args), span: start.to(self.last_span()) })
    }

    fn path(&mut self) -> Res<Expr> {
        let mut segs = Vec::new();
        let start = self.span();
        loop {
            let span = self.span();
            let name = self.name()?;
            let index = if self.eat_op("[") {
                let e = self.expr()?;
                self.expect_op("]")?;
                Some(Box::new(e))
            } else {
                None
            };
            segs.push(Seg { name, index, span });
            if !(self.is_op(".") && matches!(self.peek_at(1), Some(Tok::Name(_)))) {
                break;
            }
            self.at += 1;
        }
        Ok(Expr { kind: Kind::Path(segs), span: start.to(self.last_span()) })
    }

    /// `if c { a } else { b }`, or the call `if(c, a, b)`: it is the call when the
    /// parentheses after `if` hold a comma at their top level, so that the text is read once.
    fn if_expr(&mut self) -> Res<Expr> {
        let start = self.span();
        if matches!(self.peek_at(1), Some(Tok::Op("("))) && self.has_comma(self.at + 1) {
            return self.call("if", start);
        }
        self.at += 1;
        self.if_block(start)
    }

    /// Whether the brackets that open at token `open` hold a comma outside any brackets of their own.
    fn has_comma(&self, open: usize) -> bool {
        let mut level = 0usize;
        for t in &self.tokens[open..] {
            match &t.tok {
                Tok::Op("(" | "[" | "{") => level += 1,
                Tok::Op(")" | "]" | "}") => {
                    level = level.saturating_sub(1);
                    if level == 0 {
                        return false;
                    }
                }
                Tok::Op(",") if level == 1 => return true,
                _ => {}
            }
        }
        false
    }

    fn if_block(&mut self, start: Span) -> Res<Expr> {
        let condition = self.expr()?;
        self.expect_op("{")?;
        let then = self.block()?;
        self.expect_op("}")?;
        let otherwise = if self.eat_word("else") {
            Some(Box::new(if self.is_word("if") {
                self.enter()?;
                let chained = self.if_expr();
                self.depth -= 1;
                chained?
            } else {
                self.expect_op("{")?;
                let e = self.block()?;
                self.expect_op("}")?;
                e
            }))
        } else {
            None
        };
        Ok(Expr { kind: Kind::If(Box::new(condition), Box::new(then), otherwise), span: start.to(self.last_span()) })
    }

    /// A `match`; its patterns and bodies are one level deeper than the `match` itself.
    fn match_expr(&mut self) -> Res<Expr> {
        self.enter()?;
        let e = self.match_arms();
        self.depth -= 1;
        e
    }

    fn match_arms(&mut self) -> Res<Expr> {
        let start = self.span();
        self.at += 1;
        let scrutinee = self.expr()?;
        self.expect_op("{")?;
        let mut arms = Vec::new();
        while !self.eat_op("}") {
            let mut patterns = vec![self.pattern()?];
            while self.eat_word("or") {
                patterns.push(self.pattern()?);
            }
            self.expect_op("=>")?;
            let body = self.expr()?;
            arms.push(Arm { patterns, body });
            if !self.eat_op(",") {
                self.expect_op("}")?;
                break;
            }
        }
        Ok(Expr { kind: Kind::Match(Box::new(scrutinee), arms), span: start.to(self.last_span()) })
    }

    fn pattern(&mut self) -> Res<Pattern> {
        if self.eat_word("_") {
            return Ok(Pattern::Any);
        }
        if let Some(op) = self.operator().filter(|op| op.level() == 5 && *op != Bin::Eq) {
            self.at += 1;
            return Ok(Pattern::Cmp(op, self.tier(Bin::Join.level())?));
        }
        let low = self.tier(Bin::Join.level())?;
        if self.eat_op("..") {
            return Ok(Pattern::Range(low, self.tier(Bin::Join.level())?));
        }
        Ok(Pattern::Value(low))
    }
}

#[cfg(test)]
mod tests;
