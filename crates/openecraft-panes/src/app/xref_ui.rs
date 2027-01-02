//! Cross reference settings: format, structure, interruption points, contact images.

use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::{ContactImageForm, ContactImagePlace, CrossRefs, InterruptionMode, ReferenceFormat, XrefPage, XrefStructure};
use openecraft_core::references;
use super::go_to_ui::representation_title;
use openecraft_i18n::{tr, tr_fmt};

/// The cross reference settings `after` instead of the project's, as an edit that stays open while the user types or
/// clicks: one undo step at the commit after the gesture.
pub fn open_xref(session: &mut Session, after: CrossRefs) -> Result<(), String> {
    if after == session.prj.xref {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::xref(session.prj.xref.clone()), FieldValue::xref(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

pub fn structure_title(s: XrefStructure) -> &'static str {
    match s {
        XrefStructure::Different => tr("When it differs from the page"),
        XrefStructure::Always => tr("Always"),
        XrefStructure::Never => tr("Never"),
    }
}

pub fn page_title(p: XrefPage) -> &'static str {
    match p {
        XrefPage::Full => tr("Full page name"),
        XrefPage::LocalInSection => tr("Number within the section if the target is in the same section"),
    }
}

pub fn interruption_title(m: InterruptionMode) -> &'static str {
    match m {
        InterruptionMode::All => tr("All other points of the name"),
        InterruptionMode::Star => tr("Star: the first point refers to all, the others to it"),
        InterruptionMode::Pairs => tr("Pairs in schematic order (1-2, 3-4 …)"),
        InterruptionMode::Chain => tr("Chain: outgoing points to the next page, incoming points to the previous one"),
    }
}

pub fn display_title(d: references::Display) -> &'static str {
    match d {
        references::Display::Automatic => tr("Automatic"),
        references::Display::Never => tr("Never"),
        references::Display::Always => tr("Always"),
    }
}

/// The display switch of the cross references (`own`: the stored value, empty for
/// none) with `inherit` as the entry of no value. Gives the value picked.
pub fn display_row(ui: &mut egui::Ui, id: &str, own: &str, inherit: &'static str) -> Option<String> {
    ui.horizontal(|ui| {
        ui.label(tr("Cross references"));
        display_field(ui, id, own, inherit)
    })
    .inner
}

/// Only the combo box of [`display_row`], for aligned two-column grids.
pub fn display_field(ui: &mut egui::Ui, id: &str, own: &str, inherit: &'static str) -> Option<String> {
    let title = |v: &str| references::Display::from_code(v).map_or(inherit, display_title);
    let mut chosen = own.to_string();
    egui::ComboBox::from_id_salt(id).selected_text(title(&chosen)).show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, String::new(), inherit);
        for d in references::Display::ALL {
            ui.selectable_value(&mut chosen, d.code().to_string(), display_title(d));
        }
    })
    .response
    .on_hover_text(tr("Automatic: as the drawing decides; Never: no cross references; Always: also those the function beside it of the same device shows"));
    (chosen != own).then_some(chosen)
}

/// A reference to the page 3 of the structure `designation`, as the settings write it.
pub fn sample_reference(x: &CrossRefs, designation: &str, column: &str) -> String {
    let place = match (x.row, x.format.row_first) {
        (false, _) => column.to_string(),
        (true, false) => format!("{column}{}B", x.effective_row_separator()),
        (true, true) => format!("B{}{column}", x.effective_row_separator()),
    };
    let text = format!("{designation}{}3{}{place}", x.prefix, x.separator);
    if x.format.parentheses { format!("({text})") } else { text }
}

/// Further settings of how a reference is written.
pub fn reference_format(ui: &mut egui::Ui, x: &mut CrossRefs) {
    for (name, field) in ReferenceFormat::FLAGS {
        let (text, example, applies) = match name {
            "parentheses" => (tr("In parentheses"), "(/3.4)", true),
            "row_first" => (tr("Row before the column"), "/3.B.4", x.row),
            "omit_same_page" => (tr("Without the page on the same page"), ".4", true),
            _ => (tr("Only the differing aspects of another page"), "+CAB2/3.4", x.structure == XrefStructure::Different),
        };
        ui.add_enabled(applies, egui::Checkbox::new(field(&mut x.format), text)).on_hover_text(tr_fmt!("Example: {}", example));
    }
    egui::CollapsingHeader::new(tr("Prefix by the kind of the target page")).id_salt("reference_prefixes").default_open(!x.format.prefixes.is_empty()).show(ui, |ui| {
        egui::Grid::new("reference_prefixes").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            for class in ReferenceFormat::CLASSES {
                let name = match class {
                    "schematic" => tr("Schematic"),
                    "overview" => tr("Overview"),
                    "graphic" => tr("Graphics"),
                    "report" => tr("Report"),
                    _ => tr("Panel layout"),
                };
                let mut own = x.format.prefixes.contains_key(class);
                if ui.checkbox(&mut own, name).changed() {
                    if own {
                        x.format.prefixes.insert(class.into(), x.prefix.clone());
                    } else {
                        x.format.prefixes.remove(class);
                    }
                }
                match x.format.prefixes.get_mut(class) {
                    Some(prefix) => ui.add(egui::TextEdit::singleline(prefix).desired_width(60.0)),
                    None => ui.weak(x.prefix.as_str()),
                };
                ui.end_row();
            }
        });
    });
}

/// The table of the representation types: a row per type a function is drawn in, a column per type it refers to.
pub fn reference_table(ui: &mut egui::Ui, x: &mut CrossRefs) {
    use openecraft_core::representation::referring_types;
    egui::CollapsingHeader::new(tr("Which representation types refer to each other")).id_salt("reference_table").default_open(!x.unreferred.is_empty()).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("reference_table").show(ui, |ui| {
            egui::Grid::new("reference_table").striped(true).show(ui, |ui| {
                ui.weak(tr("From / to"));
                for to in referring_types() {
                    ui.label(representation_title(to.key));
                }
                ui.end_row();
                for from in referring_types() {
                    ui.label(representation_title(from.key));
                    for to in referring_types() {
                        let at = x.unreferred.iter().position(|(a, b)| a == from.key && b == to.key);
                        let mut on = at.is_none();
                        let hint = tr_fmt!("A function drawn in {} shows its cross references to {}", representation_title(from.key), representation_title(to.key));
                        if ui.checkbox(&mut on, "").on_hover_text(hint).changed() {
                            match at {
                                Some(i) => drop(x.unreferred.remove(i)),
                                None => x.unreferred.push((from.key.into(), to.key.into())),
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        });
    });
}

pub fn contact_image_place_title(p: ContactImagePlace) -> &'static str {
    match p {
        ContactImagePlace::Symbol => tr("Below the symbol"),
        ContactImagePlace::PageBottom => tr("At the bottom of the page"),
    }
}

pub fn contact_image_form_title(f: ContactImageForm) -> &'static str {
    match f {
        ContactImageForm::Mirror => tr("Contacts with connection points"),
        ContactImageForm::Cross => tr("Cross with cross references"),
    }
}
