//! The elements of a format, for the visual editor (roadmap 2.7 PR 8): the `let` variables
//! of its top level and the parts of its result (one expression, a chain of `&` or the
//! arguments of `join`), each the text of one expression. An edit changes the elements;
//! [`Elements::text`] gives the format back, with the unchanged text of a list that kept its
//! order copied byte for byte (comments included) and only a reordered list printed anew.

use super::lex::{FormatError, Span};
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
    /// The first argument of `join` when it is a text, or a `sep(…)` among its arguments.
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
    /// Where the expression was in the source.
    span: Span,
    /// Where its `let` began (the start of `span` for a part).
    head: usize,
    changed: bool,
    renamed: bool,
}

/// A format seen as its elements.
#[derive(Clone, Debug)]
pub struct Elements {
    source: String,
    lets: Vec<Element>,
    form: Form,
    items: Vec<Element>,
    lets_start: usize,
    body: Span,
    lets_moved: bool,
    items_moved: bool,
}

impl Elements {
    /// The elements of a format; an error when it does not parse. Every format that parses
    /// has elements: one that is no chain or `join` is a single part.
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
            lets.push(element(ElementKind::Variable, name.clone(), slice(value.span), value.span, body.span.start));
            body = rest;
        }
        let (form, spans) = match &body.kind {
            Kind::Call(name, args) if name == "join" && args.iter().all(|a| a.name.is_none()) => {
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
        let items = spans.into_iter().map(|s| element(ElementKind::Expression, String::new(), slice(s), s, s.start)).collect();
        let lets_start = lets.first().map_or(body.span.start, |l: &Element| l.head);
        let mut out = Elements { source: text.to_string(), lets, form, items, lets_start, body: body.span, lets_moved: false, items_moved: false };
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
        let mut out = self.source[..self.lets_start].to_string();
        if self.lets_moved {
            for l in &self.lets {
                out.push_str(&format!("let {} = {}\n", l.name, l.text));
            }
        } else {
            let mut at = self.lets_start;
            for l in self.lets.iter().filter(|l| l.changed) {
                let (from, new) = if l.renamed { (l.head, format!("let {} = {}", l.name, l.text)) } else { (l.span.start, l.text.clone()) };
                out.push_str(&self.source[at..from]);
                out.push_str(&new);
                at = l.span.end;
            }
            out.push_str(&self.source[at..self.body.start]);
        }
        let part = |e: &Element| if self.form == Form::Concat { operand(&e.text) } else { e.text.clone() };
        if self.items_moved {
            let parts: Vec<String> = self.items.iter().map(part).collect();
            match self.form {
                Form::Single => out.push_str(&parts[0]),
                Form::Concat => out.push_str(&parts.join(" & ")),
                Form::Join => out.push_str(&format!("join({})", parts.join(", "))),
            }
        } else {
            let mut at = self.body.start;
            for e in self.items.iter().filter(|e| e.changed) {
                out.push_str(&self.source[at..e.span.start]);
                out.push_str(&part(e));
                at = e.span.end;
            }
            out.push_str(&self.source[at..self.body.end]);
        }
        out.push_str(&self.source[self.body.end..]);
        out
    }

    /// Sets the expression of part `i`.
    pub fn set(&mut self, i: usize, text: &str) -> Result<(), FormatError> {
        let text = expression(text)?;
        self.edit(|me| {
            let e = &mut me.items[i];
            e.text = text;
            e.changed = true;
        })
    }

    /// Sets the name and the value of variable `i`. Uses of the old name are not renamed.
    pub fn set_let(&mut self, i: usize, name: &str, text: &str) -> Result<(), FormatError> {
        let text = expression(text)?;
        let name = variable_name(name)?;
        self.edit(|me| {
            let l = &mut me.lets[i];
            l.renamed |= l.name != name;
            l.name = name;
            l.text = text;
            l.changed = true;
        })
    }

    /// Inserts a part before part `at` (at the end for the number of parts). A single part
    /// becomes a chain of `&`.
    pub fn insert(&mut self, at: usize, text: &str) -> Result<(), FormatError> {
        let text = expression(text)?;
        self.edit(|me| {
            me.items.insert(at, element(ElementKind::Expression, String::new(), text, Span::default(), 0));
            if me.form == Form::Single {
                me.form = Form::Concat;
            }
            me.items_moved = true;
        })
    }

    /// Inserts a variable before variable `at`.
    pub fn insert_let(&mut self, at: usize, name: &str, text: &str) -> Result<(), FormatError> {
        let text = expression(text)?;
        let name = variable_name(name)?;
        self.edit(|me| {
            me.lets.insert(at, element(ElementKind::Variable, name, text, Span::default(), 0));
            me.lets_moved = true;
        })
    }

    /// Removes element `i` of a list. The last part cannot go; a chain left with one part
    /// is that part.
    pub fn remove(&mut self, list: List, i: usize) -> Result<(), FormatError> {
        if list == List::Items && self.items.len() <= 1 {
            return Err(FormatError::new(Span::default(), tr_fmt!("A format needs at least one element")));
        }
        self.edit(|me| {
            if list == List::Lets {
                me.lets.remove(i);
                me.lets_moved = true;
            } else {
                me.items.remove(i);
                if me.form == Form::Concat && me.items.len() == 1 {
                    me.form = Form::Single;
                }
                me.items_moved = true;
            }
        })
    }

    /// Moves element `from` of a list to place `to`.
    pub fn move_to(&mut self, list: List, from: usize, to: usize) -> Result<(), FormatError> {
        if from == to {
            return Ok(());
        }
        self.edit(|me| {
            let (v, moved) = if list == List::Lets { (&mut me.lets, &mut me.lets_moved) } else { (&mut me.items, &mut me.items_moved) };
            let e = v.remove(from);
            v.insert(to, e);
            *moved = true;
        })
    }

    /// Applies a change and keeps it only when the text it gives reads as the elements say:
    /// a value can join the text after it (a name before `(` is a call, a `--` comments out
    /// the rest of the line).
    fn edit(&mut self, change: impl FnOnce(&mut Elements)) -> Result<(), FormatError> {
        let before = self.clone();
        change(self);
        self.classify();
        if parse(&self.text()).ok() != Some(self.tree()) {
            *self = before;
            return Err(FormatError::new(Span::default(), tr_fmt!("The element would run into the text around it; put it in parentheses")));
        }
        Ok(())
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
        let form = self.form;
        for (i, e) in self.items.iter_mut().enumerate() {
            let Ok(tree) = parse(&e.text) else { continue };
            let join = form == Form::Join;
            e.kind = match &tree.kind {
                Kind::Path(_) => ElementKind::Path,
                Kind::Text(_) if join && i == 0 => ElementKind::Separator,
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

fn element(kind: ElementKind, name: String, text: String, span: Span, head: usize) -> Element {
    let changed = span == Span::default();
    Element { kind, name, text, span, head, changed, renamed: changed }
}

/// The text of one expression, trimmed; a `let` line is refused (that is a variable).
fn expression(text: &str) -> Result<String, FormatError> {
    let text = text.trim();
    if matches!(parse(text)?.kind, Kind::Let(..)) && text.starts_with("let") {
        return Err(FormatError::new(Span::default(), tr_fmt!("A let line is a variable, not an element")));
    }
    Ok(text.to_string())
}

fn variable_name(name: &str) -> Result<String, FormatError> {
    let name = name.trim();
    let ok = parse(&format!("let {name} = 0\n{name}")).is_ok_and(|e| matches!(&e.kind, Kind::Let(n, ..) if n == name));
    if ok { Ok(name.to_string()) } else { Err(FormatError::new(Span::default(), tr_fmt!("{} is not a name", name))) }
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
