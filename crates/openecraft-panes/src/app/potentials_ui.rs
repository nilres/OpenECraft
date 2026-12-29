//! Potentials window: potential definitions with wire colour and cross-section, the
//! default of nets without a defined potential, the wire colour codes of the project,
//! presets. Fields of the wire properties that fall back to these automatic values.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_i18n::{tr, tr_fmt};
use crate::session::Session;
use super::remote_ui::{kept, kept_note};
use super::{edit_copy, keep_refusal, show_refusal, stale_list};
use openecraft_core::collab::ReadOnly;
use openecraft_core::conndef;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::potentials::{self, ColorCode, ConnectionClass, Extent, Palette, PotentialDef, PotentialKind, Preset};
use egui::{Color32, RichText};
use std::collections::HashMap;
use std::sync::Arc;

/// Small colour swatch of a colour code, two halves for two colours (nothing for unknown codes).
pub fn swatch(ui: &mut egui::Ui, palette: Palette, code: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let parts = palette.parts(code);
    let Some(&first) = parts.first() else { return };
    ui.painter().rect_filled(rect, 2.0, rgb(first));
    if let Some(&second) = parts.get(1) {
        let half = egui::Rect::from_min_max(rect.center_top(), rect.right_bottom());
        ui.painter().rect_filled(half, 0.0, rgb(second));
    }
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
}

/// Colour code field with a menu of the codes of IEC 60757 and of the project; `auto` is
/// the colour used while the field is empty.
pub fn color_field(ui: &mut egui::Ui, palette: Palette, value: &mut String, auto: &str, hint: &str, width: f32) {
    swatch(ui, palette, if value.is_empty() { auto } else { value });
    let resp = ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(width));
    if value.is_empty() && !hint.is_empty() {
        resp.on_hover_text(hint);
    }
    let r = icons::button(ui, Icon::ChevronDown, tr("Colour codes"));
    egui::Popup::menu(&r).show(|ui| {
        for (code, name, _) in palette.codes() {
            ui.horizontal(|ui| {
                swatch(ui, palette, &code);
                if ui.button(format!("{code}  {name}")).clicked() {
                    *value = code.clone();
                    ui.close();
                }
            });
        }
    });
}

/// The field of a cross-section with the menu of those to choose from ([`openecraft_core::conductors::sizes_of`]); what is typed
/// can be another one. Its hint shows the size in the other measure.
pub fn cross_section_field(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, id: impl std::hash::Hash + std::fmt::Debug, value: &mut String, hint: &str, width: f32) {
    use openecraft_core::conductors::{in_other_unit, sizes_of};
    let resp = ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(width));
    match in_other_unit(value) {
        Some(other) => _ = resp.on_hover_text(tr_fmt!("about {}", other)),
        None if value.is_empty() && !hint.is_empty() => _ = resp.on_hover_text(hint),
        None => {}
    }
    ui.push_id(("cross_sections", id), |ui| {
        ui.menu_button("⏷", |ui| {
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for size in sizes_of(prj) {
                    let r = ui.selectable_label(*value == size, &size);
                    if in_other_unit(&size).map_or(r.clone(), |other| r.on_hover_text(tr_fmt!("about {}", other))).clicked() {
                        value.clone_from(&size);
                        ui.close();
                    }
                }
            });
        })
        .response
        .on_hover_text(tr("Cross-sections of the project"));
    });
}

/// Connection class field of the wire properties: a menu of the classes of the project and
/// none; a class the project lacks is shown as it is.
pub fn class_field(ui: &mut egui::Ui, value: &mut String, classes: &[ConnectionClass]) {
    ui.label(tr("Connection class"));
    let shown = if value.is_empty() { tr("(none)").to_string() } else { value.clone() };
    egui::ComboBox::from_id_salt("connection_class").selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(value.is_empty(), tr("(none)")).clicked() {
            value.clear();
        }
        for c in classes {
            let r = ui.selectable_label(*value == c.name, &c.name);
            if r.on_hover_text(class_values(c)).clicked() {
                value.clone_from(&c.name);
            }
        }
    })
    .response
    .on_hover_text(tr("Colour, cross-section and wire type where the wire has none (Connections › Connection classes)"));
    ui.end_row();
}

/// The menu of the layers a potential or a definition point draws its connections as; `varies`: several points have different
/// ones. Gives whether one was chosen.
pub fn line_layer_menu(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, layer: &mut String, prj: &openecraft_core::model::Project, varies: bool) -> bool {
    let mut chosen = false;
    let shown = if varies { tr("(several)") } else if layer.is_empty() { tr("(none)") } else { layer.as_str() }.to_string();
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(80.0).show_ui(ui, |ui| {
        if ui.selectable_label(!varies && layer.is_empty(), tr("(none)")).clicked() {
            layer.clear();
            chosen = true;
        }
        for n in openecraft_core::graphics::layer_names(prj).iter().filter(|n| !n.is_empty()) {
            if ui.selectable_label(!varies && layer == n, n).clicked() {
                layer.clone_from(n);
                chosen = true;
            }
        }
    })
    .response
    .on_hover_text(tr("The connections are drawn with the line type and line weight of the layer, and with its colour where they show no wire colour; hiding the layer does not hide them"));
    chosen
}

/// [`line_layer_menu`] as a row of the properties.
pub fn line_layer_row(ui: &mut egui::Ui, layer: &mut String, prj: &openecraft_core::model::Project) {
    ui.label(tr("Layer"));
    line_layer_menu(ui, "line_layer", layer, prj, false);
    ui.end_row();
}

/// A length of a connection as its field shows it; empty: not set.
pub fn length_text(length: f32) -> String {
    if length > 0.0 { format!("{length}") } else { String::new() }
}

/// The length typed in metres, 0 for an empty field; none for a text that is no length a connection can have.
pub fn length_of(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches('m').trim_end().replace(',', ".");
    if text.is_empty() {
        return Some(0.0);
    }
    text.parse().ok().filter(|l| (0.0..=conndef::MAX_LENGTH).contains(l))
}

/// The values of a class as one line: `BU  0.75 mm²  H07V-K`.
pub fn class_values(c: &ConnectionClass) -> String {
    [&c.color, &c.cross_section, &c.wire_type, &c.part].into_iter().filter(|v| !v.is_empty()).map(String::as_str).collect::<Vec<_>>().join("  ")
}

/// The fields the pane edits.
pub struct Draft {
    pub potentials: Vec<PotentialDef>,
    pub wire_colors: bool,
    pub wire_defaults: potentials::WireDefaults,
}

/// Where the pane keeps the reason of a refused click.
pub const ERROR_KEY: &str = "potentials_error";

/// A click of the pane that changes the list: one undo step each.
pub enum Step {
    /// A new potential, named after the number of the potentials.
    Add,
    /// Removes the potential of the row and the name; refused when the row holds another name now.
    Remove(usize, String),
    /// Replaces the definitions by a preset.
    Preset(Preset),
    /// A new wire colour code of the project.
    AddCode,
    /// The project defaults pass on through the potentials, or no longer.
    ThroughPotentials(bool),
    /// The cross-sections of the project to choose from; none: the usual ones.
    CrossSections(Vec<String>),
    /// Removes the colour code of the row and the code; refused when the row holds another code
    /// now or wires or potentials use it.
    RemoveCode(usize, String),
}

/// The colour of a new colour code: light blue.
pub const NEW_CODE_RGB: [u8; 3] = [90, 170, 230];

/// What the window is to do for the pane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// Show the potential overview report.
    pub overview: bool,
    /// Show the symbol or wire with this id (page index, id).
    pub jump: Option<(usize, u64)>,
    /// Track the potential, signal or net from this wire over the pages.
    pub track: Option<(u64, Extent)>,
    /// Place a potential symbol of this name with the next click on the page.
    pub place: Option<String>,
}

/// Draws the pane and gives what is asked of the window. The fields edit a copy that
/// becomes an edit of the session while it is typed (one undo step when the typing ends); the clicks that
/// change the list are steps of their own, a refused one shows its reason on top of the pane. `sections`: what working
/// sections keep off the project; the potentials are data of the whole project, read only then.
pub fn potentials_pane(session: &mut Session, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> Asked {
    show_refusal(ui, ERROR_KEY);
    let shut = kept(sections, |l| l.potentials());
    kept_note(ui, shut);
    let mut wires: HashMap<&str, usize> = HashMap::new();
    for net in session.analysis.netlist.nets.iter().filter(|n| n.named) {
        *wires.entry(net.name.as_str()).or_default() += net.wires.len();
    }
    let mut steps = Vec::new();
    let mut asked = Asked::default();
    let mut renamed = None;
    let mut prj = Draft { potentials: session.prj.potentials.clone(), wire_colors: session.prj.wire_colors, wire_defaults: session.prj.wire_defaults.clone() };
    let own = prj.wire_defaults.colors.clone();
    let palette = Palette::new(&own);
    let uses: Vec<usize> = own.iter().map(|c| potentials::color_code_uses(&session.prj, &c.code)).collect();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(shut.is_none(), |ui| {
                    if icons::text_button(ui, Icon::Plus, tr("New potential")).clicked() {
                        steps.push(Step::Add);
                    }
                    ui.menu_button(tr("Load preset"), |ui| {
                        for p in Preset::ALL {
                            if ui.button(p.title()).clicked() {
                                steps.push(Step::Preset(p));
                                ui.close();
                            }
                        }
                    });
                });
                if icons::text_button(ui, Icon::Report, tr("Potential overview")).clicked() {
                    asked.overview = true;
                }
                ui.separator();
                if shut.is_some() {
                    ui.disable();
                }
                ui.checkbox(&mut prj.wire_colors, tr("Wire colours"))
                    .on_hover_text(tr("Draw wires in their colour (also in PDF and SVG); saved with the project"));
            });
            ui.weak(tr("Wires without their own colour or cross-section take them from the potential of their connection; cable cores keep the values of the cable."));
        });
        egui::ScrollArea::vertical().id_salt("potentials_pane").auto_shrink([false, false]).show(ui, |ui| {
            open_card(ui, shut.is_none(), |ui| {
                egui::ScrollArea::horizontal().id_salt("potentials_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("potentials").striped(true).num_columns(14).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in [tr("Potential"), tr("Signal of"), tr("Type"), tr("Voltage"), tr("Frequency"), tr("Counter potentials"), tr("Colour"), tr("Cross-section"), tr("Wire type"), tr("Part"), tr("Layer"), tr("Description"), tr("Wires"), ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        let roots: Vec<String> = prj.potentials.iter().filter(|d| d.signal_of.is_empty()).map(|d| d.name.clone()).collect();
                        let holds: Vec<String> = prj.potentials.iter().map(|d| d.signal_of.clone()).filter(|n| !n.is_empty()).collect();
                        let all: Vec<String> = prj.potentials.iter().map(|d| d.name.clone()).collect();
                        for (i, d) in prj.potentials.iter_mut().enumerate() {
                            let name = d.name.clone();
                            let menu = row_menu::begin(ui, ("potential", row_menu::content(d)));
                            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(70.0));
                            if d.name != name {
                                renamed = Some((name.clone(), d.name.clone()));
                            }
                            definition_fields(ui, (i, &name), d, &Known { roots: &roots, holds: &holds, all: &all, palette, prj: &session.prj }, false);
                            ui.label(wires.get(d.name.as_str()).copied().unwrap_or(0).to_string());
                            if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                                steps.push(Step::Remove(i, d.name.clone()));
                            }
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| places_card(ui, session, &mut asked));
            ui.add_space(6.0);
            open_card(ui, shut.is_none(), |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr(if prj.wire_defaults.through_potentials { "Defaults of the project" } else { "Connections without a defined potential" }));
                default_fields(ui, &session.prj, palette, &mut prj.wire_defaults);
                if let Some(on) = through_potentials(ui, session) {
                    steps.push(Step::ThroughPotentials(on));
                }
                type_layers(ui, &mut prj.wire_defaults, &session.prj);
                size_list(ui, &session.prj, &mut steps);
            });
            ui.add_space(6.0);
            open_card(ui, shut.is_none(), |ui| {
                color_codes(ui, &mut prj.wire_defaults.colors, &uses, &mut steps);
            });
        });
    });
    if let Some((old, new)) = renamed {
        for d in prj.potentials.iter_mut().filter(|d| !old.is_empty() && d.signal_of == old) {
            d.signal_of.clone_from(&new);
        }
        prj.potentials.iter_mut().flat_map(|d| &mut d.counters).filter(|c| !old.is_empty() && **c == old).for_each(|c| c.clone_from(&new));
    }
    let writes = session.prj.writes();
    let mut error = open_potentials(session, prj).err();
    let acted = !steps.is_empty() || session.prj.writes() != writes;
    for step in steps {
        if let Err(e) = potentials_step(session, step) {
            error = Some(e);
        }
    }
    keep_refusal(ui.ctx(), ERROR_KEY, error, acted);
    asked
}

/// The colour codes of the project with how often each is used (`uses`).
fn color_codes(ui: &mut egui::Ui, colors: &mut [ColorCode], uses: &[usize], steps: &mut Vec<Step>) {
    openecraft_ui::ui_kit::card_header_with(ui, tr("Colour codes of the project"), |ui| {
        if icons::text_button(ui, Icon::Plus, tr("New colour code")).clicked() {
            steps.push(Step::AddCode);
        }
    });
    ui.weak(tr("Beside those of IEC 60757, e.g. LBU light blue and DBU dark blue; accepted wherever a wire colour is."));
    egui::ScrollArea::horizontal().id_salt("color_codes").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("color_codes").striped(true).num_columns(5).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Code"), tr("Name"), tr("Colour"), tr("Used"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            let height = ui.spacing().interact_size.y;
            for (i, c) in colors.iter_mut().enumerate() {
                let menu = row_menu::begin(ui, ("colour code", row_menu::content(c)));
                ui.add_sized([60.0, height], egui::TextEdit::singleline(&mut c.code).hint_text(tr("e.g. LBU")));
                ui.add_sized([140.0, height], egui::TextEdit::singleline(&mut c.name).hint_text(tr("e.g. light blue")));
                ui.color_edit_button_srgb(&mut c.rgb);
                match potentials::own_color_code(&c.code) {
                    _ if c.code.trim().is_empty() => ui.label(""),
                    Err(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                    Ok(_) => ui.label(tr_fmt!("used {} times", uses.get(i).copied().unwrap_or(0))),
                };
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    steps.push(Step::RemoveCode(i, c.code.clone()));
                }
                ui.end_row();
                menu.end(ui);
            }
        });
    });
}

/// A card whose fields can be used only when `open`.
fn open_card(ui: &mut egui::Ui, open: bool, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_enabled_ui(open, |ui| openecraft_ui::ui_kit::card(ui, add));
}

/// The switch that passes the project defaults on through the potentials. Where that changes connections it says
/// how many and asks first; gives what was chosen.
fn through_potentials(ui: &mut egui::Ui, session: &Session) -> Option<bool> {
    let now = session.prj.wire_defaults.through_potentials;
    let key = egui::Id::unique("defaults_through_potentials");
    let mut on = now;
    let mut chosen = None;
    if ui
        .checkbox(&mut on, tr("Pass on through the potentials"))
        .on_hover_text(tr("The defaults also reach the connections of a defined potential, for each value the potential does not set"))
        .clicked()
    {
        match potentials::changed_by_defaults(&session.prj, on) {
            0 => chosen = Some(on),
            n => {
                ui.data_mut(|d| d.insert_temp(key, (session.history.rev, on, n)));
            }
        }
    }
    // Asked for the project as it was then: another step makes the number wrong.
    let asked = ui.data(|d| d.get_temp::<(u64, bool, usize)>(key)).filter(|a| a.0 == session.history.rev && a.1 != now);
    if let Some((_, on, n)) = asked {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(crate::style::warning(), tr_fmt!("Connections that get other values: {}", n));
            let change = ui.button(tr("Change them")).clicked();
            if change {
                chosen = Some(on);
            }
            if change | ui.button(tr("Cancel")).clicked() {
                ui.data_mut(|d| d.remove::<(u64, bool, usize)>(key));
            }
        });
    }
    chosen
}

/// What the fields of a definition offer: the potentials that are no signals, those that have signals, all names, the
/// wire colours and the layers.
struct Known<'a> {
    roots: &'a [String],
    holds: &'a [String],
    all: &'a [String],
    palette: Palette<'a>,
    prj: &'a openecraft_core::model::Project,
}

/// The fields of the definition `d` of the row `i` after its name, which was `name` when the row began: side by side, or
/// each `below` the other with its title before it.
fn definition_fields(ui: &mut egui::Ui, (i, name): (usize, &String), d: &mut PotentialDef, known: &Known, below: bool) {
    let title = |ui: &mut egui::Ui, text: &str| {
        if below {
            ui.end_row();
            ui.label(text);
        }
    };
    title(ui, tr("Signal of"));
    // A potential with signals is no signal itself.
    ui.add_enabled_ui(!known.holds.contains(name), |ui| {
        egui::ComboBox::from_id_salt(("potsignal", i)).selected_text(d.signal_of.as_str()).width(60.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut d.signal_of, String::new(), tr("(none)"));
            for of in known.roots.iter().filter(|r| *r != name) {
                ui.selectable_value(&mut d.signal_of, of.clone(), of);
            }
        })
        .response
        .on_hover_text(tr("A signal takes the values it does not set from its potential; tracking the potential runs through its signals"));
    });
    title(ui, tr("Type"));
    egui::ComboBox::from_id_salt(("potkind", i)).selected_text(d.kind.title()).show_ui(ui, |ui| {
        for k in PotentialKind::ALL {
            ui.selectable_value(&mut d.kind, k, k.title());
        }
    });
    title(ui, tr("Voltage"));
    ui.add(egui::TextEdit::singleline(&mut d.voltage).hint_text(tr("e.g. 400 V AC")).desired_width(110.0));
    title(ui, tr("Frequency"));
    ui.add(egui::DragValue::new(&mut d.frequency).speed(1.0).range(0.0..=potentials::MAX_FREQUENCY).clamp_existing_to_range(false).suffix(" Hz")).on_hover_text(tr("Frequency in Hz (0: not set)"));
    title(ui, tr("Counter potentials"));
    counter_menu(ui, i, name, &mut d.counters, known.all);
    title(ui, tr("Colour"));
    ui.horizontal(|ui| color_field(ui, known.palette, &mut d.color, "", "", 60.0));
    title(ui, tr("Cross-section"));
    ui.horizontal(|ui| cross_section_field(ui, known.prj, i, &mut d.cross_section, tr("e.g. 1.5 mm²"), 80.0));
    title(ui, tr("Wire type"));
    ui.add(egui::TextEdit::singleline(&mut d.wire_type).hint_text(tr("e.g. H07V-K")).desired_width(80.0));
    title(ui, tr("Part"));
    ui.add(egui::TextEdit::singleline(&mut d.part).desired_width(100.0)).on_hover_text(tr("Part number of the wire"));
    title(ui, tr("Wire ends"));
    ui.horizontal(|ui| end_default_field(ui, ("potential", i), &mut d.ends));
    title(ui, tr("Layer"));
    line_layer_menu(ui, ("potlayer", i), &mut d.layer, known.prj, false);
    title(ui, tr("Description"));
    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut d.description, 180.0));
}

/// What the definition of a potential shown at its symbol asks for.
pub enum AtSymbol {
    /// The potential of this name is defined.
    Define(String),
    /// The definition goes from the first to the second.
    Change(Box<PotentialDef>, Box<PotentialDef>),
}

/// The definition of the potential `name` below the name of its symbol, for the whole potential; a button makes one where
/// there is none.
pub fn definition_at_symbol(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, name: &str) -> Option<AtSymbol> {
    let i = prj.potentials.iter().position(|d| d.name == name);
    let Some(i) = i else {
        let define = icons::text_button(ui, Icon::Plus, tr("Define this potential")).on_hover_text(tr("Type, voltage, colour and the other values every connection of the potential takes")).clicked();
        return (define && !name.trim().is_empty()).then(|| AtSymbol::Define(name.to_string()));
    };
    let list = |f: &dyn Fn(&PotentialDef) -> Option<String>| prj.potentials.iter().filter_map(f).collect::<Vec<_>>();
    let roots = list(&|d| d.signal_of.is_empty().then(|| d.name.clone()));
    let holds = list(&|d| (!d.signal_of.is_empty()).then(|| d.signal_of.clone()));
    let all = list(&|d| Some(d.name.clone()));
    let before = &prj.potentials[i];
    let mut after = before.clone();
    ui.weak(tr("These values are those of the whole potential."));
    egui::Grid::new("potential_at_symbol").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Potential"));
        ui.label(name);
        definition_fields(ui, (i, &before.name), &mut after, &Known { roots: &roots, holds: &holds, all: &all, palette: Palette::of(prj), prj }, true);
        ui.end_row();
    });
    (after != *before).then(|| AtSymbol::Change(Box::new(before.clone()), Box::new(after)))
}

/// The potentials a consumer may be connected to beside the potential `name`, each to tick.
fn counter_menu(ui: &mut egui::Ui, i: usize, name: &String, counters: &mut Vec<String>, all: &[String]) {
    let shown = if counters.is_empty() { tr("(not stated)").to_string() } else { counters.join(", ") };
    egui::ComboBox::from_id_salt(("potcounter", i)).selected_text(shown).width(90.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        // One that is no longer defined can be taken off too.
        let gone: Vec<String> = counters.iter().filter(|c| !all.contains(c)).cloned().collect();
        for n in all.iter().filter(|n| *n != name && !n.is_empty()).chain(&gone) {
            let mut on = counters.contains(n);
            if ui.checkbox(&mut on, n).changed() {
                if on { counters.push(n.clone()) } else { counters.retain(|c| c != n) }
            }
        }
    })
    .response
    .on_hover_text(tr("Potentials a consumer on this one may also be connected to; the check reports a consumer between two that do not go together"));
}

/// The values of the project defaults in one line.
fn default_fields(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, palette: Palette, defaults: &mut potentials::WireDefaults) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Colour"));
        color_field(ui, palette, &mut defaults.color, "", "", 60.0);
        ui.label(tr("Cross-section"));
        cross_section_field(ui, prj, "default", &mut defaults.cross_section, tr("e.g. 1.5 mm²"), 80.0);
        ui.label(tr("Wire type"));
        ui.add(egui::TextEdit::singleline(&mut defaults.wire_type).hint_text(tr("e.g. H07V-K")).desired_width(80.0));
        ui.label(tr("Part"));
        ui.add(egui::TextEdit::singleline(&mut defaults.part).desired_width(100.0)).on_hover_text(tr("Part number of the wire"));
        ui.label(tr("Wire ends"));
        end_default_field(ui, "project", &mut defaults.ends);
    });
}

/// The termination and the stripping length a level of the defaults gives to the wire ends nothing is chosen at.
pub fn end_default_field(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, ends: &mut potentials::EndDefault) {
    use openecraft_core::production::{Termination, LONGEST_STRIP, SHORTEST_STRIP};
    egui::ComboBox::from_id_salt(("end_default", id)).selected_text(ends.kind.map_or(tr("(none)"), |k| k.title())).width(110.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut ends.kind, None, tr("(none)"));
        for k in Termination::ALL.into_iter().filter(|k| *k != Termination::TwinFerrule) {
            ui.selectable_value(&mut ends.kind, Some(k), k.title());
        }
    })
    .response
    .on_hover_text(tr("How the wires are terminated where nothing is chosen at their end: first the connection class, then the potential, then the project, at last as the layout sets ferrules"));
    let r = ui.add(egui::DragValue::new(&mut ends.strip).speed(0.2).range(0.0..=LONGEST_STRIP).clamp_existing_to_range(false).max_decimals(0).suffix(" mm"));
    if r.changed() {
        // Between none and the shortest there is no length.
        ends.strip = if ends.strip.round() < 1.0 { 0.0 } else { ends.strip.round().max(SHORTEST_STRIP) };
    }
    r.on_hover_text(tr("Stripping length of the wire ends in mm where nothing is chosen at them (0: that of the termination)"));
}

/// The cross-sections to choose from as one line of text, taken when the field is left.
fn size_list(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, steps: &mut Vec<Step>) {
    let key = egui::Id::unique("cross_section_list");
    let now = prj.wire_defaults.cross_sections.join("; ");
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| now.clone());
    ui.horizontal(|ui| {
        ui.label(tr("Cross-sections of the project"));
        let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text(tr("the usual ones; or your own, e.g. 0.75 mm²; 1.5 mm²; 14 AWG")).desired_width(ui.available_width()));
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        } else {
            ui.data_mut(|d| d.remove::<String>(key));
            if r.lost_focus() && text != now && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                steps.push(Step::CrossSections(text.split(';').map(|s| s.trim().to_string()).collect()));
            }
        }
    });
}

/// The layer of each type of potential.
fn type_layers(ui: &mut egui::Ui, defaults: &mut potentials::WireDefaults, prj: &openecraft_core::model::Project) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Layer by type of potential:"));
        for kind in PotentialKind::ALL.into_iter().filter(|k| *k != PotentialKind::Other) {
            ui.label(kind.title());
            let was = defaults.type_layer(kind).to_string();
            let mut layer = was.clone();
            line_layer_menu(ui, ("typelayer", kind.title()), &mut layer, prj, false);
            if layer != was {
                defaults.set_type_layer(kind, &layer);
            }
        }
    });
}

/// The tree of the potentials with the netlist it was made of.
#[derive(Clone)]
struct Tree {
    of: (u64, usize, usize),
    potentials: std::sync::Arc<Vec<potentials::PotentialNode>>,
}

/// [`potentials::tree`] of the analysis shown, made once for it.
fn tree_of(ui: &egui::Ui, session: &Session) -> std::sync::Arc<Vec<potentials::PotentialNode>> {
    let open = &session.analysis.open;
    let of = (session.history.rev, open.nets.as_ptr() as usize, open.nets.len());
    let key = egui::Id::unique("potential_tree");
    if let Some(t) = ui.data(|d| d.get_temp::<Tree>(key)).filter(|t| t.of == of) {
        return t.potentials;
    }
    let potentials = std::sync::Arc::new(potentials::tree(&session.prj, &session.analysis.netlist, open));
    ui.data_mut(|d| d.insert_temp(key, Tree { of, potentials: potentials.clone() }));
    potentials
}

/// The potentials in the drawing as a tree: each with its places and nets, and its signals with theirs below it.
fn places_card(ui: &mut egui::Ui, session: &Session, asked: &mut Asked) {
    let prj = &session.prj;
    openecraft_ui::ui_kit::card_header(ui, tr("Places in the drawing"));
    let all = tree_of(ui, session);
    if all.iter().flat_map(|p| &p.signals).all(|s| s.at.symbols.is_empty() && s.nets.is_empty()) {
        ui.weak(tr("No potential symbol is placed yet"));
    }
    for p in all.iter() {
        let title = if prj.potential(&p.name).is_some() { p.name.clone() } else { tr_fmt!("{} (not defined)", p.name) };
        egui::CollapsingHeader::new(title).id_salt(("potential_places", &p.name)).show(ui, |ui| {
            for s in &p.signals {
                if s.at.name == p.name {
                    signal_rows(ui, session, s, Extent::Potential, asked);
                } else {
                    egui::CollapsingHeader::new(tr_fmt!("Signal {}", s.at.name)).id_salt(("signal_places", &s.at.name)).show(ui, |ui| signal_rows(ui, session, s, Extent::Signal, asked));
                }
            }
        });
    }
}

/// The places of a potential or signal, the button that tracks it, and its nets, each to show or track.
fn signal_rows(ui: &mut egui::Ui, session: &Session, s: &potentials::SignalNode, extent: Extent, asked: &mut Asked) {
    let prj = &session.prj;
    let pages: Vec<&str> = s.at.pages().into_iter().map(|i| prj.pages[i].name.as_str()).collect();
    if !pages.is_empty() {
        ui.weak(tr_fmt!("Pages: {}", pages.join(", ")));
    }
    ui.horizontal_wrapped(|ui| {
        for q in &s.at.symbols {
            let symbol = &prj.pages[q.page].symbols[q.sym];
            let at = openecraft_core::index::Loc { page: q.page, sym_id: symbol.id, pos: symbol.pos };
            if ui.link(at.reference(prj)).on_hover_text(tr("Show")).clicked() {
                asked.jump = Some((q.page, symbol.id));
            }
        }
    });
    let nets: Vec<&openecraft_core::netlist::Net> = s.nets.iter().filter_map(|i| session.analysis.open.nets.get(*i)).collect();
    if let Some(w) = s.at.wires.first().or_else(|| nets.first().and_then(|n| n.wires.first())) {
        let text = if extent == Extent::Potential { tr("Track potential") } else { tr("Track signal") };
        if icons::text_button(ui, Icon::Potential, text).clicked() {
            asked.track = Some((w.1, extent));
        }
    }
    if icons::text_button(ui, Icon::Plus, tr("Place symbol")).on_hover_text(tr("Place a potential symbol of this name with the next click on the page")).clicked() {
        asked.place = Some(s.at.name.clone());
    }
    if nets.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(tr_fmt!("Nets: {}", nets.len())).id_salt(("signal_nets", &s.at.name)).show(ui, |ui| {
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().id_salt(("signal_nets_scroll", &s.at.name)).max_height(260.0).auto_shrink([false, true]).show_rows(ui, height, nets.len(), |ui, rows| {
            for net in &nets[rows] {
                net_row(ui, prj, net, asked);
            }
        });
    });
}

/// A net as a row: its wire number and connection points, which show its first wire, and the button that tracks it.
fn net_row(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, net: &openecraft_core::netlist::Net, asked: &mut Asked) {
    let Some(&(page, wire)) = net.wires.first() else { return };
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Wire, tr("Track net")).clicked() {
            asked.track = Some((wire, Extent::Net));
        }
        let points: Vec<String> = net.pins.iter().map(|q| openecraft_core::netlist::pin_designation(prj, *q)).collect();
        let number = openecraft_core::wirenum::number_of(prj, net);
        let text = [number, points.join(" – ")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
        let text = if text.is_empty() { prj.pages[page].name.clone() } else { text };
        if ui.link(text).on_hover_text(tr("Show")).clicked() {
            asked.jump = Some((page, wire));
        }
    });
}

/// The fields `after` instead of the project's, as an edit that stays open while the user types: one undo step at
/// the commit after the gesture.
pub fn open_potentials(session: &mut Session, after: Draft) -> Result<(), String> {
    let prj = &session.prj;
    let mut ops = Vec::new();
    if after.potentials != prj.potentials {
        ops.push(TypedOp::set_field(FieldValue::potentials(prj.potentials.clone()), FieldValue::potentials(after.potentials)));
    }
    if after.wire_colors != prj.wire_colors {
        ops.push(TypedOp::set_field(FieldValue::wire_colors(prj.wire_colors), FieldValue::wire_colors(after.wire_colors)));
    }
    if after.wire_defaults != prj.wire_defaults {
        ops.push(TypedOp::set_field(FieldValue::wire_defaults(prj.wire_defaults.clone()), FieldValue::wire_defaults(after.wire_defaults)));
    }
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step (an edit still open is committed first); a refused one changes nothing.
pub fn potentials_step(session: &mut Session, step: Step) -> Result<(), String> {
    edit_copy(session, "edit_potentials", |prj| {
        match step {
            Step::Add => {
                let name = format!("P{}", prj.potentials.len() + 1);
                prj.potentials.push(PotentialDef { name, ..Default::default() });
            }
            Step::Remove(i, name) => {
                if prj.potentials.get(i).is_none_or(|d| d.name != name) {
                    return Err(stale_list().to_string());
                }
                prj.potentials.remove(i);
            }
            Step::Preset(preset) => prj.apply_preset(preset),
            Step::ThroughPotentials(on) => prj.wire_defaults.through_potentials = on,
            Step::CrossSections(sizes) => openecraft_core::conductors::set_sizes(prj, &sizes)?,
            Step::AddCode => prj.wire_defaults.colors.push(ColorCode { rgb: NEW_CODE_RGB, ..Default::default() }),
            Step::RemoveCode(i, code) => {
                if prj.wire_defaults.colors.get(i).is_none_or(|c| c.code != code) {
                    return Err(stale_list().to_string());
                }
                let uses = if code.trim().is_empty() { 0 } else { potentials::color_code_uses(prj, &code) };
                if uses > 0 {
                    return Err(tr_fmt!("Wire colour code {} is used {} times (wires, potentials, wire default)", potentials::normalize_color(&code), uses));
                }
                prj.wire_defaults.colors.remove(i);
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
