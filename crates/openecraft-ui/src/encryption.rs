//! The switch of Require encryption (`openecraft_client::encryption`), shown under
//! Advanced in the settings of the editor and the parts manager.

use openecraft_i18n::tr;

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

/// The question about the first connection to a server whose certificate no
/// certification authority signed (`openecraft_client::pins::pending`): Trust pins it,
/// Cancel leaves it untrusted. Shown by the applications every frame.
pub fn trust_dialog(ctx: &egui::Context) {
    use openecraft_client::pins;
    let Some(first) = pins::pending() else { return };
    egui::Modal::new(egui::Id::unique("trust_certificate")).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.strong(tr("Trust this server?"));
        ui.label(first.message());
        ui.weak(tr("Then repeat what you were doing."));
        ui.horizontal(|ui| {
            if ui.button(tr("Trust")).clicked() {
                pins::trust(&first.origin, &first.fingerprint);
            }
            if ui.button(tr("Cancel")).clicked() {
                pins::dismiss(&first.origin);
            }
        });
    });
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
