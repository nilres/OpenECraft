use super::*;
use crate::lighting;
use openecraft_i18n::{with_lang, Lang};

const LAMP: &str = "GEN.LAMP-CEILING-LED";

/// What was drawn: filled areas with their ink and corners, lines, texts.
#[derive(Default)]
struct Rec {
    fills: Vec<(Ink, Vec<P>)>,
    lines: Vec<(P, P, Ink)>,
    texts: Vec<(P, String, Ink)>,
    circles: Vec<(P, Ink)>,
}

impl Draw for Rec {
    fn line(&mut self, a: P, b: P, _: f32, ink: Ink, _: bool) {
        self.lines.push((a, b, ink));
    }
    fn poly(&mut self, pts: &[P], closed: bool, _: f32, ink: Ink, fill: bool) {
        if fill {
            self.fills.push((ink, pts.to_vec()));
        } else {
            let n = pts.len();
            (0..if closed { n } else { n - 1 }).for_each(|i| self.lines.push((pts[i], pts[(i + 1) % n], ink)));
        }
    }
    fn circle(&mut self, c: P, _: f32, _: f32, ink: Ink, _: bool) {
        self.circles.push((c, ink));
    }
    fn text(&mut self, pos: P, text: &str, _: f32, _: Anchor, _: VAnchor, ink: Ink) {
        self.texts.push((pos, text.to_string(), ink));
    }
}

/// A project with the room +R1 of 4 × 3 m on no level and a ceiling light in its middle.
fn project() -> (Project, usize, u64) {
    let mut prj = Project::default();
    let room = panel::new_room(&mut prj, "+R1", 4000.0, 3000.0, 2800.0);
    prj.layout.enclosures.push(room);
    let ri = prj.layout.enclosures.len() - 1;
    let q = panel::site_poses(&prj)[ri].apply([2000.0, 0.0, 1500.0]);
    let item = installation::place(&mut prj, ri, LAMP, [q[0], q[2]]).unwrap();
    (prj, ri, item)
}

/// The plan of the rooms at 1 : 100 with the plant's corner at (10, 10).
fn plan(prj: &Project, rooms: &[usize]) -> Map {
    let (lo, _) = extent(prj, rooms).unwrap();
    Map::new(lo, p(10.0, 10.0), 100.0)
}

fn drawn(prj: &Project, ri: usize, show: Show, current: bool, picked: Option<u64>) -> Rec {
    let c = lighting::calculate(prj, ri).unwrap();
    let mut rec = Rec::default();
    with_lang(Lang::En, || draw(&mut rec, prj, &[ri], &[RoomMap { room: ri, result: &c, current }], &plan(prj, &[ri]), show, picked));
    rec
}

fn coloured(rec: &Rec) -> Vec<&(Ink, Vec<P>)> {
    rec.fills.iter().filter(|(ink, _)| matches!(ink, Ink::Color(c) if COLOURS.contains(c))).collect()
}

#[test]
fn rooms_are_found_by_their_level() {
    let (mut prj, ri, _) = project();
    assert_eq!(with_lang(Lang::En, || levels(&prj)), vec![(0, "Rooms without a level".to_string())]);
    assert_eq!(rooms_of(&prj, 0), vec![ri]);
    assert!(rooms_of(&prj, 7).is_empty());
    assert!(levels(&Project::default()).is_empty());
    // On a level of a building the room is listed there.
    panel::buildings::add_building(&mut prj, "B1").unwrap();
    let level = prj.layout.buildings[0].levels[0].id;
    let name = format!("B1 {}", prj.layout.buildings[0].levels[0].name);
    prj.layout.enclosures[ri].level = level;
    assert_eq!(levels(&prj), vec![(level, name)]);
    assert_eq!((rooms_of(&prj, level), rooms_of(&prj, 0)), (vec![ri], vec![]));
}

#[test]
fn the_extent_takes_the_walls_in() {
    let (prj, ri, _) = project();
    let (lo, hi) = extent(&prj, &[ri]).unwrap();
    let t = prj.layout.enclosures[ri].wall();
    assert!(t > 0.0);
    assert!(((hi[0] - lo[0]) - (4000.0 + 2.0 * t)).abs() < 0.5 && ((hi[1] - lo[1]) - (3000.0 + 2.0 * t)).abs() < 0.5);
    assert!(extent(&prj, &[]).is_none() && extent(&prj, &[99]).is_none());
}

#[test]
fn the_map_lies_inside_the_room_in_the_colours_of_its_values() {
    let (prj, ri, _) = project();
    let rec = drawn(&prj, ri, Show { colours: true, isolines: false, values: false }, true, None);
    let boxes = coloured(&rec);
    assert!(!boxes.is_empty());
    // 1 : 100 from (10, 10) plus the wall: the working plane lies 0.5 m inside the walls.
    let t = prj.layout.enclosures[ri].wall() / 100.0;
    let (x0, y0) = (10.0 + t + 5.0, 10.0 + t + 5.0);
    for (_, pts) in &boxes {
        assert!(pts.iter().all(|q| q.x > x0 - 0.01 && q.x < x0 + 30.01 && q.y > y0 - 0.01 && q.y < y0 + 20.01), "{pts:?}");
    }
    // The boxes cover the working plane of 3 × 2 m once.
    let area: f32 = boxes.iter().map(|(_, q)| (q[1].x - q[0].x).abs() * (q[2].y - q[1].y).abs()).sum();
    assert!((area - 600.0).abs() < 0.5, "{area}");
    // Under the luminaire the brightest band of the room, in the corner the darkest.
    let c = lighting::calculate(&prj, ri).unwrap();
    let ink_at = |x: f32, y: f32| boxes.iter().find(|(_, q)| x >= q[0].x && x <= q[1].x && y >= q[0].y && y <= q[2].y).map(|b| b.0);
    assert_eq!(ink_at(x0 + 15.0, y0 + 10.0), Some(Ink::Color(isolines::colour(c.maximum))));
    assert_eq!(ink_at(x0 + 0.5, y0 + 0.5), Some(Ink::Color(isolines::colour(c.minimum))));
    // Fewer boxes than points: neighbours of a band are one box.
    assert!(boxes.len() < 35);
    // Without colours nothing is filled in a colour of the scale.
    assert!(coloured(&drawn(&prj, ri, Show { colours: false, isolines: true, values: false }, true, None)).is_empty());
}

#[test]
fn lines_and_values_are_drawn_when_asked_for() {
    let (prj, ri, _) = project();
    let c = lighting::calculate(&prj, ri).unwrap();
    let limits = isolines::levels(&c);
    assert!(!limits.is_empty());
    let plain = drawn(&prj, ri, Show { colours: false, isolines: false, values: false }, true, None);
    let with_lines = drawn(&prj, ri, Show { colours: false, isolines: true, values: false }, true, None);
    assert!(with_lines.lines.len() > plain.lines.len());
    // Each limit is named once, in its colour without the bands.
    for l in &limits {
        assert_eq!(with_lines.texts.iter().filter(|t| t.1 == format!("{l:.0}")).count(), 1, "{l}");
        assert!(with_lines.lines.iter().any(|x| x.2 == Ink::Color(isolines::colour(*l))));
    }
    let with_values = drawn(&prj, ri, Show { colours: true, isolines: true, values: true }, true, None);
    let numbers: Vec<f64> = with_values.texts.iter().filter_map(|t| t.1.parse().ok()).collect();
    // The points are 4.3 mm apart on the plan: every second one along x has room.
    assert_eq!(numbers.len(), 4 * 5);
    assert!(numbers.iter().all(|v| *v >= c.minimum.floor() && *v <= c.maximum.ceil()));
    // On the colours the numbers are white or black, by the band below.
    assert!(with_values.texts.iter().filter(|t| t.1.parse::<f64>().is_ok()).all(|t| matches!(t.2, Ink::Color([255, 255, 255]) | Ink::Color([0, 0, 0]))));
}

#[test]
fn the_room_has_its_walls_its_luminaire_and_its_numbers() {
    let (prj, ri, item) = project();
    let rec = drawn(&prj, ri, Show::default(), true, None);
    let c = lighting::calculate(&prj, ri).unwrap();
    assert!(rec.texts.iter().any(|t| t.1 == "+R1" && t.2 == Ink::Text));
    assert!(rec.texts.iter().any(|t| t.1 == format!("{:.0} lx, uniformity {:.2}", c.average, c.uniformity)));
    // The luminaire in the middle of the room, on paper.
    let t = prj.layout.enclosures[ri].wall() / 100.0;
    let middle = p(10.0 + t + 20.0, 10.0 + t + 15.0);
    assert!(rec.circles.iter().any(|(c, ink)| (c.x - middle.x).abs() < 0.01 && (c.y - middle.y).abs() < 0.01 && *ink == Ink::Paper));
    assert!(!rec.lines.iter().any(|l| l.2 == Ink::Selected) && !rec.circles.iter().any(|c| c.1 == Ink::Selected));
    // Picked it is drawn as the selection.
    let picked = drawn(&prj, ri, Show::default(), true, Some(item));
    assert!(picked.lines.iter().any(|l| l.2 == Ink::Selected) || picked.circles.iter().any(|c| c.1 == Ink::Selected));
    // An earlier result is shown without its numbers.
    let earlier = drawn(&prj, ri, Show::default(), false, None);
    assert!(earlier.texts.iter().any(|t| t.1 == "Calculating …") && !earlier.texts.iter().any(|t| t.1.contains("uniformity")));
    assert!(!coloured(&earlier).is_empty());
    // A room without a result: its walls and its name only.
    let mut bare = Rec::default();
    draw(&mut bare, &prj, &[ri], &[], &plan(&prj, &[ri]), Show::default(), None);
    assert!(coloured(&bare).is_empty() && bare.texts.iter().filter(|t| t.2 == Ink::Text).count() == 1 && !bare.lines.is_empty());
}

#[test]
fn the_legend_names_every_limit() {
    let mut rec = Rec::default();
    legend(&mut rec, p(100.0, 50.0), 4.0);
    let (w, h) = legend_size(4.0);
    let bands: Vec<&(Ink, Vec<P>)> = coloured(&rec);
    assert_eq!(bands.len(), COLOURS.len());
    // The brightest band on top.
    assert_eq!(bands[0].0, Ink::Color(COLOURS[12]));
    assert!(bands.windows(2).all(|b| b[0].1[0].y < b[1].1[0].y));
    for l in LEVELS {
        assert_eq!(rec.texts.iter().filter(|t| t.1 == format!("{l:.0}")).count(), 1);
    }
    assert!(rec.texts.iter().any(|t| t.1 == "lx"));
    let inside = |q: &P| q.x >= 100.0 && q.x <= 100.0 + w && q.y >= 50.0 && q.y <= 50.0 + h;
    assert!(bands.iter().all(|b| b.1.iter().all(inside)) && rec.texts.iter().all(|t| inside(&t.0)));
}
