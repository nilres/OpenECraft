//! Symbol editor: user symbols of the project (graphics, connection points,
//! function), copies of built-in symbols and symbol library files.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use super::App;
use crate::editor::{EguiDraw, Palette, Tool};
use openecraft_core::geom::{p, P, R, GRID};
use openecraft_core::grips::symbol as symbol_grips;
use openecraft_core::letter_codes;
use crate::io::Purpose;
use openecraft_core::model::SymbolInst;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, ObjectClass};
use openecraft_core::render::{self, Draw, Ink, VAnchor};
use openecraft_core::symbols::{self, Anchor, BlockAlign, BlockRow, FieldKind, Func, PictureSource, PlcPoint, Prim, PropertyBlock};
use openecraft_core::symlib::{self, Hit, SymbolLibrary, UserPin, UserSymbol, DRAW_SNAP};
use crate::handles::{Handle, Handles, Turn};
use egui::{pos2, vec2, Key, PointerButton, Pos2, RichText, Sense, Stroke};

const DEFAULT_ZOOM: f32 = 12.0;
const MIN_ZOOM: f32 = 0.1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SymTool {
    #[default]
    Select,
    Line,
    Rect,
    Circle,
    Text,
    Pin,
    TagField,
    LabelField,
    AttributeBlock,
    PartPicture,
}

impl SymTool {
    const ALL: [(SymTool, &'static str, &'static str); 10] = [
        (SymTool::Select, tr_const!("⬉ Select"), tr_const!("Select and drag elements; the grips of the selected one change its size, its round handle turns it; Del deletes")),
        (SymTool::Line, tr_const!("— Line"), tr_const!("Click start and end point")),
        (SymTool::Rect, tr_const!("☐ Rect"), tr_const!("Click two corners")),
        (SymTool::Circle, tr_const!("○ Circle"), tr_const!("Click centre, then a point on the circle")),
        (SymTool::Text, tr_const!("T Text"), tr_const!("Click to place the text from the field below")),
        (SymTool::Pin, tr_const!("• Connection point"), tr_const!("Click on the 4 mm grid")),
        (SymTool::TagField, tr_const!("Tag field"), tr_const!("Position of the device tag (instead of the tag block)")),
        (SymTool::LabelField, tr_const!("Label field"), tr_const!("Position of the label (terminal number, address …)")),
        (SymTool::AttributeBlock, tr_const!("Attribute block"), tr_const!("Click to place an attribute block with flowing property rows")),
        (SymTool::PartPicture, tr_const!("Part picture"), tr_const!("Click two corners of the area the picture of the device's part fills")),
    ];
}

pub struct SymbolEditor {
    pub open: bool,
    /// Key of the edited symbol.
    sel: Option<String>,
    show_library: bool,
    show_properties: bool,
    fit_pending: bool,
    tool: SymTool,
    start: Option<P>,
    hit: Option<Hit>,
    /// Pointer position of the running drag (symbol coordinates, snapped).
    drag: Option<P>,
    /// The grip of the selected element being dragged and the grid point it was last
    /// dragged to.
    grip: Option<(symbol_grips::Grab, Option<P>)>,
    /// The selected element being turned.
    turning: Option<(symbol_grips::Turning, Turn)>,
    text: String,
    /// Pixels per millimetre.
    zoom: f32,
    /// A fit can require less than the usual minimum; wheel steps share this limit.
    min_zoom: f32,
    /// Where the symbol origin lies from the middle of the canvas, in pixels.
    pan: egui::Vec2,
}

impl Default for SymbolEditor {
    fn default() -> Self {
        SymbolEditor { open: false, sel: None, show_library: true, show_properties: true, fit_pending: true, tool: SymTool::Select, start: None, hit: None, drag: None, grip: None, turning: None, text: "Text".into(), zoom: DEFAULT_ZOOM, min_zoom: MIN_ZOOM, pan: egui::Vec2::ZERO }
    }
}

impl SymbolEditor {
    pub(super) fn select_symbol(&mut self, key: Option<String>) {
        if self.sel != key {
            self.sel = key;
            self.hit = None;
            self.start = None;
            self.stop_drag();
            self.fit_pending = true;
        }
    }

    /// True while a drag is running (the symbol is registered when it ends).
    pub fn busy(&self) -> bool {
        self.drag.is_some() || self.grip.is_some() || self.turning.is_some()
    }

    fn stop_drag(&mut self) {
        self.drag = None;
        self.grip = None;
        self.turning = None;
    }

    /// The selected graphic element.
    fn selected(&self, u: &UserSymbol) -> Option<usize> {
        match self.hit {
            Some(Hit::Prim(i)) if i < u.prims.len() => Some(i),
            _ => None,
        }
    }

    fn set_tool(&mut self, t: SymTool) {
        self.tool = t;
        self.start = None;
    }
}

enum Action {
    Import,
    Export,
    Place(String),
    Duplicate(usize),
    Delete(usize),
    /// Choose the fallback image of the selected part picture.
    FallbackImage,
}

impl App {
    #[allow(clippy::too_many_lines)]
    pub(super) fn symbol_editor_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let mut action = None;
        let (prj, se) = (&mut self.session.prj, &mut self.symed);
        if se.sel.as_ref().map(|k| !prj.symbols.iter().any(|u| &u.key == k)).unwrap_or(true) {
            se.select_symbol(prj.symbols.first().map(|u| u.key.clone()));
        }
        ui.scope(|ui| {
            let width = ui.available_width();
            egui::Panel::top("symbol_view_tools").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if icons::toggle_button(ui, Icon::Panes, tr("Library"), se.show_library).clicked() {
                        se.show_library = !se.show_library;
                    }
                    ui.add_enabled_ui(se.sel.is_some(), |ui| {
                        if icons::toggle_button(ui, Icon::Properties, tr("Properties"), se.show_properties).clicked() {
                            se.show_properties = !se.show_properties;
                        }
                        if icons::text_button(ui, Icon::Fit, tr("Fit")).clicked() {
                            se.fit_pending = true;
                        }
                    });
                });
            });
            if se.show_library {
                let max_width = (width * 0.28).min(360.0);
                let frame = egui::Frame::side_top_panel(ui.style());
                let separator = ui.visuals().widgets.noninteractive.bg_stroke.width.round();
                let import_button = ui.spacing().interact_size.y + button_text_width(ui, tr("Import…"));
                let min_width = (import_button + frame.total_margin().sum().x + separator).ceil().min(max_width);
                egui::Panel::left("symbol_library").resizable(min_width < max_width).size_range(min_width..=max_width)
                    .frame(frame).default_size(225.0_f32.clamp(min_width, max_width)).show(ui, |ui| {
                    egui::ScrollArea::horizontal().id_salt("symbol_library_tools").min_scrolled_width(0.0)
                        .auto_shrink([false, true]).show(ui, |ui| library_tools(ui, se, prj, &mut action));
                    ui.separator();
                    // Report the requested panel width even when a long translation or name cannot fit.
                    egui::ScrollArea::both().id_salt("symlist").min_scrolled_width(0.0).min_scrolled_height(0.0)
                        .auto_shrink([false, false]).show(ui, |ui| {
                        let mut libs: Vec<&str> = prj.symbols.iter().map(|u| u.library.as_str()).collect();
                        libs.sort();
                        libs.dedup();
                        let mut pick = None;
                        for lib in libs {
                            ui.add(egui::Label::new(RichText::new(if lib.is_empty() { "(no library)" } else { lib }).strong()).truncate());
                            for u in prj.symbols.iter().filter(|u| u.library == lib) {
                                let n = symlib::usage(prj, &u.key);
                                let text = if n > 0 { format!("{}  ({n}×)", u.name) } else { u.name.clone() };
                                if ui.add(egui::Button::selectable(se.sel.as_ref() == Some(&u.key), &text).truncate()).on_hover_text(text).clicked() {
                                    pick = Some(u.key.clone());
                                }
                            }
                        }
                        if let Some(k) = pick {
                            se.select_symbol(Some(k));
                        }
                        if prj.symbols.is_empty() {
                            ui.weak(tr("No user symbols yet. Create one or copy a built-in symbol."));
                        }
                    });
                });
            }
            let Some(si) = se.sel.as_ref().and_then(|k| prj.symbols.iter().position(|u| &u.key == k)) else {
                return;
            };
            // The widgets take mutable values even when the user is only viewing the symbol.
            let mut edited = prj.symbols[si].clone();
            if se.show_properties {
                let max_width = (width * 0.42).min(560.0);
                let min_width = 190.0_f32.min(max_width);
                egui::Panel::right("symbol_properties").resizable(min_width < max_width).size_range(min_width..=max_width)
                    .default_size(420.0_f32.min(max_width)).show(ui, |ui| {
                    let usage = symlib::usage(prj, &edited.key);
                    let u = &mut edited;
                    egui::ScrollArea::both().id_salt("symprops").min_scrolled_width(0.0).min_scrolled_height(0.0)
                        .auto_shrink([false, false]).show(ui, |ui| {
                        symbol_properties(ui, prj, u);
                        ui.separator();
                        if element_properties(ui, prj, se, u) {
                            action = Some(Action::FallbackImage);
                        }
                        ui.separator();
                        let problems = symlib::problems(u);
                        for msg in &problems {
                            ui.colored_label(crate::style::lock(), format!("⚠ {msg}"));
                        }
                        ui.label(tr_fmt!("Placed {}× in the project", usage));
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled_ui(problems.is_empty(), |ui| icons::text_button(ui, Icon::Markup, tr("Place in schematic"))).inner.clicked() {
                                action = Some(Action::Place(u.key.clone()));
                            }
                            if ui.button(tr("Duplicate")).clicked() {
                                action = Some(Action::Duplicate(si));
                            }
                            let del = ui.add_enabled_ui(usage == 0, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.on_disabled_hover_text(tr("The symbol is placed in the project"));
                            if del.clicked() {
                                action = Some(Action::Delete(si));
                            }
                        });
                    });
                });
            }
            egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(6)).show(ui, |ui| {
                drawing_tools(ui, se);
                if se.tool == SymTool::Text {
                    ui.horizontal(|ui| {
                        ui.label(tr("Text"));
                        ui.text_edit_singleline(&mut se.text);
                    });
                }
                let hint = tr("Wheel: zoom · right click: cancel · graphics snap to 0.5 mm, connection points to the 4 mm grid");
                if ui.available_height() >= 64.0 {
                    egui::Panel::bottom("symbol_canvas_hint").frame(egui::Frame::NONE).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(hint).weak()).truncate()).on_hover_text(hint);
                    });
                }
                canvas(ui, se, &mut edited);
            });
            if edited != prj.symbols[si] {
                prj.symbols[si] = edited;
            }
        });
        match action {
            Some(Action::Import) => self.io.open(ctx, Purpose::Symbols),
            Some(Action::Export) => {
                let lib = SymbolLibrary { symbols: self.session.prj.symbols.to_vec() };
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "symbols.json".into(), (tr("OpenECraft symbol library"), "json"), json);
            }
            Some(Action::Place(key)) => {
                if let Some((key, name)) = self.session.prj.symbol(&key).map(|def| (def.key, def.name)) {
                    self.set_workspace(super::Workspace::Schematic);
                    self.editor.set_tool(Tool::Place(key));
                    self.notify(ctx, tr_fmt!("Click into the page to place {}", tr(name)));
                }
            }
            Some(Action::Duplicate(si)) => {
                let mut copy = self.session.prj.symbols[si].clone();
                copy.name = format!("{} (copy)", copy.name);
                copy.key = symlib::new_key(&self.session.prj.symbols, &copy.name);
                self.symed.select_symbol(Some(copy.key.clone()));
                self.session.prj.symbols.push(copy);
            }
            Some(Action::Delete(si)) => {
                self.session.prj.symbols.remove(si);
                self.symed.select_symbol(None);
            }
            Some(Action::FallbackImage) => self.io.open(ctx, Purpose::SymbolPicture),
            None => {}
        }
    }

    /// Makes the bitmap `file` the fallback image of the part picture selected in the
    /// symbol editor.
    pub(super) fn symbol_picture_loaded(&mut self, file: openecraft_core::document::Document) {
        let se = &self.symed;
        let Some(u) = se.sel.as_ref().and_then(|k| self.session.prj.symbols.iter_mut().find(|u| &u.key == k)) else { return };
        if let Some(Prim::PartPicture { name, data, .. }) = se.selected(u).and_then(|i| u.prims.get_mut(i)) {
            *name = file.name;
            *data = file.data;
        }
    }
}

fn symbol_properties(ui: &mut egui::Ui, prj: &Project, u: &mut UserSymbol) {
    ui.label(RichText::new(tr("Symbol")).strong());
    egui::Grid::new("symprops_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut u.name);
        ui.end_row();
        ui.label(tr("Library"));
        ui.text_edit_singleline(&mut u.library).on_hover_text(tr("Group in the symbol list, e.g. your company"));
        ui.end_row();
        ui.label(tr("Function"));
        egui::ComboBox::from_id_salt("symfunc").selected_text(u.func.title()).width(200.0).show_ui(ui, |ui| {
            for f in Func::ALL {
                ui.selectable_value(&mut u.func, f, f.title());
            }
        });
        ui.end_row();
        if u.func == Func::Plc && u.plc_channel.is_none() && u.plc_channels.is_empty() {
            ui.label(tr("Signal type"));
            let shown = u.plc_point.unwrap_or(PlcPoint::DigitalInput);
            egui::ComboBox::from_id_salt("symplcpoint").selected_text(shown.title()).width(200.0).show_ui(ui, |ui| {
                for point in PlcPoint::ALL {
                    if ui.selectable_label(shown == point, point.title()).clicked() {
                        u.plc_point = Some(point);
                    }
                }
            });
            ui.end_row();
        }
        ui.label(tr("Identifying letter"));
        ui.add(egui::TextEdit::singleline(&mut u.letter).desired_width(60.0).hint_text(tr("K, Q, MM …")));
        ui.end_row();
        ui.label(tr("Letter-code class"));
        let shown = if u.class.is_empty() { tr("None").to_string() } else { letter_codes::class_title_in(prj, &u.class) };
        egui::ComboBox::from_id_salt("symclass")
            .selected_text(shown)
            .width(200.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut u.class, String::new(), tr("None"));
                for (key, title) in letter_codes::classes(prj) {
                    ui.selectable_value(&mut u.class, key, title);
                }
            })
            .response
            .on_hover_text(tr("What its devices are for (IEC 81346-2): gives them the letters of the project's scheme and lets the check compare their tags"));
        ui.end_row();
        ui.label(tr("Default label"));
        ui.add(egui::TextEdit::singleline(&mut u.default_label).desired_width(80.0)).on_hover_text(tr("Terminal number, PLC address, potential name …"));
        ui.end_row();
        ui.label(tr("Default function text"));
        ui.text_edit_multiline(&mut u.default_function_text);
        ui.end_row();
    });
    ui.checkbox(&mut u.show_tag, tr("Show device tag and cross references"));
    ui.collapsing(tr("Default properties"), |ui| {
        let mut changes = Vec::new();
        for (key, value) in &mut u.default_values {
            ui.horizontal(|ui| {
                let mut next_key = key.clone();
                let title = properties::valid_key(prj, key).map(|d| d.title_of(key)).unwrap_or_else(|| key.clone());
                if let Some(key) = super::properties_ui::key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint], true, &title) { next_key = key; }
                ui.text_edit_multiline(value);
                if ui.small_button(tr("Delete")).clicked() { next_key.clear(); }
                if next_key != *key { changes.push((key.clone(), next_key, value.clone())); }
            });
        }
        for (old, new, value) in changes {
            if new.is_empty() || !u.default_values.contains_key(&new) {
                u.default_values.remove(&old);
                if !new.is_empty() { u.default_values.insert(new, value); }
            }
        }
        if let Some(key) = super::properties_ui::key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint], true, tr("Add default property")) { u.default_values.entry(key).or_default(); }
    });
    ui.checkbox(&mut u.show_pin_labels, tr("Show connection point designations"));
    if u.func == Func::Junction {
        ui.checkbox(&mut u.directed_junction, tr("Preserve junction target paths"));
    }
    if matches!(u.func, Func::Aux(_)) {
        ui.checkbox(&mut u.auto_number, tr("Number contacts automatically (13/14, 21/22 …)"));
    }
    if u.func.is_feedthrough() && u.pins.len() >= 2 {
        let mut bridged = u.bridges.contains(&(0, 1));
        if ui.checkbox(&mut bridged, tr("Connection points 1 and 2 are connected inside")).changed() {
            u.bridges.retain(|b| *b != (0, 1));
            if bridged {
                u.bridges.push((0, 1));
            }
        }
    }
    ui.weak(tr_fmt!("Key: {}", u.key));
}

fn point_edit(ui: &mut egui::Ui, label: &str, q: &mut P, speed: f32) {
    ui.label(label);
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut q.x).speed(speed).prefix("x "));
        ui.add(egui::DragValue::new(&mut q.y).speed(speed).prefix("y "));
    });
    ui.end_row();
}

fn pin_contact_directions(ui:&mut egui::Ui,u:&mut UserSymbol,i:usize) {
    ui.label(tr("Side contact directions"));
    let mut mask=u.pin_directions.get(&i).copied().unwrap_or(15);
    ui.horizontal_wrapped(|ui| {
        for (title,bit) in [(tr_const!("Up"),1),(tr_const!("Right"),2),(tr_const!("Down"),4),(tr_const!("Left"),8)] {
            let mut enabled=mask&bit!=0;
            if ui.checkbox(&mut enabled,tr(title)).changed() {if enabled {mask|=bit;} else {mask&=!bit;}}
        }
    });
    if mask==15 {u.pin_directions.remove(&i);} else {u.pin_directions.insert(i,mask);}
}

fn block_properties(ui: &mut egui::Ui, prj: &Project, block: &mut PropertyBlock) {
    point_edit(ui, tr("Position"), &mut block.pos, 0.1);
    point_edit(ui, tr("Row step"), &mut block.step, 0.1);
    ui.label(tr("Size"));
    ui.add(egui::DragValue::new(&mut block.size).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false));
    ui.end_row();
    anchor_edit(ui, &mut block.anchor);
    ui.label(tr("Angle"));
    ui.add(egui::DragValue::new(&mut block.angle).range(-360.0..=360.0).clamp_existing_to_range(false));
    ui.end_row();
    ui.label(tr("Flow alignment"));
    egui::ComboBox::from_id_salt("block_align").selected_text(match block.align { BlockAlign::Start => tr("Start"), BlockAlign::Middle => tr("Centre"), BlockAlign::End => tr("End") }).show_ui(ui, |ui| {
        ui.selectable_value(&mut block.align, BlockAlign::Start, tr("Start"));
        ui.selectable_value(&mut block.align, BlockAlign::Middle, tr("Centre"));
        ui.selectable_value(&mut block.align, BlockAlign::End, tr("End"));
    });
    ui.end_row();
    let mut remove = None;
    for (i, row) in block.rows.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            egui::ComboBox::from_id_salt("block_row_kind").selected_text(match row { BlockRow::Property(_) => tr("Property"), BlockRow::Field(_) => tr("Field"), BlockRow::Text(_) => tr("Text") }).show_ui(ui, |ui| {
                if ui.selectable_label(matches!(row, BlockRow::Property(_)), tr("Property")).clicked() { *row = BlockRow::Property("function.manufacturer".into()); }
                if ui.selectable_label(matches!(row, BlockRow::Field(_)), tr("Field")).clicked() { *row = BlockRow::Field(FieldKind::FunctionText); }
                if ui.selectable_label(matches!(row, BlockRow::Text(_)), tr("Text")).clicked() { *row = BlockRow::Text(String::new()); }
            });
        });
        ui.horizontal(|ui| {
            match row {
                BlockRow::Property(key) => {
                    let title = properties::valid_key(prj, key).map(|d| d.title_of(key)).unwrap_or_else(|| key.clone());
                    if let Some(picked) = super::properties_ui::key_picker(ui, prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint, ObjectClass::Part, ObjectClass::Cable, ObjectClass::Page, ObjectClass::Project], false, &title) { *key = picked; }
                }
                BlockRow::Text(text) => { ui.text_edit_multiline(text); }
                BlockRow::Field(kind) => { ui.push_id(i, |ui| { field_kind_edit(ui, kind); }); }
            }
            if ui.small_button(tr("Delete")).clicked() { remove = Some(i); }
        });
        ui.end_row();
    }
    if let Some(i) = remove { block.rows.remove(i); }
    if ui.button(tr("Add row")).clicked() { block.rows.push(BlockRow::Property("function.manufacturer".into())); }
    ui.end_row();
}

fn button_text_width(ui: &egui::Ui, text: &str) -> f32 {
    let style = egui::TextStyle::Button.resolve(ui.style());
    ui.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), style, egui::Color32::WHITE).size().x)
        + 2.0 * ui.spacing().button_padding.x
}

fn library_tools(ui: &mut egui::Ui, se: &mut SymbolEditor, prj: &mut Project, action: &mut Option<Action>) {
    let (new, copy, import, export) = (tr("New"), tr("Copy built-in…"), tr("Import…"), tr("Export…"));
    let icon_width = ui.spacing().interact_size.y;
    let gap = ui.spacing().item_spacing.x;
    let creation_width = icon_width + button_text_width(ui, new) + gap
        + button_text_width(ui, copy).max(ui.spacing().interact_size.x);
    let transfer_width = icon_width + button_text_width(ui, import) + gap
        + icon_width + button_text_width(ui, export);
    let paired = ui.available_width() >= creation_width.max(transfer_width).ceil();
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Plus, new).clicked() {
            let mut u = UserSymbol::default();
            u.key = symlib::new_key(&prj.symbols, &u.name);
            u.prims.push(Prim::Poly { pts: vec![p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], closed: true, fill: false });
            u.pins = vec![UserPin { pos: p(0.0, -8.0), label: "1".into(), internal: false }, UserPin { pos: p(0.0, 8.0), label: "2".into(), internal: false }];
            u.prims.push(Prim::Line { a: p(0.0, -8.0), b: p(0.0, -4.0), dashed: false });
            u.prims.push(Prim::Line { a: p(0.0, 4.0), b: p(0.0, 8.0), dashed: false });
            se.select_symbol(Some(u.key.clone()));
            prj.symbols.push(u);
        }
        if !paired {
            ui.end_row();
        }
        let menu = egui::menu::MenuButton::from_button(egui::Button::new(copy).truncate());
        let (response, _) = menu.ui(ui, |ui| {
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                for cat in symbols::Category::ALL {
                    ui.menu_button(cat.title(), |ui| {
                        for def in symbols::library().iter().filter(|d| d.category == cat) {
                            if ui.button(tr(def.name)).clicked() {
                                let mut u = symlib::from_def(def, &prj.symbols);
                                if u.class.is_empty() {
                                    u.class = letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
                                }
                                se.select_symbol(Some(u.key.clone()));
                                prj.symbols.push(u);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        response.on_hover_text(copy);
        ui.end_row();
        if icons::text_button(ui, Icon::Upload, import).on_hover_text(tr("Merge a symbol library file")).clicked() {
            *action = Some(Action::Import);
        }
        let enabled = !prj.symbols.is_empty();
        let export = if paired {
            ui.add_enabled(enabled, |ui: &mut egui::Ui| icons::text_button(ui, Icon::Download, export))
        } else {
            ui.end_row();
            ui.add_enabled(enabled, egui::Button::new(export).truncate())
        };
        if export.on_hover_text(tr("All user symbols as library file")).clicked() {
            *action = Some(Action::Export);
        }
    });
}

fn drawing_tools(ui: &mut egui::Ui, se: &mut SymbolEditor) {
    let icon_width = ui.spacing().interact_size.y;
    let gap = ui.spacing().item_spacing.x;
    let full_width = SymTool::ALL.iter().map(|(_, label, _)| {
        button_text_width(ui, tr(label)).max(ui.spacing().interact_size.x)
    }).sum::<f32>() + gap * (SymTool::ALL.len() - 1) as f32;
    let full = ui.available_width() >= full_width.ceil();
    let quick = ui.available_width() >= 2.0 * icon_width + gap;
    ui.horizontal(|ui| {
        if full {
            for (tool, label, tip) in SymTool::ALL {
                if ui.selectable_label(se.tool == tool, tr(label)).on_hover_text(tr(tip)).clicked() {
                    se.set_tool(tool);
                }
            }
        } else if quick && icons::toggle_button(ui, Icon::Select, tr("⬉ Select"), se.tool == SymTool::Select).clicked() {
            se.set_tool(SymTool::Select);
        }
        if !full {
            let menu = icons::button(ui, Icon::ChevronDown, tr("Tools"));
            egui::Popup::menu(&menu).show(|ui| {
                for (tool, label, tip) in SymTool::ALL {
                    if ui.selectable_label(se.tool == tool, tr(label)).on_hover_text(tr(tip)).clicked() {
                        se.set_tool(tool);
                        ui.close();
                    }
                }
            });
        }
    });
}

/// The properties of the selected element; gives whether the fallback image of a part
/// picture is to be chosen.
fn element_properties(ui: &mut egui::Ui, prj: &Project, se: &mut SymbolEditor, u: &mut UserSymbol) -> bool {
    let mut delete = false;
    let mut choose = false;
    match se.hit {
        Some(Hit::Pin(i)) if i < u.pins.len() => {
            ui.label(RichText::new(tr_fmt!("Connection point {}", i + 1)).strong());
            egui::Grid::new("pinprops").num_columns(2).show(ui, |ui| {
                ui.label(tr("Designation"));
                ui.text_edit_singleline(&mut u.pins[i].label);
                ui.end_row();
                point_edit(ui, tr("Position"), &mut u.pins[i].pos, GRID);
            });
            u.pins[i].pos = symlib::snap(u.pins[i].pos, GRID);
            ui.checkbox(&mut u.pins[i].internal, tr("Internal bridge attachment"));
            if u.func == Func::Junction {
                for target in 0..u.pins.len() {
                    if target == i { continue; }
                    let mut connected = u.bridges.contains(&(i, target)) || u.bridges.contains(&(target, i));
                    if ui.checkbox(&mut connected, tr_fmt!("Path to connection point {}", target + 1)).changed() {
                        u.bridges.retain(|pair| *pair != (i, target) && *pair != (target, i));
                        if connected { u.bridges.push((i, target)); }
                    }
                }
            }
            pin_contact_directions(ui,u,i);
            if u.domain != openecraft_core::symbols::SymbolDomain::Electrical {
                let mut kind = u.fluid_ports.get(&i).copied();
                egui::ComboBox::from_label(tr("Port function")).selected_text(kind.map_or_else(|| tr("Automatic"), |k| k.title())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut kind, None, tr("Automatic"));
                    for value in openecraft_core::fluid::PortKind::ALL {
                        ui.selectable_value(&mut kind, Some(value), value.title());
                    }
                });
                if let Some(kind) = kind { u.fluid_ports.insert(i, kind); } else { u.fluid_ports.remove(&i); }
            }
            delete = icons::text_button(ui, Icon::Delete, tr("Delete connection point")).clicked();
        }
        Some(Hit::Prim(i)) if i < u.prims.len() => {
            let prim = &mut u.prims[i];
            let kind = match prim {
                Prim::Image { .. } => tr("Image"),
                Prim::PartPicture { .. } => tr("Part picture"),
                Prim::Line { .. } => tr("Line"),
                Prim::Poly { .. } | Prim::Path {..} => tr("Polyline / rectangle"),
                Prim::Circle { .. } => tr("Circle"),
                Prim::Text { .. } => tr("Text"),
                Prim::Field { .. } => tr("Field"),
                Prim::PropertyBlock(_) => tr("Attribute block"),
            };
            ui.label(RichText::new(kind).strong());
            egui::Grid::new("primprops").num_columns(2).show(ui, |ui| {
                size_rows(ui, prim);
                match prim {
                Prim::PropertyBlock(block) => block_properties(ui, prj, block),
                Prim::Image { corners, .. } => {
                    for corner in corners {
                        point_edit(ui, tr("Position"), corner, 0.1);
                    }
                }
                Prim::PartPicture { source, name, data, .. } => choose = part_picture_properties(ui, source, name, data),
                Prim::Line { a, b, dashed } => {
                    point_edit(ui, tr("Start"), a, 0.1);
                    point_edit(ui, tr("End"), b, 0.1);
                    ui.label(tr("Dashed"));
                    ui.checkbox(dashed, "");
                    ui.end_row();
                }
                Prim::Poly { pts, closed, fill } | Prim::Path { pts, closed, fill, .. } => {
                    ui.label(tr("Points"));
                    ui.label(pts.len().to_string());
                    ui.end_row();
                    ui.label(tr("Closed / filled"));
                    ui.horizontal(|ui| {
                        ui.checkbox(closed, "");
                        ui.checkbox(fill, "");
                    });
                    ui.end_row();
                }
                Prim::Circle { c, r, fill, .. } => {
                    point_edit(ui, tr("Centre"), c, 0.1);
                    ui.label(tr("Radius"));
                    ui.add(egui::DragValue::new(r).speed(0.1).range(0.1..=100.0).clamp_existing_to_range(false));
                    ui.end_row();
                    ui.label(tr("Filled"));
                    ui.checkbox(fill, "");
                    ui.end_row();
                }
                Prim::Text { pos, text, size, anchor, .. } => {
                    ui.label(tr("Text"));
                    ui.text_edit_singleline(text);
                    ui.end_row();
                    point_edit(ui, tr("Position"), pos, 0.1);
                    ui.label(tr("Size"));
                    ui.add(egui::DragValue::new(size).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false));
                    ui.end_row();
                    anchor_edit(ui, anchor);
                }
                Prim::Field { kind, pos, size, anchor, angle } => {
                    field_kind_edit(ui, kind);
                    point_edit(ui, tr("Position"), pos, 0.1);
                    ui.label(tr("Size"));
                    ui.add(egui::DragValue::new(size).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false));
                    ui.end_row();
                    anchor_edit(ui, anchor);
                    ui.label(tr("Angle"));
                    let mut degrees = angle.unwrap_or_default();
                    if ui.add(egui::DragValue::new(&mut degrees).range(-360.0..=360.).clamp_existing_to_range(false)).changed() {
                        *angle = Some(degrees);
                    }
                    ui.end_row();
                }
                }
            });
            match prim {
                Prim::Path { width, color, dashed, .. } => {
                    super::drawing_ui::color_field(ui,color);
                    ui.horizontal(|ui| {
                        ui.label(tr("Width"));
                        ui.add(egui::DragValue::new(width).speed(0.05).range(0.01..=10.).clamp_existing_to_range(false));
                        ui.checkbox(dashed,tr("Dashed"));
                    });
                }
                Prim::Text { angle,color,.. } => {
                    super::drawing_ui::color_field(ui,color);
                    let mut degrees=angle.unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(tr("Angle"));
                        if ui.add(egui::DragValue::new(&mut degrees).range(-360.0..=360.).clamp_existing_to_range(false)).changed() {
                            *angle=Some(degrees);
                        }
                    });
                }
                Prim::Circle { color,.. } => super::drawing_ui::color_field(ui,color),
                Prim::PropertyBlock(block) => super::drawing_ui::color_field(ui, &mut block.color),
                _ => (),
            }
            delete = icons::text_button(ui, Icon::Delete, tr("Delete element")).clicked();
        }
        _ => {
            ui.weak(tr("Click an element in the drawing to edit it."));
        }
    }
    if delete {
        delete_hit(se, u);
    }
    choose
}

/// Which part's picture a part picture shows and the image drawn when the part has
/// none; gives whether that image is to be chosen.
fn part_picture_properties(ui: &mut egui::Ui, source: &mut PictureSource, name: &mut String, data: &mut openecraft_parts::Shared<String>) -> bool {
    ui.label(tr("Picture of"));
    let title = |s: PictureSource| match s {
        PictureSource::Part(1) => tr("Main part of the device"),
        PictureSource::Part(_) => tr("Part of the device by position"),
        PictureSource::Function => tr("Part of this function"),
    };
    egui::ComboBox::from_id_salt("picture_source").selected_text(title(*source)).show_ui(ui, |ui| {
        ui.selectable_value(source, PictureSource::Part(1), title(PictureSource::Part(1)));
        let n = if let PictureSource::Part(n) = *source { n.max(2) } else { 2 };
        ui.selectable_value(source, PictureSource::Part(n), title(PictureSource::Part(n)));
        ui.selectable_value(source, PictureSource::Function, title(PictureSource::Function));
    });
    ui.end_row();
    if let PictureSource::Part(n) = source {
        if *n != 1 {
            ui.label(tr("Position in the parts list"));
            ui.add(egui::DragValue::new(n).range(2..=99).clamp_existing_to_range(false).speed(0.1));
            ui.end_row();
        }
    }
    ui.label(tr("Without picture"));
    let mut choose = false;
    ui.horizontal(|ui| {
        if data.is_empty() {
            ui.weak(tr("None"));
        } else {
            ui.label(name.as_str());
        }
        choose = ui.button(tr("Choose image…")).on_hover_text(tr("Image drawn when the part has no picture")).clicked();
        if !data.is_empty() && ui.small_button(tr("Remove")).clicked() {
            name.clear();
            *data = Default::default();
        }
    });
    ui.end_row();
    choose
}

/// Width and height of a rectangle or an image and the length of a line, typed to
/// change them.
fn size_rows(ui: &mut egui::Ui, prim: &mut Prim) {
    let size = |ui: &mut egui::Ui, v: &mut f32| ui.add(egui::DragValue::new(v).range(0.01..=1000.0).clamp_existing_to_range(false).speed(0.1).suffix(" mm")).changed();
    if let Prim::Line { a, b, .. } = prim {
        let mut l = a.dist(*b);
        ui.label(tr("Length"));
        if size(ui, &mut l) {
            symbol_grips::set_length(prim, l);
        }
        ui.end_row();
        return;
    }
    let Some(f) = symbol_grips::frame(prim) else { return };
    let (mut w, mut h) = (f.r.width(), f.r.height());
    ui.label(tr("Width"));
    let cw = size(ui, &mut w);
    ui.end_row();
    ui.label(tr("Height"));
    let ch = size(ui, &mut h);
    ui.end_row();
    if cw || ch {
        symbol_grips::set_frame_size(prim, w, h);
    }
}

fn field_kind_edit(ui: &mut egui::Ui, kind: &mut FieldKind) {
    ui.label(tr("Shows"));
    ui.horizontal(|ui| {
        ui.selectable_value(kind, FieldKind::Tag, tr("Device tag"));
        ui.selectable_value(kind, FieldKind::TagName, tr("Device name only"));
        let product = if let FieldKind::Product(n) = *kind { n } else { 2 };
        ui.selectable_value(kind, FieldKind::Product(product), tr("Product designation levels"));
        ui.selectable_value(kind, FieldKind::Label, tr("Label"));
        ui.selectable_value(kind, FieldKind::FunctionText, tr("Function text"));
        ui.selectable_value(kind, FieldKind::Pin(0), tr("Connection point"));
    });
    ui.end_row();
    match kind {
        FieldKind::Product(levels) => {
            ui.label(tr("Product designation levels"));
            ui.add(egui::DragValue::new(levels).range(1..=usize::MAX).clamp_existing_to_range(false).speed(1));
            ui.end_row();
        }
        FieldKind::Pin(index) => {
            ui.label(tr("Connection point"));
            ui.add(egui::DragValue::new(index).speed(1));
            ui.end_row();
        }
        _ => {}
    }
}

fn anchor_edit(ui: &mut egui::Ui, anchor: &mut Anchor) {
    ui.label(tr("Alignment"));
    ui.horizontal(|ui| {
        ui.selectable_value(anchor, Anchor::Left, tr("Left"));
        ui.selectable_value(anchor, Anchor::Center, tr("Centre"));
        ui.selectable_value(anchor, Anchor::Right, tr("Right"));
    });
    ui.end_row();
}

fn delete_hit(se: &mut SymbolEditor, u: &mut UserSymbol) {
    match se.hit.take() {
        Some(Hit::Pin(i)) => symlib::remove_pin(u, i),
        Some(Hit::Prim(i)) if i < u.prims.len() => {
            u.prims.remove(i);
        }
        _ => {}
    }
}

fn symbol_preview(u: &UserSymbol) -> SymbolInst {
    let mut inst = SymbolInst {
        tag: "-K1".into(), label: if u.default_label.is_empty() { "1".into() } else { u.default_label.clone() },
        function_text: u.default_function_text.clone(), values: u.default_values.clone(),
        pins: u.pins.iter().map(|pin| pin.label.clone()).collect(), ..Default::default()
    };
    for prim in &u.prims {
        if let Prim::PropertyBlock(block) = prim {
            for row in &block.rows {
                if let BlockRow::Property(key) = row {
                    inst.values.entry(key.clone()).or_insert_with(|| format!("{{{key}}}"));
                }
            }
        }
    }
    inst
}

/// Wheel, trackpad, two fingers and the pan gesture zoom and pan the canvas; gives
/// whether the canvas is navigated instead of drawn on.
fn navigate(ui: &egui::Ui, se: &mut SymbolEditor, resp: &egui::Response) -> bool {
    let gesture = openecraft_ui::nav::read(ui, resp);
    se.pan += gesture.pan;
    let panning = crate::gestures::get(ui.ctx()).dragged(crate::gestures::MouseAction::PanView, resp, ui.input(|i| i.modifiers));
    if panning {
        se.pan += resp.drag_delta();
    }
    if let (true, Some(at)) = (gesture.zooms(), gesture.at) {
        let before = (at - resp.rect.center() - se.pan) / se.zoom;
        se.zoom = (se.zoom * gesture.zoom).clamp(se.min_zoom, 60.0);
        se.pan = at - resp.rect.center() - before * se.zoom;
    }
    let navigating = gesture.touch || (panning && resp.dragged_by(PointerButton::Primary));
    if navigating {
        se.stop_drag();
    }
    navigating
}

/// The grips and the turning handle of the selected element (screen).
fn handles(se: &SymbolEditor, u: &UserSymbol, to_screen: impl Fn(P) -> Pos2) -> Handles {
    let Some(prim) = se.selected(u).filter(|_| se.tool == SymTool::Select).map(|i| &u.prims[i]) else { return Handles::default() };
    let mut turn = symbol_grips::turn_handle(prim);
    // While turning it turns about where it started.
    if let (Some((t, _)), Some((_, base))) = (&se.turning, turn) {
        turn = Some((t.pivot, base));
    }
    Handles::new(symbol_grips::grips(prim), turn, symbol_grips::frame(prim).map_or(0.0, |f| f.angle), to_screen)
}

fn draw_grid(painter: &egui::Painter, rect: egui::Rect, origin: Pos2, zoom: f32, pal: &Palette) {
    // At low zoom, draw a subset of the major grid that is still distinguishable.
    let step = if zoom >= 8.0 { 1 } else { GRID as i32 * (4.0 / (zoom * GRID)).ceil().max(1.0) as i32 };
    let spacing = step as f32 * zoom;
    for axis in [0, 1] {
        let lo = ((rect.min[axis] - origin[axis]) / spacing).ceil() as i32;
        let hi = ((rect.max[axis] - origin[axis]) / spacing).floor() as i32;
        for i in lo..=hi {
            let mut a = rect.min;
            let mut b = rect.max;
            a[axis] = origin[axis] + i as f32 * spacing;
            b[axis] = a[axis];
            let color = if i == 0 { pal.frame } else if step != 1 || i % GRID as i32 == 0 { pal.grid } else { pal.grid.gamma_multiply(0.35) };
            painter.line_segment([a, b], Stroke::new(if i == 0 { 1.0 } else { 0.5 }, color));
        }
    }
}

fn canvas(ui: &mut egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol) -> egui::Rect {
    let pal = Palette::new(ui.visuals().dark_mode);
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = resp.rect;
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return rect;
    }
    painter.rect_filled(rect, 4.0, pal.paper);
    if se.fit_pending && rect.width() >= 64.0 && rect.height() >= 64.0 {
        fit_symbol(se, u, &painter, rect.size());
        se.fit_pending = false;
    }
    let navigating = navigate(ui, se, &resp);
    let origin = rect.center() + se.pan;
    let zoom = se.zoom;
    let to_mm = move |s: egui::Pos2| p((s.x - origin.x) / zoom, (s.y - origin.y) / zoom);
    let to_screen = move |q: P| pos2(origin.x + q.x * zoom, origin.y + q.y * zoom);
    let painter = painter.with_clip_rect(rect);
    draw_grid(&painter, rect, origin, zoom, &pal);
    let ptr = resp.hover_pos().map(to_mm);
    let step = if se.tool == SymTool::Pin || matches!(se.hit, Some(Hit::Pin(_))) && se.tool == SymTool::Select { GRID } else { DRAW_SNAP };
    let snapped = ptr.map(|q| symlib::snap(q, step));

    // Keyboard
    if resp.hovered() || resp.has_focus() {
        let (esc, del) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Delete)));
        if esc {
            if se.start.is_some() {
                se.start = None;
            } else {
                se.set_tool(SymTool::Select);
            }
        }
        if del && !ui.ctx().egui_wants_keyboard_input() {
            delete_hit(se, u);
        }
    }
    if crate::gestures::get(ui.ctx()).clicked(crate::gestures::MouseAction::CancelTool, &resp, ui.input(|i| i.modifiers)) {
        if se.start.is_some() {
            se.start = None;
        } else {
            se.set_tool(SymTool::Select);
        }
    }

    // Mouse (not while fingers navigate)
    let clicked = resp.clicked_by(PointerButton::Primary);
    match (se.tool, snapped) {
        _ if navigating => {}
        (SymTool::Select, _) => select(ui, se, u, &resp, (to_mm, to_screen), (ptr, clicked)),
        (SymTool::Pin, Some(q)) if clicked => {
            add_pin(se, u, q);
        }
        (SymTool::Text, Some(q)) if clicked => {
            let text = if se.text.trim().is_empty() { "Text".to_string() } else { se.text.clone() };
            u.prims.push(Prim::Text { pos: q, text, size: 2.0, anchor: Anchor::Left, angle: None, color:None });
            se.hit = Some(Hit::Prim(u.prims.len() - 1));
        }
        (SymTool::AttributeBlock, Some(q)) if clicked => add_block(se, u, q),
        (SymTool::TagField | SymTool::LabelField, Some(q)) if clicked => {
            let kind = if se.tool == SymTool::TagField { FieldKind::Tag } else { FieldKind::Label };
            u.prims.push(Prim::Field { kind, pos: q, size: 2.2, anchor: Anchor::Left, angle: None });
            se.hit = Some(Hit::Prim(u.prims.len() - 1));
        }
        (SymTool::Line | SymTool::Rect | SymTool::Circle | SymTool::PartPicture, Some(q)) if clicked => match se.start.take() {
            None => se.start = Some(q),
            Some(a) if !a.same(q) => {
                let prim = match se.tool {
                    SymTool::Line => Prim::Line { a, b: q, dashed: false },
                    SymTool::Rect => Prim::Poly { pts: vec![a, p(q.x, a.y), q, p(a.x, q.y)], closed: true, fill: false },
                    SymTool::PartPicture => {
                        let r = openecraft_core::geom::R::from_points(a, q);
                        let corners = [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)];
                        Prim::PartPicture { source: PictureSource::default(), corners, name: String::new(), data: Default::default() }
                    }
                    _ => Prim::Circle { c: a, r: a.dist(q), fill: false, color:None },
                };
                u.prims.push(prim);
                se.hit = Some(Hit::Prim(u.prims.len() - 1));
            }
            Some(_) => {}
        },
        _ => {}
    }

    // Drawing
    let mut d = EguiDraw { painter: &painter, origin, zoom: se.zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    let inst = symbol_preview(u);
    render::draw_prims(&mut d, &u.prims, &inst, Ink::Line);
    if let Some(Hit::Prim(i)) = se.hit {
        if let Some(prim) = u.prims.get(i) {
            render::draw_prims(&mut d, std::slice::from_ref(prim), &inst, Ink::Selected);
        }
    }
    draw_handles(ui, se, u, &painter, &pal, to_screen, resp.hover_pos());
    draw_pins(&mut d, u, se.hit);
    // Previews
    let mut g = EguiDraw { painter: &painter, origin, zoom: se.zoom, pal: &pal, force: Some(Ink::Ghost), mirror: None, textures: None, links: Vec::new() };
    if let (Some(a), Some(q)) = (se.start, snapped) {
        match se.tool {
            SymTool::Line => g.line(a, q, 0.25, Ink::Ghost, false),
            SymTool::Rect | SymTool::PartPicture => g.rect(a, q, 0.25, Ink::Ghost, false),
            SymTool::Circle => g.circle(a, a.dist(q), 0.25, Ink::Ghost, false),
            _ => {}
        }
    }
    if let (Some(q), true) = (snapped, se.tool != SymTool::Select) {
        let c = pos2(origin.x + q.x * se.zoom, origin.y + q.y * se.zoom);
        painter.circle_stroke(c, 3.0, Stroke::new(1.0, pal.ghost));
    }
    if let Some(q) = ptr {
        painter.text(rect.left_top() + vec2(6.0, 6.0), egui::Align2::LEFT_TOP, format!("x {:.1}  y {:.1} mm", q.x, q.y), egui::FontId::monospace(11.0), pal.frame);
    }
    rect
}

fn draw_pins(d: &mut dyn Draw, u: &UserSymbol, selected: Option<Hit>) {
    for (i, pin) in u.pins.iter().enumerate() {
        let ink = if selected == Some(Hit::Pin(i)) { Ink::Selected } else { Ink::Pin };
        d.circle(pin.pos, 0.7, 0.2, ink, false);
        d.text(pin.pos + p(1.0, -0.9), &pin.label, 1.6, Anchor::Left, VAnchor::Middle, Ink::CrossRef);
    }
}

fn fit_symbol(se: &mut SymbolEditor, u: &UserSymbol, painter: &egui::Painter, size: egui::Vec2) {
    let mut draw = PreviewBounds { bounds: R::nothing(), painter };
    render::draw_prims(&mut draw, &u.prims, &symbol_preview(u), Ink::Line);
    draw_pins(&mut draw, u, None);
    let b = draw.bounds;
    if !b.is_valid() {
        se.zoom = DEFAULT_ZOOM;
        se.min_zoom = MIN_ZOOM;
        se.pan = egui::Vec2::ZERO;
        return;
    }
    let inner = size - egui::Vec2::splat(32.0);
    se.zoom = (inner.x / b.width().max(1.0)).min(inner.y / b.height().max(1.0)).min(DEFAULT_ZOOM);
    se.min_zoom = se.zoom.min(MIN_ZOOM);
    let center = b.center();
    se.pan = -vec2(center.x, center.y) * se.zoom;
}

/// Measures the same primitives and resolved text that the canvas draws.
struct PreviewBounds<'a> {
    bounds: R,
    painter: &'a egui::Painter,
}

impl Draw for PreviewBounds<'_> {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, _: bool) {
        self.poly(&[a, b], false, width, ink, false);
    }

    fn poly(&mut self, pts: &[P], _: bool, width: f32, _: Ink, _: bool) {
        let mut b = R::nothing();
        pts.iter().for_each(|q| b.extend(*q));
        if b.is_valid() {
            self.bounds.union(b.expand(width / 2.0));
        }
    }

    fn circle(&mut self, c: P, r: f32, width: f32, _: Ink, _: bool) {
        let d = r + width / 2.0;
        self.bounds.union(R::from_points(c - p(d, d), c + p(d, d)));
    }

    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.styled_text(pos, text, &render::TextStyle::plain(size, h, v), ink);
    }

    fn styled_text(&mut self, pos: P, text: &str, style: &render::TextStyle, _: Ink) {
        if text.is_empty() || style.size <= 0.0 {
            return;
        }
        let scale = 8.0;
        let galley = self.painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(style.size * scale * 1.25), egui::Color32::WHITE);
        let size = galley.size() / scale;
        let (w, h) = (size.x * style.width, size.y);
        let x = match style.h { Anchor::Left => 0.0, Anchor::Center => -w / 2.0, Anchor::Right => -w };
        let y = match style.v { VAnchor::Top => 0.0, VAnchor::Middle => -h / 2.0, VAnchor::Bottom => -h };
        for q in [p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)] {
            self.bounds.extend(pos + q.turned(style.angle));
        }
    }

    fn image_quad(&mut self, _: &openecraft_core::model::ImageItem, corners: &[P; 4]) {
        corners.iter().for_each(|q| self.bounds.extend(*q));
    }
}

/// The grips and the turning handle of the selected element, the one under the pointer
/// `hover` or dragged filled and larger, and the pointer telling what they do.
fn draw_handles(ui: &egui::Ui, se: &SymbolEditor, u: &UserSymbol, painter: &egui::Painter, pal: &Palette, to_screen: impl Fn(P) -> Pos2, hover: Option<Pos2>) {
    let h = handles(se, u, to_screen);
    let dragging = se.grip.as_ref().map(|(g, _)| Handle::Grip(g.grip)).or(se.turning.as_ref().map(|_| Handle::Turn));
    let hover_handle = hover.filter(|_| se.drag.is_none() && dragging.is_none()).and_then(|s| h.hit(s));
    h.cursor(ui.ctx(), hover_handle, dragging);
    let turning = se.turning.as_ref().zip(hover).map(|((_, t), s)| (s, t.deg));
    h.draw(painter, (pal.selected, pal.paper), dragging.or(hover_handle), turning);
}

/// The select tool: the turning handle and the grips of the selected element, else
/// the element or connection point under the pointer, dragged to move it.
fn select(ui: &egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, resp: &egui::Response, (to_mm, to_screen): (impl Fn(Pos2) -> P + Copy, impl Fn(P) -> Pos2 + Copy), (ptr, clicked): (Option<P>, bool)) {
    let tol = 6.0 / se.zoom;
    if resp.drag_started_by(PointerButton::Primary) {
        if let Some(s) = ui.input(|i| i.pointer.press_origin()) {
            let q = to_mm(s);
            // The turning handle and the grips of the selected element first.
            match (se.selected(u), handles(se, u, to_screen).hit(s)) {
                (Some(i), Some(Handle::Turn)) => se.turning = symbol_grips::start_turn(&u.prims[i]).map(|t| (t.clone(), Turn::new(t.pivot, q))),
                (Some(i), Some(Handle::Grip(g))) => se.grip = symbol_grips::grab(&u.prims[i], g).map(|g| (g, None)),
                _ => {
                    se.hit = symlib::hit(u, q, tol);
                    let step = if matches!(se.hit, Some(Hit::Pin(_))) { GRID } else { DRAW_SNAP };
                    se.drag = se.hit.map(|_| symlib::snap(q, step));
                }
            }
        }
    }
    if let (Some(i), Some(q)) = (se.selected(u), resp.interact_pointer_pos().map(to_mm)) {
        if let Some((g, last)) = &mut se.grip {
            let at = symlib::snap(q, DRAW_SNAP);
            if *last != Some(at) {
                symbol_grips::drag(&mut u.prims[i], g, at);
                *last = Some(at);
            }
        }
        if let Some((t, turn)) = &mut se.turning {
            if let Some(deg) = turn.to(ui.input(|i| i.modifiers.alt), t.pivot, q) {
                symbol_grips::turn(&mut u.prims[i], t, deg);
            }
        }
    }
    if let (Some(last), Some(q)) = (se.drag, resp.interact_pointer_pos().map(to_mm)) {
        let step = if matches!(se.hit, Some(Hit::Pin(_))) { GRID } else { DRAW_SNAP };
        let q = symlib::snap(q, step);
        let d = q - last;
        if d.x != 0.0 || d.y != 0.0 {
            match se.hit {
                Some(Hit::Pin(i)) if i < u.pins.len() => u.pins[i].pos = u.pins[i].pos + d,
                Some(Hit::Prim(i)) if i < u.prims.len() => symlib::translate(&mut u.prims[i], d),
                _ => {}
            }
            se.drag = Some(q);
        }
    }
    if resp.drag_stopped() {
        se.stop_drag();
    }
    if clicked {
        se.hit = ptr.and_then(|q| symlib::hit(u, q, tol));
    }
}

fn add_block(se: &mut SymbolEditor, u: &mut UserSymbol, pos: P) {
    u.prims.push(Prim::PropertyBlock(PropertyBlock {
        rows: vec![BlockRow::Field(FieldKind::FunctionText), BlockRow::Property("part.number".into()), BlockRow::Property("function.manufacturer".into())],
        pos, step: p(0., 3.), size: 2.5, anchor: Anchor::Left, angle: 0., align: BlockAlign::Start, color: None,
    }));
    se.hit = Some(Hit::Prim(u.prims.len() - 1));
}

fn add_pin(se: &mut SymbolEditor, u: &mut UserSymbol, pos: P) {
    if !u.pins.iter().any(|pin| pin.pos.same(pos)) {
        u.pins.push(UserPin { pos, label: symlib::next_pin_label(u), internal: false });
        se.hit = Some(Hit::Pin(u.pins.len() - 1));
    }
}

#[cfg(test)]
mod tests;
