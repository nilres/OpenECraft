//! The AI assistant pane: a chat with the model of a service the user connects, which
//! reads the project with the tools of the plugins and changes it once the user
//! allowed it. Every change of a tool is an undo step of its own; a request can be
//! taken back from the chat (Restore). The agent program of a subscription (Claude
//! Code, Codex, Gemini CLI) runs a request itself and reaches the project through an
//! endpoint of its own, whose changes wait here too. The settings page connects
//! services and the MCP endpoint through which agents on this computer use the open
//! project.

use egui::RichText;
use openecraft_assistant::agent::Allow;
use openecraft_assistant::provider::Kind;
use openecraft_i18n::tr;
use serde_json::{Map, Value};

/// Mentions and prompts offered under the input, at most.
pub const SUGGESTIONS: usize = 8;

/// The program and the model of the agent program of a subscription, what its test
/// found and how to sign in; returns whether to test it.
pub fn program_settings(ui: &mut egui::Ui, p: &mut openecraft_assistant::provider::Provider, checking: bool, version: Option<&Result<String, String>>) -> bool {
    let mut check = false;
    egui::Grid::new(("assistant_program", &p.id)).num_columns(2).show(ui, |ui| {
        ui.label(tr("Program"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut p.program).hint_text(tr("found on the search path")).desired_width(260.0));
            check = ui.add_enabled(!checking, egui::Button::new(tr("Test program"))).on_hover_text(tr("Starts the program to see that it is installed")).clicked();
            if checking {
                ui.spinner();
            }
        });
        ui.end_row();
        ui.label(tr("Model"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("assistant_models", &p.id)).selected_text(p.model.clone()).width(160.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.model, String::new(), tr("(set in the program)"));
                for m in p.models.clone() {
                    ui.selectable_value(&mut p.model, m.clone(), m);
                }
            });
            ui.add(egui::TextEdit::singleline(&mut p.model).hint_text(tr("set in the program")).desired_width(160.0));
        });
        ui.end_row();
    });
    match version {
        Some(Ok(v)) => ui.label(RichText::new(v).color(crate::style::ok())),
        Some(Err(e)) => ui.label(RichText::new(e).color(crate::style::error())),
        None => ui.weak(""),
    };
    ui.weak(sign_in(p.kind));
    check
}

/// How to sign in to the agent program of a subscription.
pub fn sign_in(kind: Kind) -> &'static str {
    match kind {
        Kind::ClaudeCode => tr("Sign in once in a terminal: claude, then /login. Requests count against your Claude subscription."),
        Kind::Codex => tr("Sign in once in a terminal: codex login. Requests count against your ChatGPT subscription."),
        Kind::GeminiCli => tr("Sign in once in a terminal: gemini, then Sign in with Google. Requests count against your Google account."),
        _ => "",
    }
}

/// A change waiting for the user: what it is, its arguments and the buttons. `chat`: the button that allows it for the
/// chat (or the session); none for a change that is asked for each time.
pub fn change_card(ui: &mut egui::Ui, title: &str, args: &Map<String, Value>, chat: Option<&str>) -> Option<Allow> {
    let mut allow = None;
    egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, crate::style::warning())).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong());
        ui.monospace(serde_json::to_string_pretty(args).unwrap_or_default());
        allow = allow_buttons(ui, chat);
    });
    allow
}

/// Allow once, for the chat (or the session) and always when `chat` is given, or skip.
pub fn allow_buttons(ui: &mut egui::Ui, chat: Option<&str>) -> Option<Allow> {
    let mut allow = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Allow")).clicked() {
            allow = Some(Allow::Once);
        }
        if let Some(chat) = chat {
            if ui.button(chat).clicked() {
                allow = Some(Allow::Chat);
            }
            if ui.button(tr("Always allow")).clicked() {
                allow = Some(Allow::Always);
            }
        }
        if ui.button(tr("Skip")).clicked() {
            allow = Some(Allow::Skip);
        }
    });
    allow
}
