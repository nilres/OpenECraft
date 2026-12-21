//! The 3D view of a large panel layout (roadmap 1.18): all enclosures of
//! `sample::layout_bench_project` in the 3D view of `PanelUi`, in a headless `egui::Context`
//! of 1920 × 1080 points, drawn by the graphics card as in the editor (the scene is uploaded
//! when it changes, a frame only passes the camera).
//!
//!     cargo bench -p openecraft-canvas --bench view3d              # 500 pages
//!     cargo bench -p openecraft-canvas --bench view3d -- 1000      # the pages of the project
//!
//! Measured: the build of the scene (the first frame), the processor time of a frame while the
//! camera orbits (UI pass and tessellation; the time of the graphics card itself is not
//! measured, as in `frame.rs`), a frame that selects an item by a click (the scene is built
//! again with the selection) and picking the item under the pointer at 1,000 places of the view.

use egui::epaint::Primitive;
use egui::{pos2, vec2, Event, Pos2, RawInput, Rect, Vec2};
use openecraft_canvas::panel_ui::{PanelUi, View};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::parts::PartsDb;
use openecraft_core::sample::{layout_bench_project, BENCH_SEED, LAYOUT_BENCH_PAGES};
use std::time::Instant;

const SCREEN: Vec2 = vec2(1920.0, 1080.0);

/// `target`: the budget of roadmap 1.18 (60 fps: 16 ms a frame; picking under 1 ms), only
/// reported. `limit`: what the run enforces on the project of [`LAYOUT_BENCH_PAGES`] pages, about
/// twice the first measurement on a desktop.
struct Budget {
    name: &'static str,
    unit: &'static str,
    target: Option<f64>,
    limit: f64,
}

const BUILD: Budget = Budget { name: "scene build", unit: "ms", target: None, limit: 8_000.0 };
const ORBIT: Budget = Budget { name: "orbit, frame p95", unit: "ms", target: Some(16.0), limit: 5.0 };
const ZOOM: Budget = Budget { name: "zoom at the pointer, frame median", unit: "ms", target: Some(16.0), limit: 10.0 };
const SELECT: Budget = Budget { name: "select by click, 2 frames median", unit: "ms", target: None, limit: 8_000.0 };
const PICK: Budget = Budget { name: "pick p95", unit: "ms", target: Some(1.0), limit: 2.0 };

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut t = v.to_vec();
    t.sort_by(f64::total_cmp);
    t[(((t.len() as f64) * p).ceil() as usize).clamp(1, t.len()) - 1]
}

fn median(v: &[f64]) -> f64 {
    percentile(v, 0.5)
}

/// The 3D view of all enclosures in its own context.
struct Harness {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    db: PartsDb,
    time: f64,
    /// Where the view was drawn in the last frame.
    rect: Rect,
}

impl Harness {
    fn new(prj: Project) -> Harness {
        let an = Analysis::build(&prj);
        let ctx = egui::Context::default();
        openecraft_ui::fonts::install(&ctx, &[]);
        let mut ui = PanelUi::default();
        (ui.view, ui.show_site, ui.show_wires, ui.gpu_3d) = (View::ThreeD, true, true, true);
        ui.show_enclosure(&prj, 0);
        Harness { ctx, ui, prj, an, db: PartsDb::default(), time: 0.0, rect: Rect::NOTHING }
    }

    /// One frame of the view (UI pass and tessellation), its time in milliseconds and the
    /// vertices tessellated.
    fn frame(&mut self, events: Vec<Event>) -> (f64, usize) {
        self.time += 1.0 / 60.0;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, time: Some(self.time), ..Default::default() };
        let at = Instant::now();
        let (ui, prj, an, db) = (&mut self.ui, &mut self.prj, &self.an, &self.db);
        let mut rect = Rect::NOTHING;
        let out = self.ctx.run_ui(input, |root| {
            rect = root.available_rect_before_wrap();
            ui.canvas(root, prj, an, db);
        });
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        self.rect = rect;
        let vertices = prims.iter().map(|p| if let Primitive::Mesh(m) = &p.primitive { m.vertices.len() } else { 0 }).sum();
        (ms, vertices)
    }

    /// Frames until the wires, cables and tubes are laid out on their thread: how many.
    fn settle(&mut self) -> usize {
        let mut n = 0;
        while self.ui.busy() && n < 10_000 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.frame(Vec::new());
            n += 1;
        }
        self.frame(Vec::new());
        n
    }
}

/// `n` frames (120) orbiting the camera by a drag with the left button, back and forth.
fn orbit(h: &mut Harness, n: usize) -> Vec<f64> {
    let from = h.rect.center();
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.frame(vec![Event::PointerMoved(from), button(from, true)]);
    let (mut times, mut x) = (Vec::new(), 0.0);
    for k in 0..n {
        x += if k / 30 % 2 == 0 { 6.0 } else { -6.0 };
        times.push(h.frame(vec![Event::PointerMoved(from + vec2(x, 0.0))]).0);
    }
    h.frame(vec![button(from + vec2(x, 0.0), false)]);
    times
}

/// Places of the view on a grid of `n` points, off the pixel centres.
fn places(rect: Rect, n: usize) -> Vec<Pos2> {
    (0..n).map(|i| pos2(rect.left() + (i * 37 % 1000) as f32 / 1000.0 * rect.width() + 0.37, rect.top() + (i * 91 % 997) as f32 / 997.0 * rect.height() + 0.61)).collect()
}

/// `n` picks (1,000) of the item under the pointer: their times and how many met an item.
fn pick(h: &mut Harness, n: usize) -> (Vec<f64>, usize) {
    let (mut times, mut found) = (Vec::new(), 0);
    let rect = h.rect;
    for at in places(rect, n) {
        let t = Instant::now();
        found += h.ui.item_at_3d(&h.ctx, &h.prj, &h.an, rect, at).is_some() as usize;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    (times, found)
}

/// `n` clicks (10) on different items of the enclosure shown, each found where the view is
/// then: the times of the frame of each click and the next one, which shows the item
/// selected, and how many changed the selection. A first click, not timed, makes the
/// enclosure under the pointer the one shown (an item of another one would switch to it).
fn select(h: &mut Harness, n: usize) -> (Vec<f64>, usize) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let click = |h: &mut Harness, at: Pos2| {
        h.frame(vec![Event::PointerMoved(at)]);
        h.frame(vec![button(at, true)]);
        h.frame(vec![button(at, false)]).0 + h.frame(Vec::new()).0
    };
    let find = |h: &mut Harness, ok: &dyn Fn(&(usize, u64)) -> bool| {
        let rect = h.rect;
        places(rect, 1000).into_iter().find_map(|at| h.ui.item_at_3d(&h.ctx, &h.prj, &h.an, rect, at).filter(ok).map(|i| (at, i)))
    };
    if let Some((at, _)) = find(h, &|_| true) {
        click(h, at);
        // The camera glides to the enclosure.
        for _ in 0..120 {
            h.frame(Vec::new());
        }
    }
    let (mut times, mut changed, mut clicked) = (Vec::new(), 0, Vec::new());
    for _ in 0..n {
        let shown = h.ui.enclosure;
        let Some((at, item)) = find(h, &|i| i.0 == shown && !clicked.contains(i)) else { break };
        clicked.push(item);
        let before = h.ui.selection.clone();
        times.push(click(h, at));
        changed += usize::from(h.ui.selection != before);
    }
    (times, changed)
}

/// `n` frames (12) zooming in at the middle of the view, onto the face under the pointer.
fn zoom_in(h: &mut Harness, n: usize) -> Vec<f64> {
    let at = h.rect.center();
    (0..n).map(|_| h.frame(vec![Event::PointerMoved(at), Event::Zoom(1.3)]).0).collect()
}

/// Prints one result and returns whether it is within its limit (enforced on the project of
/// [`LAYOUT_BENCH_PAGES`] pages only).
fn report(what: &str, enforced: bool, b: &Budget, value: f64, extra: &str) -> bool {
    let target = b.target.map_or("-".to_string(), |t| format!("{t:.0}"));
    let over = enforced && value > b.limit;
    let note = if over { "OVER LIMIT" } else if b.target.is_some_and(|t| value > t) { "over target" } else { "ok" };
    println!("{what:<10} {:<30} {value:>10.2} {:<2}   target {target:>5}   limit {:>8.0}   {note}{extra}", b.name, b.unit, b.limit);
    !over
}

fn main() {
    let arg = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let pages = match arg.as_deref().map(str::parse::<usize>) {
        None => LAYOUT_BENCH_PAGES,
        Some(Ok(n)) if n >= 2 => n,
        _ => {
            eprintln!("unknown size '{}': the pages of the project, e.g. {LAYOUT_BENCH_PAGES}", arg.unwrap_or_default());
            std::process::exit(2);
        }
    };
    let enforced = pages == LAYOUT_BENCH_PAGES;
    let what = format!("{pages} pages");
    let prj = layout_bench_project(pages, BENCH_SEED);
    let items: usize = prj.layout.enclosures.iter().map(|e| e.items.len()).sum();
    println!("{what}: {} enclosures, {items} items, {} devices", prj.layout.enclosures.len(), prj.devices.len());
    let mut h = Harness::new(prj);
    let (build, _) = h.frame(Vec::new());
    let settled = h.settle();
    let mut ok = report(&what, enforced, &BUILD, build, &format!("   (wires laid out after {settled} more frames)"));
    let times = orbit(&mut h, 120);
    ok &= report(&what, enforced, &ORBIT, percentile(&times, 0.95), &format!("   (median {:.2} ms)", median(&times)));
    let picks = |h: &mut Harness, ok: &mut bool, view: &str| {
        let (times, found) = pick(h, 1000);
        let max = times.iter().copied().fold(0.0, f64::max);
        *ok &= report(&what, enforced, &PICK, percentile(&times, 0.95), &format!("   ({view}: median {:.3} ms, max {max:.3} ms, {found} of {} on an item)", median(&times), times.len()));
    };
    picks(&mut h, &mut ok, "all in view");
    let times = zoom_in(&mut h, 12);
    ok &= report(&what, enforced, &ZOOM, median(&times), &format!("   (max {:.2} ms)", times.iter().copied().fold(0.0, f64::max)));
    picks(&mut h, &mut ok, "zoomed in");
    let (times, changed) = select(&mut h, 10);
    ok &= report(&what, enforced, &SELECT, median(&times), &format!("   ({} clicks, {changed} changed the selection, max {:.1} ms)", times.len(), times.iter().copied().fold(0.0, f64::max)));
    if !ok {
        eprintln!("3D view budget exceeded");
        std::process::exit(1);
    }
}
