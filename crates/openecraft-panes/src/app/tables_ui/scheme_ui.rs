//! The scheme of a table in the pane: which columns it shows and a file gets, in which order, and which of
//! them only inform. A scheme is an export profile (`openecraft_core::tables::scheme`).

use openecraft_core::model::integration::ExportProfile;
use openecraft_core::model::Project;
use openecraft_core::tables::{self, scheme, TableKind};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// A column offered in the editor of a scheme.
#[derive(Clone, Debug, PartialEq)]
pub struct EditColumn {
    /// The name in the profile: the English name, or the key of a property.
    pub name: String,
    pub index: usize,
    pub shown: bool,
    pub information: bool,
    pub heading: String,
}

/// A scheme being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemeEdit {
    /// The name of the scheme it was opened from; empty: a new one.
    pub saved: String,
    pub name: String,
    pub language: String,
    pub filter: String,
    pub csv: bool,
    pub columns: Vec<EditColumn>,
}

impl SchemeEdit {
    /// The scheme `p` of the table `kind` to edit, or a new one with all columns.
    pub fn new(prj: &Project, kind: TableKind, p: Option<&ExportProfile>) -> SchemeEdit {
        let properties = tables::property_columns(prj, kind, &tables::ViewUnits::new());
        let name = |i: usize| kind.columns().get(i).map_or_else(|| properties[i - kind.columns().len()].key.clone(), |c| c.name.to_string());
        let column = |index: usize, shown: bool| EditColumn { name: name(index), index, shown, information: false, heading: String::new() };
        let total = tables::column_count(prj, kind);
        let Some(p) = p else {
            return SchemeEdit { saved: String::new(), name: String::new(), language: String::new(), filter: String::new(), csv: false, columns: (0..total).map(|i| column(i, true)).collect() };
        };
        let of = scheme::Scheme::of_profile(prj, p).map(|s| s.columns).unwrap_or_default();
        let mut columns: Vec<EditColumn> = of.iter().map(|c| EditColumn { information: c.information, heading: c.heading.clone().unwrap_or_default(), ..column(c.index, true) }).collect();
        columns.extend((0..total).filter(|i| !of.iter().any(|c| c.index == *i)).map(|i| column(i, false)));
        SchemeEdit { saved: p.name.clone(), name: p.name.clone(), language: p.language.clone(), filter: p.options.get("filter").cloned().unwrap_or_default(), csv: p.exporter == scheme::CSV, columns }
    }

    /// The export profile of the scheme, once it is one: a name, a column at least, no heading twice.
    pub fn profile(&self, prj: &Project, kind: TableKind) -> Result<ExportProfile, String> {
        if self.name.trim().is_empty() {
            return Err(tr("An export profile needs a name").to_string());
        }
        let shown: Vec<&EditColumn> = self.columns.iter().filter(|c| c.shown).collect();
        if shown.is_empty() {
            return Err(tr("The scheme needs a column").to_string());
        }
        if let Some(c) = shown.iter().find(|c| c.heading.contains(';')) {
            return Err(tr_fmt!("A heading cannot contain {}: {}", ";", c.heading));
        }
        let entry = |c: &&EditColumn| if c.heading.trim().is_empty() { c.name.clone() } else { format!("{}={}", c.name, c.heading.trim()) };
        let information: Vec<&str> = shown.iter().filter(|c| c.information).map(|c| c.name.as_str()).collect();
        let options = [("table", kind.key().to_string()), ("columns", shown.iter().map(entry).collect::<Vec<_>>().join(";")), ("information", information.join(";")), ("filter", self.filter.trim().to_string())];
        let old = openecraft_core::interchange::profile(prj, self.name.trim()).ok();
        if old.is_some_and(|p| !scheme::is_scheme(p)) {
            return Err(tr_fmt!("The export profile {} is no scheme of a table", self.name.trim()));
        }
        // Another scheme, maybe of another table, is not written over.
        if old.is_some_and(|p| p.name != self.saved) {
            return Err(tr_fmt!("{} exists already", self.name.trim()));
        }
        let p = ExportProfile {
            name: self.name.trim().to_string(),
            exporter: if self.csv { scheme::CSV } else { scheme::XLSX }.to_string(),
            language: self.language.clone(),
            options: options.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect(),
            charset: old.and_then(|p| p.charset.clone()),
        };
        scheme::Scheme::of_profile(prj, &p)?.headings(prj)?;
        Ok(p)
    }
}

/// What the editor of a scheme is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SchemeAsk {
    Save,
    Delete,
    Close,
}

/// The editor of a scheme under the toolbar of the table.
pub fn scheme_editor(ui: &mut egui::Ui, prj: &Project, kind: TableKind, edit: &mut SchemeEdit) -> Option<SchemeAsk> {
    let mut ask = None;
    let properties = tables::property_columns(prj, kind, &tables::ViewUnits::new());
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Name"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut edit.name, 140.0));
        ui.label(tr("Language"));
        let source = tr("Source language");
        egui::ComboBox::from_id_salt("tbl_scheme_lang").selected_text(if edit.language.is_empty() { source } else { &edit.language }).show_ui(ui, |ui| {
            ui.selectable_value(&mut edit.language, String::new(), source);
            for l in prj.languages.all() {
                ui.selectable_value(&mut edit.language, l.clone(), &l);
            }
        });
        ui.label(tr("Filter"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut edit.filter, 140.0));
        ui.selectable_value(&mut edit.csv, false, "Excel");
        ui.selectable_value(&mut edit.csv, true, "CSV");
        if ui.button(tr("Save")).clicked() {
            ask = Some(SchemeAsk::Save);
        }
        if ui.add_enabled(!edit.saved.is_empty(), egui::Button::new(tr("Delete"))).clicked() {
            ask = Some(SchemeAsk::Delete);
        }
        if ui.button(tr("Close")).clicked() {
            ask = Some(SchemeAsk::Close);
        }
    });
    let mut moved = None;
    egui::ScrollArea::vertical().id_salt("tbl_scheme").max_height(180.0).show(ui, |ui| {
        egui::Grid::new("tbl_scheme_columns").striped(true).num_columns(4).show(ui, |ui| {
            for h in [tr("Column"), tr("Heading in the file"), tr("Only informs"), ""] {
                ui.strong(h);
            }
            ui.end_row();
            let last = edit.columns.len().saturating_sub(1);
            for (i, c) in edit.columns.iter_mut().enumerate() {
                let built_in = kind.columns();
                let name = built_in.get(c.index).map_or_else(|| properties.get(c.index - built_in.len()).map_or(c.name.as_str(), |p| p.name.as_str()), |b| tr(b.name));
                ui.checkbox(&mut c.shown, name);
                ui.add_enabled(c.shown, egui::TextEdit::singleline(&mut c.heading).desired_width(140.0));
                ui.add_enabled(c.shown, egui::Checkbox::new(&mut c.information, "")).on_hover_text(tr("A change of this column in the file is not applied"));
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        moved = Some((i, i - 1));
                    }
                    if ui.add_enabled_ui(i < last, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        moved = Some((i, i + 1));
                    }
                });
                ui.end_row();
            }
        });
    });
    if let Some((a, b)) = moved {
        edit.columns.swap(a, b);
    }
    ask
}
