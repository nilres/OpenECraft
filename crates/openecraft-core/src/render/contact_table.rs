//! The contact image as a ruled table: a column per kind of contact with its heading and the
//! cross references below it; contacts not placed yet stand there by their connection points.

use super::*;

/// The least size of a cell: the contact that heads it fits.
const MIN_CELL: P = P { x: 7.0, y: 3.0 };

/// The columns of a table (its lines when it is turned) and the size of its cells.
pub(super) struct Table<'a> {
    columns: Vec<(ContactKind, &'a str, Vec<&'a ContactRow>)>,
    /// Entries of the longest column.
    entries: usize,
    cell: P,
    upright: bool,
}

fn cell_text(row: &ContactRow) -> std::borrow::Cow<'_, str> {
    match &row.reference {
        Some((text, ..)) => text.as_str().into(),
        None => format!("{}/{}", row.left, row.right).into(),
    }
}

impl<'a> Table<'a> {
    /// Main contacts (only if there are any), normally open and normally closed contacts; a
    /// changeover contact is listed in both of the last two.
    pub(super) fn of(rows: &'a [ContactRow], o: &'a ContactImageOptions, size: f32) -> Table<'a> {
        let column = |kind: ContactKind, heading: &'a str| {
            let of = |r: &&ContactRow| r.kind.base() == kind || (r.kind.base() == ContactKind::Changeover && kind != ContactKind::MainNo);
            (kind, heading.trim(), rows.iter().filter(|r| r.symbol.is_none()).filter(of).collect::<Vec<_>>())
        };
        let mut columns = vec![column(ContactKind::MainNo, &o.main_heading), column(ContactKind::No, &o.no_heading), column(ContactKind::Nc, &o.nc_heading)];
        if columns[0].2.is_empty() {
            columns.remove(0);
        }
        let width = |t: &str| row_text_width(t) * size / SMALL_SIZE;
        let widest = columns.iter().map(|c| width(c.1)).chain(rows.iter().map(|r| width(&cell_text(r)))).fold(0.0, f32::max);
        let cell = p((widest + 1.5).max(MIN_CELL.x), size * MIN_CELL.y / SMALL_SIZE.min(size));
        let mut table = Table { entries: columns.iter().map(|c| c.2.len()).max().unwrap_or(0).max(1), columns, cell, upright: o.upright };
        let (x, y) = table.grid();
        table.cell = p(cell.x.max(o.table_width / x as f32), cell.y.max(o.table_height / y as f32));
        table
    }

    /// Cells in X and Y, the headings included.
    fn grid(&self) -> (usize, usize) {
        if self.upright { (self.entries + 1, self.columns.len()) } else { (self.columns.len(), self.entries + 1) }
    }

    fn size(&self) -> P {
        let (x, y) = self.grid();
        p(x as f32 * self.cell.x, y as f32 * self.cell.y)
    }

    /// Middle of the cell of entry `i` of a column, 0 is its heading.
    fn cell_at(&self, origin: P, column: usize, i: usize) -> P {
        let (x, y) = if self.upright { (i, column) } else { (column, i) };
        origin + p((x as f32 + 0.5) * self.cell.x, (y as f32 + 0.5) * self.cell.y)
    }

    /// Area of the table with its top left corner at `origin`.
    pub(super) fn bounds(&self, origin: P) -> R {
        R::from_points(origin, origin + self.size())
    }
}

/// Where the table of a symbol is drawn when it is not placed by hand: below an upright
/// symbol right of its connection points, below the middle of a turned one, or at the
/// bottom of the page in the column of the symbol.
pub(super) fn origin(prj: &Project, page_i: usize, def: &SymbolDef, s: &SymbolInst, rows: &[ContactRow], o: &ContactImageOptions) -> P {
    let size = Table::of(rows, o, SMALL_SIZE).size();
    let bounds = s.bounds(def);
    match s.contact_image_place.unwrap_or(prj.xref.contact_image_place) {
        ContactImagePlace::Symbol | ContactImagePlace::None => {
            let x = if s.rot.is_multiple_of(2) { pins_right(def, s) + 1.5 } else { bounds.center().x };
            p(x, bounds.max.y + 1.5)
        }
        ContactImagePlace::PageBottom => {
            let bottom = crate::frame::of_page(prj, page_i).area().max.y;
            p(bounds.center().x - size.x / 2.0, bottom - 1.0 - size.y)
        }
    }
}

/// Draws the table in the settings of its arrangement entry `at`.
pub(super) fn draw(d: &mut dyn Draw, prj: &Project, export: bool, at: Option<&ArrangedText>, image: &ContactImage, ink: Ink) {
    let (o, size) = (image.origin + image.shift, image.size);
    let table = Table::of(&image.rows, &image.style.options, size);
    let layer = at.map(|a| a.text.layer.as_str()).filter(|l| !l.is_empty());
    let line_ink = if ink == Ink::Text { Ink::Line } else { ink };
    let (all, (nx, ny)) = (table.size(), table.grid());
    d.layer(layer);
    for i in 0..=nx {
        let x = o.x + i as f32 * table.cell.x;
        d.line(p(x, o.y), p(x, o.y + all.y), 0.18, line_ink, false);
    }
    for i in 0..=ny {
        let y = o.y + i as f32 * table.cell.y;
        d.line(p(o.x, y), p(o.x + all.x, y), 0.18, line_ink, false);
    }
    for (i, (kind, heading, _)) in table.columns.iter().enumerate() {
        if heading.is_empty() {
            contact_rows::mirror_glyph(d, table.cell_at(o, i, 0), *kind, false, line_ink);
        }
    }
    d.layer(None);
    for (i, (_, heading, rows)) in table.columns.iter().enumerate() {
        if !heading.is_empty() {
            arranged_text(d, prj, export, at, table.cell_at(o, i, 0), heading, size, Anchor::Center, VAnchor::Middle, ink);
        }
        for (j, row) in rows.iter().enumerate() {
            let q = table.cell_at(o, i, j + 1);
            match &row.reference {
                Some(reference) => contact_rows::draw_reference(d, prj, export, contact_rows::underlined(at, row, &image.style.options).as_ref(), q, reference, size, Anchor::Center),
                None => arranged_text(d, prj, export, at, q, &cell_text(row), size, Anchor::Center, VAnchor::Middle, if ink == Ink::Text { Ink::FrameText } else { ink }),
            }
        }
    }
}
