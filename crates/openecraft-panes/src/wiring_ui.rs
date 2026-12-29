//! Wiring assistant workspace for the workshop (tablet friendly): checklist of the
//! routed wires, the current wire with its end treatment, highlighted in 3D, and the
//! wiring progress.

use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_core::model::Project;
use openecraft_core::panel::RoutedWire;
use crate::panel_ui::{Others, PanelUi};
use openecraft_core::potentials::Palette;
use openecraft_core::analysis::Analysis;
use openecraft_core::wiring::{self, Check, Order, Side, State, Status, Step, Verdict};
use crate::code_field::CodeField;
use crate::session::Session;
use openecraft_harness_formats::workshop_code;
use crate::style::WORKBENCH_TARGET;
use openecraft_core::engine::TypedOp;
use egui::{vec2, Color32, RichText, Stroke};

/// A click of the assistant that changes the project: one undo step each, run by the app
/// after drawing ([`WiringUi::apply`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Brings the routed wire of the row (`wire`) and the ends (`key`, from and to) into the
    /// state, with the note; with `advance` the next wire that needs work becomes the current one.
    Mark { wire: usize, key: (String, String), state: State, note: String, advance: bool },
    /// Records the verdict on the wired wire (none: to be checked again), under the name of the user.
    Check { wire: usize, key: (String, String), verdict: Option<Verdict>, note: String, advance: bool },
    /// Removes the marks of wires that no longer exist.
    RemoveStale,
    /// What the 3D view changed (a drag, a drop, a deletion), as the ops from the project it
    /// was drawn on.
    View(Vec<TypedOp>),
}

/// Draws the 3D view of the current enclosure on a copy of `prj` (the view takes the project
/// to change); gives the ops of what it changed. The copy is compared by `engine::diff`, which
/// takes a cable length that is no number as equal to itself.
pub fn view_3d(ui: &mut egui::Ui, prj: &Project, an: &Analysis, panel: &mut PanelUi) -> Option<Vec<TypedOp>> {
    let mut copy = prj.clone();
    panel.view_3d_current(ui, &mut copy, an);
    let ops = openecraft_core::engine::diff(prj, &copy);
    (!ops.is_empty()).then_some(ops)
}

/// The settings of the 3D view both assistants have.
pub(crate) fn view_options(ui: &mut egui::Ui, panel: &mut PanelUi) {
    ui.checkbox(&mut panel.hold_view, tr("Hold the view")).on_hover_text(tr("The view keeps its angle, zoom and place while you go from one to the next"));
    egui::ComboBox::from_id_salt("assistant_others").selected_text(panel.others.title()).show_ui(ui, |ui| {
        for o in Others::ALL {
            ui.selectable_value(&mut panel.others, o, o.title());
        }
    });
}

/// The edits of the 3D view as an edit still open while the user drags: one undo step at
/// the commit after the gesture. Ops that no longer fit change nothing.
pub fn view_edit(session: &mut Session, ops: Vec<TypedOp>) -> Result<(), String> {
    session.apply_ops(ops.into_iter().map(openecraft_core::engine::Op::Typed).collect()).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    /// Open, changed and problem wires.
    #[default]
    Todo,
    Wired,
    /// Changed since they were wired, and the wired ones that are gone.
    Changed,
    All,
}

impl Filter {
    const ALL: [Filter; 4] = [Filter::Todo, Filter::Wired, Filter::Changed, Filter::All];

    fn title(self) -> &'static str {
        match self {
            Filter::Todo => tr("To do"),
            Filter::Wired => tr("Wired"),
            Filter::Changed => tr("Changed"),
            Filter::All => tr("All"),
        }
    }

    fn shows(self, s: Status) -> bool {
        match self {
            Filter::Todo => s != Status::Done,
            Filter::Wired => matches!(s, Status::Done | Status::Changed),
            Filter::Changed => s == Status::Changed,
            Filter::All => true,
        }
    }
}

/// The wires of the check, by its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CheckFilter {
    #[default]
    ToCheck,
    Checked,
    Wrong,
    All,
}

impl CheckFilter {
    const ALL: [CheckFilter; 4] = [CheckFilter::ToCheck, CheckFilter::Checked, CheckFilter::Wrong, CheckFilter::All];

    fn title(self) -> &'static str {
        match self {
            CheckFilter::ToCheck => Check::ToCheck.title(),
            CheckFilter::Checked => Check::Correct.title(),
            CheckFilter::Wrong => Check::Wrong.title(),
            CheckFilter::All => tr("All"),
        }
    }

    fn shows(self, c: Check) -> bool {
        match self {
            CheckFilter::ToCheck => c == Check::ToCheck,
            CheckFilter::Checked => c == Check::Correct,
            CheckFilter::Wrong => c == Check::Wrong,
            // What is not wired yet has nothing to check.
            CheckFilter::All => c != Check::NotWired,
        }
    }
}

#[derive(Default)]
pub struct WiringUi {
    pub order: Order,
    pub filter: Filter,
    /// The wired wires are checked instead of wired.
    pub checking: bool,
    pub check_filter: CheckFilter,
    /// Who checks: the name of the user (the app keeps it).
    pub user: String,
    /// Enclosure shown; None = all.
    pub enclosure: Option<usize>,
    /// Current wire (from, to).
    pub current: Option<(String, String)>,
    pub show_others: bool,
    /// The details of the current wire are hidden (the app keeps it).
    pub details_hidden: bool,
    /// The checklist scrolls to the wire picked in the 2D or 3D view (the app keeps it).
    pub follow: bool,
    /// The checklist scrolls to the current wire when it is drawn next.
    scroll: bool,
    note: String,
    code: CodeField,
    /// Export of the checklist as CSV requested.
    pub export: bool,
}

/// Visual state for workshop checklist rows and hero badges.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StepBadge {
    Open,
    Half,
    Locked,
    Done,
    Changed,
    Problem,
}

/// Touch status button drawn with crisp vector icons instead of Unicode symbols.
pub(crate) fn status_button(ui: &mut egui::Ui, badge: StepBadge, tip: &str) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let s = crate::style::tones(ui.visuals());
    let c = crate::style::colors(dark);
    let (bg, fg) = match badge {
        StepBadge::Open | StepBadge::Locked => (ui.visuals().widgets.inactive.weak_bg_fill, ui.visuals().weak_text_color()),
        StepBadge::Half => (ui.visuals().widgets.inactive.weak_bg_fill, c.ok),
        StepBadge::Done => (s.ok_bg, c.ok),
        StepBadge::Changed => (s.warning_bg, c.warning),
        StepBadge::Problem => (s.error_bg, c.error),
    };
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(WORKBENCH_TARGET), egui::Sense::click());
    let stroke = if resp.hovered() { Stroke::new(1.5, fg) } else { Stroke::new(1.0, s.card_border) };
    ui.painter().rect_filled(rect, egui::CornerRadius::same(8), bg);
    ui.painter().rect_stroke(rect, egui::CornerRadius::same(8), stroke, egui::StrokeKind::Inside);
    let inner = rect.shrink(12.0);
    match badge {
        StepBadge::Open => {
            ui.painter().rect_stroke(inner.shrink(1.0), egui::CornerRadius::same(4), Stroke::new(2.0, fg), egui::StrokeKind::Inside);
        }
        // Half of the box is filled.
        StepBadge::Half => {
            let bx = inner.shrink(1.0);
            ui.painter().rect_filled(bx.split_left_right_at_fraction(0.5).0, egui::CornerRadius::same(4), fg);
            ui.painter().rect_stroke(bx, egui::CornerRadius::same(4), Stroke::new(2.0, fg), egui::StrokeKind::Inside);
        }
        StepBadge::Locked => icons::paint(ui.painter(), inner, Icon::Lock, fg),
        StepBadge::Done => icons::paint(ui.painter(), inner, Icon::Check, fg),
        StepBadge::Changed => icons::paint(ui.painter(), inner, Icon::Rotate, fg),
        StepBadge::Problem => icons::paint(ui.painter(), inner, Icon::Warning, fg),
    }
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    resp.on_hover_text(tip)
}

/// Tonal status pill for the current step hero card.
pub(crate) fn status_pill(ui: &mut egui::Ui, badge: StepBadge, label: &str) {
    let dark = ui.visuals().dark_mode;
    let s = crate::style::tones(ui.visuals());
    let c = crate::style::colors(dark);
    let (bg, fg, icon) = match badge {
        StepBadge::Open => (s.header, ui.visuals().weak_text_color(), None),
        StepBadge::Half => (s.header, c.ok, None),
        StepBadge::Locked => (s.header, ui.visuals().weak_text_color(), Some(Icon::Lock)),
        StepBadge::Done => (s.ok_bg, c.ok, Some(Icon::Check)),
        StepBadge::Changed => (s.warning_bg, c.warning, Some(Icon::Rotate)),
        StepBadge::Problem => (s.error_bg, c.error, Some(Icon::Warning)),
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, fg))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(icon) = icon {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    icons::paint(ui.painter(), r, icon, fg);
                }
                ui.label(RichText::new(label).strong().color(fg));
            });
        });
}

/// The main button of the workbench ("Wired" / "Mounted").
pub(crate) fn primary_ok_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let s = crate::style::tones(ui.visuals());
    let (bg, fg) = (s.ok_button, s.ok_button_text);
    let atom = egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| icons::paint(ui.painter(), args.rect, Icon::Check, fg));
    ui.add(
        egui::Button::new((atom, RichText::new(label).strong().color(fg)))
            .fill(bg)
            .stroke(Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(8))
            .min_size(vec2(110.0, WORKBENCH_TARGET)),
    )
}

/// Touch-sized icon + text button for secondary workshop actions.
pub(crate) fn touch_icon_button(ui: &mut egui::Ui, icon: Icon, label: &str, tint: Option<Color32>) -> egui::Response {
    let color = tint.unwrap_or_else(|| ui.visuals().text_color());
    let atom = egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| icons::paint(ui.painter(), args.rect, icon, color));
    let btn = egui::Button::new((atom, RichText::new(label).strong().color(color)))
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(vec2(0.0, WORKBENCH_TARGET));
    ui.add(btn)
}

/// Touch-sized navigation icon button (Previous / Next).
pub(crate) fn touch_nav_button(ui: &mut egui::Ui, icon: Icon, tip: &str) -> egui::Response {
    let color = ui.visuals().text_color();
    let atom = egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| icons::paint(ui.painter(), args.rect, icon, color));
    ui.add(
        egui::Button::new(atom)
            .corner_radius(egui::CornerRadius::same(8))
            .min_size(egui::Vec2::splat(WORKBENCH_TARGET)),
    )
    .on_hover_text(tip)
}

/// Prominent accented tonal hero card for the active workshop step.
pub(crate) fn hero_card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let s = crate::style::tones(ui.visuals());
    egui::Frame::new()
        .fill(s.card)
        .stroke(Stroke::new(1.5, s.accent_fg))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner
}

/// Compact metric chip for workshop step details (replaces vertical separators in wrapped rows).
pub(crate) fn metric_chip(ui: &mut egui::Ui, text: &str, strong: bool) {
    let s = crate::style::tones(ui.visuals());
    egui::Frame::new()
        .fill(s.header)
        .stroke(Stroke::new(1.0, s.card_border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            let rt = if strong { RichText::new(text).strong() } else { RichText::new(text) };
            ui.label(rt);
        });
}

fn badge_of(s: Status) -> StepBadge {
    match s {
        Status::Open => StepBadge::Open,
        Status::OneEnd(_) => StepBadge::Half,
        Status::Locked => StepBadge::Locked,
        Status::Done => StepBadge::Done,
        Status::Changed => StepBadge::Changed,
        Status::Problem | Status::Wrong => StepBadge::Problem,
    }
}

fn check_badge(c: Check) -> StepBadge {
    match c {
        Check::NotWired | Check::ToCheck => StepBadge::Open,
        Check::Correct => StepBadge::Done,
        Check::Wrong => StepBadge::Problem,
    }
}

/// Colour swatch of a wire colour code (two halves for two-colour codes).
fn swatch(ui: &mut egui::Ui, palette: Palette, code: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    let parts = palette.parts(code);
    let painter = ui.painter();
    match parts.as_slice() {
        [c] => {
            painter.rect_filled(rect, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
        }
        [a, b] => {
            let (l, r) = rect.split_left_right_at_fraction(0.5);
            painter.rect_filled(l, 0.0, Color32::from_rgb(a[0], a[1], a[2]));
            painter.rect_filled(r, 0.0, Color32::from_rgb(b[0], b[1], b[2]));
        }
        _ => {}
    }
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
}

impl WiringUi {
    fn steps(&self, prj: &Project, an: &Analysis) -> Vec<Step> {
        wiring::steps(prj, &an.ends, &an.wiring, self.enclosure, self.order)
    }

    fn current_index(&self, an: &Analysis) -> Option<usize> {
        let key = self.current.as_ref()?;
        an.wiring.iter().position(|w| &w.key() == key)
    }

    fn select(&mut self, prj: &Project, panel: &mut PanelUi, w: &RoutedWire) {
        self.current = Some(w.key());
        self.note = wiring::mark_of(prj, w).map(|m| m.note.clone()).unwrap_or_default();
        panel.focus_wire(prj, w);
    }

    /// Makes the wire the current one that `code` stands for; of several the first that needs work, and the next one
    /// each time the code comes again.
    pub fn find(&mut self, prj: &Project, an: &Analysis, panel: &mut PanelUi, code: &str) {
        let hits = workshop_code::wires(prj, an, code);
        let mut found: Vec<Step> = self.steps(prj, an).into_iter().filter(|s| hits.contains(&s.wire)).collect();
        if found.is_empty() && !hits.is_empty() {
            // Its wires are in another enclosure.
            self.enclosure = None;
            found = self.steps(prj, an).into_iter().filter(|s| hits.contains(&s.wire)).collect();
        }
        let todo = |s: &Step| if self.checking { wiring::check(prj, &an.wiring[s.wire]) == Check::ToCheck } else { s.status != Status::Done };
        let open: Vec<bool> = found.iter().map(todo).collect();
        if let Some(i) = self.code.pick(code, &open) {
            self.select(prj, panel, &an.wiring[found[i].wire]);
            self.scroll = true;
        }
    }

    /// Goes on with the next wire that needs work after `wire` (an index of `an.wiring`).
    fn advance(&mut self, prj: &Project, an: &Analysis, panel: &mut PanelUi, wire: usize) {
        let steps = self.steps(prj, an);
        let at = steps.iter().position(|s| s.wire == wire);
        let next = if self.checking { wiring::next_to_check(prj, &an.wiring, &steps, at) } else { wiring::next_open(&steps, at) };
        match next {
            Some(i) => self.select(prj, panel, &an.wiring[steps[i].wire]),
            None => {
                self.current = None;
                panel.selected_wire = None;
            }
        }
    }

    /// Keeps the current wire valid and in sync with picking in the 3D view.
    pub fn sync(&mut self, prj: &Project, an: &Analysis, panel: &mut PanelUi) {
        if panel.selected_wire.is_some() && panel.selected_wire != self.current {
            self.current = panel.selected_wire.clone();
            self.scroll = self.follow;
            if let Some(i) = self.current_index(an) {
                self.note = wiring::mark_of(prj, &an.wiring[i]).map(|m| m.note.clone()).unwrap_or_default();
            }
        }
        if self.current.is_some() && self.current_index(an).is_none() {
            self.current = None;
        }
        if self.current.is_none() {
            let steps = self.steps(prj, an);
            if let Some(i) = wiring::next_open(&steps, None) {
                self.select(prj, panel, &an.wiring[steps[i].wire]);
            }
        }
        self.enclosure = self.enclosure.filter(|e| *e < prj.layout.enclosures.len());
        panel.done_wires = an.wiring.iter().filter(|w| matches!(wiring::status(prj, w), Status::Done | Status::Changed)).map(|w| w.key()).collect();
    }

    /// Runs the click `action` as one undo step: a mark (`set_wire_mark`) and the removal of
    /// old marks (`remove_stale_wire_marks`) on a copy, from the wires the session's analysis
    /// holds (the commands `mark_wire` and `remove_old_wiring_marks` analyse the project
    /// anew), the edits of the 3D view as an edit still open. A wire whose row and ends are
    /// both gone from the analysis is refused; a refused action changes nothing.
    pub fn apply(&mut self, session: &mut Session, panel: &mut PanelUi, action: Action) -> Result<(), String> {
        match action {
            Action::Mark { wire, key, state, note, advance } => {
                let an = &session.analysis;
                // The wire of the row clicked, unless the wiring changed since: then the wire of the ends.
                let Some(wire) = an.wiring.get(wire).filter(|w| w.key() == key).map(|_| wire).or_else(|| an.wiring.iter().position(|w| w.key() == key)) else {
                    return Err(tr_fmt!("No routed wire {} – {}", key.0, key.1));
                };
                let w = an.wiring[wire].clone();
                crate::app::edit_copy(session, "set_wire_mark", |prj| wiring::set_state(prj, &w, state, &note))?;
                if advance {
                    self.advance(&session.prj, &session.analysis, panel, wire);
                }
                Ok(())
            }
            Action::Check { wire, key, verdict, note, advance } => {
                let an = &session.analysis;
                let Some(wire) = an.wiring.get(wire).filter(|w| w.key() == key).map(|_| wire).or_else(|| an.wiring.iter().position(|w| w.key() == key)) else {
                    return Err(tr_fmt!("No routed wire {} – {}", key.0, key.1));
                };
                if verdict.is_some() && self.user.trim().is_empty() {
                    return Err(tr("The check of a wire needs your name: set it in Settings › General").into());
                }
                let (w, user, date) = (an.wiring[wire].clone(), self.user.clone(), openecraft_ui::io::today());
                crate::app::edit_copy(session, "check_wire", |prj| wiring::set_check(prj, &w, verdict, &user, &date, &note))?;
                if advance {
                    self.advance(&session.prj, &session.analysis, panel, wire);
                }
                Ok(())
            }
            Action::RemoveStale => {
                let wires = session.analysis.wiring.clone();
                crate::app::edit_copy(session, "remove_stale_wire_marks", |prj| {
                    wiring::remove_stale(prj, &wires);
                    Ok(())
                })
            }
            Action::View(ops) => view_edit(session, ops),
        }
    }

    /// Progress, filters and the checklist (left side); gives the clicks that change the
    /// project.
    pub fn checklist(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, panel: &mut PanelUi) -> Vec<Action> {
        crate::style::workbench(ui.spacing_mut());
        let mut actions = Vec::new();
        let prog = wiring::progress(prj, &an.wiring, self.enclosure);
        ui.add_space(4.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::segmented_tabs(ui, "wiring_mode_tabs", &[(false, tr("Wiring")), (true, tr("Check"))], &mut self.checking);
            let bar = |ui: &mut egui::Ui, share: f32, text: String| ui.add(egui::ProgressBar::new(share).desired_height(28.0).text(RichText::new(text).strong()));
            if self.checking {
                bar(ui, prog.checked as f32 / prog.total.max(1) as f32, tr_fmt!("{} of {} wires checked", prog.checked, prog.total));
            } else {
                bar(ui, prog.fraction(), tr_fmt!("{} of {} wires", prog.done - prog.changed, prog.total));
            }
            if prog.wrong > 0 {
                ui.colored_label(crate::style::warning(), tr_fmt!("{} wires to be corrected", prog.wrong));
            }
            ui.label(tr_fmt!("{} m of {} m wired", format!("{:.1}", prog.length_done / 1000.0), format!("{:.1}", prog.length_total / 1000.0)));
            if prog.changed > 0 || prog.problems > 0 {
                ui.colored_label(crate::style::warning(), tr_fmt!("{} changed since wired · {} problems", prog.changed, prog.problems));
            }
            if prog.one_end > 0 || prog.locked > 0 {
                ui.label(tr_fmt!("{} connected at one end · {} locked", prog.one_end, prog.locked));
            }
            openecraft_ui::ui_kit::hairline(ui);
            if let Some(code) = self.code.ui(ui, tr("Selects the wire with this number, connection point or device, or this ID of the lists for wire machines")) {
                self.find(prj, an, panel, &code);
            }
            let all = tr("All enclosures");
            let name = |e: Option<usize>| e.and_then(|e| prj.layout.enclosures.get(e)).map(|e| e.name.clone()).unwrap_or_else(|| all.to_string());
            egui::ComboBox::from_id_salt("wiring_enc").width(ui.available_width()).selected_text(name(self.enclosure)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.enclosure, None, all);
                for (i, e) in prj.layout.enclosures.iter().enumerate() {
                    ui.selectable_value(&mut self.enclosure, Some(i), &e.name);
                }
            });
            egui::ComboBox::from_id_salt("wiring_order").width(ui.available_width()).selected_text(self.order.title()).show_ui(ui, |ui| {
                for o in Order::ALL {
                    ui.selectable_value(&mut self.order, o, o.title());
                }
            });
            if self.checking {
                let filters: Vec<(CheckFilter, &str)> = CheckFilter::ALL.into_iter().map(|f| (f, f.title())).collect();
                openecraft_ui::ui_kit::segmented_tabs(ui, "wiring_check_tabs", &filters, &mut self.check_filter);
            } else {
                let filters: Vec<(Filter, &str)> = Filter::ALL.into_iter().map(|f| (f, f.title())).collect();
                openecraft_ui::ui_kit::segmented_tabs(ui, "wiring_filter_tabs", &filters, &mut self.filter);
            }
        });
        ui.add_space(6.0);
        // Pin the footer BEFORE the scroll area so Export CSV / Remove old marks are never clipped.
        let gone = wiring::stale(prj, &an.wiring);
        let stale = gone.len();
        let footer_frame = egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 6, bottom: 2 });
        egui::Panel::bottom("wiring_checklist_footer").frame(footer_frame).show_separator_line(true).show(ui, |ui| {
            crate::style::workbench(ui.spacing_mut());
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Export CSV")).on_hover_text(tr("Checklist with the wiring state")).clicked() {
                    self.export = true;
                }
                if stale > 0 && ui.button(tr_fmt!("Remove {} old marks", stale)).on_hover_text(tr("Marks of wires that no longer exist")).clicked() {
                    actions.push(Action::RemoveStale);
                }
            });
        });
        let steps = self.steps(prj, an);
        let current = self.current_index(an);
        // A picked wire the filter hides has no row: the list stays where it is.
        let scroll = std::mem::take(&mut self.scroll);
        let mut clicked: Option<usize> = None;
        let mut toggled: Option<usize> = None;
        let surf = crate::style::tones(ui.visuals());
        egui::ScrollArea::vertical().id_salt("wiring_steps").auto_shrink([false, false]).show(ui, |ui| {
            let checks = |s: &Step| wiring::check(prj, &an.wiring[s.wire]);
            let shown: Vec<&Step> = steps.iter().filter(|s| if self.checking { self.check_filter.shows(checks(s)) } else { self.filter.shows(s.status) }).collect();
            let with_gone = !self.checking && self.filter == Filter::Changed;
            if with_gone {
                // Their wires are gone: what is in the cabinet is to be taken out.
                for m in &gone {
                    openecraft_ui::ui_kit::card(ui, |ui| {
                        ui.label(RichText::new(format!("{} – {}", m.from, m.to)).strong());
                        let number = if m.number.is_empty() { String::new() } else { format!("{} · ", m.number) };
                        ui.weak(format!("{number}{} · {}", m.color, m.cross_section));
                        ui.colored_label(crate::style::warning(), tr("No longer in the project: take it out if it was wired"));
                    });
                    ui.add_space(4.0);
                }
            }
            if shown.is_empty() && (!with_gone || gone.is_empty()) {
                ui.weak(if an.wiring.is_empty() { tr("No routed wires: place the devices in the panel layout.") } else { tr("Nothing left in this list.") });
            }
            for s in shown {
                let menu = row_menu::begin(ui, ("wire", s.wire));
                let w = &an.wiring[s.wire];
                let selected = Some(s.wire) == current;
                let frame = egui::Frame::new()
                    .fill(if selected { surf.accent_soft } else { surf.card })
                    .stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { surf.accent_fg } else { surf.card_border }))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(8, 6));
                let row = frame.show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if self.checking {
                            // The verdict is given beside the wire, not by a tap in the list.
                            let c = checks(s);
                            if status_button(ui, check_badge(c), c.title()).offered(tr("Show")).clicked() {
                                clicked = Some(s.wire);
                            }
                        }
                        let (tip, entry) = match s.status {
                            Status::Open | Status::OneEnd(_) => (tr("Mark as wired"), tr("Mark as wired")),
                            Status::Locked => (tr("Locked: shows the wire, where it can be opened again"), tr("Show")),
                            _ => (tr("Mark as open"), tr("Mark as open")),
                        };
                        if !self.checking && status_button(ui, badge_of(s.status), tip).offered(entry).clicked() {
                            toggled = Some(s.wire);
                        }
                        swatch(ui, Palette::of(prj), &w.color, 16.0);
                        let mut text = egui::text::LayoutJob::default();
                        let strong = egui::TextFormat { font_id: egui::FontId::proportional(16.0), color: ui.visuals().strong_text_color(), ..Default::default() };
                        let weak = egui::TextFormat { font_id: egui::FontId::proportional(13.0), color: ui.visuals().weak_text_color(), ..Default::default() };
                        text.append(&format!("{} – {}\n", w.from, w.to), 0.0, strong);
                        let number = if w.number.is_empty() { String::new() } else { format!("{} · ", w.number) };
                        text.append(&format!("{number}{} · {} · {:.0} mm", w.color, w.cross_section, w.length), 0.0, weak);
                        if ui.add(egui::Button::selectable(selected, text).fill(Color32::TRANSPARENT).min_size(vec2(ui.available_width(), WORKBENCH_TARGET))).clicked() {
                            clicked = Some(s.wire);
                        }
                    });
                });
                if selected && scroll {
                    row.response.scroll_to_me(None);
                }
                menu.end(ui);
            }
        });
        if let Some(i) = toggled {
            let w = &an.wiring[i];
            let state = match wiring::status(prj, w) {
                Status::Open | Status::OneEnd(_) => Some(State::Wired),
                // Not opened by a tap in the list.
                Status::Locked => None,
                _ => Some(State::Open),
            };
            match state {
                Some(state) => actions.push(Action::Mark { wire: i, key: w.key(), state, note: String::new(), advance: false }),
                None => clicked = Some(i),
            }
        }
        if let Some(i) = clicked {
            self.select(prj, panel, &an.wiring[i]);
        }
        actions
    }
}

/// The button at the right of the title of the current step that hides its details,
/// its buttons and its note, so that the 3D view gets the room.
pub fn details_toggle(ui: &mut egui::Ui, hidden: &mut bool) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let (icon, tip) = if *hidden { (Icon::ChevronDown, tr("Show the details, the buttons and the note")) } else { (Icon::ChevronUp, tr("Hide the details, the buttons and the note")) };
        if icons::button(ui, icon, tip).clicked() {
            *hidden = !*hidden;
        }
    });
}

impl WiringUi {
    /// The current wire under a heading with its actions, above the 3D view; gives the clicks
    /// that change the project.
    pub fn workbench(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, panel: &mut PanelUi) -> Vec<Action> {
        crate::style::workbench(ui.spacing_mut());
        let mut actions = Vec::new();
        let Some(wi) = self.current_index(an) else {
            ui.add_space(8.0);
            let done = !an.wiring.is_empty() && wiring::progress(prj, &an.wiring, self.enclosure).fraction() >= 1.0;
            ui.heading(if done { tr("✔ All wires are wired.") } else { tr("Select a wire in the list or in the 3D view.") });
            ui.separator();
            actions.extend(self.view(ui, prj, an, panel));
            return actions;
        };
        let w = an.wiring[wi].clone();
        let status = wiring::status(prj, &w);
        let wire_ends = &an.ends;
        let ends = [(&w.from, &w.to), (&w.to, &w.from)].map(|(at, other)| wire_ends.end(prj, at, other, &w.cross_section));
        let twins = [(&w.from, &w.to), (&w.to, &w.from)].map(|(at, other)| wire_ends.twin(prj, at, other));
        hero_card(ui, |ui| {
            ui.horizontal(|ui| {
                swatch(ui, Palette::of(prj), &w.color, ui.text_style_height(&egui::TextStyle::Heading));
                ui.label(RichText::new(format!("{}  –  {}", w.from, w.to)).heading().strong());
                let label = if let Status::OneEnd(side) = status { tr_fmt!("Only {} connected", side.of(&w)) } else { status.title().to_string() };
                let checked = wiring::check(prj, &w);
                if self.checking && checked != Check::NotWired {
                    status_pill(ui, check_badge(checked), checked.title());
                } else {
                    status_pill(ui, badge_of(status), &label);
                }
                details_toggle(ui, &mut self.details_hidden);
            });
            if self.details_hidden {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if !w.number.is_empty() {
                    metric_chip(ui, &tr_fmt!("Wire no. {}", w.number), true);
                }
                metric_chip(ui, &format!("{} · {}", w.color, w.cross_section), false);
                metric_chip(ui, &tr_fmt!("Length {} mm", format!("{:.0}", w.length)), true);
                // What the ends get: once where both get the same.
                let what = |e: &openecraft_core::production::EndTreatment| if e.part().is_empty() { e.describe() } else { format!("{} ({})", e.describe(), e.part()) };
                match ends {
                    [Some(a), Some(b)] if a == b => {
                        metric_chip(ui, &tr_fmt!("Strip {} mm", format!("{:.0}", a.strip)), false);
                        metric_chip(ui, &what(&a), false);
                    }
                    _ => {
                        for (at, e) in [(&w.from, ends[0]), (&w.to, ends[1])] {
                            if let Some(e) = e {
                                metric_chip(ui, &tr_fmt!("{}: strip {} mm, {}", at, format!("{:.0}", e.strip), what(&e)), false);
                            }
                        }
                    }
                }
                let torques = [&w.from, &w.to].map(|at| wire_ends.clamp(at).torque_text());
                match &torques {
                    [a, b] if a == b && !a.is_empty() => metric_chip(ui, &tr_fmt!("Tighten with {} Nm", a), false),
                    _ => {
                        for (at, torque) in [&w.from, &w.to].into_iter().zip(&torques).filter(|(_, t)| !t.is_empty()) {
                            metric_chip(ui, &tr_fmt!("{}: tighten with {} Nm", at, torque), false);
                        }
                    }
                }
                // Wires sharing a twin ferrule are crimped together.
                for (at, t) in [&w.from, &w.to].into_iter().zip(&twins) {
                    if let Some(t) = t {
                        metric_chip(ui, &tr_fmt!("{}: crimp together with the wire to {}", at, t.with), true);
                    }
                }
                metric_chip(ui, w.routing(), false);
                if w.potential != w.number && !w.potential.is_empty() {
                    metric_chip(ui, &tr_fmt!("Potential {}", w.potential), false);
                }
            });
            if status == Status::Changed {
                if let Some(m) = wiring::mark_of(prj, &w) {
                    ui.colored_label(
                        crate::style::warning(),
                        tr_fmt!("Changed since wired: was {} · {} · {}", m.color, m.cross_section, if m.number.is_empty() { "–" } else { &m.number }),
                    );
                }
            }
            if let Some(c) = wiring::verdict_of(prj, &w).filter(|_| wiring::check(prj, &w) != Check::NotWired) {
                ui.label(if c.date.is_empty() { tr_fmt!("Checked by {}", c.by) } else { tr_fmt!("Checked by {} on {}", c.by, c.date) });
            }
            if self.checking {
                self.check_buttons(ui, prj, an, panel, wi, &mut actions);
            } else {
                ui.horizontal_wrapped(|ui| {
                    let mark = |state: State, note: &str, advance: bool| Action::Mark { wire: wi, key: w.key(), state, note: note.to_string(), advance };
                    let locked = status == Status::Locked;
                    if ui.add_enabled_ui(!locked, |ui| primary_ok_button(ui, tr("Wired"))).inner.clicked() {
                        actions.push(mark(State::Wired, &self.note, true));
                    }
                    // One end after the other: the second makes the wire wired.
                    if !locked && status != Status::Done {
                        for side in [Side::From, Side::To] {
                            if status != Status::OneEnd(side) && touch_icon_button(ui, Icon::Check, side.of(&w), None).on_hover_text(tr("This end is connected; with the other end the wire is wired")).clicked() {
                                actions.push(mark(State::End(side), &self.note, matches!(status, Status::OneEnd(_))));
                            }
                        }
                    }
                    let warn_color = crate::style::colors(ui.visuals().dark_mode).error;
                    if !locked {
                        if touch_icon_button(ui, Icon::Warning, tr("Problem"), Some(warn_color)).on_hover_text(tr("Mark as not wirable; describe the problem in the note")).clicked() {
                            actions.push(mark(State::Problem, &self.note, true));
                        }
                        if touch_icon_button(ui, Icon::Lock, tr("Lock"), None).on_hover_text(tr("Not to be wired for now; say why in the note")).clicked() {
                            actions.push(mark(State::Locked, &self.note, true));
                        }
                    }
                    if status != Status::Open && ui.add(egui::Button::new(tr("Reset")).corner_radius(egui::CornerRadius::same(8)).min_size(vec2(0.0, WORKBENCH_TARGET))).on_hover_text(tr("Mark as open")).clicked() {
                        actions.push(mark(State::Open, "", false));
                    }
                    let steps = self.steps(prj, an);
                    let at = steps.iter().position(|s| s.wire == wi);
                    let n = steps.len();
                    if let Some(at) = at.filter(|_| n > 1) {
                        if touch_nav_button(ui, Icon::ChevronLeft, tr("Previous wire")).clicked() {
                            self.select(prj, panel, &an.wiring[steps[(at + n - 1) % n].wire]);
                        }
                        if touch_nav_button(ui, Icon::ChevronRight, tr("Next wire")).clicked() {
                            self.select(prj, panel, &an.wiring[steps[(at + 1) % n].wire]);
                        }
                        ui.label(RichText::new(format!("{} / {n}", at + 1)).strong());
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(tr("Note"));
                ui.add(egui::TextEdit::singleline(&mut self.note).desired_width(f32::INFINITY).hint_text(tr("e.g. wire too short, terminal missing")));
            });
        });
        actions.extend(self.view(ui, prj, an, panel));
        actions
    }

    /// The buttons of the check for the wire `wi`: its verdict and the wires before and after it in the list.
    fn check_buttons(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, panel: &mut PanelUi, wi: usize, actions: &mut Vec<Action>) {
        let w = &an.wiring[wi];
        let now = wiring::check(prj, w);
        ui.horizontal_wrapped(|ui| {
            let give = |verdict: Option<Verdict>, note: &str, advance: bool| Action::Check { wire: wi, key: w.key(), verdict, note: note.to_string(), advance };
            if now == Check::NotWired {
                ui.weak(tr("Not wired yet: nothing to check"));
            } else {
                if primary_ok_button(ui, tr("Correct")).clicked() {
                    actions.push(give(Some(Verdict::Correct), &self.note, true));
                }
                let color = crate::style::colors(ui.visuals().dark_mode).error;
                if touch_icon_button(ui, Icon::Warning, tr("Wrong"), Some(color)).on_hover_text(tr("To be corrected; describe what is wrong in the note")).clicked() {
                    actions.push(give(Some(Verdict::Wrong), &self.note, true));
                }
                if now != Check::ToCheck && touch_icon_button(ui, Icon::Undo, tr("Take back"), None).on_hover_text(tr("The wire is to be checked again")).clicked() {
                    actions.push(give(None, "", false));
                }
            }
            let steps: Vec<Step> = self.steps(prj, an).into_iter().filter(|s| s.wire == wi || self.check_filter.shows(wiring::check(prj, &an.wiring[s.wire]))).collect();
            let n = steps.len();
            if let Some(at) = steps.iter().position(|s| s.wire == wi).filter(|_| n > 1) {
                if touch_nav_button(ui, Icon::ChevronLeft, tr("Previous wire")).clicked() {
                    self.select(prj, panel, &an.wiring[steps[(at + n - 1) % n].wire]);
                }
                if touch_nav_button(ui, Icon::ChevronRight, tr("Next wire")).clicked() {
                    self.select(prj, panel, &an.wiring[steps[(at + 1) % n].wire]);
                }
                ui.label(RichText::new(format!("{} / {n}", at + 1)).strong());
            }
        });
    }

    /// The 3D view of the current enclosure; it is drawn on a copy of the project, whose
    /// changes it gives as [`Action::View`].
    fn view(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis, panel: &mut PanelUi) -> Option<Action> {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_others, tr("Show the other wires"));
            panel.door_button(ui);
            view_options(ui, panel);
            if icons::text_button(ui, Icon::Fit, tr("Fit")).clicked() {
                panel.reset_camera();
                if let Some(w) = self.current_index(an).map(|i| an.wiring[i].clone()) {
                    panel.focus_wire(prj, &w);
                }
            }
        });
        let show = panel.show_wires;
        panel.show_wires = self.show_others;
        let after = view_3d(ui, prj, an, panel);
        panel.show_wires = show;
        after.map(Action::View)
    }
}

#[cfg(test)]
mod tests;
