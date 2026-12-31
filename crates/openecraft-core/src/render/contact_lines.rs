//! The lines above and below a contact image, whatever its form: the place of the device's own symbol and the
//! numbers and types of its first two parts (roadmap F07.6).

use super::*;

/// A line of text, with the symbol it refers to.
pub(super) struct Line {
    text: String,
    /// Page and symbol it leads to.
    target: Option<(usize, u64)>,
}

/// The lines of a contact image, from top to bottom.
#[derive(Default)]
pub(super) struct Lines {
    above: Vec<Line>,
    below: Vec<Line>,
}

fn pitch(size: f32) -> f32 {
    CONTACT_ROW * (size / SMALL_SIZE).max(1.0)
}

impl Lines {
    /// The lines the options of the image of the symbol `s` ask for; a part or type the device has not gives none.
    pub(super) fn of(prj: &Project, page_i: usize, s: &SymbolInst, o: &ContactImageOptions) -> Lines {
        let mut lines = Lines::default();
        if o.own_reference {
            lines.above.push(Line { text: crate::frame::reference(prj, page_i, s.pos), target: Some((page_i, s.id)) });
        }
        let parts = prj.devices.get(&s.tag).map(|d| d.parts.as_slice()).unwrap_or_default();
        for (i, number, kind) in [(0, o.first_part, o.first_type), (1, o.second_part, o.second_type)] {
            let Some(part) = parts.get(i).filter(|p| !p.number.is_empty()) else { continue };
            let type_number = || parts::find_part(prj, None, &part.number).map(|p| p.type_number.clone()).unwrap_or_default();
            for (place, text) in [(number, part.number.clone()), (kind, if kind == ContactImageLine::Hidden { String::new() } else { type_number() })] {
                let list = match place {
                    ContactImageLine::Hidden => continue,
                    ContactImageLine::Above => &mut lines.above,
                    ContactImageLine::Below => &mut lines.below,
                };
                if !text.is_empty() {
                    list.push(Line { text, target: None });
                }
            }
        }
        lines
    }

    /// Height of the lines above and below at a text height.
    pub(super) fn heights(&self, size: f32) -> (f32, f32) {
        (self.above.len() as f32 * pitch(size), self.below.len() as f32 * pitch(size))
    }

    /// Each line with its middle, around the area `image` of the image itself.
    fn placed(&self, image: R, size: f32) -> impl Iterator<Item = (P, &Line)> {
        let (x, step) = (image.center().x, pitch(size));
        let top = image.min.y - self.above.len() as f32 * step;
        let above = self.above.iter().enumerate().map(move |(i, l)| (p(x, top + (i as f32 + 0.5) * step), l));
        above.chain(self.below.iter().enumerate().map(move |(i, l)| (p(x, image.max.y + (i as f32 + 0.5) * step), l)))
    }

    /// The area `image` with the lines.
    pub(super) fn around(&self, image: R, size: f32) -> R {
        let mut area = image;
        for (q, line) in self.placed(image, size) {
            let half = p(text_width(&line.text, size).max(row_text_width(&line.text) * size / SMALL_SIZE) / 2.0, pitch(size) / 2.0);
            area.extend(q - half);
            area.extend(q + half);
        }
        area
    }

    pub(super) fn draw(&self, d: &mut dyn Draw, prj: &Project, export: bool, at: Option<&ArrangedText>, image: &ContactImage, ink: Ink) {
        let size = image.size;
        for (q, line) in self.placed(image.area(), size) {
            match line.target {
                Some((page, id)) => contact_rows::draw_reference(d, prj, export, at, q, &(line.text.clone(), page, id), size, Anchor::Center),
                None => arranged_text(d, prj, export, at, q, &line.text, size, Anchor::Center, VAnchor::Middle, ink),
            }
        }
    }
}
