//! Editor of a drawn report form (Forms › Report forms › Own drawn form): the page
//! graphics and the row drawing on a preview of the report page with its first rows.

use super::forms_ui::{add_buttons, drag, draw_handles, image_outlines, item_list, item_properties, load_pictures, mark_selected, pick, Edit, FormsUi};
use crate::editor::{EguiDraw, Palette};
use egui::{vec2, RichText, Sense, Stroke};
use openecraft_core::forms::{self, FormItem, FormLayout};
use openecraft_core::geom::{p, P};
use openecraft_core::model::report_blocks::{PageTable, RowKind, RowMark};
use openecraft_core::model::Project;
use openecraft_core::table::Table;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::row_menu;

/// The drawing of a form the editor changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LayoutArea {
    #[default]
    Page,
    Row,
    /// Of a heading, by its level.
    Heading(usize),
    /// Of sums, by their level.
    Sum(usize),
}

impl LayoutArea {
    /// Its elements; none for a drawing the form does not have.
    pub fn items(self, layout: &FormLayout) -> Option<&Vec<FormItem>> {
        match self {
            LayoutArea::Page => Some(&layout.header),
            LayoutArea::Row => Some(&layout.row),
            LayoutArea::Heading(level) => layout.headings.get(level).map(|r| &r.items),
            LayoutArea::Sum(level) => layout.sums.get(level).map(|r| &r.items),
        }
    }

    fn items_mut(self, layout: &mut FormLayout) -> Option<&mut Vec<FormItem>> {
        match self {
            LayoutArea::Page => Some(&mut layout.header),
            LayoutArea::Row => Some(&mut layout.row),
            LayoutArea::Heading(level) => layout.headings.get_mut(level).map(|r| &mut r.items),
            LayoutArea::Sum(level) => layout.sums.get_mut(level).map(|r| &mut r.items),
        }
    }

    /// Where its elements stand in the preview `t`, whose headings come first and whose sums last.
    fn offset(self, layout: &FormLayout, t: &PageTable) -> P {
        let mut at = layout.first_row;
        if self == LayoutArea::Page {
            return p(0.0, 0.0);
        }
        for mark in &t.marks {
            let here = match mark.kind {
                RowKind::Row => LayoutArea::Row,
                RowKind::Heading => LayoutArea::Heading(mark.level as usize),
                RowKind::Sum => LayoutArea::Sum(mark.level as usize),
            };
            if here == self {
                return at;
            }
            let own = if mark.kind == RowKind::Row { None } else { layout.drawing(mark.kind == RowKind::Sum, mark.level) };
            at = at + own.and_then(|r| r.step).unwrap_or(layout.step);
        }
        at
    }
}

/// Adds the drawings of headings or sums up to `level` that the form does not have yet, to start from; `keys`: the
/// columns with their places.
pub fn add_drawings(layout: &mut FormLayout, sum: bool, level: usize, keys: &[(f32, &str)]) {
    let width = forms::items_bounds(&layout.row).map_or(180.0, |(a, b)| b.x - a.x);
    let row_h = layout.step.y.max(3.0);
    let list = if sum { &mut layout.sums } else { &mut layout.headings };
    while list.len() <= level {
        list.push(forms::starting_row(list.len(), width, row_h, if sum { keys } else { &[] }));
    }
}

/// The columns a row drawing names, with where their texts stand.
fn placed_columns<'a>(layout: &FormLayout, table: &'a Table) -> Vec<(f32, &'a str)> {
    let texts = |name: &str| layout.row.iter().find_map(|it| match it {
        FormItem::Text { pos, text, .. } if text.trim() == format!("{{{name}}}") => Some(pos.x - 1.2),
        _ => None,
    });
    table.header_keys().into_iter().skip(1).filter_map(|k| Some((texts(k)?, k))).collect()
}

/// `levels`: the headings of the form. Gives what changed.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)]
pub fn layout_editor(ui: &mut egui::Ui, fu: &mut FormsUi, prj: &Project, page: usize, layout: &mut FormLayout, levels: usize, table: &Table, title: &str) -> Edit {
    let mut edit = Edit::None;
    let area = openecraft_core::frame::of_page(prj, page).area();
    let size = p(area.width(), area.height());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Drawn form")).strong());
        ui.label(tr("Edit"));
        let before = fu.layout_area;
        ui.selectable_value(&mut fu.layout_area, LayoutArea::Page, tr("Page graphics"));
        ui.selectable_value(&mut fu.layout_area, LayoutArea::Row, tr("Row drawing"));
        for level in 0..levels.max(layout.headings.len()) {
            ui.selectable_value(&mut fu.layout_area, LayoutArea::Heading(level), tr_fmt!("Heading {}", level + 1)).on_hover_text(tr("The drawing of the headings of this level; {heading} is their text. The first click adds it"));
        }
        for level in 0..levels.max(layout.sums.len()).max(1) {
            ui.selectable_value(&mut fu.layout_area, LayoutArea::Sum(level), tr_fmt!("Sums {}", level + 1)).on_hover_text(tr("The drawing of the subtotals of this level; the first one is that of the total and the carried sums too. The first click adds it"));
        }
        if fu.layout_area != before {
            fu.select(None);
            let missing = match fu.layout_area {
                LayoutArea::Heading(level) if level >= layout.headings.len() => Some((false, level)),
                LayoutArea::Sum(level) if level >= layout.sums.len() => Some((true, level)),
                _ => None,
            };
            if let Some((sum, level)) = missing {
                let columns = placed_columns(layout, table);
                add_drawings(layout, sum, level, &columns);
                edit.clicked(true, "add_form_row_drawing");
            }
        }
        // Undone or another form: the drawing is gone.
        if fu.layout_area.items(layout).is_none() {
            fu.layout_area = LayoutArea::Row;
            fu.select(None);
        }
        let remove = matches!(fu.layout_area, LayoutArea::Heading(_) | LayoutArea::Sum(_)) && ui.button(tr("Remove")).on_hover_text(tr("Removes this drawing and those of the levels below it")).clicked();
        if remove {
            match fu.layout_area {
                LayoutArea::Heading(level) => layout.headings.truncate(level),
                LayoutArea::Sum(level) => layout.sums.truncate(level),
                _ => {}
            }
            fu.layout_area = LayoutArea::Row;
            fu.select(None);
            edit.clicked(true, "remove_form_row_drawing");
        }
        ui.separator();
        ui.label(tr("First row"));
        edit.changed(drag(ui, &mut layout.first_row.x, |d| d.speed(0.5).prefix("x ")).changed());
        edit.changed(drag(ui, &mut layout.first_row.y, |d| d.speed(0.5).prefix("y ")).changed());
        ui.label(tr("Next row"));
        edit.changed(drag(ui, &mut layout.step.x, |d| d.speed(0.5).prefix("x ")).on_hover_text(tr("Offset from one row to the next: downwards for lists, sideways for rows side by side")).changed());
        edit.changed(drag(ui, &mut layout.step.y, |d| d.speed(0.5).prefix("y ")).changed());
        let step = layout.step;
        let own = match fu.layout_area {
            LayoutArea::Heading(level) => layout.headings.get_mut(level),
            LayoutArea::Sum(level) => layout.sums.get_mut(level),
            _ => None,
        };
        if let Some(own) = own {
            ui.label(tr("After this row"));
            let mut to = own.step.unwrap_or(step);
            let mut moved = drag(ui, &mut to.x, |d| d.speed(0.5).prefix("x ")).changed();
            moved |= drag(ui, &mut to.y, |d| d.speed(0.5).prefix("y ")).changed();
            if moved {
                own.step = (to != step).then_some(to);
                edit.changed(true);
            }
        }
    });
    let extra = layout.headings.len() + layout.sums.len();
    let rows = table.rows.len().min(page_rows(layout, size).saturating_sub(extra).max(1));
    // The headings above the first rows, the sums below them, the innermost first.
    let mut marks: Vec<RowMark> = (0..layout.headings.len()).map(|level| RowMark { kind: RowKind::Heading, level: level as u8 }).collect();
    marks.extend((0..rows).map(|_| RowMark::default()));
    marks.extend((0..layout.sums.len()).rev().map(|level| RowMark { kind: RowKind::Sum, level: level as u8 }));
    let first = table.rows.first().cloned().unwrap_or_else(|| vec![String::new(); table.headers.len()]);
    let named = |text: String| first.iter().cloned().chain([text]).collect::<Vec<_>>();
    let mut preview: Vec<Vec<String>> = (0..layout.headings.len()).map(|level| named(tr_fmt!("Heading {}", level + 1))).collect();
    preview.extend(table.rows.iter().take(rows).cloned());
    preview.extend((0..layout.sums.len()).rev().map(|level| named(if level == 0 { tr("Total").to_string() } else { tr_fmt!("Sums {}", level + 1) })));
    let t = PageTable {
        marks,
        title: title.to_string(),
        headers: table.header_texts().into_iter().map(String::from).collect(),
        keys: table.header_keys().into_iter().map(String::from).collect(),
        rows: preview,
        ..Default::default()
    };
    // The preview: the whole drawing area of the page.
    let width = ui.available_width().clamp(400.0, 1400.0);
    let zoom = width / size.x;
    let (resp, painter) = ui.allocate_painter(vec2(width, size.y * zoom), Sense::click_and_drag());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 2.0, pal.paper);
    let origin = resp.rect.min;
    let area = fu.layout_area;
    let offset = area.offset(layout, &t);
    let items_origin = origin + vec2(offset.x, offset.y) * zoom;
    if let Some(items) = area.items_mut(layout) {
        edit.changed(pick(fu, &resp, ui, items, items_origin, zoom));
    }
    let all: Vec<FormItem> = layout.items().cloned().collect();
    load_pictures(ui.ctx(), fu, prj, &all);
    let mut d = EguiDraw { painter: &painter, origin, zoom, pal: &pal, force: None, mirror: None, textures: Some(&fu.textures), links: Vec::new() };
    forms::draw_layout(&mut d, layout, &t, prj, page, p(0.0, 0.0));
    let items = area.items(layout).unwrap_or(&layout.row);
    image_outlines(&painter, &pal, items, prj, items_origin, zoom);
    if let Some(item) = fu.selected().and_then(|i| items.get(i)) {
        let ctx = forms::Context { logo: prj.info.logo.as_ref(), page_type: None, value: &|text| text.to_string() };
        mark_selected(&painter, &pal, item, items_origin, zoom, &|s| forms::draw_items(s, std::slice::from_ref(item), p(0.0, 0.0), 1.0, &ctx));
    }
    draw_handles(ui, fu, items, (&painter, &pal), (items_origin, zoom), resp.hover_pos());
    if area != LayoutArea::Page {
        // Where the row drawing of the first row starts.
        painter.circle_stroke(items_origin, 4.0, Stroke::new(1.0, pal.selected));
    }
    ui.separator();
    let Some(items) = area.items_mut(layout) else { return edit };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(380.0);
            let first = table.header_keys().first().map(|k| format!("{{{k}}}")).unwrap_or_default();
            let mid = if area == LayoutArea::Page { size * 0.5 } else { p(20.0, 3.0) };
            if let Some(i) = add_buttons(ui, items, mid, match area {
                LayoutArea::Page => "{report}",
                LayoutArea::Row => &first,
                _ => "{heading}",
            }) {
                fu.select(Some(i));
                edit.clicked(true, "add_form_element");
            }
            let _parent = row_menu::within(("layout row", area));
            if let Some(i) = item_list(ui, "layoutitems", items, fu.selected()) {
                fu.select(Some(i));
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.set_width(330.0);
            edit.and(item_properties(ui, fu, items));
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.label(RichText::new(tr("Placeholders")).strong());
            ui.weak(tr("Click to add to the selected text."));
            egui::ScrollArea::vertical().id_salt("layoutph").max_height(240.0).show(ui, |ui| {
                let columns = table.header_keys().into_iter().zip(table.header_texts()).map(|(k, t)| (format!("{{{k}}}"), t.to_string()));
                let page = std::iter::once(("{report}".to_string(), tr("Report name (page heading)").to_string()));
                let common = forms::PLACEHOLDERS.iter().map(|(ph, meaning)| (ph.to_string(), tr(meaning).to_string()));
                let heading = matches!(area, LayoutArea::Heading(_) | LayoutArea::Sum(_)).then(|| ("{heading}".to_string(), tr("Text of the heading or of the sums").to_string()));
                for (ph, meaning) in heading.into_iter().chain(columns).chain(page).chain(common) {
                    ui.horizontal(|ui| {
                        if ui.link(RichText::new(&ph).monospace()).clicked() {
                            if let Some(FormItem::Text { text, .. }) = fu.selected().and_then(|i| items.get_mut(i)) {
                                text.push_str(&ph);
                                edit.clicked(true, "add_placeholder");
                            }
                        }
                        ui.weak(meaning);
                    });
                }
            });
        });
    });
    edit
}

/// Rows that fit the drawing area (at least one, at most 200).
pub fn page_rows(layout: &FormLayout, size: P) -> usize {
    let fits = |start: f32, step: f32, len: f32| if step > 0.01 { ((len - start) / step).floor().max(1.0) as usize } else { 200 };
    fits(layout.first_row.x, layout.step.x, size.x).min(fits(layout.first_row.y, layout.step.y, size.y)).clamp(1, 200)
}
