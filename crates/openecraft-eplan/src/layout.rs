//! Layout of cabinets: which device sits where on a mounting plate.
//!
//! The box of the function that stands for a plate is not its outline, often it is the frame of the sheet. A plate is
//! only taken where something tells its size and place (see [`Evidence`]), a device only with an outline whose middle is
//! on one plate; all others are listed with the reason.

mod outline;
#[cfg(test)]
mod tests;

pub use outline::{Evidence, Rect, Refused};

use crate::eod::{Prop, Value};
use crate::graphics::{Drawing, Graphics, Item};
use crate::project::{structure, Function, Project, Props};
use crate::symbols::Shape;
use outline::{contains, hull, is_area, plate_drawn_freely, plate_of_macro, plate_with_dimensions, rectangles};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Point = (f64, f64);

/// Properties of parts.
const NUMBER: u16 = 22001;
const HEIGHT: u16 = 22012;
const WIDTH: u16 = 22013;
const DEPTH: u16 = 22014;
const SUBGROUP: u16 = 22028;
const GROUP: u16 = 22041;
/// Properties of functions: the letter of the device and the position in the legend.
const LETTER: u16 = 20013;
const LEGEND: u16 = 20450;
/// Groups of parts: enclosures, of these only bodies, cabinets, and rails.
const ENCLOSURES: i64 = 49;
const BODIES: i64 = 151;
const CABINETS: i64 = 55;
const RAIL: (i64, i64) = (51, 140);
/// Definitions of functions.
const TERMINAL_STRIP: (i64, i64, i64) = (8, 1, 2);
const PLATE: (i64, i64, i64) = (7, 1, 1);
const DIMENSION: u16 = 97;
const BLOCK: u16 = 144;
/// How exactly the outline of a view has the size of the cabinet.
const VIEW: f64 = 0.02;

/// Why a device is not placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Unplaced {
    /// It stands for a plate.
    Plate,
    /// There is no plate on the page whose size and place are known.
    NoPlate,
    /// Which point of the part its insertion point is, is not known.
    NoOutline,
    Outside,
    OnSeveralPlates,
    /// It is on a door or side wall.
    InView,
    /// The page has such views and no plate, but the device is in none of them.
    PageOfViews,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub function: u32,
    pub page: u32,
    pub tag: String,
    pub unplaced: Option<Unplaced>,
}

/// A device on a plate, in mm from its upper left corner, y down.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub function: u32,
    pub tag: String,
    pub part: String,
    pub legend: String,
    pub pos: Point,
    pub size: Point,
    pub depth: Option<f64>,
    pub rail: bool,
    pub terminal_strip: bool,
    /// It stands out over the edge.
    pub over_edge: bool,
}

/// Why the depth of a cabinet is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoDepth {
    NoCabinet,
    SeveralCabinets,
    /// The page has several plates and one cabinet.
    SeveralPlates,
    NotStated,
    TooSmall,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub page: u32,
    /// Where it is, if the functions of the page agree.
    pub location: String,
    pub evidence: Evidence,
    /// Width and height of the cabinet it was compared with.
    pub cabinet: Option<Point>,
    pub size: Point,
    pub devices: Vec<Placed>,
    pub depth: Result<f64, NoDepth>,
    /// Without a depth: cabinets of the project the plate fits into.
    pub might_be_in: Vec<String>,
}

/// What a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    Door,
    LeftWing,
    RightWing,
    LeftSide,
    RightSide,
    LeftSideInside,
    RightSideInside,
}

/// A view of a cabinet besides the plate.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub sign: String,
    pub shows: Option<Shows>,
    pub outline: Rect,
    /// It is as wide as the cabinet is deep.
    pub from_side: bool,
}

/// The layouts of a project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub plates: Vec<Plate>,
    /// Every device on a page with a plate, once.
    pub devices: Vec<Device>,
    pub refused: Vec<(u32, Refused)>,
    pub views: BTreeMap<u32, Vec<View>>,
    /// Rails among the parts of plates: where they are is not stated.
    pub rails_of_plates: usize,
    /// Functions placed in 3D, and those of them whose device is on no plate.
    pub in_3d: (usize, usize),
}

/// A function placed on a page, in mm of the cabinet.
struct Place<'a> {
    id: u32,
    f: &'a Function,
    page: u32,
    is_plate: bool,
    location: String,
    legend: String,
    outline: Option<Rect>,
}

impl Place<'_> {
    fn part(&self) -> &str {
        self.f.part_numbers.first().map(String::as_str).unwrap_or_default()
    }

    fn is(&self, definition: (i64, i64, i64)) -> bool {
        self.f.definition == (Some(definition.0), Some(definition.1), Some(definition.2))
    }
}

/// Size and groups of a part.
#[derive(Clone, Copy, Default, PartialEq)]
struct Size {
    width: f64,
    height: f64,
    depth: f64,
    group: Option<i64>,
    subgroup: Option<i64>,
}

impl Size {
    fn is_cabinet(&self) -> bool {
        self.group == Some(CABINETS) || self.group == Some(ENCLOSURES) && self.subgroup == Some(BODIES)
    }

    fn same_as(&self, o: &Size) -> bool {
        (self.width, self.height, self.depth) == (o.width, o.height, o.depth)
    }
}

/// An object of a page: the macros it is in and its lines.
struct Drawn<'a> {
    id: u32,
    class: u16,
    props: &'a [Prop],
    macros: Vec<u32>,
    shapes: Vec<Shape>,
}

/// A plate found, before the devices are on it.
struct Found {
    location: String,
    evidence: Evidence,
    cabinet: Option<Point>,
    rect: Rect,
}

fn middle(r: &Rect) -> Point {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

impl Layout {
    pub fn read(project: &Project, graphics: &Graphics) -> Layout {
        let (sizes, depths) = sizes(project);
        let places = places(project);
        let mut on_page: BTreeMap<u32, Vec<&Place>> = BTreeMap::new();
        places.iter().for_each(|p| on_page.entry(p.page).or_default().push(p));
        let cabinets = cabinets(&places, &sizes);
        let mut all_cabinets: Vec<Size> = Vec::new();
        for c in cabinets.values().flatten() {
            if !all_cabinets.iter().any(|a| a.same_as(c)) {
                all_cabinets.push(*c);
            }
        }
        let mut out = Layout::default();
        let mut found: BTreeMap<u32, Vec<Found>> = BTreeMap::new();
        let drawn_pages = graphics.pages();
        for &page in &drawn_pages {
            let drawn = drawn(graphics, page);
            let devices = on_page.get(&page).map(Vec::as_slice).unwrap_or_default();
            let views = views(&drawn, cabinets.get(&page).filter(|c| !c.is_empty()).unwrap_or(&all_cabinets));
            let (plates, refused) = plates(&drawn, devices, &sizes, !views.is_empty());
            let reason = |r| if !views.is_empty() && plates.is_empty() { Refused::Views } else { r };
            out.refused.extend(refused.into_iter().map(|r| (page, reason(r))));
            if !plates.is_empty() {
                found.insert(page, plates);
            }
            if !views.is_empty() {
                out.views.insert(page, views);
            }
        }
        // A page with functions of a plate and nothing drawn.
        for (&page, devices) in on_page.iter().filter(|(p, _)| !drawn_pages.contains(p)) {
            out.refused.extend(plates(&[], devices, &sizes, false).1.into_iter().map(|r| (page, r)));
        }
        let mut seen = HashSet::new();
        out.refused.retain(|r| seen.insert(*r));
        out.refused.sort();

        let pages: BTreeSet<u32> = on_page.iter().filter(|(_, l)| l.iter().any(|p| p.is_plate)).map(|(&p, _)| p).chain(found.keys().copied()).collect();
        for page in pages {
            let devices = on_page.get(&page).map(Vec::as_slice).unwrap_or_default();
            out.place(page, devices, found.remove(&page).unwrap_or_default(), &sizes, &depths);
        }
        out.find_depths(&cabinets, &sizes);
        out.rails_of_plates = places.iter().filter(|p| p.is(PLATE)).flat_map(|p| &p.f.part_numbers).filter(|n| is_rail(&sizes, n)).count();
        out.in_3d = in_3d(project, &out.devices);
        out
    }

    /// Puts the devices of a page on its plates.
    fn place(&mut self, page: u32, places: &[&Place], found: Vec<Found>, sizes: &HashMap<&str, Size>, depths: &HashMap<&str, f64>) {
        let views = self.views.get(&page).map(Vec::as_slice).unwrap_or_default();
        let mut devices: Vec<Vec<Placed>> = found.iter().map(|_| Vec::new()).collect();
        for p in places {
            let in_view = |m: Point| views.iter().filter(|v| contains(&v.outline, m)).count() == 1;
            let on = |m: Point| (0..found.len()).filter(|&i| contains(&found[i].rect, m)).collect::<Vec<_>>();
            let unplaced = match p.outline.as_ref().map(middle) {
                _ if p.is_plate => Some(Unplaced::Plate),
                m if found.is_empty() => Some(match m {
                    Some(m) if in_view(m) => Unplaced::InView,
                    _ if !views.is_empty() => Unplaced::PageOfViews,
                    _ => Unplaced::NoPlate,
                }),
                None => Some(Unplaced::NoOutline),
                Some(m) => match on(m)[..] {
                    [i] => {
                        devices[i].extend(placed(p, &found[i].rect, sizes, depths));
                        None
                    }
                    [] if in_view(m) => Some(Unplaced::InView),
                    [] => Some(Unplaced::Outside),
                    _ => Some(Unplaced::OnSeveralPlates),
                },
            };
            self.devices.push(Device { function: p.id, page, tag: p.f.tag.clone(), unplaced });
        }
        for (f, devices) in found.into_iter().zip(devices) {
            let size = (rounded(f.rect[2] - f.rect[0]), rounded(f.rect[3] - f.rect[1]));
            self.plates.push(Plate { page, location: f.location, evidence: f.evidence, cabinet: f.cabinet, size, devices, depth: Err(NoDepth::NoCabinet), might_be_in: Vec::new() });
        }
    }

    /// The depth is that of the one cabinet of the page, if the plate is the only one there and fits into it.
    fn find_depths(&mut self, cabinets: &BTreeMap<u32, Vec<Size>>, sizes: &HashMap<&str, Size>) {
        let mut count: HashMap<u32, usize> = HashMap::new();
        self.plates.iter().for_each(|p| *count.entry(p.page).or_default() += 1);
        for p in &mut self.plates {
            let fits = |c: &Size| p.size.0 < c.width && p.size.1 < c.height;
            p.depth = match cabinets.get(&p.page).map(Vec::as_slice).unwrap_or_default() {
                [] => Err(NoDepth::NoCabinet),
                [_] if count[&p.page] > 1 => Err(NoDepth::SeveralPlates),
                [c] if c.depth <= 0.0 => Err(NoDepth::NotStated),
                [c] if !fits(c) => Err(NoDepth::TooSmall),
                [c] => Ok(rounded(c.depth)),
                _ => Err(NoDepth::SeveralCabinets),
            };
            if p.depth.is_err() {
                p.might_be_in = sizes.iter().filter(|(_, c)| c.is_cabinet() && c.depth > 0.0 && fits(c)).map(|(n, _)| n.to_string()).collect();
                p.might_be_in.sort();
            }
        }
    }
}

fn rounded(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn is_rail(sizes: &HashMap<&str, Size>, number: &str) -> bool {
    sizes.get(number).is_some_and(|s| (s.group, s.subgroup) == (Some(RAIL.0), Some(RAIL.1)))
}

fn placed(p: &Place, plate: &Rect, sizes: &HashMap<&str, Size>, depths: &HashMap<&str, f64>) -> Option<Placed> {
    let r = p.outline?;
    Some(Placed {
        function: p.id,
        tag: p.f.tag.clone(),
        part: p.part().to_string(),
        legend: p.legend.clone(),
        pos: (rounded(r[0] - plate[0]), rounded(plate[3] - r[3])),
        size: (rounded(r[2] - r[0]), rounded(r[3] - r[1])),
        depth: depths.get(p.part()).copied().map(rounded),
        rail: p.f.part_numbers.iter().any(|n| is_rail(sizes, n)),
        terminal_strip: p.is(TERMINAL_STRIP),
        over_edge: r[0] < plate[0] || r[2] > plate[2] || r[1] < plate[1] || r[3] > plate[3],
    })
}

fn places(project: &Project) -> Vec<Place<'_>> {
    let mut out = Vec::new();
    for (id, f) in project.functions.iter().filter(|(_, f)| f.readable && !f.only_3d) {
        let (Some(page), Some(pos)) = (f.page, f.pos) else { continue };
        let props = project.tables.get("Function").and_then(|t| t.get(id)?.props.as_deref()).unwrap_or_default();
        let tag = props.fields(0xEAF6);
        let scale = project.pages.get(page).map_or(1.0, |p| p.scale);
        let pos = (pos.0 * scale, pos.1 * scale);
        let outline = f.frame.map(|b| b.map(|v| v * scale)).map(|b| [pos.0 + b[0].min(b[2]), pos.1 + b[1].min(b[3]), pos.0 + b[0].max(b[2]), pos.1 + b[1].max(b[3])]);
        let is_plate = tag.text(LETTER).to_uppercase().starts_with("MP");
        let location = structure(&tag, project.separator.sign);
        out.push(Place { id, f, page, is_plate, location, legend: props.fields(0xEA6B).text(LEGEND).to_string(), outline });
    }
    out.sort_by_key(|p| p.id);
    out
}

/// Sizes of the parts by their numbers, and their depths where one is stated.
fn sizes(project: &Project) -> (HashMap<&str, Size>, HashMap<&str, f64>) {
    let (mut sizes, mut depths) = (HashMap::new(), HashMap::new());
    for p in project.records("Article").filter_map(|r| r.props.as_deref()) {
        let mut texts: HashMap<u16, &str> = HashMap::new();
        for (id, _, text) in p.entries(0xEA6B).into_iter().filter(|e| e.1 == 0) {
            texts.entry(id).or_insert(text);
        }
        let Some(number) = texts.get(&NUMBER).copied().filter(|n| !n.is_empty()) else { continue };
        let length = |id| texts.get(&id).and_then(|t| t.trim().replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or_default();
        let whole = |id| texts.get(&id).and_then(|t| t.trim().parse().ok());
        let size = Size { width: length(WIDTH), height: length(HEIGHT), depth: length(DEPTH), group: whole(GROUP), subgroup: whole(SUBGROUP) };
        sizes.entry(number).or_insert(size);
        if size.depth > 0.0 {
            depths.entry(number).or_insert(size.depth);
        }
    }
    (sizes, depths)
}

/// The cabinets among the parts of the plates of each page. Accessories are there too: parts without a group count only
/// as the largest one of the page.
fn cabinets(places: &[Place], sizes: &HashMap<&str, Size>) -> BTreeMap<u32, Vec<Size>> {
    let mut out: BTreeMap<u32, Vec<Size>> = BTreeMap::new();
    let mut without_group: BTreeMap<u32, Size> = BTreeMap::new();
    let with_size = places.iter().filter(|p| p.is_plate).filter_map(|p| Some((p.page, *sizes.get(p.part())?))).filter(|(_, s)| s.width > 0.0 && s.height > 0.0);
    let add = |l: &mut Vec<Size>, s: Size| {
        if !l.iter().any(|o| o.same_as(&s)) {
            l.push(s);
        }
    };
    for (page, s) in with_size {
        if s.is_cabinet() {
            add(out.entry(page).or_default(), s);
        } else if s.group.is_none() {
            let largest = without_group.entry(page).or_insert(s);
            if s.width * s.height > largest.width * largest.height {
                *largest = s;
            }
        }
    }
    without_group.into_iter().for_each(|(page, s)| add(out.entry(page).or_default(), s));
    out
}

fn drawn<'a>(graphics: &'a Graphics, page: u32) -> Vec<Drawn<'a>> {
    let on_page = graphics.on_page(page).filter_map(|r| Some((r, r.props.as_deref()?)));
    on_page
        .map(|(r, props)| {
            let mut d = Drawing::default();
            match r.class {
                31 | 34 | 44 | 89 | 128 => d.items.extend(graphics.item(r.class, props)),
                BLOCK => graphics.block(props, 0, &mut d),
                _ => {}
            }
            let shapes = d.items.into_iter().filter_map(|i| if let Item::Shape(s @ (Shape::Line(_) | Shape::Path(..)), _) = i { Some(s) } else { None });
            Drawn { id: r.id, class: r.class, props, macros: graphics.macros(props), shapes: shapes.collect() }
        })
        .collect()
}

/// The lines of all objects of which this holds, but not of this one.
fn shapes(drawn: &[Drawn], without: Option<u32>, which: impl Fn(&Drawn) -> bool) -> Vec<Shape> {
    drawn.iter().filter(|d| Some(d.id) != without && which(d)).flat_map(|d| d.shapes.iter().cloned()).collect()
}

/// The first value of a property, also in the objects inside.
fn deep(p: &[Prop], id: u16) -> Option<&Value> {
    p.iter().find_map(|q| match &q.value {
        v if q.id == id => Some(v),
        Value::Object(_, inner) => deep(inner, id),
        _ => None,
    })
}

/// The text of an object and its parts, if it names the view of a cabinet: `…@&MAKER.SERIES.NUMBER.VIEW;`.
fn reference_text(p: &[Prop]) -> Option<(&str, Vec<String>)> {
    let Some(Value::Text(text)) = deep(p, 0xEC5F) else { return None };
    let text = text.trim();
    let name = text.strip_suffix(';').map(|t| t.rsplit(['@', '＠']).next().unwrap_or_default().trim()).filter(|t| t.starts_with('&'));
    let parts: Vec<String> = name.into_iter().flat_map(|n| n.split('.')).map(String::from).collect();
    Some((text, if parts.len() > 2 && parts.iter().all(|p| !p.is_empty()) { parts } else { Vec::new() }))
}

/// Whether an object is the text at the origin of a plate.
fn is_origin(p: &[Prop]) -> bool {
    reference_text(p).is_some_and(|(text, parts)| text.ends_with("MPL;") || parts.iter().skip(1).any(|p| p == "MPL" || p == "MP"))
}

/// The view an object names, other than the plate.
fn view_sign(p: &[Prop]) -> Option<String> {
    let (_, parts) = reference_text(p).filter(|_| !is_origin(p))?;
    parts.iter().skip(2).rfind(|p| p.chars().all(|c| c.is_ascii_alphabetic())).map(|p| p.to_uppercase())
}

/// The plates of a page, and why others are none. Without an origin they are not looked for where doors and side walls are
/// shown.
fn plates(drawn: &[Drawn], places: &[&Place], sizes: &HashMap<&str, Size>, has_views: bool) -> (Vec<Found>, Vec<Refused>) {
    let plate_functions = || places.iter().filter(|p| p.is_plate);
    let locations: BTreeSet<&str> = plate_functions().map(|p| p.location.as_str()).filter(|l| !l.is_empty()).collect();
    let location = if locations.len() == 1 { locations.first().unwrap_or(&"").to_string() } else { String::new() };
    let largest = plate_functions().filter_map(|p| sizes.get(p.part())).filter(|s| s.width > 0.0 && s.height > 0.0);
    let cabinet = largest.fold(None, |best: Option<Point>, s| best.filter(|b| b.0 * b.1 >= s.width * s.height).or(Some((s.width, s.height))));
    let (mut found, mut refused) = (Vec::new(), Vec::new());
    let mut origins = drawn.iter().filter_map(|d| if let Some(Value::Point(x, y)) = deep(d.props, 0xEC55).filter(|_| is_origin(d.props)) { Some((d, (*x, *y))) } else { None }).peekable();
    let has_origin = origins.peek().is_some();
    for (d, origin) in origins {
        let plate = match d.macros.first() {
            Some(m) => plate_of_macro(&shapes(drawn, Some(d.id), |o| o.macros.contains(m)), origin, cabinet),
            None => plate_drawn_freely(&shapes(drawn, Some(d.id), |o| o.macros.is_empty()), origin, cabinet),
        };
        match plate {
            Ok((rect, evidence)) => found.push(Found { location: location.clone(), evidence, cabinet, rect }),
            Err(r) => refused.push(r),
        }
    }
    if has_origin || plate_functions().next().is_none() {
        return (found, refused);
    }
    if plate_functions().any(|p| p.f.part_numbers.iter().any(|n| !n.is_empty())) {
        return (found, vec![Refused::NoOrigin]);
    }
    if has_views {
        return (found, vec![Refused::Views]);
    }
    let inner: BTreeSet<u32> = drawn.iter().filter_map(|d| d.macros.first().copied()).collect();
    let groups: Vec<Vec<Shape>> = inner.into_iter().map(|m| shapes(drawn, None, |o| o.macros.contains(&m))).collect();
    let point = |p: &[Prop], id| if let Some(Value::Point(x, y)) = p.value(id) { Some((*x, *y)) } else { None };
    let dimensions: Vec<[Point; 2]> = drawn.iter().filter(|d| d.class == DIMENSION).filter_map(|d| Some([point(d.props, 0xF141)?, point(d.props, 0xF144)?])).collect();
    let devices: Vec<Point> = places.iter().filter(|p| !p.is_plate).filter_map(|p| p.outline.as_ref().map(middle)).collect();
    match plate_with_dimensions(&groups, &rectangles(&shapes(drawn, None, |_| true)), &dimensions, &devices) {
        Some((rect, evidence)) => found.push(Found { location, evidence, cabinet: None, rect }),
        None => refused.push(Refused::NoCabinetNoOrigin),
    }
    (found, refused)
}

/// Doors and side walls: macros with a text that names the view and an outline as large as a cabinet.
fn views(drawn: &[Drawn], cabinets: &[Size]) -> Vec<View> {
    let (mut seen, mut found) = (HashSet::new(), Vec::new());
    for (d, sign) in drawn.iter().filter_map(|d| Some((d, view_sign(d.props)?))) {
        let Some(m) = d.macros.first().filter(|m| seen.insert(**m)) else { continue };
        found.extend(hull(&shapes(drawn, Some(d.id), |o| o.macros.contains(m))).filter(is_area).map(|h| (sign, h)));
    }
    let is_wing = |s: &str| s == "DL" || s == "DR";
    let wings: Vec<Rect> = found.iter().filter(|f| is_wing(&f.0)).map(|f| f.1).collect();
    // Two wings together are as large as the cabinet.
    let both = wings.iter().copied().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).filter(|_| wings.len() > 1);
    let both = both.and_then(|r| from_side(&r, cabinets));
    let view = |(sign, outline): (String, Rect)| {
        let own = from_side(&outline, cabinets);
        let from_side = own.or(both.filter(|_| is_wing(&sign)))?;
        // A wing as wide as the cabinet is the whole door.
        let shows = if is_wing(&sign) && own == Some(false) { Some(Shows::Door) } else { shows(&sign) };
        Some(View { sign, shows, outline, from_side })
    };
    found.into_iter().filter_map(view).collect()
}

/// Whether an outline is as large as a cabinet from the front (`false`) or from the side.
fn from_side(r: &Rect, cabinets: &[Size]) -> Option<bool> {
    let fits = |a: f64, b: f64| b > 0.0 && (a - b).abs() <= VIEW * b;
    let (width, height) = (r[2] - r[0], r[3] - r[1]);
    cabinets.iter().filter(|c| fits(height, c.height)).find_map(|c| if fits(width, c.width) { Some(false) } else { fits(width, c.depth).then_some(true) })
}

fn shows(sign: &str) -> Option<Shows> {
    Some(match sign {
        "D" | "AXD" => Shows::Door,
        "DL" => Shows::LeftWing,
        "DR" => Shows::RightWing,
        "SWL" | "USLEFTSIDE" => Shows::LeftSide,
        "SWR" | "USRIGHTSIDE" => Shows::RightSide,
        "USSIDEVIEWINSIDELEFT" => Shows::LeftSideInside,
        "USSIDEVIEWINSIDERIGHT" => Shows::RightSideInside,
        _ => return None,
    })
}

/// Functions placed in 3D: those that say so, and unreadable ones of classes that always are.
fn in_3d(project: &Project, devices: &[Device]) -> (usize, usize) {
    let mut classes: HashMap<u16, bool> = HashMap::new();
    for (_, f) in project.functions.iter().filter(|(_, f)| f.readable) {
        *classes.entry(f.class).or_insert(true) &= f.only_3d;
    }
    let placed: HashSet<&str> = devices.iter().filter(|d| d.unplaced.is_none() && !d.tag.is_empty()).map(|d| d.tag.as_str()).collect();
    let all = || project.functions.iter().map(|(_, f)| f).filter(|f| if f.readable { f.only_3d } else { classes.get(&f.class) == Some(&true) });
    (all().count(), all().filter(|f| f.readable && !f.tag.is_empty() && !placed.contains(f.tag.as_str())).count())
}
