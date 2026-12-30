//! What is drawn on the sheets: graphics, forms, frames and the values in the title block.

use super::symbols::{arc, WIDTH};
use super::{r2, Import, LICENSE, TEXTS};
use crate::graphics::{Dash, Form, Item, LeftOut, Placeholder, Text};
use crate::project::{Page, Props};
use crate::symbols::Shape;
use base64::prelude::{Engine, BASE64_STANDARD};
use openecraft_import::model::{self, Frame, Image, LossKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What has a property that a frame or form shows.
const PAGE: i64 = 4;
const PROJECT: i64 = 14;
const FRAME_ITSELF: i64 = 21;
const FORM_ITSELF: i64 = 51;
const COLUMN: i64 = 53;
/// Properties of pages: the form, the name, the description, the next and the previous one, plant and location.
const FORM: u16 = 11015;
const NAME: i64 = 11000;
const DESCRIPTION: i64 = 11011;
const NEXT: i64 = 11040;
const PREVIOUS: i64 = 11041;
const PLANT: i64 = 1140;
const LOCATION: i64 = 1240;
/// The number of sheets of the project; of a form its name, when it was created and changed.
const SHEETS: i64 = 10300;
const FORM_NAME: i64 = 18000;
const FORM_DATES: [i64; 2] = [14021, 14023];
/// Number of a column, that of the first one and how many digits they have.
const COLUMN_NUMBER: i64 = 19005;
const FIRST_COLUMN: u16 = 12025;
const DIGITS: u16 = 12029;
const DATES: [i64; 7] = [11021, 11024, 11074, 10021, 10023, 10027, 10058];
/// Forms begin above the title block of the sheet.
const TITLE_BLOCK: f64 = 20.0;
/// Lines this short are none, in mm.
const NOTHING: f64 = 1e-6;
/// Height of a line of text in a box by that of its letters.
const LINE: f64 = 1.32;
/// Values of pages the project has a property for.
const VALUES: [(u16, &str); 5] = [(11030, "page.drawing_number"), (11021, "page.created"), (11022, "page.edited_by"), (11080, "page.checked_by"), (11059, "page.note")];

/// Property of the source and a text of a frame: who has it, its number and index.
type Shown = (i64, i64, i64);

/// The placeholder of the program for a property.
fn placeholder(source: i64, property: i64) -> Option<String> {
    let own = match (source, property) {
        (PAGE, NAME) => "{page.name}",
        (PAGE, NEXT) => "{page.next}",
        (PAGE, PREVIOUS) => "{page.previous}",
        (PROJECT, 10011) => "{project.description}",
        (PROJECT, 10015) => "{company}",
        (PROJECT, SHEETS) => "{sheets}",
        (PAGE, p) => return VALUES.iter().find(|v| i64::from(v.0) == p).map(|v| format!("{{prop:{}}}", v.1)),
        _ => return None,
    };
    Some(own.into())
}

fn key(of: Shown) -> String {
    format!("eplan.{}.{}.{}", of.0, of.1, of.2)
}

/// The date of a Unix time as the source shows it.
pub(crate) fn date(text: &str) -> String {
    let day = text.trim().parse().ok().map(openecraft_parts::date_from_unix).unwrap_or_default();
    match day.split('-').collect::<Vec<_>>()[..] {
        [y, m, d] => format!("{d}.{m}.{y}"),
        _ => String::new(),
    }
}

fn shown(p: &Placeholder) -> Option<Shown> {
    Some((p.source?, p.property?, p.index))
}

fn text_at(p: &Placeholder, text: String) -> Text {
    Text { pos: p.pos, text, height: p.height, on_paper: false, angle: p.angle, anchor: p.anchor, color: None, bold: false, italic: false, of: None }
}

/// The number of a property of a frame, if it is one in this range.
fn number(form: &Form, id: u16, range: std::ops::RangeInclusive<u32>) -> Option<Result<u32, String>> {
    let text = form.fields.iter().find(|f| f.0 == id).map(|f| f.2.trim()).filter(|t| !t.is_empty())?;
    Some(text.parse().ok().filter(|n| range.contains(n)).ok_or_else(|| text.to_string()))
}

fn first_column(form: &Form) -> u32 {
    number(form, FIRST_COLUMN, 0..=100_000).and_then(Result::ok).unwrap_or(0)
}

/// The number of the column a text of a frame is in.
fn column(form: &Form, x: f64) -> String {
    let (mut right, widths) = (form.columns.0, &form.columns.1);
    let i = widths.iter().take(widths.len().saturating_sub(1)).take_while(|w| {
        right += **w;
        x > right
    });
    let digits = number(form, DIGITS, 1..=12).and_then(Result::ok).unwrap_or(1) as usize;
    format!("{:0digits$}", first_column(form) + i.count() as u32)
}

/// Something drawn, on a sheet.
enum Drawn {
    Shape(model::Shape),
    Text(model::Text),
    Image(Image),
}

impl<'a> Import<'a> {
    pub(super) fn drawing(&mut self) {
        let project = self.project;
        // Values of texts with a box: the frame shows those of the page where one of them is cut.
        let mut cut: HashMap<String, BTreeSet<Shown>> = HashMap::new();
        let mut used: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (id, page) in project.pages.iter() {
            let Some(&sheet) = self.sheets.get(&id) else { continue };
            let height = self.sheet_height(Some(id));
            let drawing = self.graphics.page(id, &Default::default());
            for l in &drawing.left_out {
                let (kind, text, place) = match l {
                    LeftOut::HiddenLayer => (LossKind::Note, "drawing on a layer that is not shown", String::new()),
                    LeftOut::Class(c) => (LossKind::Missing, "drawing of an unknown kind", c.to_string()),
                    LeftOut::SymbolWithoutVariant => (LossKind::Missing, "symbol without a function whose variant is not in the project", self.sheet_name(Some(id))),
                    LeftOut::UnreadableBlock(..) => (LossKind::Missing, "block of a drawing that is not readable", self.sheet_name(Some(id))),
                    LeftOut::MissingPicture(p) => (LossKind::Missing, "picture that is not in the archive", p.clone()),
                };
                self.find(kind, text, place);
            }
            for item in drawing.items {
                self.draw(sheet, &item.moved((0.0, 0.0), page.scale), height);
            }
            for t in self.graphics.evaluated(id) {
                self.draw(sheet, &Item::Text(t), height);
            }
            self.form(sheet, id, page, height);
            let fields = self.page_props(id).fields(TEXTS);
            for (property, name) in VALUES {
                let v = self.page_text(property.into(), fields.text(property));
                if !v.is_empty() {
                    self.out.pages[sheet].title_block.insert(name.into(), v);
                }
            }
            let name = self.frame_name(id);
            let Some(values) = self.with_frame(&name, |f| self.frame_values(f, id, page)) else {
                self.find(LossKind::Missing, "frame of a sheet that is not in the project", name);
                continue;
            };
            let first = used.len();
            used.entry(name.clone()).or_insert((0, first)).0 += 1;
            let target = &mut self.out.pages[sheet];
            target.frame = name.clone();
            target.source.insert("eplan.normblatt".into(), name.as_str().into());
            for (of, value, is_cut) in values {
                target.source.insert(key(of), value.into());
                if is_cut {
                    cut.entry(name.clone()).or_default().insert(of);
                }
            }
        }
        for name in used.keys() {
            let of_page = cut.remove(name).unwrap_or_default();
            if let Some((frame, odd)) = self.with_frame(name, |f| self.frame(f, &of_page)) {
                self.out.frames.insert(name.clone(), frame);
                for o in odd {
                    self.find(LossKind::Different, "number of a column that cannot be read, the usual one taken", o);
                }
            }
        }
        self.out.default_frame = used.into_iter().max_by_key(|(_, (n, first))| (*n, std::cmp::Reverse(*first))).map(|u| u.0).unwrap_or_default();
    }

    fn draw(&mut self, sheet: usize, item: &Item, height: f64) {
        let target = self.drawn(item, height);
        let page = &mut self.out.pages[sheet];
        match target {
            Some(Drawn::Shape(s)) => page.shapes.push(s),
            Some(Drawn::Text(t)) => page.texts.push(t),
            Some(Drawn::Image(i)) => page.images.push(i),
            None if matches!(item, Item::Picture(..)) => self.find(LossKind::Missing, "picture that is not in the archive", ""),
            None => {}
        }
    }

    /// `None` for what is not visible.
    fn drawn(&self, item: &Item, height: f64) -> Option<Drawn> {
        let to = |p: (f64, f64)| (r2(p.0), r2(height - p.1));
        let (shape, style) = match item {
            Item::Shape(shape, style) => (shape, style),
            Item::Text(t) => return (!t.text.trim().is_empty()).then(|| Drawn::Text(self.text(t, height))),
            Item::Picture([a, b], path) => {
                let name = path.rsplit('/').next().unwrap_or_default().to_string();
                let data = BASE64_STANDARD.encode(self.graphics.picture_file(path)?);
                return Some(Drawn::Image(Image { a: to((a.0.min(b.0), a.1.max(b.1))), b: to((a.0.max(b.0), a.1.min(b.1))), name, data }));
            }
        };
        let (kind, points) = match shape {
            Shape::Line([a, b]) => (((a.0 - b.0).hypot(a.1 - b.1) >= NOTHING).then_some("Line")?, vec![to(*a), to(*b)]),
            Shape::Path(l, closed) => {
                let mut points: Vec<_> = l.iter().map(|p| to(*p)).collect();
                if *closed && points.len() > 2 && points.first() == points.last() {
                    points.pop();
                }
                (if *closed { "Polygon" } else { "Polyline" }, points)
            }
            Shape::Arc { center, radius, from, to: end } if from == end => ("Circle", vec![to(*center), to((center.0 + radius, center.1))]),
            Shape::Arc { center, radius, from, to: end } => ("Polyline", arc(*center, *radius, *from, *end).into_iter().map(to).collect()),
        };
        let visible = points.len() > 1;
        visible.then(|| Drawn::Shape(model::Shape { kind: kind.into(), points, filled: style.filled, dashed: style.dash != Dash::None, width: style.width.filter(|&w| w > 0.0).unwrap_or(WIDTH), color: style.color, ..Default::default() }))
    }

    /// The form of a page that is evaluated: all others only have its name.
    fn form(&mut self, sheet: usize, id: u32, page: &Page, height: f64) {
        let name = self.page_props(id).fields(TEXTS).text(FORM).to_string();
        if name.is_empty() || page.kind.is_none() {
            return;
        }
        let Some(form) = self.graphics.form(&name, page.kind, TITLE_BLOCK) else {
            self.find(LossKind::Missing, "form of a sheet that is not in the project", name);
            return;
        };
        for item in &form.drawing.items {
            self.draw(sheet, item, height);
        }
        for p in &form.placeholders {
            let value = match (p.source, p.property) {
                (Some(FORM_ITSELF), Some(FORM_NAME)) => form.name.clone(),
                (Some(FORM_ITSELF), Some(of)) => {
                    let text = form.fields.iter().find(|f| i64::from(f.0) == of).map(|f| f.2.as_str()).unwrap_or_default();
                    if FORM_DATES.contains(&of) { date(text) } else { self.project.text(text) }
                }
                _ => shown(p).and_then(|of| self.value(of, id, page, None)).unwrap_or_default(),
            };
            self.draw(sheet, &Item::Text(text_at(p, value)), height);
        }
    }

    fn page_text(&self, property: i64, text: &str) -> String {
        if DATES.contains(&property) { date(text) } else { self.project.text(text) }
    }

    /// The value a frame or form shows on a page; `None` where it is not known what it is.
    fn value(&self, (source, property, index): Shown, id: u32, page: &Page, frame: Option<&Form>) -> Option<String> {
        let sheet = |step: isize| self.sheets.get(&id).and_then(|i| self.out.pages.get(i.checked_add_signed(step)?)).map(|p| p.full_name()).unwrap_or_default();
        let signed = |sign: char, name: &str| if name.is_empty() { String::new() } else { format!("{sign}{name}") };
        Some(match (source, property) {
            (PAGE, NAME) => page.number.clone(),
            (PAGE, DESCRIPTION) => page.title.trim_end().to_string(),
            (PAGE, NEXT) => sheet(1),
            (PAGE, PREVIOUS) => sheet(-1),
            (PAGE, PLANT) => signed('=', &page.plant),
            (PAGE, LOCATION) => signed('+', &page.location),
            (PAGE, _) => {
                let entries = self.page_props(id).entries(TEXTS);
                let text = entries.iter().find(|e| i64::from(e.0) == property && i64::from(e.1) == index).map(|e| e.2).unwrap_or_default();
                self.page_text(property, text)
            }
            (PROJECT, LICENSE) => return None,
            (PROJECT, _) => match self.project.info.get(&property.to_string()).filter(|t| !t.is_empty()) {
                Some(text) => self.page_text(property, text),
                None if property == SHEETS => self.project.pages.len().to_string(),
                None => String::new(),
            },
            (FRAME_ITSELF, _) => {
                let text = frame?.fields.iter().find(|f| i64::from(f.0) == property && i64::from(f.1) == index);
                text.map(|f| self.project.text(&f.2)).unwrap_or_default()
            }
            _ => return None,
        })
    }

    /// What a frame shows on a page and the program has no placeholder for, and whether it is cut there: a box holds
    /// some lines only.
    fn frame_values(&self, frame: &Form, id: u32, page: &Page) -> Vec<(Shown, String, bool)> {
        let mut out = Vec::new();
        for p in &frame.placeholders {
            let Some(of) = shown(p).filter(|of| of.0 != COLUMN) else { continue };
            if p.frame.is_none() && placeholder(of.0, of.1).is_some() {
                continue;
            }
            let Some(value) = self.value(of, id, page, Some(frame)) else { continue };
            let most = p.frame.map_or(usize::MAX, |(_, height)| ((height + 0.05) / (LINE * if p.height > 0.0 { p.height } else { 2.5 })).max(1.0) as usize);
            let is_cut = value.lines().count() > most;
            let value = if is_cut { value.lines().take(most).collect::<Vec<_>>().join("\n") } else { value };
            if !value.is_empty() {
                out.push((of, value, is_cut));
            }
        }
        out
    }

    /// The drawing of a frame, and numbers of its columns that are none.
    fn frame(&self, form: &Form, cut: &BTreeSet<Shown>) -> (Frame, Vec<String>) {
        let height = form.size.map_or(super::A3, |s| s.1);
        let (width, own_height) = form.size.unwrap_or_default();
        let mut out = Frame { name: form.name.clone(), width, height: own_height, columns: Some((form.columns.0, form.columns.1.clone(), first_column(form))), ..Default::default() };
        let texts = form.placeholders.iter().filter_map(|p| {
            let of = shown(p)?;
            let text = match (of.0, of.1) {
                (COLUMN, COLUMN_NUMBER) => column(form, p.pos.0),
                _ => placeholder(of.0, of.1).filter(|_| !cut.contains(&of)).unwrap_or_else(|| format!("{{prop:import.{}}}", key(of))),
            };
            Some(Item::Text(text_at(p, text)))
        });
        for item in form.drawing.items.iter().cloned().chain(texts) {
            match self.drawn(&item, height) {
                Some(Drawn::Shape(s)) => out.shapes.push(s),
                Some(Drawn::Text(t)) => out.texts.push(t),
                Some(Drawn::Image(i)) => out.images.push(i),
                None => {}
            }
        }
        let odd = [(FIRST_COLUMN, 0..=100_000), (DIGITS, 1..=12)].into_iter().filter_map(|(id, range)| number(form, id, range)?.err()).map(|t| format!("{}: {t}", form.name)).collect();
        (out, odd)
    }
}
