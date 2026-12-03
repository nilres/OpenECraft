use super::*;
use crate::model::VAnchor;
use crate::parts::FnKind;
use crate::simulation::Circuit;
use crate::symbols::Anchor;
use crate::testkit::Kit;

struct Lamp {
    k: Kit,
    s1: u64,
    s2: u64,
    p1: u64,
    /// The wires from +24V to -S1, between the buttons, to the lamp and back to 0V.
    wires: [u64; 4],
}

/// +24V, the push buttons -S1 and -S2 in series and a lamp -P1 to 0V.
fn lamp_circuit() -> Lamp {
    let mut k = Kit::new();
    let plus = k.sym("pot_24", 20.0, 20.0, "", "");
    let minus = k.sym("pot_0v", 20.0, 140.0, "", "");
    let s1 = k.sym("pb_no", 60.0, 40.0, "-S1", "");
    let s2 = k.sym("pb_no", 60.0, 70.0, "-S2", "");
    let p1 = k.sym("lamp", 60.0, 100.0, "-P1", "");
    let wires = [k.wire((plus, ""), (s1, "13")), k.wire((s1, "14"), (s2, "13")), k.wire((s2, "14"), (p1, "X1")), k.wire((p1, "X2"), (minus, ""))];
    k.part("-P1", FnKind::Signal, "X1 X2", |p| {
        p.voltage = "24 V DC".into();
        p.power = "2.4 W".into();
    });
    Lamp { k, s1, s2, p1, wires }
}

fn live_of(l: &Lamp, pressed: &[&str]) -> Live {
    let nl = Netlist::build(&l.k.prj, true);
    let mut run = Run::new(Circuit::build(&l.k.prj, &nl));
    for tag in pressed {
        let device = run.circuit().find_device(tag).unwrap();
        run.operate(device, true);
    }
    page(&run, &l.k.prj, &nl, 0)
}

#[test]
fn wires_show_whether_they_are_live_the_return_path_or_dead() {
    let l = lamp_circuit();
    let live = live_of(&l, &[]);
    let inks: Vec<Ink> = l.wires.iter().map(|w| live.wires[w]).collect();
    assert_eq!(inks, [Ink::Color(LIVE), Ink::Color(DEAD), Ink::Color(RETURN), Ink::Color(RETURN)]);
    assert!(live.symbols.is_empty() && live.paths.is_empty());
}

#[test]
fn pressed_buttons_conduct_and_the_lamp_works() {
    let l = lamp_circuit();
    let live = live_of(&l, &["-S1"]);
    assert_eq!(live.wires[&l.wires[1]], Ink::Color(LIVE));
    assert_eq!(live.wires[&l.wires[2]], Ink::Color(RETURN));
    assert_eq!(live.symbols.get(&l.s1), Some(&Ink::Color(ACTUATED)));
    assert_eq!(live.symbols.get(&l.p1), None);
    assert_eq!(live.paths.len(), 1);
    let live = live_of(&l, &["-S1", "-S2"]);
    assert_eq!(live.wires[&l.wires[2]], Ink::Color(LIVE));
    assert_eq!(live.wires[&l.wires[3]], Ink::Color(RETURN));
    assert_eq!(live.symbols.get(&l.s2), Some(&Ink::Color(ACTUATED)));
    assert_eq!(live.symbols.get(&l.p1), Some(&Ink::Color(WORKING)));
    // The paths run from connection point to connection point of the buttons.
    assert_eq!(live.paths.len(), 2);
    let (a, b, ink) = live.paths[0];
    assert_eq!(ink, Ink::Color(LIVE));
    assert!((a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 5.0, "{a:?} {b:?}");
}

#[test]
fn a_page_without_simulated_symbols_or_an_unknown_page_shows_nothing() {
    let l = lamp_circuit();
    let nl = Netlist::build(&l.k.prj, true);
    let run = Run::new(Circuit::build(&l.k.prj, &nl));
    assert_eq!(page(&run, &l.k.prj, &nl, 7), Live::default());
}

struct Lines(Vec<(P, P, f32, Ink)>);

impl Draw for Lines {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, _dashed: bool) {
        self.0.push((a, b, width, ink));
    }
    fn poly(&mut self, _pts: &[P], _closed: bool, _width: f32, _ink: Ink, _fill: bool) {}
    fn circle(&mut self, _c: P, _r: f32, _width: f32, _ink: Ink, _fill: bool) {}
    fn text(&mut self, _pos: P, _text: &str, _size: f32, _h: Anchor, _v: VAnchor, _ink: Ink) {}
}

#[test]
fn the_conducting_paths_are_drawn_wider_than_the_wires() {
    let l = lamp_circuit();
    let live = live_of(&l, &["-S1", "-S2"]);
    let mut d = Lines(Vec::new());
    draw(&mut d, &live);
    assert_eq!(d.0.len(), 2);
    assert!(d.0.iter().all(|l| l.2 > WIRE_W && l.3 == Ink::Color(LIVE)));
}
