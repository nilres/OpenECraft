//! The export window: what it holds, and its row to take the settings from an export profile of the project and to keep
//! them as one.

use super::edit_copy;
use super::plugins_ui::form_args;
use crate::session::Session;
use openecraft_api::Exporter;
use openecraft_core::charset::Charset;
use openecraft_core::interchange;
use openecraft_core::model::integration::ExportProfile;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};

/// Marks the text of a revision marking chosen in the export window; without it the export follows the project.
pub const CHOSEN: &str = "=";

/// An export whose parameters are being entered.
pub struct ExportForm {
    pub exporter: Exporter,
    /// The language of the texts; none: the source language.
    pub lang: Option<String>,
    /// The text of each parameter.
    pub texts: Vec<String>,
    /// The name of the profile chosen or to save.
    pub name: String,
    /// The characters of the target, from the profile chosen.
    pub charset: Option<Charset>,
}

/// What the row of the profiles asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileAsk {
    Choose(String),
    Save,
    Delete,
}

/// Whether the export `e` takes a revision marking of its own (`style` and `since`).
pub fn marks_revisions(e: &Exporter) -> bool {
    e.params.iter().any(|p| p.name == "style") && e.params.iter().any(|p| p.name == "since")
}

/// The export profiles of the project for the export `e`.
fn profiles<'a>(prj: &'a Project, e: &Exporter) -> Vec<&'a ExportProfile> {
    interchange::profiles(prj).into_iter().filter(|p| p.exporter == e.name).collect()
}

/// The row of the profiles and that of the language, in the grid of the export window.
pub fn profile_rows(ui: &mut egui::Ui, prj: &Project, form: &mut ExportForm) -> Option<ProfileAsk> {
    let mut ask = None;
    let all = profiles(prj, &form.exporter);
    let known = all.iter().any(|p| p.name == form.name.trim());
    ui.label(tr("Export profile")).on_hover_text(tr("The settings of this window kept in the project under a name; File › Export and the command line run the export with them"));
    ui.horizontal(|ui| {
        if !all.is_empty() {
            egui::ComboBox::from_id_salt("export_profile").selected_text(if known { form.name.trim() } else { tr("None") }).show_ui(ui, |ui| {
                for p in &all {
                    if ui.selectable_label(p.name == form.name.trim(), &p.name).clicked() {
                        ask = Some(ProfileAsk::Choose(p.name.clone()));
                    }
                }
            });
        }
        ui.add(egui::TextEdit::singleline(&mut form.name).hint_text(tr("Name")).desired_width(140.0));
        let hover = tr("Keeps the settings under this name, instead of those the profile of this name has; a password is never kept");
        if ui.add_enabled(!form.name.trim().is_empty(), egui::Button::new(tr("Save"))).on_hover_text(hover).clicked() {
            ask = Some(ProfileAsk::Save);
        }
        if known && ui.button(tr("Delete")).clicked() {
            ask = Some(ProfileAsk::Delete);
        }
    });
    ui.end_row();
    ui.label(tr("Language"));
    let source = tr("Source language");
    egui::ComboBox::from_id_salt("export_language").selected_text(form.lang.as_deref().unwrap_or(source)).show_ui(ui, |ui| {
        ui.selectable_value(&mut form.lang, None, source);
        for l in prj.languages.all() {
            ui.selectable_value(&mut form.lang, Some(l.clone()), &l);
        }
    });
    ui.end_row();
    ask
}

/// Does what the row of the profiles asks for, and gives the message for the user. `page`: the name of the page open.
pub fn profile_step(session: &mut Session, form: &mut ExportForm, page: &str, ask: ProfileAsk) -> Result<Option<String>, String> {
    match ask {
        ProfileAsk::Choose(name) => {
            let p = interchange::profile(&session.prj, &name)?.clone();
            fill(form, &p, page)?;
            Ok(None)
        }
        ProfileAsk::Save => {
            let p = kept(&session.prj, form, page)?;
            let name = p.name.clone();
            edit_copy(session, "set_export_profile", |prj| interchange::put_profile(prj, p))?;
            form.name = name.clone();
            let password = form.exporter.params.iter().zip(&form.texts).any(|(p, t)| p.name == "password" && !t.is_empty());
            Ok(Some(if password { tr_fmt!("Export profile {} saved, without the password", name) } else { tr_fmt!("Export profile {} saved", name) }))
        }
        ProfileAsk::Delete => {
            let name = form.name.trim().to_string();
            edit_copy(session, "remove_export_profile", |prj| interchange::remove_profile(prj, &name).map(|_| ()))?;
            form.name.clear();
            form.charset = None;
            Ok(Some(tr_fmt!("Export profile {} deleted", name)))
        }
    }
}

/// Fills the window with the settings of the profile. A profile without a page takes the page open; what is typed as
/// password stays, since no profile has one.
fn fill(form: &mut ExportForm, p: &ExportProfile, page: &str) -> Result<(), String> {
    interchange::profile_args(p, &form.exporter.params)?;
    let marks = marks_revisions(&form.exporter);
    let section = p.options.get("working_section").is_some_and(|s| !s.trim().is_empty());
    for (param, t) in form.exporter.params.iter().zip(form.texts.iter_mut()) {
        let value = p.options.get(param.name.as_ref());
        *t = match param.name.as_ref() {
            "password" => continue,
            "page" if value.is_none() && !section => page.to_string(),
            "style" | "since" if marks => value.map(|v| format!("{CHOSEN}{v}")).unwrap_or_default(),
            _ => value.cloned().unwrap_or_default(),
        };
    }
    form.name = p.name.clone();
    form.lang = Some(p.language.clone()).filter(|l| !l.is_empty());
    form.charset = p.charset.clone();
    Ok(())
}

/// The profile with the settings of the window. The page open is not named in it (the export takes the page open when it
/// runs); a page left empty is kept as all pages.
fn kept(prj: &Project, form: &ExportForm, page: &str) -> Result<ExportProfile, String> {
    let name = form.name.trim().to_string();
    let old = interchange::profiles(prj).into_iter().find(|p| p.name == name);
    if old.is_some_and(|p| p.exporter != form.exporter.name) {
        return Err(tr_fmt!("The export profile {} belongs to another export: choose another name", name));
    }
    let marks = marks_revisions(&form.exporter);
    let mut profile = ExportProfile {
        name,
        exporter: form.exporter.name.to_string(),
        language: form.lang.clone().unwrap_or_default(),
        charset: form.charset.clone().or_else(|| old.and_then(|p| p.charset.clone())),
        ..Default::default()
    };
    for (param, t) in form.exporter.params.iter().zip(&form.texts) {
        let value = match param.name.as_ref() {
            "password" | "file" => None,
            "page" if t.trim().is_empty() => (!param.required).then_some(""),
            "page" => Some(t.trim()).filter(|t| *t != page),
            "style" | "since" if marks => t.strip_prefix(CHOSEN),
            _ => Some(t.as_str()).filter(|t| !t.trim().is_empty()),
        };
        if let Some(v) = value {
            form_args(std::slice::from_ref(param), &[v.to_string()])?;
            profile.options.insert(param.name.to_string(), v.to_string());
        }
    }
    Ok(profile)
}

#[cfg(test)]
mod tests;
