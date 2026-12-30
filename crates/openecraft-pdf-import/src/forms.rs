//! Puts what is drawn alike on many pages into a common frame, and texts there that change into its
//! fields, so that a frame and title block are held once and not on each page.
//!
//! A page gets a frame only when it has all of its parts, else the frame would draw something the page
//! does not show. Bold, italic and stretched texts stay on the page, a frame draws them plain.

use openecraft_import::model::{Frame, Image, Page, Shape, Source, Text};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Pages a frame is for, and their share a part has to be on.
const PAGES: usize = 3;
const SHARE: f64 = 0.3;
/// Coordinates this close are one.
const NEAR: f64 = 0.05;
const STRETCHED: f64 = 0.03;
const SMALLEST: f64 = 0.8;

/// The coordinates of all pages of a size, close ones as one: copies of a drawing differ in their last digits.
struct Coordinates(Vec<f64>);

impl Coordinates {
    fn of(pages: &[&Page]) -> Coordinates {
        let points = pages.iter().flat_map(|p| p.shapes.iter().flat_map(|s| s.points.iter().copied()).chain(p.texts.iter().map(|t| t.at)).chain(p.images.iter().flat_map(|i| [i.a, i.b])));
        let mut all: Vec<f64> = points.flat_map(|p| [p.0, p.1]).collect();
        all.sort_by(f64::total_cmp);
        let mut first = f64::MIN;
        all.retain(|v| {
            let next = v - first > NEAR;
            if next {
                first = *v;
            }
            next
        });
        Coordinates(all)
    }

    fn at(&self, p: (f64, f64)) -> (usize, usize) {
        let k = |v: f64| self.0.partition_point(|c| *c <= v);
        (k(p.0), k(p.1))
    }

    fn shape(&self, s: &Shape) -> Option<String> {
        let drawn = matches!(s.kind.as_str(), "Line" | "Rect" | "Polyline" | "Polygon" | "Circle");
        let points: Vec<_> = s.points.iter().map(|p| self.at(*p)).collect();
        drawn.then(|| format!("{} {points:?} {} {} {:.3} {:?}", s.kind, s.filled, s.dashed, s.width, s.color))
    }

    /// The place and style of a text a frame draws as the page does.
    fn text(&self, t: &Text) -> Option<String> {
        let plain = !t.bold && !t.italic && t.link.is_empty() && (t.width_factor - 1.0).abs() <= STRETCHED && t.size >= SMALLEST && !t.text.contains('{') && !t.text.trim().is_empty();
        plain.then(|| format!("text {:?} {:.2} {:.1} {:?}", self.at(t.at), t.size, t.angle, t.color))
    }

    fn image(&self, i: &Image) -> String {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        i.data.hash(&mut h);
        format!("image {:?} {:?} {:x}", self.at(i.a), self.at(i.b), h.finish())
    }
}

/// The parts of a page by what they look like: the first shape, text or picture of each.
#[derive(Default)]
struct Parts {
    shapes: HashMap<String, usize>,
    texts: HashMap<String, usize>,
    images: HashMap<String, usize>,
    /// The texts at each place.
    places: BTreeMap<String, Vec<usize>>,
}

impl Parts {
    fn of(p: &Page, c: &Coordinates) -> Parts {
        let mut out = Parts::default();
        for (k, s) in p.shapes.iter().enumerate() {
            if let Some(key) = c.shape(s) {
                out.shapes.entry(key).or_insert(k);
            }
        }
        for (k, t) in p.texts.iter().enumerate() {
            if let Some(place) = c.text(t) {
                out.texts.entry(format!("{place} {}", t.text)).or_insert(k);
                out.places.entry(place).or_default().push(k);
            }
        }
        for (k, i) in p.images.iter().enumerate() {
            out.images.entry(c.image(i)).or_insert(k);
        }
        out
    }

    fn keys(&self) -> impl Iterator<Item = &String> {
        self.shapes.keys().chain(self.texts.keys()).chain(self.images.keys())
    }

    fn has(&self, key: &String) -> bool {
        self.shapes.contains_key(key) || self.texts.contains_key(key) || self.images.contains_key(key)
    }
}

type Value = fn(&Page) -> String;

/// What a frame can show of a page.
const VALUES: [(&str, Value); 7] = [
    ("{page.description}", |p| p.title.clone()),
    ("{page.name}", |p| p.name.clone()),
    ("{page.function}", |p| p.function.clone()),
    ("{page.location}", |p| p.location.clone()),
    ("{prop:page.created_by}", |p| p.title_block.get("page.created_by").cloned().unwrap_or_default()),
    ("{prop:page.created}", |p| p.title_block.get("page.created").cloned().unwrap_or_default()),
    ("{prop:import.pdf.file}", |p| p.source.get("pdf.file").and_then(|v| v.as_str()).unwrap_or_default().to_string()),
];

/// `Sheet: 2/3`, `Sheet: 3/3` → `Sheet: {page.name}/3`, when just one such text fits all pages.
fn field(texts: &[&str], pages: &[&Page]) -> Option<String> {
    VALUES.iter().find_map(|(name, value)| {
        let mut fits: Option<BTreeSet<String>> = None;
        for (t, p) in texts.iter().zip(pages) {
            let v = value(p);
            let v = v.trim();
            if v.is_empty() {
                return None;
            }
            // `aa` may be found at each letter of `aaa`.
            let here: BTreeSet<String> = t.char_indices().filter(|(i, _)| t[*i..].starts_with(v)).map(|(i, _)| format!("{}\0{}", &t[..i], &t[i + v.len()..])).collect();
            fits = Some(match fits {
                None => here,
                Some(f) => f.intersection(&here).cloned().collect(),
            });
        }
        let fits = fits?;
        let one = fits.first().filter(|f| fits.len() == 1 && !f.contains(['{', '}']))?;
        Some(one.replace('\0', name))
    })
}

fn black<T>(c: Option<T>, black: T) -> Option<T> {
    // A frame has a colour of its own.
    Some(c.unwrap_or(black))
}

fn on_frame(t: &Text, text: String) -> Text {
    Text { text, color: black(t.color, [0; 3]), width_factor: 1.0, ..t.clone() }
}

fn keep<T>(list: &mut Vec<T>, away: &HashSet<usize>) {
    let mut k = 0;
    list.retain(|_| {
        k += 1;
        !away.contains(&(k - 1))
    });
}

/// Makes the frames of all pages of one size; the pages that have one.
pub fn share(src: &mut Source) -> usize {
    let mut by_frame: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (k, p) in src.pages.iter().enumerate() {
        by_frame.entry(p.frame.clone()).or_default().push(k);
    }
    let mut shared = 0;
    for (sheet, pages) in by_frame.into_iter().filter(|b| b.1.len() >= PAGES) {
        let all: Vec<&Page> = pages.iter().map(|k| &src.pages[*k]).collect();
        let coordinates = Coordinates::of(&all);
        let parts: Vec<Parts> = all.iter().map(|p| Parts::of(p, &coordinates)).collect();
        let mut count: HashMap<&String, usize> = HashMap::new();
        for key in parts.iter().flat_map(Parts::keys) {
            *count.entry(key).or_default() += 1;
        }
        let least = (SHARE * pages.len() as f64).max(PAGES as f64);
        let mut sets: BTreeMap<BTreeSet<&String>, usize> = BTreeMap::new();
        for p in &parts {
            let set: BTreeSet<&String> = p.keys().filter(|k| count[*k] as f64 >= least).collect();
            if !set.is_empty() {
                *sets.entry(set).or_default() += 1;
            }
        }
        // Each page takes the largest set it has all of.
        let mut sets: Vec<BTreeSet<&String>> = sets.into_iter().filter(|s| s.1 >= PAGES).map(|s| s.0).collect();
        sets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let chosen: Vec<Option<usize>> = parts.iter().map(|p| sets.iter().position(|s| s.iter().all(|k| p.has(k)))).collect();
        let size = src.frames.get(&sheet).map_or((0.0, 0.0), |f| (f.width, f.height));
        for (n, set) in sets.iter().enumerate() {
            let on: Vec<usize> = (0..pages.len()).filter(|i| chosen[*i] == Some(n)).collect();
            if on.len() < PAGES {
                continue;
            }
            let name = format!("{sheet} ({})", n + 1);
            let first = &src.pages[pages[on[0]]];
            let of = |map: &HashMap<String, usize>| map.iter().filter(|m| set.contains(m.0)).map(|m| *m.1).collect::<BTreeSet<usize>>();
            let mut frame = Frame { name: name.clone(), width: size.0, height: size.1, ..Frame::default() };
            frame.shapes = of(&parts[on[0]].shapes).into_iter().map(|k| &first.shapes[k]).map(|s| Shape { color: black(s.color, [0; 3]), ..s.clone() }).collect();
            frame.texts = of(&parts[on[0]].texts).into_iter().map(|k| &first.texts[k]).map(|t| on_frame(t, t.text.clone())).collect();
            frame.images = of(&parts[on[0]].images).into_iter().map(|k| first.images[k].clone()).collect();
            let mut away: Vec<HashSet<usize>> = on.iter().map(|i| of(&parts[*i].texts).into_iter().collect()).collect();
            // Places with just one further text on each page.
            let others = |j: usize, place: &String| {
                let mut rest = parts[on[j]].places.get(place)?.iter().filter(|k| !away[j].contains(k));
                rest.next().copied().filter(|_| rest.next().is_none())
            };
            let fields: Vec<Vec<usize>> = parts[on[0]].places.keys().filter_map(|p| (0..on.len()).map(|j| others(j, p)).collect::<Option<Vec<_>>>()).collect();
            let mut values: Vec<(usize, String, String)> = Vec::new();
            for f in fields {
                let list: Vec<&Page> = on.iter().map(|i| &src.pages[pages[*i]]).collect();
                let texts: Vec<&str> = f.iter().zip(&list).map(|(k, p)| p.texts[*k].text.as_str()).collect();
                if texts.iter().all(|t| *t == texts[0]) {
                    continue;
                }
                let text = field(&texts, &list).unwrap_or_else(|| {
                    let key = format!("pdf.field_{}_{}", n + 1, values.iter().map(|v| &v.1).collect::<BTreeSet<_>>().len() + 1);
                    values.extend(texts.iter().enumerate().map(|(j, t)| (j, key.clone(), t.to_string())));
                    format!("{{prop:import.{key}}}")
                });
                frame.texts.push(on_frame(&list[0].texts[f[0]], text));
                for (j, k) in f.into_iter().enumerate() {
                    away[j].insert(k);
                }
            }
            let shapes: Vec<HashSet<usize>> = on.iter().map(|i| of(&parts[*i].shapes).into_iter().collect()).collect();
            let images: Vec<HashSet<usize>> = on.iter().map(|i| of(&parts[*i].images).into_iter().collect()).collect();
            for (j, key, text) in values {
                src.pages[pages[on[j]]].source.insert(key, json!(text));
            }
            for (j, i) in on.iter().enumerate() {
                let p = &mut src.pages[pages[*i]];
                keep(&mut p.shapes, &shapes[j]);
                keep(&mut p.texts, &away[j]);
                keep(&mut p.images, &images[j]);
                p.frame = name.clone();
            }
            shared += on.len();
            src.frames.insert(name, frame);
        }
    }
    let used: HashSet<&String> = src.pages.iter().map(|p| &p.frame).collect();
    src.frames.retain(|name, _| used.contains(name));
    shared
}

#[cfg(test)]
mod tests;
