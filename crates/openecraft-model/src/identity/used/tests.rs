use super::*;
use crate::model::options::SwitchedOff;
use crate::model::prop_value::PropValue;
use crate::model::process::PctLoop;
use crate::model::{DeviceData, PageKind};

/// A small generator with a fixed seed, so that a failure comes back.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Few enough that they meet: on pages, in structures of their own, in the device list (-K1) and in a loop (-K2, -K3).
const TAGS: [&str; 9] = ["-K1", "-K2", "-K3", "-K4", "=A1+C1-K1", "=A1.B2+C2-K5", "=A1-K2", "+C2-X1", ""];
const FUNCTIONS: [&str; 4] = ["", "A1", "A1.B2", "D7.E8"];

fn project() -> Project {
    let mut prj = Project { pages: (1..=5).map(|i| Page::new(i, &i.to_string(), "", PageKind::Schematic)).collect::<Vec<_>>().into(), ..Project::default() };
    prj.next_id = 1000;
    prj.devices.insert("-K1".into(), DeviceData::default());
    prj.pct_loops.push(PctLoop { name: "1".into(), devices: vec!["-K2".into(), "-K3".into()], ..PctLoop::default() });
    prj.sync_device_ids();
    prj
}

fn symbol(prj: &mut Project, rng: &mut Rng) -> SymbolInst {
    let mut s = SymbolInst { id: prj.new_id(), sym: "coil".into(), ..SymbolInst::default() };
    s.set_tag(TAGS[rng.below(TAGS.len())]);
    s
}

/// One random edit of what a page holds.
fn edit(prj: &mut Project, rng: &mut Rng) {
    let at = rng.below(prj.pages.len());
    let of = |n: usize, rng: &mut Rng| (n > 0).then(|| rng.below(n));
    match rng.below(9) {
        0..=2 => {
            let s = symbol(prj, rng);
            prj.pages[at].symbols.push(s);
        }
        3 | 4 => {
            if let Some(i) = of(prj.pages[at].symbols.len(), rng) {
                prj.pages[at].symbols.remove(i);
            }
        }
        5 => {
            if let Some(i) = of(prj.pages[at].symbols.len(), rng) {
                prj.pages[at].symbols[i].set_tag(TAGS[rng.below(TAGS.len())]);
            }
        }
        6 => prj.pages[at].function = FUNCTIONS[rng.below(FUNCTIONS.len())].into(),
        7 => {
            // To another page, with its id.
            if let Some(i) = of(prj.pages[at].symbols.len(), rng) {
                let s = prj.pages[at].symbols.remove(i);
                let to = rng.below(prj.pages.len());
                prj.pages[to].symbols.push(s);
            }
        }
        _ => {
            if prj.pages[at].switched_off.pop().is_none() {
                let s = symbol(prj, rng);
                prj.pages[at].switched_off.push(SwitchedOff { index: 0, item: Item::Symbol(Box::new(s)) });
            }
        }
    }
}

#[test]
fn the_sync_of_an_edit_gives_what_the_sync_of_the_project_gives() {
    let (mut rng, mut part) = (Rng(0x9e37_79b9_7f4a_7c15), project());
    let pages = part.pages.clone();
    let mut used = IdUse::of(&mut part, &pages);
    let prop = crate::schema::builtin_by_name(crate::structure::FURTHER_DESIGNATIONS).expect("built in").id;
    for step in 0..3000 {
        // A value of a symbol already there (its op is none of a page, so an edit has it before): it goes with the symbol.
        if let Some(id) = part.pages[rng.below(5)].symbols.first().map(|s| s.id) {
            part.property_rows.set(id, prop, 0, Some(PropValue::Text("a value".into())));
        }
        for _ in 0..=rng.below(3) {
            edit(&mut part, &mut rng);
        }
        let mut whole = part.clone();
        whole.sync_device_ids();
        assert!(part.sync_ids_of(&mut used));
        assert!(part.names == whole.names, "names after step {step}: {:?} {:?}", part.names, whole.names);
        assert_eq!(part.structures.segments, whole.structures.segments, "structures after step {step}");
        assert!(part.property_rows == whole.property_rows, "values after step {step}");
        assert_eq!(part.bound_ids(), whole.bound_ids(), "holders after step {step}");
        assert_eq!(part.clone().new_id(), whole.clone().new_id(), "the counter of ids after step {step}");
        assert!(part == whole && part.device_ids_current() && part.device_tables_agree(), "step {step}");
    }
}

#[test]
fn a_project_put_back_after_a_refused_edit_is_counted_right() {
    let (mut rng, mut prj) = (Rng(77), project());
    let pages = prj.pages.clone();
    let mut used = IdUse::of(&mut prj, &pages);
    for _ in 0..500 {
        let before = prj.clone();
        edit(&mut prj, &mut rng);
        assert!(prj.sync_ids_of(&mut used));
        if rng.below(2) == 0 {
            // Undone or refused: the pages, names and levels as they were.
            prj = before;
        }
    }
    edit(&mut prj, &mut rng);
    let mut whole = prj.clone();
    whole.sync_device_ids();
    assert!(prj.sync_ids_of(&mut used) && prj == whole && prj.bound_ids() == whole.bound_ids());
}

#[test]
fn another_list_of_pages_is_left_to_the_sync_of_the_project() {
    let mut prj = project();
    let pages = prj.pages.clone();
    let mut used = IdUse::of(&mut prj, &pages);
    prj.pages.push(Page::new(9, "9", "", PageKind::Schematic));
    assert!(!prj.sync_ids_of(&mut used));
    prj.pages.pop();
    assert!(prj.sync_ids_of(&mut used));
}

#[test]
fn only_what_a_placement_shows_concerns_it() {
    let mut prj = project();
    for (page, id, tag, function) in [(0, 100, "-Q1", 0), (1, 200, "-Q1", 100), (2, 300, "-Q2", 0)] {
        let mut s = SymbolInst { id, sym: "coil".into(), function, ..SymbolInst::default() };
        s.set_tag(tag);
        prj.pages[page].symbols.push(s);
    }
    prj.sync_device_ids();
    let pages = prj.pages.clone();
    let used = IdUse::of(&mut prj, &pages);
    let concerned = |f: &dyn Fn(&mut Project)| {
        let mut edited = prj.clone();
        f(&mut edited);
        used.placements_concerned(&edited)
    };
    assert!(!concerned(&|_| {}));
    assert!(!concerned(&|p| p.pages[2].symbols[0].set_tag("-Q3")));
    assert!(!concerned(&|p| p.pages[2].symbols.clear()));
    assert!(concerned(&|p| p.pages[0].symbols[0].set_tag("-Q3")), "the function");
    assert!(concerned(&|p| p.pages[0].symbols.clear()), "the function deleted");
    assert!(concerned(&|p| p.pages[1].symbols[0].set_tag("-Q3")), "the placement");
    assert!(concerned(&|p| p.pages[2].symbols[0].auxiliary = true), "a new auxiliary function");
}
