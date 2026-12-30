//! The structure of GRAFCET charts (IEC 60848): steps, transitions and actions with what joins them.
//!
//! The project has no GRAFCET. The chart is drawn, its structure stays with the project as data.

use openecraft_import::union::Union;
use crate::file::{center, corner, far, Circuit, Key, Object, Point};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub(crate) struct Pin<'a> {
    pub key: Key<'a>,
    pub name: &'a str,
    /// Sheet and place in hundredths of a millimetre.
    pub at: (usize, i64, i64),
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Node<'a> {
    Pin(usize, Key<'a>),
    /// All points of a branch or of an action are one.
    Whole(usize),
}

#[derive(Default)]
pub(crate) struct Chart {
    pub data: Value,
    pub steps: usize,
    pub transitions: usize,
    pub actions: usize,
    /// What the file leaves open, with its number.
    pub open: BTreeMap<&'static str, usize>,
}

/// A condition as IEC 60848 writes it.
fn condition(text: &str) -> String {
    let mut out = String::new();
    for word in text.replace(".signal", "").replace(['[', ']'], "").replace('*', " · ").replace('+', " + ").replace('(', "( ").split_whitespace() {
        match word {
            "RE" => out.push('⬆'),
            "FE" => out.push('⬇'),
            _ => {
                out.push_str(word);
                if word != "(" {
                    out.push(' ');
                }
            }
        }
    }
    out.trim_end().into()
}

/// `objects`: those of GRAFCET with their connection points.
pub(crate) fn chart<'a>(circuit: &Circuit<'a>, objects: &[(Object<'a>, Vec<Pin<'a>>)]) -> Option<Chart> {
    let kind = |i: usize| objects[i].0.reference().strip_prefix("Grafcet.").unwrap_or("");
    let of = |k: &'static str| (0..objects.len()).filter(move |&i| kind(i) == k);
    of("Step").next()?;
    let mut nets: Union<Node> = Union::default();
    let node = |i: usize, key: Key<'a>| if matches!(kind(i), "MultiPin" | "SyncRule" | "Action") { Node::Whole(i) } else { Node::Pin(i, key) };
    let mut places = BTreeMap::new();
    for (i, (_, pins)) in objects.iter().enumerate() {
        for p in pins {
            // Points on each other are joined without a line.
            let first = places.entry(p.at).or_insert_with(|| node(i, p.key)).clone();
            nets.join(node(i, p.key), first);
        }
    }
    for c in circuit.named("connect") {
        let end = |name: &str| {
            let (id, pin) = c.e.attr(name)?.split_once('.')?;
            let i = objects.iter().position(|o| o.0.id() == id)?;
            Some(node(i, objects[i].0.key(pin)))
        };
        if let (Some(a), Some(b)) = (end("con1"), end("con2")) {
            nets.join(a, b);
        }
    }
    let mut roots: Vec<Vec<(&str, usize)>> = Vec::new();
    for (i, (_, pins)) in objects.iter().enumerate() {
        roots.push(pins.iter().map(|p| (p.name, nets.root(node(i, p.key)))).collect());
    }
    let at = |i: usize, pin: &str| roots[i].iter().find(|r| r.0 == pin).map(|r| r.1);
    let joined = |k: &'static str, pin: &'static str, net: usize| of(k).filter(|&i| roots[i].contains(&(pin, net))).collect::<Vec<_>>();
    let mut out = Chart::default();
    let mut open = |what: &'static str| *out.open.entry(what).or_default() += 1;

    // Steps lie in the smallest frame around them that has a name.
    let mut frames: Vec<(f64, &str, Point, Point)> = of("SubGrafcet").map(|i| {
        let o = objects[i].0;
        let (a, b) = (corner(o.e), far(o.e));
        ((b.0 - a.0) * (b.1 - a.1), o.value("name"), a, b)
    }).filter(|f| !f.1.is_empty()).collect();
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut names: BTreeMap<usize, String> = BTreeMap::new();
    let mut steps = Vec::new();
    for i in of("Step") {
        let o = objects[i].0;
        let flags: Vec<&str> = o.value("flags").split_whitespace().collect();
        let has = |f: &str| flags.contains(&f);
        let number = o.value("name");
        if number.is_empty() {
            open("steps without a number");
        }
        let prefix = if has("macro") { "M" } else if has("enclosing") { "" } else if has("mentry") { "E" } else if has("mexit") { "S" } else { "" };
        let mut step = Map::new();
        step.insert("n".into(), format!("{prefix}{number}").into());
        if has("macro") {
            step.insert("kind".into(), "macro".into());
        } else if has("enclosing") {
            step.insert("kind".into(), "enclosing".into());
            step.insert("encloses".into(), o.value("enclosedSubs").split_whitespace().map(|s| format!("G{s}")).collect());
        }
        if has("initial") {
            step.insert("initial".into(), true.into());
        } else if has("alink") {
            step.insert("activation".into(), true.into());
        }
        let c = center(o.e);
        if let Some(f) = frames.iter().find(|f| f.2 .0 <= c.0 && c.0 <= f.3 .0 && f.2 .1 <= c.1 && c.1 <= f.3 .1) {
            step.insert("grafcet".into(), format!("G{}", f.1).into());
        }
        if flags.iter().any(|f| !["initial", "alink", "enclosing", "macro", "mentry", "mexit"].contains(f)) {
            open("step flags not known");
        }
        names.insert(i, format!("{prefix}{number}"));
        steps.push(Value::Object(step));
    }
    let mut transitions = Vec::new();
    for i in of("Transition") {
        let o = objects[i].0;
        let mut ends = [Vec::new(), Vec::new()];
        for (end, (own, of_step)) in ends.iter_mut().zip([("GC_T_in", "GC_S_out"), ("GC_T_out", "GC_S_in")]) {
            let Some(net) = at(i, own) else { continue };
            *end = joined("Step", of_step, net).iter().map(|s| names[s].clone()).collect();
            if end.len() > 1 {
                if joined("Transition", own, net).len() > 1 {
                    open("branches with several steps and several transitions");
                } else if !of("SyncRule").any(|s| nets.root(Node::Whole(s)) == net) {
                    open("several steps at a transition without a double line");
                }
            }
        }
        let [from, mut to] = ends;
        let mut t = Map::new();
        let jumps = to.is_empty() && !o.value("target-info").is_empty();
        if jumps {
            to = o.value("target-info").split([',', ';', ' ']).filter(|s| !s.is_empty()).map(str::to_string).collect();
            t.insert("jump".into(), true.into());
            to.iter().filter(|n| !names.values().any(|s| s == *n)).for_each(|_| open("jumps to a step that does not exist"));
        }
        if from.is_empty() {
            open("transitions without a step before");
        }
        if to.is_empty() {
            open("transitions without a step after");
        }
        let receptivity = Some(condition(o.value("condition"))).filter(|c| !c.is_empty()).unwrap_or("1".into());
        t.extend([("from".to_string(), json!(from)), ("to".into(), json!(to)), ("receptivity".into(), receptivity.into()), ("id".into(), o.id().into())]);
        if !o.value("cond-descr").is_empty() {
            t.insert("comment".into(), o.value("cond-descr").into());
        }
        transitions.push(Value::Object(t));
    }
    let mut actions = Vec::new();
    for i in of("Action") {
        let o = objects[i].0;
        let net = nets.root(Node::Whole(i));
        let mut a = Map::from_iter([("id".to_string(), Value::from(o.id()))]);
        let of_steps: Vec<&String> = joined("Step", "GC_S_A", net).iter().map(|s| &names[s]).collect();
        let of_transitions = joined("Transition", "GC_T_A", net);
        match (of_steps.as_slice(), of_transitions.as_slice()) {
            ([step], _) => drop(a.insert("step".into(), json!(step))),
            ([_, _, ..], _) => {
                open("actions at several steps");
                a.insert("steps".into(), json!(of_steps));
            }
            ([], [t]) => drop(a.insert("transition".into(), objects[*t].0.id().into())),
            _ => open("actions without a step"),
        }
        let (var, when) = (o.value("var"), condition(o.value("condition")));
        let assigned = || format!("{var} := {}", Some(o.value("allocation")).filter(|v| !v.is_empty()).unwrap_or("1"));
        let (kind, text) = match o.value("actionType") {
            "" | "0" => ("continuous", var.to_string()),
            "1" => ("conditional", var.to_string()),
            "2" | "4" => ("on_activation", assigned()),
            "3" => ("on_deactivation", assigned()),
            "5" => ("on_event", assigned()),
            "6" => ("forcing", format!("G{}{{{}}}", o.value("sub-grafcet"), o.value("steps"))),
            _ => {
                open("actions of a kind not known");
                continue;
            }
        };
        a.extend([("kind".to_string(), Value::from(kind)), ("text".into(), text.into())]);
        match o.value("actionType") {
            "1" if !when.is_empty() => drop(a.insert("condition".into(), when.into())),
            "5" if when.starts_with(['⬆', '⬇']) => drop(a.insert("condition".into(), when.into())),
            "5" if !when.is_empty() => drop(a.insert("condition".into(), format!("⬆({when})").into())),
            "4" => {
                open("actions when a transition clears, kept as on activation");
                a.insert("approximated".into(), true.into());
            }
            _ => {}
        }
        if !o.value("alloc-descr").is_empty() {
            a.insert("comment".into(), o.value("alloc-descr").into());
        }
        actions.push(Value::Object(a));
    }
    (out.steps, out.transitions, out.actions) = (steps.len(), transitions.len(), actions.len());
    let ids: BTreeMap<&str, &String> = names.iter().map(|(&i, n)| (objects[i].0.id(), n)).collect();
    out.data = json!({ "source": { "format": "FluidSIM", "step_ids": ids }, "steps": steps, "transitions": transitions, "actions": actions });
    Some(out)
}
