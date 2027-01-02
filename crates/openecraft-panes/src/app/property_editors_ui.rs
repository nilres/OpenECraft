//! The property editors of the plugins at the field of a property: a list of values to choose from, or a dialog. The
//! editor is asked once when the user opens it, beside the window, since a plugin may take its time; the value it gives
//! is written by the caller like one that was typed.

use super::plugins_ui::{form_args, param_row};
use crate::jobs::Job;
use egui::RichText;
use openecraft_api::params::{self, text, Args};
use openecraft_api::{Plugins, PropertyAsk, PropertyChoice, PropertyEditor, PropertyEditorKind, PropertyForm};
use openecraft_core::model::Project;
use openecraft_core::properties::{Object, PropDef};
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};

/// The field the editors are offered at.
pub struct Field<'a> {
    pub plugins: &'a Plugins,
    pub prj: &'a Project,
    /// The objects that get the value.
    pub objects: &'a [Object],
    pub key: &'a str,
    pub def: &'a PropDef,
    /// The value of their own.
    pub value: &'a str,
}

/// The editor opened at a field of a list of properties.
#[derive(Default)]
pub struct EditorState {
    // Boxed: it holds a whole project, and every list of properties has one of these.
    opened: Option<Box<Opened>>,
}

struct Opened {
    editor: PropertyEditor,
    question: Question,
    shown: Shown,
    /// The pass its field was drawn in last: once the field is gone or the list was closed, the editor is asked anew.
    pass: u64,
}

/// What an editor is asked, kept for the thread it runs on.
#[derive(Clone)]
struct Question {
    prj: Project,
    objects: Vec<Object>,
    key: String,
    value: String,
}

enum Shown {
    Choices(Asked<Vec<PropertyChoice>>),
    Dialog {
        form: Asked<PropertyForm>,
        /// The text typed for each field of the form.
        texts: Vec<String>,
        value: Option<Asked<String>>,
    },
}

enum Asked<T> {
    Waits(Job<Result<T, String>>),
    Answered(Result<T, String>),
}

impl<T: Send + 'static> Asked<T> {
    fn start(ctx: &egui::Context, name: &str, question: &Question, ask: impl FnOnce(&PropertyAsk) -> Result<T, String> + Send + 'static) -> Asked<T> {
        let (q, lang) = (question.clone(), openecraft_i18n::lang());
        let work = move || openecraft_i18n::with_lang(lang, || ask(&PropertyAsk { prj: &q.prj, objects: &q.objects, key: &q.key, value: &q.value }));
        Asked::Waits(Job::start(name.to_string(), ctx, work))
    }

    /// The answer once it is there.
    fn answer(&mut self) -> Option<&Result<T, String>> {
        if let Asked::Waits(job) = self {
            let done = job.take()?;
            *self = Asked::Answered(done.unwrap_or_else(Err));
        }
        match self {
            Asked::Answered(answer) => Some(answer),
            Asked::Waits(_) => None,
        }
    }
}

impl Opened {
    fn ask(ctx: &egui::Context, editor: &PropertyEditor, field: &Field) -> Opened {
        let question = Question { prj: field.prj.clone(), objects: field.objects.to_vec(), key: field.key.to_string(), value: field.value.to_string() };
        let shown = match editor.kind.clone() {
            PropertyEditorKind::Choices(run) => Shown::Choices(Asked::start(ctx, &editor.name, &question, move |q| run(q))),
            PropertyEditorKind::Dialog { form, .. } => Shown::Dialog { form: Asked::start(ctx, &editor.name, &question, move |q| form(q)), texts: Vec::new(), value: None },
        };
        Opened { editor: editor.clone(), question, shown, pass: ctx.cumulative_pass_nr() }
    }

    fn is(&self, editor: &PropertyEditor, field: &Field) -> bool {
        self.editor.name == editor.name && self.question.key == field.key && self.question.objects == field.objects
    }
}

/// A button for each editor of the property of `field`; the value the user took from one of them.
pub fn buttons(ui: &mut egui::Ui, st: &mut EditorState, field: &Field) -> Option<String> {
    let pass = ui.ctx().cumulative_pass_nr();
    st.opened.take_if(|o| o.pass + 1 < pass);
    let mut given = None;
    for editor in field.plugins.property_editors().filter(|e| e.edits(field.def)) {
        let taken = ui.push_id((&editor.name, field.key), |ui| match editor.kind {
            PropertyEditorKind::Choices(_) => {
                let button = icons::button(ui, Icon::ChevronDown, text(&editor.title));
                egui::Popup::menu(&button).show(|ui| {
                    if !st.opened.as_ref().is_some_and(|o| o.is(editor, field)) {
                        st.opened = Some(Box::new(Opened::ask(ui.ctx(), editor, field)));
                    }
                    choices(ui, st.opened.as_mut()?, field.value)
                })?.inner
            }
            PropertyEditorKind::Dialog { .. } => {
                if icons::button(ui, Icon::Dots, text(&editor.title)).clicked() {
                    st.opened = Some(Box::new(Opened::ask(ui.ctx(), editor, field)));
                }
                let (taken, close) = dialog(ui.ctx(), st.opened.as_mut().filter(|o| o.is(editor, field))?);
                if close {
                    st.opened = None;
                }
                taken
            }
        });
        given = given.or(taken.inner);
    }
    // A list opened before the field was locked takes nothing any more.
    given.filter(|v| ui.is_enabled() && v != field.value)
}

/// The list of the values offered; the one clicked.
fn choices(ui: &mut egui::Ui, opened: &mut Opened, now: &str) -> Option<String> {
    opened.pass = ui.ctx().cumulative_pass_nr();
    let Shown::Choices(asked) = &mut opened.shown else { return None };
    let mut taken = None;
    match asked.answer() {
        None => {
            ui.spinner();
        }
        Some(Err(e)) => error(ui, e),
        Some(Ok(offered)) if offered.is_empty() => {
            ui.weak(tr("Nothing to show"));
        }
        Some(Ok(offered)) => {
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for c in offered {
                    let title = if c.title.is_empty() { &c.value } else { &c.title };
                    if ui.selectable_label(c.value == now, title).clicked() {
                        taken = Some(c.value.clone());
                    }
                }
            });
        }
    }
    taken
}

/// The dialog of an editor: the value it gave, and whether it closes.
fn dialog(ctx: &egui::Context, opened: &mut Opened) -> (Option<String>, bool) {
    opened.pass = ctx.cumulative_pass_nr();
    let Opened { editor, question, shown, .. } = opened;
    let (Shown::Dialog { form, texts, value }, PropertyEditorKind::Dialog { value: run, .. }) = (shown, &editor.kind) else { return (None, true) };
    if let Some(Ok(v)) = value.as_mut().and_then(Asked::answer) {
        return (Some(v.clone()), true);
    }
    let (mut ok, mut cancel) = (false, false);
    egui::Modal::new(egui::Id::unique("property_editor")).show(ctx, |ui| {
        ui.set_min_width(380.0);
        let waits = value.as_ref().is_some_and(|v| matches!(v, Asked::Waits(_)));
        let form = form.answer();
        let title = form.and_then(|f| f.as_ref().ok()).map(|f| text(&f.title)).filter(|t| !t.is_empty());
        ui.label(RichText::new(title.unwrap_or(text(&editor.title))).strong());
        ui.add_space(8.0);
        match form {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => error(ui, e),
            Some(Ok(form)) => {
                if texts.len() != form.fields.len() {
                    let default = |p: &params::Param| p.default.as_ref().map_or_else(String::new, |v| v.as_str().map_or_else(|| v.to_string(), str::to_string));
                    *texts = form.fields.iter().map(default).collect();
                }
                ui.add_enabled_ui(!waits, |ui| {
                    for (p, t) in form.fields.iter().zip(texts.iter_mut()) {
                        param_row(ui, p, t);
                    }
                });
            }
        }
        if let Some(Asked::Answered(Err(e))) = &*value {
            error(ui, e);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ready = !waits && matches!(form, Some(Ok(_)));
            ok = ui.add_enabled(ready, egui::Button::new(tr("OK"))).clicked();
            cancel = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            if waits {
                ui.spinner();
            }
        });
    });
    if let Some(Ok(form)) = form.answer().filter(|_| ok) {
        let args = form_args(&form.fields, texts).and_then(|args| params::check(&form.fields, &args).map(|()| args));
        *value = Some(match args {
            Ok(args) => {
                let run = run.clone();
                Asked::start(ctx, &editor.name, question, move |q| run(q, &Args(&args)))
            }
            Err(e) => Asked::Answered(Err(e)),
        });
    }
    (None, cancel)
}

fn error(ui: &mut egui::Ui, e: &str) {
    ui.add(egui::Label::new(RichText::new(e).color(crate::style::error())).wrap());
}

#[cfg(test)]
mod tests;
