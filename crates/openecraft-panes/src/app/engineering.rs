//! Engineering windows: macros, terminal strips, PLC overview and marking.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use crate::editor::{EguiDraw, Palette};
use openecraft_core::macros::Macro;
use openecraft_core::properties::PropDef;
use openecraft_core::model::*;
use openecraft_core::ops::Clip;
use openecraft_core::render::{self, Draw, Ink};
use openecraft_core::marking::{self, Category, Column, Scheme};
use openecraft_core::{strips, symbols};
use egui::vec2;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct EngineeringUi {
    pub show_macros: bool,
    pub macro_filter: String,
    /// The macro list as the tree of the Insert center (`insert_center::macro_tree`).
    pub macro_tree: crate::insert_center::CatalogCache,
    /// Name of the selected macro.
    pub macro_sel: Option<String>,
    /// Placeholder values for the next insertion.
    pub macro_values: BTreeMap<String, String>,
    /// Macro waiting for its name (save dialog) and the variant to save it as.
    pub saving: Option<Macro>,
    /// Macro to insert once the question about its missing property definitions is answered.
    pub accepting: Option<(Macro, Vec<PropDef>)>,
    pub saving_variant: String,
    /// Variant of the selected macro.
    pub macro_variant: String,
    pub show_strips: bool,
    pub show_potentials: bool,
    pub strip: String,
    /// The tag typed for a new terminal strip (New terminal strip dialog).
    pub new_strip: Option<String>,
    pub show_plc: bool,
    pub card: String,
    pub show_revisions: bool,
    pub show_marking: bool,
}

pub enum MacroAction {
    Insert(usize),
    Delete(usize),
    DeleteVariant(usize, String),
    Export,
    Import,
    UpdateBoxes,
    GotoBox(usize, u64),
    SaveBox(usize, u64),
    RemoveBox(usize, u64),
}

/// Scaled drawing of a macro's items.
pub fn clip_preview(ui: &mut egui::Ui, prj: &Project, clip: &Clip, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 4.0, pal.paper);
    let b = clip.drawing_bounds().expand(4.0);
    if !b.is_valid() {
        return;
    }
    let zoom = ((size.x - 8.0) / b.width()).min((size.y - 8.0) / b.height()).min(4.0);
    let origin = resp.rect.center() - vec2(b.center().x, b.center().y) * zoom;
    let mut d = EguiDraw { painter: &painter, origin, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    for w in &clip.wires {
        d.line(w.a, w.b, render::WIRE_W, Ink::Wire, false);
    }
    for s in &clip.shapes {
        render::draw_shape(&mut d, s, Ink::Line);
    }
    for s in &clip.symbols {
        if let Some(def) = clip.symbol(prj,&s.sym) {
            render::draw_symbol(&mut d, &def, s, Ink::Line);
        }
    }
    for t in &clip.texts {
        d.text(t.pos, t.text.lines().next().unwrap_or(""), t.size, symbols::Anchor::Left, render::VAnchor::Middle, Ink::Text);
    }
}

/// Choice of the labeling scheme and editing of the project's own schemes; returns a column
/// to move (by its code) and the one to put it before, for `move_marking_column`.
pub fn scheme_editor(ui: &mut egui::Ui, s: &mut marking::Settings) -> Option<(String, Option<String>)> {
    let all = marking::schemes(s);
    let current = marking::scheme(s, None).unwrap_or_default();
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("marking_scheme").width(260.0).selected_text(&current.name).show_ui(ui, |ui| {
            for x in &all {
                if ui.selectable_label(x.name == current.name, &x.name).clicked() {
                    s.scheme = x.name.clone();
                }
            }
        });
        if ui.button(tr("Copy")).on_hover_text(tr("New project scheme from the selected one")).clicked() {
            let mut name = tr_fmt!("{} (copy)", current.name);
            while all.iter().any(|x| x.name == name) {
                name.push('+');
            }
            s.schemes.push(Scheme { name: name.clone(), ..current.clone() });
            s.scheme = name;
        }
        let own = s.schemes.iter().any(|x| x.name == current.name);
        if own && ui.button(tr("Remove")).clicked() {
            s.schemes.retain(|x| x.name != current.name);
            s.scheme.clear();
        }
    });
    let Some(x) = s.schemes.iter_mut().find(|x| x.name == current.name) else {
        let cols: Vec<&str> = current.columns.iter().map(|c| c.title()).collect();
        ui.weak(tr_fmt!("Columns: {}", cols.join(", ")));
        ui.weak(tr("Built-in scheme: copy it to change it."));
        return None;
    };
    let mut moved = None;
    let old_name = x.name.clone();
    egui::Grid::new("marking_scheme_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut x.name);
        ui.end_row();
        ui.label(tr("Separator"));
        ui.horizontal(|ui| {
            for (sep, title) in [(";", tr("Semicolon")), (",", tr("Comma")), ("\t", tr("Tab"))] {
                if ui.selectable_label(x.separator == sep, title).clicked() {
                    x.separator = sep.into();
                }
            }
        });
        ui.end_row();
        ui.label(tr("Options"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut x.header, tr("Header row"));
            ui.checkbox(&mut x.one_row_per_label, tr("One row per label"));
            ui.checkbox(&mut x.bom, tr("Byte order mark"));
        });
        ui.end_row();
        ui.label(tr("Markers"));
        ui.horizontal(|ui| {
            for c in Category::ALL {
                let mut on = x.categories.is_empty() || x.categories.contains(&c);
                if ui.checkbox(&mut on, c.title()).changed() {
                    if x.categories.is_empty() {
                        x.categories = Category::ALL.to_vec();
                    }
                    x.categories.retain(|k| *k != c);
                    if on {
                        x.categories.push(c);
                        x.categories.sort();
                    }
                    if x.categories.len() == Category::ALL.len() {
                        x.categories.clear();
                    }
                }
            }
        });
        ui.end_row();
        ui.label(tr("Columns"));
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            let mut step = None;
            let n = x.columns.len();
            for (i, c) in x.columns.iter().enumerate() {
                ui.group(|ui| {
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronLeft, tr("Move left"))).inner.clicked() {
                        step = Some((i, true));
                    }
                    ui.label(c.title());
                    if ui.add_enabled_ui(i + 1 < n, |ui| icons::button(ui, Icon::ChevronRight, tr("Move right"))).inner.clicked() {
                        step = Some((i, false));
                    }
                    if n > 1 && icons::button(ui, Icon::Close, tr("Remove")).clicked() {
                        remove = Some(i);
                    }
                });
            }
            // Moved by the command, so the step is typed.
            let codes: Vec<String> = x.columns.iter().map(|c| c.code().to_string()).collect();
            moved = step.and_then(|(i, up)| openecraft_core::model::list_step(&codes, i, up));
            if let Some(i) = remove {
                x.columns.remove(i);
            }
            ui.menu_button("+", |ui| {
                let missing: Vec<Column> = Column::ALL.into_iter().filter(|c| !x.columns.contains(c)).collect();
                for c in missing {
                    if ui.button(c.title()).clicked() {
                        x.columns.push(c);
                    }
                }
            });
        });
        ui.end_row();
    });
    let new_name = x.name.trim().to_string();
    if new_name != old_name {
        if new_name.is_empty() || all.iter().any(|y| y.name == new_name && y.name != old_name && !marking::is_builtin(&y.name)) {
            x.name = old_name;
        } else if s.scheme == old_name || s.scheme.is_empty() {
            s.scheme = new_name;
        }
    }
    moved
}

/// A field for the level of a terminal (1 to 9) that hands the new level over only when
/// dragging stops or the field is left, not at every step; a stored level out of range is
/// shown as it is, not clamped.
pub fn level_field(ui: &mut egui::Ui, id: egui::Id, current: u8) -> (egui::Response, Option<u8>) {
    let mut level = ui.data(|d| d.get_temp::<u8>(id)).unwrap_or(current);
    let field = ui.add(egui::DragValue::new(&mut level).range(1..=strips::MAX_LEVEL).clamp_existing_to_range(false));
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, level));
    }
    let mut done = None;
    if !field.dragged() && !field.has_focus() {
        if let Some(l) = ui.data(|d| d.get_temp::<u8>(id)) {
            ui.data_mut(|d| d.remove::<u8>(id));
            done = (l != current).then_some(l);
        }
    }
    (field, done)
}

/// The number field of a terminal: a new number without `@` is handed over at every key,
/// as before; one with `@` (a key such as `3@2` being typed, or the key of a terminal
/// with a level of its own) only with Enter or when the field is left, and Escape gives
/// it up. The text being typed is kept under `slot` for terminal `id`; `slot` is an id
/// without the scope of a parent (`egui::Id::unique`), the same wherever the field is drawn,
/// so that [`pending_number`] finds a text whose field went away.
pub fn number_field(ui: &mut egui::Ui, slot: egui::Id, id: u64, current: &str, width: f32) -> Option<String> {
    let typed: Option<(u64, String)> = ui.data(|d| d.get_temp(slot));
    let mut text = typed.filter(|(t, _)| *t == id).map_or_else(|| current.to_string(), |(_, text)| text);
    let field = ui.add_sized([width, 20.0], egui::TextEdit::singleline(&mut text));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // Only the field of `id` clears what is kept for `id`.
    let mine = ui.data(|d| d.get_temp::<(u64, String)>(slot)).is_some_and(|(t, _)| t == id);
    if !text.contains('@') && !current.contains('@') {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        return (text != current).then_some(text);
    }
    if field.lost_focus() || !field.has_focus() {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        return (field.lost_focus() && !escape && text != current).then_some(text);
    }
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(slot, (id, text)));
    }
    None
}

/// A number typed into the field under `slot` of a terminal whose field is no longer
/// shown (the selection or the strip changed before Enter): handed over once, so that it
/// is not lost.
pub fn pending_number(ui: &mut egui::Ui, slot: egui::Id, shown: impl Fn(u64) -> bool) -> Option<(u64, String)> {
    let typed: (u64, String) = ui.data(|d| d.get_temp(slot))?;
    if shown(typed.0) {
        return None;
    }
    ui.data_mut(|d| d.remove::<(u64, String)>(slot));
    Some(typed)
}

/// Hands a number typed for terminal symbol `id` over as the terminal strip window does:
/// a key with a level through the checked step, any other as a new designation.
pub fn commit_number(prj: &mut Project, id: u64, text: &str) -> Result<(), String> {
    let Some((page, sym, tag)) = prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == id).map(|si| (pi, si, pg.symbols[si].tag.clone()))) else {
        return Ok(());
    };
    if strips::parse_key(text).1.is_some() {
        openecraft_core::panel::set_terminal_key(prj, &tag, id, text).map(|_| ())
    } else {
        openecraft_core::panel::relabel_terminal(prj, &tag, page, sym, text)
    }
}
