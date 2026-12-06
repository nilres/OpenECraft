//! The elements of a format, for the visual editor (roadmap 2.7 PR 8): the `let` variables
//! of its top level and the parts of its result (one expression, a chain of `&` or the
//! arguments of `join`), each the text of one expression. An edit changes the elements;
//! [`Elements::text`] gives the format back: the text around and between the elements is
//! copied byte for byte (comments included), an inserted element is put in and a removed
//! one cut out with its separator, and only a list whose elements changed order, or a
//! result none of whose source parts is left, is printed anew.

use super::lex::{lex_with, Dialect, FormatError, Span, Tok};
use super::parse::{parse, Arg, Bin, Expr, Kind};
use super::print::level;
use openecraft_i18n::tr_fmt;

/// What an element is, for its row in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    /// A `let` variable.
    Variable,
    Path,
    Text,
    Function,
    /// `if`, `match` or the call `if(…)`.
    Condition,
    /// The first argument of `join` (it stays first), or a `sep(…)` among its arguments.
    Separator,
    Expression,
}

/// How the parts of the result make it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// One expression.
    Single,
    /// `a & b & c`.
    Concat,
    /// `join(separator, a, b)` without named arguments.
    Join,
}

/// The two lists of a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Lets,
    Items,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub kind: ElementKind,
    /// The name of a `let` variable; empty for a part of the result.
    pub name: String,
    /// The text of the expression (of the value of a `let`).
    pub text: String,
    /// Where the expression was in the source; `None` for an inserted element.
    span: Option<Span>,
    /// Where its `let` began (the start of `span` for a part).
    head: usize,
    id: usize,
}

/// A format seen as its elements.
#[derive(Clone, Debug)]
pub struct Elements {
    source: String,
    lets: Vec<Element>,
    form: Form,
    items: Vec<Element>,
    /// The elements as the source has them, in its order.
    src_lets: Vec<Element>,
    src_items: Vec<Element>,
    lets_start: usize,
    body: Span,
    next_id: usize,
}

impl Elements {
    /// The elements of a format; an error when it does not parse. Every format that parses
    /// has at least one part: one that is no chain or `join` is a single part.
    pub fn of(text: &str) -> Result<Elements, FormatError> {
        let tree = parse(text)?;
        let slice = |s: Span| text[s.start..s.end].to_string();
        let mut lets = Vec::new();
        let mut body = &tree;
        // A block in braces is a `Let` too; only a `let` line of the top level is a variable.
        while let Kind::Let(name, value, rest) = &body.kind {
            if !text[body.span.start..].starts_with("let") {
                break;
            }
            lets.push(element(name.clone(), slice(value.span), Some(value.span), body.span.start, lets.len()));
            body = rest;
        }
        let (form, spans) = match &body.kind {
            // In brackets (its place starts before its name) a `join` is one part, as a chain is.
            Kind::Call(name, args)
                if name == "join" && !args.is_empty() && args.iter().all(|a| a.name.is_none()) && text[body.span.start..].starts_with("join") =>
            {
                (Form::Join, args.iter().map(|a| a.value.span).collect())
            }
            Kind::Binary(Bin::Join, ..) if !enclosed_node(body) => {
                let mut spans = Vec::new();
                let mut at = body;
                while let Kind::Binary(Bin::Join, a, b) = &at.kind {
                    if enclosed_node(at) {
                        break;
                    }
                    spans.push(b.span);
                    at = a;
                }
                spans.push(at.span);
                spans.reverse();
                (Form::Concat, spans)
            }
            _ => (Form::Single, vec![body.span]),
        };
        let first = lets.len();
        let items: Vec<Element> = spans.into_iter().enumerate().map(|(i, s)| element(String::new(), slice(s), Some(s), s.start, first + i)).collect();
        let lets_start = lets.first().map_or(body.span.start, |l: &Element| l.head);
        let next_id = first + items.len();
        let mut out = Elements { source: text.to_string(), src_lets: lets.clone(), src_items: items.clone(), lets, form, items, lets_start, body: body.span, next_id };
        out.classify();
        Ok(out)
    }

    pub fn lets(&self) -> &[Element] {
        &self.lets
    }

    pub fn form(&self) -> Form {
        self.form
    }

    pub fn items(&self) -> &[Element] {
        &self.items
    }

    /// The text of the format.
    pub fn text(&self) -> String {
        let src = self.source.as_str();
        let end_of = |e: &Element| e.span.unwrap_or_default().end;
        let mut out = src[..self.lets_start].to_string();
        if moved(&self.lets, &self.src_lets) {
            for l in &self.lets {
                out.push_str(&format!("let {} = {}\n", l.name, l.text));
            }
            // What stands between the last `let` line and the result stays.
            let gap = self.src_lets.last().map_or(self.body.start, |l| line_end(src, end_of(l)));
            out.push_str(&src[gap.min(self.body.start)..self.body.start]);
        } else {
            splice(
                src,
                (self.lets_start, self.body.start),
                &self.lets,
                &self.src_lets,
                &mut out,
                |o| vec![(o.head, line_end(src, end_of(o)))],
                |l, out| {
                    // The head as the source has it, with the name of the variable put in.
                    let value = l.span.unwrap_or_default().start;
                    match name_at(src, l.head, value) {
                        Some(name) => {
                            out.push_str(&src[l.head..name.start]);
                            out.push_str(&l.name);
                            out.push_str(&src[name.end..value]);
                        }
                        None => out.push_str(&format!("let {} = ", l.name)),
                    }
                    out.push_str(&l.text);
                },
                |l, _, out| {
                    if !(out.is_empty() || out.ends_with('\n')) {
                        out.push('\n');
                    }
                    out.push_str(&format!("let {} = {}\n", l.name, l.text));
                },
                |at| line_end(src, at),
            );
        }
        let part = |e: &Element| if self.form == Form::Concat { operand(&e.text) } else { e.text.clone() };
        let separator = if self.form == Form::Join { ", " } else { " & " };
        let kept = |e: &Element| self.items.iter().any(|i| i.id == e.id);
        if moved(&self.items, &self.src_items) || !self.src_items.iter().any(kept) {
            let parts: Vec<String> = self.items.iter().map(part).collect();
            match self.form {
                Form::Single => out.push_str(&parts[0]),
                Form::Concat => out.push_str(&parts.join(separator)),
                Form::Join => out.push_str(&format!("join({})", parts.join(separator))),
            }
        } else {
            // A removed part goes with the separator after it, the last one with the one before
            // (a comment on the line of the part before stays with it).
            let cut = |o: &Element| {
                let at = self.src_items.iter().position(|s| s.id == o.id).unwrap_or(0);
                match (self.src_items[at + 1..].iter().find(|s| kept(s)), self.src_items[..at].iter().rev().find(|s| kept(s))) {
                    (Some(n), _) => vec![(o.head, n.head)],
                    (None, Some(p)) => cut_last(src, end_of(p), o.head, end_of(o)),
                    (None, None) => vec![(o.head, end_of(o))],
                }
            };
            let new = |e: &Element, before: bool, out: &mut String| {
                if before {
                    out.push_str(&part(e));
                    out.push_str(separator);
                } else {
                    out.push_str(separator);
                    out.push_str(&part(e));
                }
            };
            splice(src, (self.body.start, self.body.end), &self.items, &self.src_items, &mut out, cut, |e, out| out.push_str(&part(e)), new, |at| at);
        }
        out.push_str(&src[self.body.end..]);
        out
    }

    /// Sets the expression of part `i`.
    pub fn set(&mut self, i: usize, text: &str) -> Result<(), FormatError> {
        place(i, self.items.len())?;
        let text = expression(text)?;
        self.edit(|me| me.items[i].text = text)
    }

    /// Sets the name and the value of variable `i`. Uses of the old name are not renamed: a
    /// rename that changes what another element reads is refused.
    pub fn set_let(&mut self, i: usize, name: &str, text: &str) -> Result<(), FormatError> {
        place(i, self.lets.len())?;
        let text = expression(text)?;
        let name = variable_name(name)?;
        if name != self.lets[i].name {
            self.unused(&name)?;
        }
        self.edit(|me| {
            let l = &mut me.lets[i];
            l.name = name;
            l.text = text;
        })
    }

    /// Inserts a part before part `at` (at the end for the number of parts). A single part
    /// becomes a chain of `&`; the separator of a `join` stays first.
    pub fn insert(&mut self, at: usize, text: &str) -> Result<(), FormatError> {
        place(at, self.items.len() + 1)?;
        self.keep_separator(at == 0)?;
        let text = expression(text)?;
        self.edit(|me| {
            me.items.insert(at, element(String::new(), text, None, 0, me.next_id));
            if me.form == Form::Single {
                me.form = Form::Concat;
            }
        })
    }

    /// Inserts a variable before variable `at`.
    pub fn insert_let(&mut self, at: usize, name: &str, text: &str) -> Result<(), FormatError> {
        place(at, self.lets.len() + 1)?;
        let text = expression(text)?;
        let name = variable_name(name)?;
        self.unused(&name)?;
        self.edit(|me| me.lets.insert(at, element(name, text, None, 0, me.next_id)))
    }

    /// Removes element `i` of a list. The last part cannot go; a chain left with one part
    /// is that part.
    pub fn remove(&mut self, list: List, i: usize) -> Result<(), FormatError> {
        place(i, if list == List::Lets { self.lets.len() } else { self.items.len() })?;
        if list == List::Items {
            if self.items.len() <= 1 {
                return Err(FormatError::new(Span::default(), tr_fmt!("The result of a format needs at least one part")));
            }
            self.keep_separator(i == 0)?;
        }
        self.edit(|me| {
            if list == List::Lets {
                me.lets.remove(i);
            } else {
                me.items.remove(i);
                if me.form == Form::Concat && me.items.len() == 1 {
                    me.form = Form::Single;
                }
            }
        })
    }

    /// Moves element `from` of a list to place `to`.
    pub fn move_to(&mut self, list: List, from: usize, to: usize) -> Result<(), FormatError> {
        let len = if list == List::Lets { self.lets.len() } else { self.items.len() };
        place(from, len)?;
        place(to, len)?;
        if list == List::Items {
            self.keep_separator(from != to && (from == 0 || to == 0))?;
        }
        if from == to {
            return Ok(());
        }
        self.edit(|me| {
            let v = if list == List::Lets { &mut me.lets } else { &mut me.items };
            let e = v.remove(from);
            v.insert(to, e);
        })
    }

    /// A new name of a variable must not shadow another one.
    fn unused(&self, name: &str) -> Result<(), FormatError> {
        if self.lets.iter().any(|l| l.name == name) {
            return Err(FormatError::new(Span::default(), tr_fmt!("{} is used already", name)));
        }
        Ok(())
    }

    /// `join` takes its first argument as the separator, whatever it is, so no other part
    /// may take its place.
    fn keep_separator(&self, touches_first: bool) -> Result<(), FormatError> {
        if self.form == Form::Join && touches_first {
            return Err(FormatError::new(Span::default(), tr_fmt!("The separator of join stays its first argument")));
        }
        Ok(())
    }

    /// Applies a change and keeps it only when the text it gives parses (a last value can run
    /// into the result: a name before `(` is a call, which leaves no result) and every name
    /// means what it meant (see [`Elements::scope`]).
    fn edit(&mut self, change: impl FnOnce(&mut Elements)) -> Result<(), FormatError> {
        let before = self.clone();
        change(self);
        self.next_id += 1;
        self.classify();
        let result = match parse(&self.text()) {
            Err(e) => Err(e),
            Ok(tree) => {
                debug_assert!(tree == self.tree(), "the text of the elements reads as they say: {}", self.text());
                self.scope(&before)
            }
        };
        if result.is_err() {
            *self = before;
        }
        result
    }

    /// An element the edit did not change reads each name from the variable it did, or from
    /// the model where it did; a changed one reads no name that only a later variable
    /// defines (that would be a property).
    fn scope(&self, before: &Elements) -> Result<(), FormatError> {
        let old = before.reads();
        let find = |me: &Elements, id: usize| me.lets.iter().chain(&me.items).find(|e| e.id == id).map(|e| e.text.clone());
        for (id, name, variable, late) in self.reads() {
            let unchanged = find(before, id).is_some_and(|t| Some(t) == find(self, id));
            match old.iter().find(|r| r.0 == id && r.1 == name) {
                Some(r) if unchanged && r.2 != variable => {
                    return Err(FormatError::new(Span::default(), tr_fmt!("The change would change what {} stands for in another element", name)));
                }
                _ if !unchanged && late => return Err(FormatError::new(Span::default(), tr_fmt!("{} is used before it is defined", name))),
                _ => {}
            }
        }
        Ok(())
    }

    /// Each single name an element reads: the element, the name, the variable that defines
    /// it there (the last one before, as in the evaluator) and whether only a later one does.
    fn reads(&self) -> Vec<(usize, String, Option<usize>, bool)> {
        let defined = |names: &[Element], n: &str| names.iter().rev().find(|v| v.name == n).map(|v| v.id);
        let mut out = Vec::new();
        for (i, l) in self.lets.iter().enumerate() {
            for n in single_names(&l.text) {
                let (variable, later) = (defined(&self.lets[..i], &n), defined(&self.lets[i + 1..], &n));
                out.push((l.id, n, variable, variable.is_none() && later.is_some()));
            }
        }
        for e in &self.items {
            for n in single_names(&e.text) {
                let variable = defined(&self.lets, &n);
                out.push((e.id, n, variable, false));
            }
        }
        out
    }

    /// The tree the elements stand for.
    fn tree(&self) -> Expr {
        let tree = |e: &Element| parse(&e.text).expect("elements are checked expressions");
        let node = |kind| Expr { kind, span: Span::default() };
        let mut body = match self.form {
            Form::Single => tree(&self.items[0]),
            Form::Concat => {
                let mut parts = self.items.iter().map(tree);
                let first = parts.next().expect("a chain has parts");
                parts.fold(first, |a, b| node(Kind::Binary(Bin::Join, Box::new(a), Box::new(b))))
            }
            Form::Join => node(Kind::Call("join".into(), self.items.iter().map(|e| Arg { name: None, value: tree(e) }).collect())),
        };
        for l in self.lets.iter().rev() {
            body = node(Kind::Let(l.name.clone(), Box::new(tree(l)), Box::new(body)));
        }
        body
    }

    fn classify(&mut self) {
        for l in &mut self.lets {
            l.kind = ElementKind::Variable;
        }
        let join = self.form == Form::Join;
        for (i, e) in self.items.iter_mut().enumerate() {
            let Ok(tree) = parse(&e.text) else { continue };
            e.kind = match &tree.kind {
                _ if join && i == 0 => ElementKind::Separator,
                Kind::Path(_) => ElementKind::Path,
                Kind::Text(_) => ElementKind::Text,
                Kind::Call(name, _) if join && name == "sep" => ElementKind::Separator,
                Kind::If(..) | Kind::Match(..) => ElementKind::Condition,
                Kind::Call(name, _) if name == "if" => ElementKind::Condition,
                Kind::Call(..) => ElementKind::Function,
                _ => ElementKind::Expression,
            };
        }
    }
}

fn element(name: String, text: String, span: Option<Span>, head: usize, id: usize) -> Element {
    Element { kind: ElementKind::Expression, name, text, span, head, id }
}

/// Whether the elements read from the source are no longer in its order.
fn moved(now: &[Element], src: &[Element]) -> bool {
    let places: Vec<usize> = now.iter().filter_map(|e| src.iter().position(|s| s.id == e.id)).collect();
    places.windows(2).any(|w| w[0] > w[1])
}

/// Copies `source[region]` into `out` with the elements of `now`, which keeps those of `src`
/// in their order: its own ones written by `write` in their places, the ones it lacks cut
/// out (`cut` gives the ranges of bytes to drop, in order), new ones put in by `new` before
/// the next own one or, after the last, at `tail` of its end.
#[allow(clippy::too_many_arguments)]
fn splice(
    source: &str,
    region: (usize, usize),
    now: &[Element],
    src: &[Element],
    out: &mut String,
    cut: impl Fn(&Element) -> Vec<(usize, usize)>,
    write: impl Fn(&Element, &mut String),
    new: impl Fn(&Element, bool, &mut String),
    tail: impl Fn(usize) -> usize,
) {
    let drop = |removed: &[Element], at: &mut usize, out: &mut String| {
        for (from, to) in removed.iter().flat_map(&cut) {
            let from = from.max(*at);
            out.push_str(&source[*at..from]);
            *at = to.max(from);
        }
    };
    let (mut at, mut next) = (region.0, 0);
    let mut pending = Vec::new();
    for e in now {
        let Some(j) = src.iter().position(|s| s.id == e.id) else {
            pending.push(e);
            continue;
        };
        drop(&src[next..j], &mut at, out);
        next = j + 1;
        out.push_str(&source[at..e.head]);
        for p in pending.drain(..) {
            new(p, true, out);
        }
        write(e, out);
        at = e.span.unwrap_or_default().end;
    }
    if !pending.is_empty() {
        let end = tail(at).min(region.1);
        out.push_str(&source[at..end]);
        at = end;
        for p in pending {
            new(p, false, out);
        }
    }
    drop(&src[next..], &mut at, out);
    out.push_str(&source[at.min(region.1)..region.1]);
}

/// The place after the line break that ends the line at `at`, when only blanks and a
/// comment are left on it; else `at`.
fn line_end(source: &str, at: usize) -> usize {
    let rest = &source[at..];
    let blank = rest.trim_start_matches([' ', '\t', '\r']);
    if !(blank.starts_with("--") || blank.starts_with('\n')) {
        return at;
    }
    blank.find('\n').map_or(at, |i| at + rest.len() - blank.len() + i + 1)
}

/// The bytes to drop for the last part of the result, which ends at `end`, when the part
/// before it ends at `from`: the separator and the part, but a comment on the line of the
/// part before stays with its line break.
fn cut_last(source: &str, from: usize, head: usize, end: usize) -> Vec<(usize, usize)> {
    let gap = &source[from..head];
    let (Some(nl), Some(comment)) = (gap.find('\n'), gap.find("--")) else { return vec![(from, end)] };
    if comment > nl {
        return vec![(from, end)];
    }
    // Only blanks, the separator and comments stand between two parts.
    match gap[..comment].find([',', '&']) {
        Some(s) => vec![(from + s, from + s + 1), (from + nl + 1, end)],
        None => vec![(from + nl + 1, end)],
    }
}

/// Where the name of the `let` at `head` is, whose value starts at `value`.
fn name_at(source: &str, head: usize, value: usize) -> Option<Span> {
    let tokens = lex_with(&source[head..value], Dialect::Format).ok()?;
    let name = tokens.get(1).filter(|t| matches!(t.tok, Tok::Name(_)))?;
    Some(Span { start: head + name.span.start, end: head + name.span.end })
}

/// A place in a list of `len` places.
fn place(i: usize, len: usize) -> Result<(), FormatError> {
    if i < len { Ok(()) } else { Err(FormatError::new(Span::default(), tr_fmt!("There is no element at place {}", i + 1))) }
}

/// The text of one expression, trimmed; a `let` line is refused (that is a variable). A
/// comment at its end gets a line break, so that it ends there.
fn expression(text: &str) -> Result<String, FormatError> {
    let text = text.trim();
    let tree = parse(text)?;
    if matches!(tree.kind, Kind::Let(..)) && text[tree.span.start..].starts_with("let") {
        return Err(FormatError::new(Span::default(), tr_fmt!("A let line is a variable, not an element")));
    }
    if parse(&format!("({text})")).is_err() {
        return Ok(format!("{text}\n"));
    }
    Ok(text.to_string())
}

fn variable_name(name: &str) -> Result<String, FormatError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(FormatError::new(Span::default(), tr_fmt!("A variable needs a name")));
    }
    let ok = parse(&format!("let {name} = 0\n{name}")).is_ok_and(|e| matches!(&e.kind, Kind::Let(n, ..) if n == name));
    if ok { Ok(name.to_string()) } else { Err(FormatError::new(Span::default(), tr_fmt!("{} is not a name", name))) }
}

/// The names an expression reads that a `let` could define: single names without an index,
/// also those read at the elements of a set (a variable comes before a field there too).
fn single_names(text: &str) -> Vec<String> {
    let Ok(tree) = parse(text) else { return Vec::new() };
    let scoped = super::scoped_paths(&tree).into_iter().map(|(_, s)| s);
    super::paths(&tree).into_iter().chain(scoped).filter(|s| s.len() == 1 && s[0].index.is_none()).map(|s| s[0].name.clone()).collect()
}

/// A chain node in parentheses or braces: its place starts before its left operand's.
fn enclosed_node(e: &Expr) -> bool {
    matches!(&e.kind, Kind::Binary(_, a, _) if a.span.start != e.span.start)
}

/// A part of a chain of `&`: in parentheses when it binds no tighter than `&`.
fn operand(text: &str) -> String {
    let loose = parse(text).is_ok_and(|e| level(&e) <= Bin::Join.level());
    let enclosed = text.starts_with('(') && text.ends_with(')') && parse(&text[1..text.len() - 1]).is_ok();
    if loose && !enclosed { format!("({text})") } else { text.to_string() }
}

#[cfg(test)]
mod tests;
