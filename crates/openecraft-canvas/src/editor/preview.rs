//! A few items moved on a page with very many (#2158): the page is not written before the drop. Until then a
//! small page holds what moves with what lies around its start and around where it is now, is routed as the page
//! will be, and what it draws differently is drawn over the kept scene.

use super::*;
use crate::scene2d::change::{ByOwner, Change};
use openecraft_core::model::{lookup, Page};
use openecraft_core::wirenum::{self, NumbersDrawn};
use std::collections::BTreeMap;

/// From this many symbols, wires and texts on, a page is not written while items of it move.
pub(super) const MANY: usize = 5_000;
/// More items are moved on the page itself.
pub(super) const FEW: usize = 500;
/// How far around what moves the small page reaches, mm.
const AROUND: f32 = 20.0;
/// How far what moves goes on before the small page is made again, mm.
const ROOM: f32 = 25.0;

/// The wire numbers of a page, and the colours of its wires where they are drawn in them.
type Looks = (Arc<NumbersDrawn>, Option<Arc<HashMap<u64, String>>>);

pub(super) struct Preview {
    /// The part of the move that is on the page.
    pub written: P,
    /// The project with the small page in place of the page. All symbols keep their places in its list, which the
    /// netlists count by; those not near are empty, so that nothing draws or finds them.
    small: Arc<Project>,
    /// The small page before its first step.
    start: Arc<Page>,
    /// The symbols of the small page that are not empty, by place.
    whole: Vec<usize>,
    moving: routing::Moving,
    keep: bool,
    /// The bounds of what moves, of the wires that stretch with it, and the ends of these that move.
    moved: Vec<R>,
    stretched: BTreeMap<u64, R>,
    moved_ends: Vec<P>,
    /// The move the small page was made for and the one it shows, both beyond `written`.
    made_for: P,
    moved_by: P,
    /// The wire numbers and colours of the whole page.
    looks: Option<Looks>,
    /// What the small page drew before the move, and what is drawn now.
    before: Option<(Opts, ByOwner)>,
    shown: Option<(Opts, P, Arc<Shown>)>,
}

/// What a preview shows.
#[derive(Default)]
pub(super) struct Shown {
    pub change: Arc<Change>,
    pub core_labels: Vec<render::CoreLabel>,
}

impl Preview {
    /// The preview of the move of `items`, of which `written` is on the page already.
    pub fn new(prj: &Project, idx: &Index, page_i: usize, items: &BTreeSet<u64>, keep: bool, written: P) -> Preview {
        let page = &prj.pages[page_i];
        let symbols = prj.symbol_table();
        let wire = |w: &Wire| w.drawn_points().into_iter().fold(R::from_points(w.a, w.b), |mut r, q| {
            r.extend(q);
            r
        });
        let mut moved: Vec<R> = page.symbols.iter().filter(|s| items.contains(&s.id)).filter_map(|s| Some(s.bounds(&*symbols.get(&s.sym)?))).collect();
        moved.extend(page.wires.iter().filter(|w| items.contains(&w.id)).map(wire));
        moved.extend(page.junctions.iter().filter(|j| items.contains(&j.id)).map(|j| R::from_points(j.pos, j.pos)));
        moved.extend(page.conn_defs.iter().filter(|c| items.contains(&c.id)).map(|c| R::from_points(c.pos, c.pos)));
        moved.extend(page.cable_defs.iter().filter(|c| items.contains(&c.id)).map(|c| R::from_points(c.a, c.b)));
        moved.extend(page.structure_boxes.iter().filter(|b| items.contains(&b.id)).map(StructureBox::rect));
        moved.extend(page.regions.iter().filter(|r| items.contains(&r.id)).map(region::Region::bounds));
        let attached: HashSet<(u64, bool)> = if keep { ops::attached_wire_ends(&symbols, page, items).into_iter().collect() } else { HashSet::new() };
        let (mut stretched, mut ends) = (BTreeMap::new(), Vec::new());
        for w in &page.wires {
            for (is_a, end) in [(true, w.a), (false, w.b)] {
                if attached.contains(&(w.id, is_a)) {
                    stretched.insert(w.id, wire(w));
                    ends.push(end);
                }
            }
        }
        let mut small = Project::clone(prj);
        let pg = &mut small.pages[page_i];
        pg.symbols.iter_mut().for_each(|s| *s = empty(s.id));
        (pg.wires, pg.junctions, pg.conn_defs, pg.cable_defs) = Default::default();
        pg.graphics_mut().ref_drawings_mut().clear();
        pg.macro_boxes.clear();
        let moving = routing::Moving::new(&small, page_i, &BTreeSet::new());
        let start = Arc::clone(&small.pages.as_arcs()[page_i]);
        let none = P::default();
        let mut out = Preview { written, small: Arc::new(small), start, whole: Vec::new(), moving, keep, moved, stretched, moved_ends: ends, made_for: none, moved_by: none, looks: None, before: None, shown: None };
        out.make(prj, idx, page_i, items);
        out
    }

    /// The project with the small page.
    pub fn small(&self) -> Arc<Project> {
        Arc::clone(&self.small)
    }

    /// What it showed last.
    pub fn last(&self) -> Option<Arc<Shown>> {
        self.shown.as_ref().map(|s| Arc::clone(&s.2))
    }

    /// Puts what lies around the start and around `made_for` on the small page, nothing moved.
    fn make(&mut self, prj: &Project, idx: &Index, page_i: usize, items: &BTreeSet<u64>) {
        let page = &prj.pages[page_i];
        let on = lookup::of(prj, page_i);
        let d = self.made_for;
        let there = |r: R| R { min: r.min + d, max: r.max + d }.expand(AROUND + ROOM);
        let mut areas: Vec<R> = self.moved.iter().chain(self.stretched.values()).map(|r| r.expand(AROUND)).collect();
        areas.extend(self.moved.iter().map(|r| there(*r)));
        areas.extend(self.moved_ends.iter().map(|q| there(R::from_points(*q, *q))));
        let symbols: HashSet<u64> = areas.iter().flat_map(|r| on.symbols_in(r)).map(|(s, _)| s.id).collect();
        // Where the conductors of the interruption points among them land: their texts name it.
        let landed: HashSet<usize> = idx.interruptions.values().flatten().filter(|l| l.page == page_i && symbols.contains(&l.sym_id)).filter_map(|l| openecraft_core::references::landing(prj, idx, l)).map(|pin| pin.sym).collect();
        let wires: HashSet<u64> = areas.iter().flat_map(|r| on.wires_near(r)).map(|w| w.id).collect();
        let near = |id: u64, q: P| items.contains(&id) || areas.iter().any(|r| r.contains(q));
        // The other functions of a device are in its contact image and its tag.
        let tags: HashSet<&str> = page.symbols.iter().filter(|s| symbols.contains(&s.id) && !s.tag.is_empty()).map(|s| s.tag.as_str()).collect();
        let small = Arc::make_mut(&mut self.small);
        small.next_id = prj.next_id;
        let pg = &mut small.pages[page_i];
        for i in self.whole.drain(..) {
            pg.symbols[i] = empty(pg.symbols[i].id);
        }
        for (i, s) in page.symbols.iter().enumerate().filter(|(i, s)| symbols.contains(&s.id) || landed.contains(i) || items.contains(&s.id) || tags.contains(s.tag.as_str())) {
            pg.symbols[i].clone_from(s);
            self.whole.push(i);
        }
        pg.wires = page.wires.iter().filter(|w| wires.contains(&w.id) || items.contains(&w.id)).cloned().collect();
        pg.junctions = page.junctions.iter().filter(|j| near(j.id, j.pos)).cloned().collect();
        pg.conn_defs = page.conn_defs.iter().filter(|c| near(c.id, c.pos)).cloned().collect();
        pg.cable_defs = page.cable_defs.iter().filter(|c| items.contains(&c.id) || areas.iter().any(|r| r.overlaps(&R::from_points(c.a, c.b)))).cloned().collect();
        pg.texts = page.texts.iter().filter(|t| items.contains(&t.id)).cloned().collect();
        pg.structure_boxes.clone_from(&page.structure_boxes);
        pg.regions.clone_from(&page.regions);
        let g = page.graphics();
        *pg.graphics_mut().shapes_mut() = g.shapes().iter().filter(|s| items.contains(&s.id)).cloned().collect();
        *pg.graphics_mut().dimensions_mut() = g.dimensions().iter().filter(|d| items.contains(&d.id)).cloned().collect();
        *pg.graphics_mut().images_mut() = g.images().iter().filter(|i| items.contains(&i.id)).cloned().collect();
        self.start = Arc::clone(&self.small.pages.as_arcs()[page_i]);
        self.moving = routing::Moving::keeping(&self.small, page_i, items, self.keep);
        self.moved_by = P::default();
        (self.before, self.shown) = (None, None);
    }

    /// Shows the items moved by `total` from where the drag began.
    pub fn step(&mut self, prj: &Project, idx: &Index, page_i: usize, items: &BTreeSet<u64>, total: P) {
        let to = total - self.written;
        let on = to - self.made_for;
        if on.x.abs() > ROOM || on.y.abs() > ROOM {
            self.made_for = to;
            self.make(prj, idx, page_i, items);
        }
        self.moving.step(Arc::make_mut(&mut self.small), page_i, items, to - self.moved_by);
        self.moved_by = to;
    }

    /// What it changes of the page drawn with `opts`.
    pub fn shown(&mut self, prj: &Project, idx: &Index, an: &Analysis, page_i: usize, opts: &Opts, cores: &openecraft_core::netlist::WireCores<'_>) -> Arc<Shown> {
        if let Some((_, _, shown)) = self.shown.as_ref().filter(|(o, at, _)| o == opts && *at == self.moved_by) {
            return Arc::clone(shown);
        }
        let (numbers, wire_colors) = self.looks.get_or_insert_with(|| {
            let colored = prj.wire_colors && !opts.plain_wires && prj.pages[page_i].kind == PageKind::Schematic;
            let colors = colored.then(|| Arc::new(openecraft_core::potentials::wire_colors(prj, &an.netlist, &an.open, Some(page_i))));
            (Arc::new(wirenum::numbers_drawn(prj, &an.open, page_i)), colors)
        }).clone();
        let small_opts = Opts { hide_frame: true, numbers: Some(numbers), wire_colors, ..opts.clone() };
        let record = |prj: &Project| {
            let labels = render::core_labels_with_index(prj, idx, cores, page_i);
            let mut b = SceneBuilder::default();
            render::draw_page_with_core_labels(&mut b, prj, idx, an, page_i, &small_opts, (&labels, cores));
            (b.by_owner(), labels)
        };
        if self.before.as_ref().is_none_or(|(o, _)| o != opts) {
            let mut start = Project::clone(&self.small);
            start.pages.as_arcs_mut()[page_i] = Arc::clone(&self.start);
            self.before = Some((opts.clone(), record(&start).0));
        }
        let (now, core_labels) = record(&self.small);
        let change = Arc::new(Change::between(&self.before.as_ref().expect("recorded").1, &now));
        let shown = Arc::new(Shown { change, core_labels });
        self.shown = Some((opts.clone(), self.moved_by, Arc::clone(&shown)));
        shown
    }
}

/// A symbol that only keeps its place in the list.
fn empty(id: u64) -> SymbolInst {
    SymbolInst { id, ..Default::default() }
}

impl Preview {
    /// The page auto-connect finds its hints on: the small page with what lies in the rows and columns of the
    /// moved items, as far as it reaches.
    pub fn facing(&self, prj: &Project, page_i: usize, moved: &BTreeSet<u64>) -> Page {
        let small = &self.small.pages[page_i];
        let mut out = Page::default();
        out.symbols = self.whole.iter().map(|i| small.symbols[*i].clone()).collect();
        (out.wires, out.junctions) = (small.wires.clone(), small.junctions.clone());
        let mut known: HashSet<u64> = out.symbols.iter().map(|s| s.id).chain(out.wires.iter().map(|w| w.id)).chain(out.junctions.iter().map(|j| j.id)).collect();
        let symbols = prj.symbol_table();
        let of_symbols = out.symbols.iter().filter(|s| moved.contains(&s.id)).filter_map(|s| Some(s.bounds(&*symbols.get(&s.sym)?)));
        let bounds: Vec<R> = of_symbols.chain(out.junctions.iter().filter(|j| moved.contains(&j.id)).map(|j| R::from_points(j.pos, j.pos))).collect();
        let (page, on, reach) = (&prj.pages[page_i], lookup::of(prj, page_i), routing::AUTOCONNECT_REACH);
        for r in bounds {
            for strip in [p(reach, 0.0), p(0.0, reach)].map(|d| R { min: r.min - d, max: r.max + d }) {
                out.symbols.extend(on.symbols_in(&strip).filter(|(s, _)| known.insert(s.id)).map(|(s, _)| s.clone()));
                out.wires.extend(on.wires_near(&strip).filter(|w| known.insert(w.id)).cloned());
                out.junctions.extend(page.junctions.iter().filter(|j| strip.expand(0.05).contains(j.pos) && known.insert(j.id)).cloned());
            }
        }
        out
    }
}
