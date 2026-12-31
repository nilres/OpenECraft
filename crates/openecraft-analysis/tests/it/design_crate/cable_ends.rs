use openecraft_core::cable_ends::{connections_of, target, Shown};
use openecraft_core::model::cable_ends::{EndBy, EndRule, EndRules};
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist, PinRef};
use openecraft_core::testkit::Kit;
use openecraft_core::{project_templates, project_wizard, sample};
use ConnectionEnd::{Source, Target};

/// A device at the top and one at the bottom, a wire between them on the cable -W1.
fn cable(top: (&str, &str), bottom: (&str, &str)) -> Project {
    let mut k = Kit::new();
    k.cable("-W1", "1 2", "1.5 mm²", 5.0);
    join(&mut k, 60.0, top, bottom);
    k.prj
}

fn join(k: &mut Kit, x: f32, top: (&str, &str), bottom: (&str, &str)) {
    let a = k.sym(top.0, x, 60.0, top.1, "1");
    let b = k.sym(bottom.0, x, 150.0, bottom.1, "1");
    let pins = |id: u64| k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.clone();
    let (p, q) = (pins(a), pins(b));
    let w = k.wire((a, &p[1]), (b, &q[0]));
    k.prj.pages[0].wires.iter_mut().find(|v| v.id == w).unwrap().set_cable("-W1");
}

fn ends(prj: &Project) -> [Vec<String>; 2] {
    let all = connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false));
    let of = connections_of(prj, &all, "-W1");
    assert!(!of.is_empty());
    Shown::new(prj, &all).devices("-W1", &of)
}

fn from_to(from: &str, to: &str) -> [Vec<String>; 2] {
    [vec![from.into()], vec![to.into()]]
}

const COIL: &str = "coil";
const TERM: &str = "term";

#[test]
fn a_terminal_is_the_source_whichever_end_is_drawn_first() {
    assert_eq!(ends(&cable((TERM, "-X1"), (COIL, "-K1"))), from_to("-X1", "-K1"));
    assert_eq!(ends(&cable((COIL, "-K1"), (TERM, "-X1"))), from_to("-X1", "-K1"));
    // Also when its place comes later.
    assert_eq!(ends(&cable((COIL, "+A1-K1"), (TERM, "+B1-X1"))), from_to("+B1-X1", "+A1-K1"));
}

#[test]
fn two_ends_of_a_kind_go_by_place_letters_and_number() {
    let terminals = |a, b| ends(&cable((TERM, a), (TERM, b)));
    assert_eq!(terminals("+B1-X1", "+A1-X9"), from_to("+A1-X9", "+B1-X1"), "the place first");
    assert_eq!(terminals("-X33", "-X4"), from_to("-X4", "-X33"), "numbers by their value");
    assert_eq!(terminals("-X1", "-Y4"), from_to("-Y4", "-X1"), "X is the target of other letters");
    assert_eq!(terminals("-B34", "-A44"), from_to("-A44", "-B34"));
    // A place only one of them has does not order them.
    assert_eq!(terminals("+Z1-X1", "-X2"), from_to("+Z1-X1", "-X2"));
}

#[test]
fn a_changed_table_turns_the_cable_round_and_the_cable_can_exchange_its_ends() {
    let mut prj = cable((TERM, "-X1"), (COIL, "-K1"));
    prj.wire_settings.cable_ends = EndRules(vec![EndRule::new(EndBy::Terminal, "", Target)]);
    assert_eq!(ends(&prj), from_to("-K1", "-X1"));
    prj.wire_settings.cable_ends = EndRules(vec![EndRule::new(EndBy::Letters, "M x", Target)]);
    assert_eq!(ends(&prj), from_to("-K1", "-X1"));
    prj.wire_settings.cable_ends = EndRules(vec![EndRule::new(EndBy::Letters, "K", Source)]);
    assert_eq!(ends(&prj), from_to("-K1", "-X1"));
    prj.cables[0].exchange_ends = true;
    assert_eq!(ends(&prj), from_to("-X1", "-K1"));
}

#[test]
fn without_a_rule_the_source_of_the_first_connection_counts() {
    let mut prj = cable((COIL, "-K1"), (TERM, "-X1"));
    prj.wire_settings.cable_ends = EndRules(Vec::new());
    assert_eq!(ends(&prj), from_to("-K1", "-X1"));
}

#[test]
fn a_project_without_a_table_keeps_the_order_of_the_drawing_and_a_new_one_has_the_rules() {
    // A file of before the rules, and one saved without them.
    let old: Project = serde_json::from_str("{}").unwrap();
    assert!(old.wire_settings.cable_ends.is_empty() && WireSettings::default().is_default());
    assert!(!serde_json::to_string(&WireSettings::default()).unwrap().contains("cable_ends"));
    let mut prj = cable((COIL, "-K1"), (TERM, "-X1"));
    prj.wire_settings = old.wire_settings.clone();
    assert_eq!(ends(&prj), from_to("-K1", "-X1"));

    let wizard = project_wizard::build(&project_wizard::Wizard::default(), &project_wizard::catalog()).unwrap();
    let new = [Project::new_default(), Project::new_with_id(), wizard].into_iter().chain(project_templates::BUILTIN.iter().map(|(n, _)| project_templates::builtin(n).unwrap()));
    for made in new {
        assert_eq!(made.wire_settings.cable_ends, EndRules::standard(), "{}", made.template.name);
        // They are written, so that a file never falls back to the order of the drawing.
        let back: WireSettings = serde_json::from_str(&serde_json::to_string(&made.wire_settings).unwrap()).unwrap();
        assert_eq!(back.cable_ends, EndRules::standard());
    }
}

/// How the reports turned the connections of a cable before there were rules.
fn before_rules(prj: &Project, conns: &[Connection], cable: &str) -> Vec<Connection> {
    let device = |at: PinRef| prj.pages[at.page].symbols[at.sym].tag.clone();
    let mut v: Vec<Connection> = conns.iter().filter(|c| c.cable == cable).cloned().collect();
    if let Some(first) = v.first() {
        let (from, to) = (device(first.a), device(first.b));
        for c in &mut v {
            if device(c.b) == from || device(c.a) == to {
                std::mem::swap(&mut c.a, &mut c.b);
            }
        }
    }
    v
}

#[test]
fn an_update_changes_no_cable_of_a_project_without_a_table() {
    let mut cables = 0;
    for mut prj in std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().filter_map(|e| sample::example(e.key))) {
        prj.wire_settings.cable_ends = EndRules::default();
        let all = connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
        for c in &prj.cables {
            let ends = |v: Vec<Connection>| v.iter().map(|c| (c.a, c.b)).collect::<Vec<_>>();
            assert_eq!(ends(connections_of(&prj, &all, &c.tag)), ends(before_rules(&prj, &all, &c.tag)), "{} {}", prj.info.name, c.tag);
            cables += 1;
        }
    }
    assert!(cables > 20, "{cables}");
}

#[test]
fn every_connection_runs_from_the_source_to_the_target() {
    let mut k = Kit::new();
    k.cable("-W1", "1 2 3", "1.5 mm²", 5.0);
    join(&mut k, 60.0, (TERM, "-X1"), (COIL, "-K1"));
    join(&mut k, 90.0, (COIL, "-K2"), (TERM, "-X1"));
    // Between other devices: by the rules themselves.
    join(&mut k, 120.0, (COIL, "-K3"), (TERM, "-X2"));
    let list = |v: [&str; 3]| v.map(String::from).to_vec();
    assert_eq!(ends(&k.prj), [vec!["-X1".to_string(), "-X2".into()], list(["-K1", "-K2", "-K3"])]);
}

/// The terminal -T1 on the cable -W1 to the plug -XP1, and what `beyond` puts behind the plug.
fn to_a_plug(beyond: impl FnOnce(&mut Kit, u64)) -> Project {
    let mut k = Kit::new();
    k.cable("-W1", "1 2", "1.5 mm²", 5.0);
    let (strip, plug) = (k.sym(TERM, 60.0, 40.0, "-T1", "1"), k.sym("plug_pair", 60.0, 80.0, "-XP1", "1"));
    let w = k.wire_at((strip, 1), (plug, 0));
    k.prj.pages[0].wires.iter_mut().find(|v| v.id == w).unwrap().set_cable("-W1");
    beyond(&mut k, plug);
    k.prj
}

/// The ends of -W1 without and with the devices behind its plugs.
fn both(mut prj: Project) -> [[Vec<String>; 2]; 2] {
    let pins = ends(&prj);
    prj.cables[0].connected_devices = true;
    [pins, ends(&prj)]
}

#[test]
fn a_cable_shows_the_devices_behind_its_plug_when_it_asks_for_them() {
    let one = to_a_plug(|k, plug| {
        let coil = k.sym(COIL, 60.0, 120.0, "-K1", "");
        k.wire_at((plug, 1), (coil, 0));
    });
    assert_eq!(both(one), [from_to("-T1", "-XP1"), from_to("-T1", "-K1")]);
    let through_a_second = to_a_plug(|k, plug| {
        let (next, coil) = (k.sym("plug_pair", 60.0, 100.0, "-XP2", "1"), k.sym(COIL, 60.0, 140.0, "-K1", ""));
        k.wire_at((plug, 1), (next, 0));
        k.wire_at((next, 1), (coil, 0));
    });
    assert_eq!(both(through_a_second), [from_to("-T1", "-XP1"), from_to("-T1", "-K1")]);
}

#[test]
fn a_plug_with_nothing_known_behind_it_stays_the_end() {
    assert_eq!(both(to_a_plug(|_, _| {})), [from_to("-T1", "-XP1"), from_to("-T1", "-XP1")], "nothing connected");
    // Another cable is a cable of its own, not the way to the device at its far end.
    let another = to_a_plug(|k, plug| {
        k.cable("-W2", "1 2", "1.5 mm²", 5.0);
        let coil = k.sym(COIL, 60.0, 120.0, "-K1", "");
        let w = k.wire_at((plug, 1), (coil, 0));
        k.prj.pages[0].wires.iter_mut().find(|v| v.id == w).unwrap().set_cable("-W2");
    });
    assert_eq!(both(another), [from_to("-T1", "-XP1"), from_to("-T1", "-XP1")]);
}

/// Two connections between the strips of the boxes -U1 and -U2, each between other strips, and one inside -U1.
fn boxes() -> Project {
    let mut k = Kit::new();
    for (x, top, bottom) in [(60.0, "+A-U1-X1", "+B-U2-X3"), (90.0, "+A-U1-X2", "+B-U2-X4"), (120.0, "+A-U1-X1", "+A-U1-X2")] {
        let (a, b) = (k.sym(TERM, x, 60.0, top, &x.to_string()), k.sym(TERM, x, 150.0, bottom, &x.to_string()));
        k.wire_at((a, 1), (b, 0));
    }
    k.prj
}

#[test]
fn the_target_of_a_cable_is_the_outermost_device_when_the_project_says_so() {
    let mut prj = Project::default();
    assert_eq!(target(&prj, "=S+A-U1-X1"), "=S+A-U1-X1");
    prj.wire_settings.superior_ends = true;
    for (tag, outer) in [("=S+A-U1-X1", "=S+A-U1"), ("-U1-A2-X1", "-U1"), ("+A-X1", "+A-X1"), ("-X1", "-X1"), ("", "")] {
        assert_eq!(target(&prj, tag), outer, "{tag}");
    }
}

#[test]
fn cables_are_generated_from_box_to_box() {
    use openecraft_core::cablegen::{generate, Options, Scope};
    let made = |superior: bool, scope: Scope| {
        let mut prj = boxes();
        prj.wire_settings.superior_ends = superior;
        let all = connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
        let out = generate(&mut prj, &all, &Options { scope, ..Default::default() });
        out.cables.iter().map(|c| (c.from.clone(), c.to.clone(), c.cores.len())).collect::<Vec<_>>()
    };
    let list = |v: &[(&str, &str, usize)]| v.iter().map(|c| (c.0.to_string(), c.1.to_string(), c.2)).collect::<Vec<_>>();
    assert_eq!(made(false, Scope::Project), list(&[("+A-U1-X1", "+B-U2-X3", 1), ("+A-U1-X2", "+B-U2-X4", 1)]));
    let one = list(&[("+A-U1", "+B-U2", 2)]);
    assert_eq!(made(true, Scope::Project), one);
    // A run from the strip or from its box; the wire inside the box gets no cable.
    for tag in ["+B-U2-X3", "+B-U2"] {
        let from = made(true, Scope::Devices([tag.to_string()].into()));
        assert!(from.len() == 1 && from[0].0 == "+A-U1" && from[0].1 == "+B-U2", "{tag}: {from:?}");
    }
    assert!(made(true, Scope::Devices(["+A-U1".to_string()].into())).iter().all(|c| c.0 != c.1));
}
