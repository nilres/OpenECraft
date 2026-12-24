//! The switch of Require encryption (`openecraft_client::encryption`), shown under
//! Advanced in the settings of the editor and the parts manager.

use openecraft_i18n::{tr, tr_fmt};

/// The check box of Require encryption; a change takes effect at once.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) {
    let r = ui.checkbox(on, tr("Require encryption")).on_hover_text(tr("Plain http:// goes only to this computer; every other server is reached over https://"));
    if r.changed() {
        openecraft_client::encryption::set_required(*on);
    }
    if !*on {
        ui.colored_label(ui.visuals().warn_fg_color, tr("Passwords, tokens and projects cross the network unencrypted to http:// servers. Only for tests and closed lab networks."));
    }
}

/// How long a question is shown before its buttons work, in seconds: a double click on
/// the one before does not answer it unread.
const READ_FIRST: f64 = 0.8;

/// The question about the first connection to a server whose certificate no
/// certification authority signed (`openecraft_client::pins::pending`): Trust pins it,
/// Cancel leaves it untrusted. Shown by the applications every frame.
pub fn trust_dialog(ctx: &egui::Context) {
    use openecraft_client::pins;
    let Some(asked) = pins::pending() else { return };
    // An id for each question: a click begun on one does not end on the next.
    let id = egui::Id::unique("trust_certificate").with((&asked.origin, &asked.fingerprint));
    let now = ctx.input(|i| i.time);
    let since = ctx.data_mut(|d| *d.get_temp_mut_or(id, now));
    let ready = now - since >= READ_FIRST;
    if !ready {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(READ_FIRST));
    }
    let answer = egui::Modal::new(id).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.strong(tr("Trust this server?"));
        ui.label(asked.message());
        ui.weak(tr("Then repeat what you were doing."));
        let buttons = |ui: &mut egui::Ui| {
            let trust = ui.button(tr("Trust")).clicked();
            let cancel = ui.button(tr("Cancel")).clicked();
            (trust || cancel).then_some(trust)
        };
        ui.add_enabled_ui(ready, |ui| ui.horizontal(buttons).inner).inner
    });
    if let Some(trust) = answer.inner {
        pins::answer(&asked, trust);
        ctx.data_mut(|d| d.remove_temp::<f64>(id));
        ctx.request_repaint();
    }
}

/// The certificates trusted on first use, each with Remove (then its next connection asks
/// again). Not on the web: the browser checks certificates itself.
pub fn trusted_list(ui: &mut egui::Ui) {
    use openecraft_client::pins;
    if !crate::io::threads() {
        return;
    }
    ui.separator();
    ui.label(tr("Trusted certificates"));
    if let Some(why) = pins::trouble() {
        ui.colored_label(ui.visuals().warn_fg_color, tr_fmt!("Not kept after the program ends: {}", why));
    }
    let all = pins::all();
    if all.is_empty() {
        ui.weak(tr("None yet: servers with a self-signed certificate are trusted when you compare its code at the first connection."));
    }
    for (origin, fingerprint) in all {
        ui.horizontal(|ui| {
            ui.monospace(openecraft_parts::certificate::short_code(&fingerprint)).on_hover_text(&fingerprint);
            ui.label(&origin);
            if ui.small_button(tr("Remove")).clicked() {
                pins::remove(&origin);
            }
        });
    }
}

#[cfg(test)]
mod tests;
