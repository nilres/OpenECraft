//! Every way the editor changes the open project, read from its source as syntax trees: the steps it names and the edits
//! it leaves open without a name. `steps/tests.rs` holds each of them against the commands of the registry (`AGENTS.md`,
//! "Extensibility").
//!
//! A step gets its name where `Session::edit_typed` or `Session::edit_ops` is called. A function that passes a parameter
//! of its own on as the name (`edit_copy`, `electrical_step`) is followed to its callers, so a new helper needs no entry
//! here. A name that is not a literal is followed through variables, constants, `if` and `match`, the fields of enum
//! variants and structs and the functions that give it; one that cannot be followed is reported, never skipped.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::Visit;
use syn::{Expr, ImplItem, Item, Pat};

/// The functions of the session that name a step, with the position of the name (without `self`).
const NAMED: [(&str, usize); 3] = [("edit_typed", 1), ("edit_ops", 1), ("track_ops", 2)];
/// The methods that change the project without a name, with the number of their arguments: the edit stays open until the
/// gesture ends. `write` and `write_page` are those of `CopyOnWrite`, which the views draw on.
const OPEN: [(&str, usize); 4] = [("apply_ops", 1), ("apply_typed", 1), ("write", 0), ("write_page", 1)];
/// Calls that give the text they are called on.
const SAME_TEXT: [&str; 7] = ["to_string", "to_owned", "into", "as_str", "clone", "as_ref", "copied"];
/// How many tuples, variants and structs a name is followed into.
const DEEPEST: usize = 4;
/// Macros that give no value.
const DIVERGING: [&str; 4] = ["unreachable", "panic", "todo", "unimplemented"];

/// What a scan found.
#[derive(Debug, Default)]
pub struct Found {
    /// The names of the steps, each with the places that make it (`<file>::<function>`).
    pub named: BTreeMap<String, BTreeSet<String>>,
    /// The functions that change the project without naming a step (`<file>::<function>`).
    pub open: BTreeSet<String>,
    /// The places whose step name could not be read, with the reason.
    pub unread: BTreeSet<String>,
}

/// A function, or a closure kept in a variable, which can be called by its name.
struct Function<'a> {
    file: &'a str,
    name: String,
    /// The names of the parameters without `self` (empty for a pattern) and their types.
    params: Vec<String>,
    types: Vec<String>,
    /// Takes the change from its caller: a closure or ops.
    passes_change: bool,
    /// Can be called from other files.
    public: bool,
    /// The type it belongs to, for a method or associated function.
    of: Option<String>,
    /// Takes `self`.
    method: bool,
    /// The function a closure is kept in.
    inside: Option<usize>,
    body: &'a Expr,
    calls: Vec<Call<'a>>,
    /// Functions taken as a value, and calls inside macros the scan cannot read.
    mentions: Vec<Call<'a>>,
    names: Names<'a>,
    /// Where a closure stands in the function it is in.
    stands: usize,
}

/// The variables of a body. A place in it is the number of expressions read before it.
#[derive(Default)]
struct Names<'a> {
    /// A pattern, what it is matched with (`None` for the parameters of a closure and loops) and where its names hold.
    binds: Vec<(&'a Pat, Option<&'a Expr>, std::ops::Range<usize>)>,
    /// Later values of a variable: `None` where it is handed out to be written.
    set: Vec<(String, Option<&'a Expr>, usize)>,
    places: HashMap<*const Expr, usize>,
}

struct Call<'a> {
    name: String,
    /// The segment before the name (`forms_ui::forms_step`), if any.
    module: Option<String>,
    /// Written with a dot.
    method: bool,
    args: Vec<&'a Expr>,
}

/// A step into a value: an element of a tuple, or a field of a variant or struct.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Inner {
    Element(usize),
    Field { of: String, field: String },
}

impl Inner {
    /// A field of a variant or struct of the program, not of an option or result.
    fn is_made(&self) -> bool {
        matches!(self, Inner::Field { of, .. } if !matches!(of.as_str(), "Some" | "Ok" | "Err"))
    }
}

/// The expressions read already, by function and way: a name that leads back to itself ends there.
type Seen = HashSet<(usize, *const Expr, Vec<Inner>)>;

/// A struct literal or a variant with its fields: its path, and the fields by name or number.
type Made<'a> = (Vec<String>, Vec<(String, &'a Expr)>);

/// The bodies, constants and constructors of the sources.
struct Sources<'a> {
    functions: Vec<Function<'a>>,
    /// The functions by name, and those that call a name.
    named: HashMap<String, Vec<usize>>,
    callers: HashMap<String, Vec<usize>>,
    /// Constants by name, with their file.
    constants: HashMap<String, Vec<(&'a str, &'a Expr)>>,
    /// The modules of the sources read for their constants only.
    others: HashSet<&'a str>,
    /// The modules of the sources scanned.
    stems: HashSet<&'a str>,
    /// The names a file gives to what it imports: `use super::edit_step as step` → `step`: `[super, edit_step]`.
    aliases: HashMap<&'a str, HashMap<String, Vec<String>>>,
    /// What a file passes on to others under another name.
    renamed: Vec<(&'a str, String)>,
    /// The text of each file.
    texts: HashMap<&'a str, &'a str>,
    /// The crates, a crate after those it can call.
    crates: Vec<&'a str>,
    /// What is made, with the function it is made in.
    made: Vec<(usize, Made<'a>)>,
}

/// The steps and open edits of `sources` (path and text), those of a crate after those of the crates it uses. `constants` are further sources read only for the constants
/// they define. A source that is no Rust is an error.
pub fn scan(sources: &[(String, String)], constants: &[(String, String)]) -> Result<Found, String> {
    let parse = |(path, text): &(String, String)| syn::parse_file(text).map(|f| (path.clone(), f)).map_err(|e| format!("{path}: {e}"));
    // Bodies as expressions, so that functions and closures are walked alike.
    let files = sources.iter().map(parse).collect::<Result<Vec<_>, _>>()?;
    let others = constants.iter().map(parse).collect::<Result<Vec<_>, _>>()?;
    let mut items = Vec::new();
    for (path, file) in &files {
        flatten(path, &file.items, &mut items);
    }
    let bodies: Vec<Expr> = items.iter().map(|i| Expr::Block(syn::ExprBlock { attrs: Vec::new(), label: None, block: i.block.clone() })).collect();
    let mut all = Sources { functions: Vec::new(), named: HashMap::new(), callers: HashMap::new(), constants: HashMap::new(), stems: sources.iter().map(|(path, _)| stem(path)).collect(), others: constants.iter().map(|(path, _)| stem(path)).collect(), aliases: HashMap::new(), renamed: Vec::new(), texts: HashMap::new(), crates: Vec::new(), made: Vec::new() };
    for (path, text) in sources {
        all.texts.insert(path, text);
        if !all.crates.contains(&crate_of(path)) {
            all.crates.push(crate_of(path));
        }
    }
    for (path, file) in files.iter().chain(&others) {
        for c in constants_of(&file.items) {
            all.constants.entry(c.0).or_default().push((path, c.1));
        }
    }
    for (path, file) in &files {
        let mut aliases = Aliases::default();
        aliases.visit_file(file);
        all.aliases.insert(path, aliases.names);
        all.renamed.extend(aliases.public.into_iter().map(|name| (path.as_str(), name)));
    }
    let mut unread = BTreeSet::new();
    for (path, file) in &files {
        let macros = file.items.iter().filter_map(|i| if let Item::Macro(m) = i { Some(calls_in_macro(&m.mac)) } else { None });
        let edits = |c: &Call| is_edit(c) || c.name == "edit_copy" || c.name == "edit_step";
        unread.extend(macros.flatten().filter(edits).map(|c| format!("{path}: `{}` inside a macro: call it outside the macro", c.name)));
    }
    for (item, body) in items.iter().zip(&bodies) {
        let params = item.sig.inputs.iter().filter_map(|a| match a {
            syn::FnArg::Typed(t) => Some((pat_name(&t.pat), tokens(&t.ty))),
            syn::FnArg::Receiver(_) => None,
        });
        let (params, types): (Vec<_>, Vec<_>) = params.unzip();
        let generics = tokens(&item.sig.generics) + &tokens(&item.sig.generics.where_clause);
        // A changed copy of the project handed in with the session (`open_changes`) is the change too.
        let copy = types.iter().any(|t| type_is(t, "Session")) && types.iter().any(|t| type_is(t, "Project"));
        // `ViewCopy` keeps such a copy for the panes that draw on it.
        let copy = copy || item.of.as_deref() == Some("ViewCopy");
        let passes_change = copy || types.iter().chain([&generics]).any(|t| takes_change(t));
        let function = Function {
            file: item.file,
            name: item.sig.ident.to_string(),
            passes_change,
            params,
            types,
            public: item.public,
            of: item.of.clone(),
            method: item.sig.receiver().is_some(),
            inside: None,
            body,
            calls: Vec::new(),
            mentions: Vec::new(),
            names: Names::default(),
            stands: 0,
        };
        all.add(function);
    }
    for (i, f) in all.functions.iter().enumerate() {
        all.named.entry(f.name.clone()).or_default().push(i);
        let called: BTreeSet<&str> = f.calls.iter().map(|c| c.name.as_str()).collect();
        called.into_iter().for_each(|name| all.callers.entry(name.to_string()).or_default().push(i));
    }
    let mut found = all.follow();
    found.unread.extend(unread);
    Ok(found)
}

/// Whether a call without its arguments names a function of the session that changes the project (`write` has too common
/// a name to say so).
fn is_edit(c: &Call) -> bool {
    is_edit_name(&c.name)
}

fn is_edit_name(name: &str) -> bool {
    NAMED.iter().any(|(n, _)| name == *n) || OPEN.iter().any(|(n, _)| name == *n && !n.starts_with("write"))
}

/// Whether a parameter of this type is the change itself: ops, or a function that writes the project.
fn takes_change(ty: &str) -> bool {
    ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "TypedOp" || w == "Op") || (ty.contains("Fn") && ty.contains("& mut Project"))
}

fn tokens(t: &impl quote::ToTokens) -> String {
    t.to_token_stream().to_string()
}

struct FnItem<'a> {
    file: &'a str,
    sig: &'a syn::Signature,
    block: &'a syn::Block,
    public: bool,
    of: Option<String>,
}

/// Whether an item is compiled for tests only.
fn for_tests(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("cfg") && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string() == "test"))
}

/// The functions of the items with those in modules, impls and traits.
fn flatten<'a>(file: &'a str, items: &'a [Item], out: &mut Vec<FnItem<'a>>) {
    let shown = |v: &syn::Visibility| !matches!(v, syn::Visibility::Inherited);
    for item in items {
        match item {
            Item::Fn(f) if !for_tests(&f.attrs) => out.push(FnItem { file, sig: &f.sig, block: &f.block, public: shown(&f.vis), of: None }),
            Item::Mod(m) if !for_tests(&m.attrs) => flatten(file, m.content.as_ref().map_or(&[], |c| &c.1), out),
            Item::Impl(i) if !for_tests(&i.attrs) => out.extend(i.items.iter().filter_map(|m| match m {
                ImplItem::Fn(f) if !for_tests(&f.attrs) => Some(FnItem { file, sig: &f.sig, block: &f.block, public: shown(&f.vis) || i.trait_.is_some(), of: Some(type_name(&i.self_ty)) }),
                _ => None,
            })),
            Item::Trait(t) => out.extend(t.items.iter().filter_map(|m| match m {
                syn::TraitItem::Fn(f) => f.default.as_ref().map(|block| FnItem { file, sig: &f.sig, block, public: true, of: Some(t.ident.to_string()) }),
                _ => None,
            })),
            _ => {}
        }
    }
}

fn constants_of(items: &[Item]) -> Vec<(String, &Expr)> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Const(c) => out.push((c.ident.to_string(), &*c.expr)),
            Item::Static(c) => out.push((c.ident.to_string(), &*c.expr)),
            Item::Mod(m) => out.extend(constants_of(m.content.as_ref().map_or(&[], |c| &c.1))),
            Item::Impl(i) => out.extend(i.items.iter().filter_map(|m| match m {
                ImplItem::Const(c) => Some((c.ident.to_string(), &c.expr)),
                _ => None,
            })),
            _ => {}
        }
    }
    out
}

/// The last name of a type path (`super::App<'a>` → `App`).
fn type_name(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(p) => segments(&p.path).pop().unwrap_or_default(),
        syn::Type::Reference(r) => type_name(&r.elem),
        _ => String::new(),
    }
}

fn pat_name(pat: &Pat) -> String {
    match pat {
        Pat::Ident(p) => p.ident.to_string(),
        Pat::Type(p) => pat_name(&p.pat),
        Pat::Reference(p) => pat_name(&p.pat),
        _ => String::new(),
    }
}

fn segments(path: &syn::Path) -> Vec<String> {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

/// The names a file imports under another one.
#[derive(Default)]
struct Aliases {
    names: HashMap<String, Vec<String>>,
    /// Those other files can use (`pub use … as …`): the scan resolves a name in its own file only.
    public: Vec<String>,
}

impl<'a> Visit<'a> for Aliases {
    fn visit_item_use(&mut self, u: &'a syn::ItemUse) {
        let names = std::mem::take(&mut self.names);
        self.read(&u.tree, &mut Vec::new());
        if !matches!(u.vis, syn::Visibility::Inherited) {
            self.public.extend(self.names.values().filter_map(|path| path.last().cloned()));
        }
        self.names.extend(names);
    }
}

impl Aliases {
    fn read(&mut self, tree: &syn::UseTree, path: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(p) => {
                path.push(p.ident.to_string());
                self.read(&p.tree, path);
                path.pop();
            }
            syn::UseTree::Rename(r) => {
                // `use pane::{self as p}` renames the module.
                let own = (r.ident != "self").then(|| r.ident.to_string());
                self.names.insert(r.rename.to_string(), path.iter().cloned().chain(own).collect());
            }
            syn::UseTree::Group(g) => g.items.iter().for_each(|t| self.read(t, path)),
            _ => {}
        }
    }
}

/// The calls among the tokens of a macro, which is no syntax the scan can read: their names, without the arguments.
fn calls_in_macro<'a>(m: &syn::Macro) -> Vec<Call<'a>> {
    let mut out = Vec::new();
    calls_in_tokens(m.tokens.clone(), &mut out);
    out
}

fn calls_in_tokens(tokens: TokenStream, out: &mut Vec<Call<'_>>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let punct = |i: Option<usize>, c: char| i.and_then(|i| tokens.get(i)).is_some_and(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == c));
    let ident = |i: Option<usize>| i.and_then(|i| tokens.get(i)).and_then(|t| if let TokenTree::Ident(n) = t { Some(n.to_string()) } else { None });
    // The place before a `::` that ends at `i`.
    let path = |i: Option<usize>| if punct(i, ':') && punct(i.and_then(|i| i.checked_sub(1)), ':') { i.and_then(|i| i.checked_sub(2)) } else { None };
    for (i, token) in tokens.iter().enumerate() {
        let TokenTree::Group(group) = token else { continue };
        calls_in_tokens(group.stream(), out);
        if group.delimiter() != Delimiter::Parenthesis {
            continue;
        }
        let mut at = i.checked_sub(1);
        // Over the types given to it: `edit_step::<()>(`.
        if punct(at, '>') {
            let mut depth = 0;
            while let Some(k) = at {
                depth += i32::from(punct(at, '>')) - i32::from(punct(at, '<'));
                at = k.checked_sub(1);
                if depth == 0 {
                    break;
                }
            }
            at = path(at);
        }
        if let Some(name) = ident(at) {
            let before = at.and_then(|i| i.checked_sub(1));
            out.push(Call { name, module: ident(path(before)), method: punct(before, '.'), args: Vec::new() });
        }
    }
}

/// Reads the calls, variables, constructors and named closures of a body.
#[derive(Default)]
struct Walk<'a> {
    calls: Vec<Call<'a>>,
    names: Names<'a>,
    made: Vec<Made<'a>>,
    closures: Vec<(String, &'a syn::ExprClosure, usize)>,
    mentions: Vec<Call<'a>>,
    place: usize,
}

impl<'a> Walk<'a> {
    fn bind(&mut self, pat: &'a Pat, value: Option<&'a Expr>) {
        self.names.binds.push((pat, value, self.place + 1..usize::MAX));
    }

    /// Reads by `f`; the names bound in it hold to its end.
    fn scope(&mut self, f: impl FnOnce(&mut Self)) {
        let first = self.names.binds.len();
        f(self);
        for (_, _, holds) in self.names.binds[first..].iter_mut().filter(|(_, _, holds)| holds.end == usize::MAX) {
            holds.end = self.place + 1;
        }
    }
}

impl<'a> Visit<'a> for Walk<'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        self.place += 1;
        self.names.places.insert(e, self.place);
        syn::visit::visit_expr(self, e);
    }
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.scope(|w| syn::visit::visit_block(w, b));
    }
    fn visit_local(&mut self, l: &'a syn::Local) {
        let Some(init) = &l.init else { return self.bind(&l.pat, None) };
        if let Expr::Closure(c) = &*init.expr {
            self.place += 1;
            return self.closures.push((pat_name(&l.pat), c, self.place));
        }
        syn::visit::visit_local(self, l);
        self.bind(&l.pat, Some(&init.expr));
    }
    fn visit_expr_let(&mut self, l: &'a syn::ExprLet) {
        syn::visit::visit_expr_let(self, l);
        self.bind(&l.pat, Some(&l.expr));
    }
    fn visit_expr_if(&mut self, e: &'a syn::ExprIf) {
        self.scope(|w| {
            w.visit_expr(&e.cond);
            w.visit_block(&e.then_branch);
        });
        if let Some((_, e)) = &e.else_branch {
            self.visit_expr(e);
        }
    }
    fn visit_expr_while(&mut self, e: &'a syn::ExprWhile) {
        self.scope(|w| syn::visit::visit_expr_while(w, e));
    }
    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        self.visit_expr(&m.expr);
        for arm in &m.arms {
            self.scope(|w| {
                w.bind(&arm.pat, Some(&m.expr));
                w.visit_arm(arm);
            });
        }
    }
    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.visit_expr(&l.expr);
        self.scope(|w| {
            w.bind(&l.pat, None);
            w.visit_block(&l.body);
        });
    }
    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        self.scope(|w| {
            c.inputs.iter().for_each(|p| w.bind(p, None));
            w.visit_expr(&c.body);
        });
    }
    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        syn::visit::visit_expr_assign(self, a);
        if let Some(name) = root(&a.left) {
            self.names.set.push((name.to_string(), Some(&a.right), self.place));
        }
    }
    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        syn::visit::visit_expr_reference(self, r);
        if let (Some(_), Expr::Path(p)) = (&r.mutability, &*r.expr) {
            self.names.set.extend(p.path.get_ident().map(|name| (name.to_string(), None, self.place)));
        }
    }
    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        if let Expr::Path(p) = &*c.func {
            let path = segments(&p.path);
            let name = path.last().cloned().unwrap_or_default();
            if name.starts_with(char::is_uppercase) {
                self.made.push((path, c.args.iter().enumerate().map(|(i, a)| (i.to_string(), a)).collect()));
            } else {
                self.calls.push(Call { name, module: path.iter().rev().nth(1).cloned(), method: false, args: c.args.iter().collect() });
            }
            // The function itself is no value taken (`visit_expr_path`).
            c.args.iter().for_each(|a| self.visit_expr(a));
            return;
        }
        syn::visit::visit_expr_call(self, c);
    }
    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        let path = segments(&p.path);
        let name = path.last().cloned().unwrap_or_default();
        self.mentions.push(Call { name, module: path.iter().rev().nth(1).cloned(), method: false, args: Vec::new() });
    }
    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        self.calls.push(Call { name: c.method.to_string(), module: None, method: true, args: c.args.iter().collect() });
        syn::visit::visit_expr_method_call(self, c);
    }
    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        self.made.push((segments(&s.path), s.fields.iter().map(|f| (tokens(&f.member), &f.expr)).collect()));
        syn::visit::visit_expr_struct(self, s);
    }
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.mentions.extend(calls_in_macro(m));
    }
    // Functions inside a body are rare and read as part of it.
}

impl<'a> Sources<'a> {
    fn add(&mut self, mut function: Function<'a>) {
        let mut walk = Walk::default();
        walk.visit_expr(function.body);
        function.calls = walk.calls;
        for c in &mut function.calls {
            self.unalias(function.file, c);
        }
        function.mentions = walk.mentions;
        for c in &mut function.mentions {
            self.unalias(function.file, c);
        }
        function.names = walk.names;
        let (at, file) = (self.functions.len(), function.file);
        self.functions.push(function);
        self.made.extend(walk.made.into_iter().map(|m| (at, m)));
        for (name, c, stands) in walk.closures {
            let params = c.inputs.iter().map(pat_name).collect();
            let types: Vec<_> = c.inputs.iter().map(tokens).collect();
            let passes_change = types.iter().any(|t| takes_change(t));
            self.add(Function { file, name, params, types, passes_change, public: false, of: None, method: false, inside: Some(at), body: &c.body, calls: Vec::new(), mentions: Vec::new(), names: Names::default(), stands });
        }
    }

    /// Gives a call the name its function or type is declared by.
    fn unalias(&self, file: &str, c: &mut Call) {
        let aliases = &self.aliases[file];
        let meant = |n: &str| aliases.get(n);
        if let Some(path) = c.module.as_deref().and_then(meant) {
            c.module = path.last().cloned();
        } else if let (None, false, Some(path)) = (&c.module, c.method, meant(&c.name)) {
            c.module = path.iter().rev().nth(1).cloned();
            c.name = path.last().cloned().unwrap_or_default();
        }
    }

    /// Whether `call` in the function `from` can be one of the function `to`.
    fn calls(&self, from: usize, call: &Call, to: usize) -> bool {
        let called = &self.functions[to];
        if call.name != called.name || call.args.len() != called.params.len() + usize::from(called.method && !call.method) {
            return false;
        }
        self.reaches(from, call, to)
    }

    /// Whether the name of `call`, as written in the function `from`, can mean the function `to`, whatever its arguments.
    fn reaches(&self, from: usize, call: &Call, to: usize) -> bool {
        let (caller, called) = (&self.functions[from], &self.functions[to]);
        if call.name != called.name {
            return false;
        }
        if let Some(inside) = called.inside {
            return !call.method && self.within(from, inside);
        }
        if call.method && !called.method {
            return false;
        }
        let same_file = caller.file == called.file;
        let order = |f: &Function| self.crates.iter().position(|c| *c == crate_of(f.file));
        if !same_file && (!called.public || order(called) > order(caller)) {
            return false;
        }
        if call.method {
            // The type of the value is not known. Where methods of several types have the name, the one that takes the
            // session is meant only when it is given one.
            let alike = |f: &Function| f.method && f.params.len() == called.params.len() && f.of != called.of;
            if let Some(i) = called.types.iter().position(|t| type_is(t, "Session")).filter(|_| self.of_name(&call.name).any(alike)) {
                if call.args.get(i).is_some_and(|a| !tokens(a).ends_with("session")) {
                    return false;
                }
            }
            // The methods of the name in this file, or every one that can be called.
            return same_file || !self.of_name(&call.name).any(|f| f.file == caller.file && f.method);
        }
        match (call.module.as_deref(), called.of.as_deref()) {
            (Some("Self"), of) => return same_file && of == caller.of.as_deref(),
            (Some(ty), of) if ty.starts_with(char::is_uppercase) => return of == Some(ty),
            (_, Some(_)) => return false,
            // A module of another crate (`plugs::step`).
            (Some(m), None) if self.others.contains(m) && !self.stems.contains(m) => return false,
            _ => {}
        }
        let own = || self.of_name(&call.name).any(|f| f.file == caller.file && f.inside.is_none() && f.of.is_none());
        match call.module.as_deref() {
            Some("self") => same_file,
            Some("super" | "crate" | "app") | None => same_file || !own(),
            Some(m) => stem(called.file) == m || !self.of_name(&call.name).any(|f| stem(f.file) == m),
        }
    }

    /// The functions of a name.
    fn of_name(&self, name: &str) -> impl Iterator<Item = &Function<'a>> {
        self.named.get(name).into_iter().flatten().map(|&i| &self.functions[i])
    }

    /// The functions that may call `to`, with those of its calls that do.
    fn callers_of(&self, to: usize) -> impl Iterator<Item = (usize, &Call<'a>)> {
        let callers = self.callers.get(&self.functions[to].name).into_iter().flatten();
        callers.flat_map(move |&g| self.functions[g].calls.iter().filter(move |c| self.calls(g, c, to)).map(move |c| (g, c)))
    }

    /// Whether a file uses `CopyOnWrite`, whose `write` changes the project.
    fn draws(&self, file: &str) -> bool {
        self.texts[file].lines().any(|l| l.contains("CopyOnWrite") && !l.trim_start().starts_with("//"))
    }

    fn within(&self, mut f: usize, outer: usize) -> bool {
        loop {
            if f == outer {
                return true;
            }
            match self.functions[f].inside {
                Some(i) => f = i,
                None => return false,
            }
        }
    }

    fn follow(&self) -> Found {
        let mut found = Found::default();
        // Named steps: from the calls of the session outwards to the callers of every function that passes a name on.
        let mut sinks: Vec<(usize, usize)> = Vec::new();
        let mut seen = HashSet::new();
        let mut names: Vec<(usize, &Expr)> = Vec::new();
        let defines = |i: usize, name: &str| self.functions[i].name == name;
        for (i, f) in self.functions.iter().enumerate() {
            for c in &f.calls {
                let named = NAMED.iter().find(|(n, _)| c.name == *n && matches!(c.args.len(), 3 | 4));
                if let Some((_, at)) = named.filter(|_| !NAMED.iter().any(|(n, _)| defines(i, n))) {
                    // `Session::edit_typed(session, …)` has the session before.
                    names.push((i, c.args[at + c.args.len() - 3]));
                }
            }
        }
        while let Some((i, expr)) = names.pop() {
            let mut out = Vec::new();
            self.read(i, expr, &[], &mut HashSet::new(), &mut out);
            if out.is_empty() {
                out.push(Read::Unread(format!("`{}` never gets a name", tokens(expr))));
            }
            for r in out {
                match r {
                    Read::Name(name) => {
                        found.named.entry(name).or_default().insert(place(&self.functions[i]));
                    }
                    Read::Param(f, param) => {
                        // A closure's type may be left out.
                        let ty = &self.functions[f].types[param];
                        if !ty.contains("str") && !ty.contains("String") && self.functions[f].inside.is_none() {
                            found.unread.insert(format!("{}: `{}` is no text", place(&self.functions[i]), self.functions[f].params[param]));
                        } else if seen.insert((f, param)) {
                            sinks.push((f, param));
                        }
                    }
                    Read::Unread(why) => {
                        found.unread.insert(format!("{}: {why}", place(&self.functions[i])));
                    }
                }
            }
            while let Some((f, param)) = sinks.pop() {
                let before = names.len();
                names.extend(self.callers_of(f).map(|(caller, c)| (caller, c.args[param + c.args.len() - self.functions[f].params.len()])));
                if names.len() == before {
                    found.unread.insert(format!("{}: names its step by a parameter, and nothing found calls it", place(&self.functions[f])));
                }
            }
        }
        // Open edits: the function that makes the change, not those that only pass it on.
        let mut open: Vec<usize> = Vec::new();
        for (i, f) in self.functions.iter().enumerate() {
            let draws = self.draws(f.file);
            let opens = |c: &Call| OPEN.iter().any(|(n, args)| c.name == *n && c.args.len() == args + usize::from(!c.method) && (draws || !n.starts_with("write")));
            if f.calls.iter().any(opens) && !OPEN.iter().any(|(n, _)| defines(i, n)) && !NAMED.iter().any(|(n, _)| defines(i, n)) {
                open.push(i);
            }
        }
        let mut done = HashSet::new();
        let mut helpers: BTreeSet<usize> = seen.iter().map(|(f, _)| *f).collect();
        while let Some(i) = open.pop() {
            if !done.insert(i) {
                continue;
            }
            if self.functions[i].passes_change {
                let before = open.len();
                open.extend(self.callers_of(i).map(|(caller, _)| caller));
                if open.len() == before {
                    found.unread.insert(format!("{}: makes a change it is given, and nothing found calls it", place(&self.functions[i])));
                }
                helpers.insert(i);
            } else {
                found.open.insert(place(&self.functions[i]));
            }
        }
        // What makes an edit has to be called where its arguments can be read.
        for (i, f) in self.functions.iter().enumerate() {
            // A variable of the function, or of the one a closure is in.
            let around: Vec<&Function> = std::iter::successors(Some(f), |f| f.inside.map(|o| &self.functions[o])).collect();
            let binds = |f: &Function, name: &str| f.params.iter().any(|p| p == name) || f.names.binds.iter().any(|(p, ..)| way(p, name).is_some());
            let local = |c: &Call| c.module.is_none() && !c.method && around.iter().any(|f| binds(f, &c.name));
            let draws = f.mentions.iter().any(|c| c.method && c.name.starts_with("write")) && self.draws(f.file);
            let writes = |c: &Call| draws && c.method && matches!(c.name.as_str(), "write" | "write_page");
            let edits = |c: &&Call| !local(c) && (is_edit(c) || writes(c) || self.named.get(&c.name).into_iter().flatten().any(|h| helpers.contains(h) && self.reaches(i, c, *h)));
            found.unread.extend(f.mentions.iter().filter(edits).map(|c| format!("{}: `{}` is taken as a value or stands in a macro: call it directly", place(f), c.name)));
        }
        let helper = |name: &str| is_edit_name(name) || self.named.get(name).into_iter().flatten().any(|h| helpers.contains(h));
        found.unread.extend(self.renamed.iter().filter(|(_, name)| helper(name)).map(|(file, name)| format!("{file}: passes `{name}` on under another name (`pub use … as …`): keep its name")));
        found
    }

    /// The texts `expr` can be in the function `at`, after the steps `into` it.
    fn read(&self, at: usize, expr: &'a Expr, into: &[Inner], seen: &mut Seen, out: &mut Vec<Read>) {
        if !seen.insert((at, std::ptr::from_ref(expr), into.to_vec())) {
            return;
        }
        if into.len() > DEEPEST {
            out.push(Read::Unread(format!("`{}` is nested too deep", tokens(expr))));
            return;
        }
        let unread = |why: &str| Read::Unread(format!("`{}` {why}", tokens(expr).chars().take(80).collect::<String>()));
        match expr {
            Expr::Paren(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Group(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Reference(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Unary(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Try(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Cast(e) => self.read(at, &e.expr, into, seen, out),
            Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => {}
            Expr::Macro(m) if DIVERGING.iter().any(|d| m.mac.path.is_ident(d)) => {}
            Expr::Block(b) => match b.block.stmts.last() {
                Some(syn::Stmt::Expr(e, None)) => self.read(at, e, into, seen, out),
                Some(syn::Stmt::Expr(Expr::Return(_), _)) => {}
                _ => out.push(unread("gives no value")),
            },
            Expr::If(e) => {
                match e.then_branch.stmts.last() {
                    Some(syn::Stmt::Expr(t, None)) => self.read(at, t, into, seen, out),
                    Some(syn::Stmt::Expr(Expr::Return(_), _)) => {}
                    _ => out.push(unread("gives no value")),
                }
                if let Some((_, e)) = &e.else_branch {
                    self.read(at, e, into, seen, out);
                }
            }
            Expr::Match(m) => m.arms.iter().for_each(|a| self.read(at, &a.body, into, seen, out)),
            Expr::Tuple(t) => match into.split_first() {
                Some((Inner::Element(i), rest)) if *i < t.elems.len() => self.read(at, &t.elems[*i], rest, seen, out),
                _ => out.push(unread("is no text")),
            },
            Expr::Call(c) => {
                let path = if let Expr::Path(p) = &*c.func { segments(&p.path) } else { Vec::new() };
                let name = path.last().cloned().unwrap_or_default();
                if name.starts_with(char::is_uppercase) {
                    match into.split_first() {
                        Some((Inner::Field { of, field }, rest)) if *of == name => match field.parse::<usize>().ok().and_then(|i| c.args.iter().nth(i)) {
                            Some(a) => self.read(at, a, rest, seen, out),
                            None => out.push(unread("has no such field")),
                        },
                        // Another variant than the one matched.
                        Some((Inner::Field { .. }, _)) => {}
                        // `Some(name)` where the caller asks for the name through `?`.
                        _ if matches!(name.as_str(), "Some" | "Ok") && c.args.len() == 1 => self.read(at, &c.args[0], into, seen, out),
                        _ => out.push(unread("is no text")),
                    }
                } else {
                    self.read_function(at, &name, path.iter().rev().nth(1).map(String::as_str), c.args.len(), expr, into, seen, out);
                }
            }
            Expr::MethodCall(c) if SAME_TEXT.contains(&c.method.to_string().as_str()) => self.read(at, &c.receiver, into, seen, out),
            Expr::MethodCall(c) => self.read_function(at, &c.method.to_string(), None, c.args.len(), expr, into, seen, out),
            Expr::Struct(s) => match into.split_first() {
                Some((Inner::Field { of, field }, rest)) if segments(&s.path).last() == Some(of) => match s.fields.iter().find(|f| tokens(&f.member) == *field) {
                    Some(f) => self.read(at, &f.expr, rest, seen, out),
                    None => out.push(unread("leaves the field out")),
                },
                Some((Inner::Field { .. }, _)) => {}
                _ => out.push(unread("is no text")),
            },
            Expr::Field(f) => {
                let field = tokens(&f.member);
                // A constant table entry (`library::SYNC.name`).
                if let Expr::Path(p) = &*f.base {
                    let path = segments(&p.path);
                    if let Some((_, Expr::Struct(s))) = self.constant(at, &path) {
                        if let Some(v) = s.fields.iter().find(|v| tokens(&v.member) == field) {
                            return self.read(at, &v.expr, into, seen, out);
                        }
                    }
                }
                // The field of a parameter or of `self`, by its type.
                let ty = match root(&f.base).filter(|_| matches!(strip(&f.base), Expr::Path(_))) {
                    Some(base) if base == "self" => self.functions[at].of.clone(),
                    Some(base) => self.functions[at].params.iter().position(|p| base == p).map(|i| last_name(&self.functions[at].types[i])),
                    None => None,
                };
                match ty {
                    Some(ty) => self.read_field(at, &ty, &field, into, expr, seen, out),
                    None => out.push(unread("is a field of a value whose type the test does not know")),
                }
            }
            Expr::Path(p) => self.read_path(at, &segments(&p.path), expr, into, seen, out),
            Expr::Lit(l) => match &l.lit {
                syn::Lit::Str(s) if into.is_empty() => out.push(Read::Name(s.value())),
                _ => out.push(unread("is no text")),
            },
            _ => out.push(unread("is an expression the test cannot follow")),
        }
    }

    fn read_path(&self, at: usize, path: &[String], expr: &'a Expr, into: &[Inner], seen: &mut Seen, out: &mut Vec<Read>) {
        let shown = path.join("::");
        if shown == "None" {
            return;
        }
        if let [name] = path {
            // The variables of the function, then of the function a closure is in.
            let (mut i, mut place) = (at, self.functions[at].names.places.get(&std::ptr::from_ref(expr)).copied().unwrap_or(usize::MAX));
            loop {
                let function = &self.functions[i];
                let names = &function.names;
                let bound = names.binds.iter().filter(|(_, _, holds)| holds.contains(&place)).filter_map(|(p, v, holds)| way(p, name).map(|w| (w, *v, holds.clone()))).max_by_key(|(_, _, holds)| holds.start);
                let param = function.params.iter().position(|p| p == name);
                let holds = bound.as_ref().map(|(_, _, holds)| holds.clone()).or(param.map(|_| 0..usize::MAX));
                if let Some(holds) = holds {
                    for (_, value, _) in names.set.iter().filter(|(n, _, p)| n == name && holds.contains(p)) {
                        match value {
                            Some(v) => self.read(i, v, into, seen, out),
                            None => out.push(Read::Unread(format!("`{name}` is handed out to be written"))),
                        }
                    }
                }
                match (bound, param) {
                    (Some((mut way, Some(v), _)), _) => {
                        way.extend(into.iter().cloned());
                        return if way.iter().any(Inner::is_made) && !gives_value(v) { self.read_made(i, &way, expr, seen, out) } else { self.read(i, v, &way, seen, out) };
                    }
                    (Some((_, None, _)), _) => return out.push(Read::Unread(format!("`{name}` comes from a loop, a closure or no value"))),
                    // `Some(name)` of a parameter is read where the caller gives it.
                    (None, Some(param)) if !into.iter().any(|w| w.is_made() || matches!(w, Inner::Element(_))) => return out.push(Read::Param(i, param)),
                    // The field of a parameter: what is put there wherever the value is made.
                    (None, Some(_)) => return self.read_made(i, into, expr, seen, out),
                    (None, None) => match function.inside {
                        Some(outer) => (i, place) = (outer, function.stands),
                        None => break,
                    },
                }
            }
        }
        match self.constant(at, path) {
            Some((_, v)) => self.read(at, v, into, seen, out),
            None => out.push(Read::Unread(format!("`{shown}` is defined nowhere the test looks"))),
        }
    }

    /// The constant of a path: that of the file, of the module named, or the only one of the name.
    fn constant(&self, at: usize, path: &[String]) -> Option<(&'a str, &'a Expr)> {
        let all = self.constants.get(path.last()?)?;
        let module = path.iter().rev().nth(1);
        let of_module = module.and_then(|m| all.iter().find(|(f, _)| stem(f) == m));
        let of_file = || all.iter().find(|(f, _)| *f == self.functions[at].file);
        of_module.or_else(of_file).or(if all.len() == 1 { all.first() } else { None }).copied()
    }

    /// What is put in the first field of `into` wherever its variant or struct is made: in the file of the function, or in
    /// files that name the module of it.
    fn read_made(&self, at: usize, into: &[Inner], expr: &'a Expr, seen: &mut Seen, out: &mut Vec<Read>) {
        match into.iter().position(Inner::is_made) {
            Some(n) => {
                let Inner::Field { of, field } = &into[n] else { return };
                self.read_field(at, of, field, &into[n + 1..], expr, seen, out);
            }
            None => out.push(Read::Unread(format!("`{}` comes from a parameter", tokens(expr)))),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_field(&self, at: usize, of: &str, field: &str, into: &[Inner], expr: &'a Expr, seen: &mut Seen, out: &mut Vec<Read>) {
        let file = self.functions[at].file;
        let mut any = false;
        for (f, (path, fields)) in &self.made {
            let Some((_, v)) = fields.iter().find(|(n, _)| n == field) else { continue };
            if !path.last().is_some_and(|l| l == of || (l == "Self" && self.functions[*f].of.as_deref() == Some(of))) {
                continue;
            }
            let other = self.functions[*f].file;
            // Several panes have a `Step`: it is made in the file of the pane, in one beside it (`steps.rs`) or in one that
            // names the pane.
            let pane = if stem(file) == "steps" { stem(dir(file)) } else { stem(file) };
            let beside = stem(other) == stem(file) || dir(other) == dir_of(file) || dir(file) == dir_of(other);
            if beside || self.texts[other].contains(&format!("{pane}::")) {
                any = true;
                self.read(*f, v, into, seen, out);
            }
        }
        if !any {
            out.push(Read::Unread(format!("`{}`: nothing found that sets the field `{field}`", tokens(expr))));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_function(&self, at: usize, name: &str, module: Option<&str>, args: usize, expr: &'a Expr, into: &[Inner], seen: &mut Seen, out: &mut Vec<Read>) {
        let call = Call { name: name.to_string(), module: module.map(str::to_string), method: matches!(expr, Expr::MethodCall(_)), args: vec![expr; args] };
        let to: Vec<usize> = self.named.get(name).into_iter().flatten().copied().filter(|&f| self.calls(at, &call, f) && self.functions[f].params.len() == args).collect();
        if to.is_empty() {
            out.push(Read::Unread(format!("`{}` calls a function the test does not know", tokens(expr).chars().take(80).collect::<String>())));
        }
        for f in to {
            let mut returns = Returns(Vec::new());
            returns.visit_expr(self.functions[f].body);
            for e in returns.0.into_iter().chain([self.functions[f].body]) {
                self.read(f, e, into, seen, out);
            }
        }
    }
}

/// The values given by `return` in a body, without its closures.
struct Returns<'a>(Vec<&'a Expr>);

impl<'a> Visit<'a> for Returns<'a> {
    fn visit_expr_return(&mut self, r: &'a syn::ExprReturn) {
        self.0.extend(r.expr.as_deref());
    }
    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}
}

/// What an expression can be read as.
enum Read {
    Name(String),
    /// The parameter of this position of this function.
    Param(usize, usize),
    Unread(String),
}

/// The expression without references and parentheses.
fn strip(e: &Expr) -> &Expr {
    match e {
        Expr::Reference(r) => strip(&r.expr),
        Expr::Paren(p) => strip(&p.expr),
        e => e,
    }
}

/// Whether the text of a type is a reference to `name`.
fn type_is(ty: &str, name: &str) -> bool {
    ty.starts_with('&') && last_name(ty) == name
}

/// The last name in the text of a type (`& super :: Prompt` → `Prompt`), without its parameters.
fn last_name(ty: &str) -> String {
    ty.split('<').next().unwrap_or(ty).split(|c: char| !c.is_alphanumeric() && c != '_').rfind(|w| !w.is_empty()).unwrap_or_default().to_string()
}

/// The variable an expression starts from (`name.as_deref()` → `name`).
fn root(e: &Expr) -> Option<&syn::Ident> {
    match e {
        Expr::Path(p) => p.path.get_ident(),
        Expr::MethodCall(c) => root(&c.receiver),
        Expr::Field(f) => root(&f.base),
        Expr::Reference(r) => root(&r.expr),
        Expr::Try(t) => root(&t.expr),
        Expr::Unary(u) => root(&u.expr),
        _ => None,
    }
}

/// Whether the value of an expression is made where it stands (not taken from a variable or parameter).
fn gives_value(e: &Expr) -> bool {
    matches!(e, Expr::Match(_) | Expr::If(_) | Expr::Block(_) | Expr::Tuple(_) | Expr::Call(_) | Expr::Struct(_))
}

/// The way from a value to the variable `name` in a pattern, `None` when it does not bind it.
fn way(pat: &Pat, name: &str) -> Option<Vec<Inner>> {
    let step = |w: Inner, inner: Option<Vec<Inner>>| inner.map(|i| [vec![w], i].concat());
    match pat {
        Pat::Ident(p) if p.ident == name => Some(Vec::new()),
        Pat::Ident(p) => p.subpat.as_ref().and_then(|(_, p)| way(p, name)),
        Pat::Type(p) => way(&p.pat, name),
        Pat::Reference(p) => way(&p.pat, name),
        Pat::Paren(p) => way(&p.pat, name),
        Pat::Or(p) => p.cases.iter().find_map(|p| way(p, name)),
        Pat::Tuple(p) => p.elems.iter().enumerate().find_map(|(i, p)| step(Inner::Element(i), way(p, name))),
        Pat::TupleStruct(p) => {
            let of = segments(&p.path).pop().unwrap_or_default();
            p.elems.iter().enumerate().find_map(|(i, p)| step(Inner::Field { of: of.clone(), field: i.to_string() }, way(p, name)))
        }
        Pat::Struct(p) => {
            let of = segments(&p.path).pop().unwrap_or_default();
            p.fields.iter().find_map(|f| step(Inner::Field { of: of.clone(), field: tokens(&f.member) }, way(&f.pat, name)))
        }
        _ => None,
    }
}

fn crate_of(file: &str) -> &str {
    file.split_once("/src/").map_or(file, |(c, _)| c)
}

fn stem(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file).trim_end_matches(".rs")
}

fn dir(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The folder of the submodules of a file.
fn dir_of(file: &str) -> &str {
    file.trim_end_matches(".rs")
}

fn place(f: &Function) -> String {
    format!("{}::{}", f.file, f.name)
}

#[cfg(test)]
mod tests;
