//! Cross reference settings: format, structure, interruption points, contact images.

use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::{ContactImageForm, ContactImageLine, ContactImageOptions, ContactImagePlace, CrossRefs, InterruptionMode, XrefPage, XrefStructure};
use openecraft_core::references;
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

/// Further settings of how a reference is written, with an example.
pub fn reference_format(ui: &mut egui::Ui, x: &mut CrossRefs) {
    use openecraft_core::model::ReferenceFormat;
    let title = |name: &str| match name {
        "parentheses" => (tr("In parentheses"), "(/3.4)"),
        "row_first" => (tr("Row before the column"), "/3.B.4"),
        "omit_same_page" => (tr("Without the page on the same page"), ".4"),
        _ => (tr("Only the differing aspects of another page"), "+CAB2/3.4"),
    };
    for (name, field) in ReferenceFormat::FLAGS {
        let (text, example) = title(name);
        ui.add_enabled(name != "row_first" || x.row, egui::Checkbox::new(field(&mut x.format), text)).on_hover_text(tr_fmt!("Example: {}", example));
    }
    egui::CollapsingHeader::new(tr("Prefix by the kind of the target page")).id_salt("reference_prefixes").default_open(!x.format.prefixes.is_empty()).show(ui, |ui| {
        egui::Grid::new("reference_prefixes").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            for class in ReferenceFormat::CLASSES {
                let mut own = x.format.prefixes.contains_key(class);
                let name = match class {
                    "schematic" => tr("Schematic"),
                    "overview" => tr("Overview"),
                    "graphic" => tr("Graphics"),
                    "report" => tr("Report"),
                    ReferenceFormat::EXTERNAL => tr("Main project of a subproject"),
                    _ => tr("Panel layout"),
                };
                if ui.checkbox(&mut own, name).changed() {
                    if own {
                        x.format.prefixes.insert(class.into(), x.prefix.clone());
                    } else {
                        x.format.prefixes.remove(class);
                    }
                }
                match x.format.prefixes.get_mut(class) {
                    Some(prefix) => drop(ui.add(egui::TextEdit::singleline(prefix).desired_width(60.0))),
                    None => drop(ui.weak(x.prefix.as_str())),
                }
                ui.end_row();
            }
        });
    });
}

/// The name of a representation type that takes part in cross references.
pub fn representation_title(key: &str) -> &'static str {
    match key {
        "multi_line" => tr("Multi-line"),
        "single_line" => tr("Single-line"),
        "pair_cross_reference" => tr("Pair cross-reference"),
        "overview" => tr("Overview"),
        "pid" => tr("P&I diagram"),
        "fluid" => tr("Fluid power"),
        "topology" => tr("Topology"),
        _ => tr("Functional"),
    }
}

/// The table of the representation types: a row per type a function is drawn in, a column per type it refers to.
pub fn reference_table(ui: &mut egui::Ui, x: &mut CrossRefs) {
    use openecraft_core::representation::referring_types;
    egui::CollapsingHeader::new(tr("Which representation types refer to each other")).id_salt("reference_table").default_open(!x.unreferred.is_empty()).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("reference_table").show(ui, |ui| {
            egui::Grid::new("reference_table").striped(true).show(ui, |ui| {
                ui.weak(tr("From / to"));
                referring_types().for_each(|to| {
                    ui.label(representation_title(to.key));
                });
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
        ContactImagePlace::None => tr("No contact image"),
    }
}

pub fn contact_image_form_title(f: ContactImageForm) -> &'static str {
    match f {
        ContactImageForm::Mirror => tr("Contacts with connection points"),
        ContactImageForm::Cross => tr("Cross with cross references"),
        ContactImageForm::Table => tr("Table with cross references"),
    }
}

fn contact_image_line_title(l: ContactImageLine) -> &'static str {
    match l {
        ContactImageLine::Hidden => tr("Not shown"),
        ContactImageLine::Above => tr("Above the image"),
        ContactImageLine::Below => tr("Below the image"),
    }
}

fn contact_image_flag_title(name: &str) -> (&'static str, &'static str) {
    match name {
        "references_left" => (tr("Cross references on the left"), tr("In rows left of the contacts, upright above them")),
        "upright" => (tr("Arrange vertically"), tr("The contacts stand upright side by side; a table has its headings on the left")),
        "underline_nc" => (tr("Underline normally closed contacts"), tr("Underlines the cross references of normally closed and changeover contacts")),
        "small_texts" => (tr("Small texts"), tr("Smaller cross references and connection point designations")),
        "hide_first_pin" => (tr("Hide the first designation"), tr("Leaves out the first connection point designation of each contact")),
        "hide_second_pin" => (tr("Hide the second designation"), tr("Leaves out the second connection point designation of each contact")),
        "own_reference" => (tr("Own cross reference"), tr("Writes the place of the symbol itself above the image")),
        _ => (tr("Only placed contacts"), tr("Leaves out the contacts of the parts that are not placed")),
    }
}

/// Does the option change a contact image of the form.
fn flag_applies(name: &str, form: ContactImageForm) -> bool {
    match name {
        "references_left" | "hide_first_pin" | "hide_second_pin" => form == ContactImageForm::Mirror,
        "upright" | "placed_only" => form != ContactImageForm::Cross,
        _ => true,
    }
}

/// Form and options of a contact image: of the project or of one device.
pub fn contact_image_style_ui(ui: &mut egui::Ui, id: &str, form: &mut ContactImageForm, options: &mut ContactImageOptions) {
    ui.horizontal_wrapped(|ui| {
        for f in ContactImageForm::ALL {
            ui.radio_value(form, f, contact_image_form_title(f));
        }
    });
    for (name, field) in ContactImageOptions::FLAGS {
        let (title, hint) = contact_image_flag_title(name);
        ui.add_enabled(flag_applies(name, *form), egui::Checkbox::new(field(options), title)).on_hover_text(hint);
    }
    egui::Grid::new((id, "contact_lines")).num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
        for ((name, field), title) in ContactImageOptions::LINES.into_iter().zip([tr("Number of the first part"), tr("Number of the second part"), tr("Type of the first part"), tr("Type of the second part")]) {
            ui.label(title);
            let place = field(options);
            egui::ComboBox::from_id_salt((id, name)).selected_text(contact_image_line_title(*place)).show_ui(ui, |ui| {
                for l in ContactImageLine::ALL {
                    ui.selectable_value(place, l, contact_image_line_title(l));
                }
            });
            ui.end_row();
        }
        ui.label(tr("Rotation"));
        egui::ComboBox::from_id_salt((id, "rotation")).selected_text(format!("{}°", options.rotation)).show_ui(ui, |ui| {
            for r in ContactImageOptions::ROTATIONS {
                ui.selectable_value(&mut options.rotation, r, format!("{r}°"));
            }
        });
        ui.end_row();
        if *form != ContactImageForm::Mirror {
            for (title, size) in [(tr("Width"), &mut options.table_width), (tr("Height"), &mut options.table_height)] {
                ui.label(title);
                ui.add(egui::DragValue::new(size).range(0.0..=ContactImageOptions::MAX_TABLE).clamp_existing_to_range(false).speed(0.5).suffix(" mm")).on_hover_text(tr("The least size of the cross or table; 0: as its entries need"));
                ui.end_row();
            }
        }
    });
    if *form != ContactImageForm::Table {
        return;
    }
    egui::Grid::new((id, "contact_headings")).num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
        for ((_, field), title) in ContactImageOptions::HEADINGS.into_iter().zip([tr("Heading of main contacts"), tr("Heading of normally open contacts"), tr("Heading of normally closed contacts")]) {
            ui.label(title);
            ui.add(egui::TextEdit::singleline(field(options)).desired_width(60.0)).on_hover_text(tr("Empty: the contact itself"));
            ui.end_row();
        }
    });
}
