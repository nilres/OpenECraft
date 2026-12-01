//! The AI assistant pane: a chat with the model of a service the user connects, which
//! reads the project with the tools of the plugins and changes it once the user
//! allowed it. Every request is one undo step and can be taken back from the chat
//! (Restore). The settings page connects services and the MCP endpoint through which
//! agents on this computer use the open project.

use super::{App, Deferred};
use crate::assistant::{External, DEFAULT_PORT};
use egui::RichText;
use openecraft_assistant::agent::{self, Allow, Mode};
use openecraft_assistant::chat::{Block, Role};
use openecraft_assistant::host::{editor_offer, EditorHost, Host};
use openecraft_assistant::provider::Kind;
use openecraft_assistant::{context, mcp};
use openecraft_api::Effect;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_shell::dock::{Pane, ToolPane};
use openecraft_ui::icons::{self, Icon};
use serde_json::{Map, Value};

/// Mentions and prompts offered under the input, at most.
const SUGGESTIONS: usize = 8;

impl App {
    /// Every frame: the answers of the model, the tool calls, the next request and the
    /// messages of agents through the endpoint.
    pub(super) fn assistant_frame(&mut self, ctx: &egui::Context) {
        let key = self.session.file_name.clone().unwrap_or_else(|| crate::assistant::UNSAVED.to_string());
        self.assistant.follow_project(ctx, &key);
        self.assistant.poll();
        self.assistant.follow_endpoint(ctx);
        let selection: Vec<u64> = self.editor.selection.iter().copied().collect();
        let a = &mut self.assistant;
        let (changed, show) = {
            let mut host = EditorHost::new(&self.plugins, &mut self.session.prj, self.session.page, selection.clone());
            let offer = editor_offer();
            a.agent.advance(&mut host, &offer, &a.settings.approvals);
            if a.agent.busy() && !a.agent.streaming() && a.agent.waiting().is_none() {
                match a.settings.provider().cloned() {
                    Some(p) => {
                        let tools = a.agent.tools(&host, &offer);
                        let lang = openecraft_i18n::lang();
                        let system = agent::system(&host.instructions(), a.agent.mode, &format!("{} ({})", lang.native_name(), lang.code()));
                        let key = a.key(&p.id).to_string();
                        if let Some(req) = a.agent.request(&p, &key, &system, &tools) {
                            a.send(ctx, req);
                        }
                    }
                    None => {
                        a.agent.stop();
                        a.agent.notice = Some(tr("Connect an AI service in the settings first.").to_string());
                    }
                }
            }
            (host.project.changed, host.show.take())
        };
        self.assistant_changed(ctx, changed, show);
        let busy = self.assistant.agent.busy();
        if !busy && self.assistant.running {
            self.assistant.running = false;
            self.session.commit(true);
            self.session.history.end_group();
            self.assistant.keep_chat();
        }
        self.endpoint_frame(ctx, &selection);
    }

    /// The tools changed the project or want to show something.
    fn assistant_changed(&mut self, ctx: &egui::Context, changed: bool, show: Option<(usize, Vec<u64>)>) {
        if changed {
            self.session.commit(true);
            self.find_ui.clear_results();
            self.unplaced_cache = Default::default();
            ctx.request_repaint();
        }
        if let Some((page, ids)) = show {
            self.deferred.push(Deferred::Select(page, ids));
        }
    }

    /// The messages of agents through the endpoint: changes wait for the user unless
    /// they are allowed.
    fn endpoint_frame(&mut self, ctx: &egui::Context, selection: &[u64]) {
        let incoming = self.assistant.endpoint.as_ref().map(|e| e.poll()).unwrap_or_default();
        for inc in incoming {
            let asks = mcp::called(&inc.message).and_then(|(tool, args)| {
                let host = EditorHost::new(&self.plugins, &mut self.session.prj, self.session.page, Vec::new());
                let effect = host.effect(&tool, &args).unwrap_or(Effect::Read);
                let a = &self.assistant;
                let allowed = effect == Effect::Read || a.settings.endpoint_trusted || a.settings.approvals.everything || a.settings.approvals.always.contains(&tool) || a.external_allowed.contains(&tool);
                (!allowed).then_some((tool, args))
            });
            match asks {
                Some((tool, args)) => {
                    self.assistant.external.push_back(External { incoming: inc, tool, args });
                    self.show_pane(Pane::Tool(ToolPane::Assistant));
                    self.notify(ctx, tr("An AI agent asks to change the project: see the AI assistant."));
                }
                None => self.answer_external(ctx, inc, selection),
            }
        }
    }

    fn answer_external(&mut self, ctx: &egui::Context, inc: openecraft_assistant::endpoint::Incoming, selection: &[u64]) {
        let (reply, changed, show) = {
            let mut host = EditorHost::new(&self.plugins, &mut self.session.prj, self.session.page, selection.to_vec());
            let reply = mcp::handle(&mut host, &editor_offer(), &inc.message);
            (reply, host.project.changed, host.show.take())
        };
        inc.answer(reply);
        self.assistant_changed(ctx, changed, show);
    }

    /// Sends the request typed (or `text`); `/name` runs a prompt of the plugins.
    pub(super) fn send_to_assistant(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.assistant.agent.busy() {
            return;
        }
        let text = match self.expand_prompt(&text) {
            Ok(t) => t,
            Err(e) => {
                self.assistant.agent.notice = Some(e);
                return;
            }
        };
        let along = self.assistant.settings.along;
        let selection: Vec<u64> = if along.selection { self.editor.selection.iter().copied().collect() } else { Vec::new() };
        let issues = along.issues.then_some(self.session.analysis.issues.as_slice());
        let mut ctx_text = context::context(&self.session.prj, along.page.then_some(self.session.page), &selection, issues);
        let mentioned = self.mentions(&text);
        if !mentioned.is_empty() {
            ctx_text = format!("{ctx_text}\nMentioned: {}.", mentioned.join(", ")).trim().to_string();
        }
        // The changes of the request become one undo step; edits before it one of their own.
        self.session.commit(true);
        self.session.history.begin_group();
        self.assistant.running = true;
        let at = self.assistant.agent.messages.len();
        self.assistant.checkpoints.push((at, self.session.prj.clone()));
        self.assistant.agent.mode = self.assistant.settings.mode;
        self.assistant.agent.ask(Some(ctx_text), text);
        self.assistant.input.clear();
    }

    /// `/name words`: the text of the prompt `name`, the words its first parameter.
    fn expand_prompt(&self, text: &str) -> Result<String, String> {
        let Some(rest) = text.strip_prefix('/') else { return Ok(text.to_string()) };
        let (name, words) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let Some(prompt) = self.plugins.prompt(name) else { return Ok(text.to_string()) };
        let mut args = Map::new();
        if let (Some(p), false) = (prompt.params.first(), words.trim().is_empty()) {
            args.insert(p.name.to_string(), Value::String(words.trim().to_string()));
        }
        openecraft_api::output::prompt_text(&self.plugins, &self.session.prj, name, &args)
    }

    /// The pages and devices named with `#` in `text`.
    fn mentions(&self, text: &str) -> Vec<String> {
        let prj = &self.session.prj;
        text.split_whitespace()
            .filter_map(|w| w.strip_prefix('#'))
            .map(|w| w.trim_end_matches([',', '.', ';', ':', '?', '!']))
            .filter(|w| !w.is_empty())
            .filter_map(|w| {
                if let Ok(Some(p)) = openecraft_core::structure::find_page(prj, w) {
                    Some(format!("page {} (index {p})", openecraft_core::structure::page_full_name(&prj.pages[p])))
                } else {
                    self.assistant.tags.1.iter().any(|t| t == w).then(|| format!("device {w}"))
                }
            })
            .collect()
    }

    /// Opens the assistant with a request about a message of the project check.
    pub(super) fn ask_about_issue(&mut self, issue: &openecraft_core::issue::Issue) {
        let place = issue.target.and_then(|(p, _)| self.session.prj.pages.get(p)).map(openecraft_core::structure::page_full_name);
        let text = match place {
            Some(page) => tr_fmt!("Explain this message of the project check on page {} and how to fix it: {}", page, issue.message()),
            None => tr_fmt!("Explain this message of the project check and how to fix it: {}", issue.message()),
        };
        self.ask_assistant(text);
    }

    /// Opens the assistant with a request; it is sent at once when a service is ready.
    pub(super) fn ask_assistant(&mut self, text: String) {
        self.show_pane(Pane::Tool(ToolPane::Assistant));
        let ready = self.assistant.settings.consent && self.assistant.settings.provider().is_some_and(|p| p.problem().is_none());
        if ready && !self.assistant.agent.busy() {
            self.send_to_assistant(text);
        } else {
            self.assistant.input = text;
        }
    }

    /// Goes back to before the request `at`: the project and the chat.
    fn restore_checkpoint(&mut self, at: usize) {
        let Some(pos) = self.assistant.checkpoints.iter().position(|(i, _)| *i == at) else { return };
        let prj = self.assistant.checkpoints[pos].1.clone();
        let text = self.assistant.agent.messages.get(at).map(|m| m.text()).unwrap_or_default();
        self.assistant.stop();
        self.assistant.agent.truncate(at);
        self.assistant.checkpoints.truncate(pos);
        self.session.prj = prj;
        // The restore is an undo step of its own.
        self.session.history.end_group();
        self.assistant.running = false;
        self.session.commit(true);
        self.find_ui.clear_results();
        self.unplaced_cache = Default::default();
        self.assistant.input = text;
        self.assistant.keep_chat();
    }

    pub(super) fn assistant_pane(&mut self, ui: &mut egui::Ui) {
        self.assistant_header(ui);
        ui.separator();
        if self.assistant.settings.providers.is_empty() {
            ui.label(tr("Connect the AI service of your choice: Anthropic (Claude), OpenAI, Google Gemini, Mistral, OpenRouter, a model on this computer (Ollama, LM Studio) or any service with the OpenAI interface."));
            if icons::text_button(ui, Icon::Settings, tr("Connect an AI service…")).clicked() {
                self.settings.open_at(super::settings_ui::Node::Assistant);
            }
            return;
        }
        if !self.assistant.settings.consent {
            ui.label(tr("The assistant sends your requests, what goes along with them (page, selection, messages of the check) and the results of its tools to the AI service you chose. Its terms decide what happens with them."));
            if ui.button(tr("Understood")).clicked() {
                self.assistant.settings.consent = true;
            }
            return;
        }
        let input_height = 170.0;
        let list_height = (ui.available_height() - input_height).max(80.0);
        let mut restore = None;
        let mut decision = None;
        let mut external = None;
        egui::ScrollArea::vertical().id_salt("assistant_chat").max_height(list_height).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            restore = self.chat_messages(ui);
            decision = self.approval_card(ui);
            external = self.external_card(ui);
            if let Some(n) = &self.assistant.agent.notice {
                ui.label(RichText::new(n).color(crate::style::error()));
            }
        });
        if let Some(at) = restore {
            self.restore_checkpoint(at);
        }
        if let Some(allow) = decision {
            let selection: Vec<u64> = self.editor.selection.iter().copied().collect();
            let a = &mut self.assistant;
            let (changed, show) = {
                let mut host = EditorHost::new(&self.plugins, &mut self.session.prj, self.session.page, selection);
                a.agent.decide(allow, &mut host, &editor_offer(), &mut a.settings.approvals);
                (host.project.changed, host.show.take())
            };
            self.assistant_changed(&ui.ctx().clone(), changed, show);
        }
        if let Some(allow) = external {
            self.decide_external(&ui.ctx().clone(), allow);
        }
        ui.separator();
        self.assistant_input(ui);
    }

    fn assistant_header(&mut self, ui: &mut egui::Ui) {
        // The pane is narrow beside the page: the row wraps.
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.assistant.settings;
            let shown = s.provider().map(|p| if p.model.is_empty() { p.name.clone() } else { p.model.clone() }).unwrap_or_default();
            let tip = s.provider().map(|p| p.name.clone()).unwrap_or_default();
            egui::ComboBox::from_id_salt("assistant_model").selected_text(shown).width(140.0).show_ui(ui, |ui| {
                for p in s.providers.clone() {
                    let models = if p.models.is_empty() { vec![p.model.clone()] } else { p.models.clone() };
                    for m in models.into_iter().filter(|m| !m.is_empty()) {
                        let on = s.current == p.id && m == p.model;
                        if ui.selectable_label(on, format!("{} · {m}", p.name)).clicked() {
                            s.current = p.id.clone();
                            if let Some(q) = s.providers.iter_mut().find(|q| q.id == p.id) {
                                q.model = m;
                            }
                        }
                    }
                }
            })
            .response
            .on_hover_text(tip);
            let busy = self.assistant.agent.busy();
            ui.add_enabled_ui(!busy, |ui| {
                let mode = &mut self.assistant.settings.mode;
                ui.selectable_value(mode, Mode::Ask, tr("Ask")).on_hover_text(tr("The assistant reads the project and answers; it changes nothing"));
                ui.selectable_value(mode, Mode::Agent, tr("Agent")).on_hover_text(tr("The assistant may change the project; you allow each change"));
            });
            if icons::button(ui, Icon::Plus, tr("New chat")).clicked() {
                self.assistant.stop();
                self.assistant.new_chat();
            }
            let mut open = None;
            let mut delete = None;
            ui.menu_button(tr("Chats"), |ui| {
                if self.assistant.chats.is_empty() {
                    ui.weak(tr("(no entries)"));
                }
                for c in &self.assistant.chats {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(self.assistant.chat == Some(c.id), &c.title).on_hover_text(&c.when).clicked() {
                            open = Some(c.id);
                            ui.close();
                        }
                        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                            delete = Some(c.id);
                        }
                    });
                }
            });
            if let Some(id) = open {
                self.assistant.stop();
                self.assistant.open_chat(id);
            }
            if let Some(id) = delete {
                self.assistant.delete_chat(id);
            }
            if icons::button(ui, Icon::Settings, tr("Settings")).clicked() {
                self.settings.open_at(super::settings_ui::Node::Assistant);
            }
        });
    }

    /// The messages of the chat; returns the request to restore.
    fn chat_messages(&self, ui: &mut egui::Ui) -> Option<usize> {
        let mut restore = None;
        let busy = self.assistant.agent.busy();
        for (i, m) in self.assistant.agent.messages.iter().enumerate() {
            match m.role {
                Role::User if m.is_request() => {
                    ui.add_space(6.0);
                    egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(m.text()).strong());
                        if let Some(Block::Context { text }) = m.blocks.iter().find(|b| matches!(b, Block::Context { .. })) {
                            egui::CollapsingHeader::new(RichText::new(tr("Context")).weak()).id_salt(("assistant_context", i)).show(ui, |ui| {
                                ui.weak(text);
                            });
                        }
                        if !busy && self.assistant.checkpoints.iter().any(|(at, _)| *at == i) {
                            let r = icons::text_button(ui, Icon::Undo, tr("Restore")).on_hover_text(tr("Go back to before this request: the project and the chat"));
                            if r.clicked() {
                                restore = Some(i);
                            }
                        }
                    });
                }
                Role::User => {}
                Role::Assistant => {
                    for b in &m.blocks {
                        match b {
                            Block::Text { text } => {
                                let lines: Vec<&str> = text.lines().collect();
                                super::help_pane::markdown(ui, &lines);
                            }
                            Block::ToolUse { id, name, input } => self.tool_row(ui, id, name, input),
                            _ => {}
                        }
                    }
                }
            }
        }
        if let Some((text, calling)) = self.assistant.agent.partial() {
            let lines: Vec<&str> = text.lines().collect();
            super::help_pane::markdown(ui, &lines);
            ui.horizontal(|ui| {
                ui.spinner();
                match calling.last() {
                    Some(tool) => ui.weak(tr_fmt!("Calling {}…", openecraft_api::title(tool))),
                    None => ui.weak(tr("Writing…")),
                };
            });
        } else if busy && self.assistant.agent.waiting().is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(tr("Waiting for the model…"));
            });
        }
        restore
    }

    /// A tool call with its arguments and result.
    fn tool_row(&self, ui: &mut egui::Ui, id: &str, name: &str, input: &Value) {
        let (shown, args) = match openecraft_assistant::host::target(name, input.as_object().unwrap_or(&Map::new())) {
            Ok((tool, args)) => (tool, Value::Object(args)),
            Err(_) => (name.to_string(), input.clone()),
        };
        let result = self.assistant.agent.result(id);
        let (icon, color) = match result {
            Some((_, true)) => (Icon::Error, crate::style::error()),
            Some(_) => (Icon::Check, crate::style::ok()),
            None => (Icon::Clock, ui.visuals().weak_text_color()),
        };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            icons::paint(ui.painter(), rect, icon, color);
            egui::CollapsingHeader::new(openecraft_api::title(&shown)).id_salt(("assistant_tool", id)).show(ui, |ui| {
                ui.monospace(serde_json::to_string_pretty(&args).unwrap_or_default());
                if let Some((text, _)) = result {
                    ui.separator();
                    let short: String = text.chars().take(2000).collect();
                    ui.monospace(short);
                }
            });
        });
    }

    /// The change waiting for the user's approval.
    fn approval_card(&self, ui: &mut egui::Ui) -> Option<Allow> {
        let call = self.assistant.agent.waiting()?;
        let mut allow = None;
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, crate::style::warning())).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr_fmt!("The assistant wants to change the project: {}", openecraft_api::title(&call.tool))).strong());
            ui.monospace(serde_json::to_string_pretty(&call.args).unwrap_or_default());
            allow = allow_buttons(ui, tr("Allow in this chat"));
        });
        allow
    }

    /// The first change of an agent through the endpoint waiting for the user.
    fn external_card(&self, ui: &mut egui::Ui) -> Option<Allow> {
        let e = self.assistant.external.front()?;
        let mut allow = None;
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, crate::style::warning())).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr_fmt!("An AI agent connected over MCP wants to change the project: {}", openecraft_api::title(&e.tool))).strong());
            ui.monospace(serde_json::to_string_pretty(&e.args).unwrap_or_default());
            allow = allow_buttons(ui, tr("Allow until the editor closes"));
        });
        allow
    }

    fn decide_external(&mut self, ctx: &egui::Context, allow: Allow) {
        let Some(e) = self.assistant.external.pop_front() else { return };
        match allow {
            Allow::Skip => {
                let id = e.incoming.message.get("id").cloned().unwrap_or(Value::Null);
                let refused = serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [{ "type": "text", "text": "The user of the editor did not allow this call." }], "isError": true } });
                e.incoming.answer(Some(refused));
                return;
            }
            Allow::Chat => {
                self.assistant.external_allowed.insert(e.tool.clone());
            }
            Allow::Always => {
                self.assistant.settings.approvals.always.insert(e.tool.clone());
            }
            Allow::Once => {}
        }
        let selection: Vec<u64> = self.editor.selection.iter().copied().collect();
        self.answer_external(ctx, e.incoming, &selection);
    }

    fn assistant_input(&mut self, ui: &mut egui::Ui) {
        self.context_chips(ui);
        let busy = self.assistant.agent.busy();
        let id = egui::Id::unique("assistant_input");
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        let r = ui.add(
            egui::TextEdit::multiline(&mut self.assistant.input)
                .id(id)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text(tr("Ask or tell the assistant… # names a page or device, / a prompt")),
        );
        let mut send = r.has_focus() && enter && !busy;
        if send {
            // The Enter that sends is no new line.
            let t = self.assistant.input.trim_end_matches(['\n', '\r']).to_string();
            self.assistant.input = t;
        }
        self.suggestions(ui, id);
        ui.horizontal(|ui| {
            if busy {
                if icons::text_button(ui, Icon::Close, tr("Stop request")).clicked() {
                    self.assistant.stop();
                }
            } else {
                send |= ui.add_enabled_ui(!self.assistant.input.trim().is_empty(), |ui| icons::text_button(ui, Icon::Next, tr("Send"))).inner.clicked();
            }
            let undo = self.session.history.undo_steps();
            ui.weak(tr_fmt!("{} undo steps", undo)).on_hover_text(tr("Every request of the assistant is one undo step"));
        });
        if send {
            let text = std::mem::take(&mut self.assistant.input);
            self.send_to_assistant(text);
        }
    }

    /// What goes along with the next request.
    fn context_chips(&mut self, ui: &mut egui::Ui) {
        let page = self.session.prj.pages.get(self.session.page).map(openecraft_core::structure::page_full_name).unwrap_or_default();
        let selected = self.editor.selection.len();
        let errors = self.session.analysis.issues.iter().filter(|i| !i.accepted && i.severity == openecraft_core::issue::Severity::Error).count();
        let along = &mut self.assistant.settings.along;
        ui.horizontal_wrapped(|ui| {
            ui.weak(tr("Along:"));
            ui.toggle_value(&mut along.page, tr_fmt!("Page {}", page)).on_hover_text(tr("The page shown goes along with the request"));
            ui.toggle_value(&mut along.selection, tr_fmt!("Selection ({})", selected)).on_hover_text(tr("The items selected on the page go along with the request"));
            ui.toggle_value(&mut along.issues, tr_fmt!("Check ({} errors)", errors)).on_hover_text(tr("The messages of the project check go along with the request"));
        });
    }

    /// Pages and devices for a `#` being typed, prompts for a `/` at the start.
    fn suggestions(&mut self, ui: &mut egui::Ui, input: egui::Id) {
        let text = self.assistant.input.clone();
        let word = text.rsplit(char::is_whitespace).next().unwrap_or_default();
        let mut pick = None;
        if let Some(typed) = word.strip_prefix('#') {
            let rev = self.session.history.rev;
            if self.assistant.tags.0 != rev {
                let idx = openecraft_core::index::Index::build(&self.session.prj);
                self.assistant.tags = (rev, idx.sorted_tags().into_iter().cloned().collect());
            }
            let typed = typed.to_lowercase();
            let pages = self.session.prj.pages.iter().map(openecraft_core::structure::page_full_name);
            let found: Vec<String> = pages.chain(self.assistant.tags.1.iter().cloned()).filter(|n| n.to_lowercase().contains(&typed)).take(SUGGESTIONS).collect();
            ui.horizontal_wrapped(|ui| {
                for n in found {
                    if ui.small_button(format!("#{n}")).clicked() {
                        pick = Some(format!("{}#{n} ", &text[..text.len() - word.len()]));
                    }
                }
            });
        } else if let Some(typed) = text.strip_prefix('/').filter(|t| !t.contains(char::is_whitespace)) {
            ui.horizontal_wrapped(|ui| {
                for p in self.plugins.prompts().filter(|p| p.name.starts_with(typed)).take(SUGGESTIONS) {
                    let r = ui.small_button(format!("/{}", p.name));
                    let tip = format!("{}
{}", openecraft_api::params::text(&p.title), openecraft_api::params::text(&p.help));
                    if r.on_hover_text(tip).clicked() {
                        pick = Some(format!("/{} ", p.name));
                    }
                }
            });
        }
        if let Some(t) = pick {
            self.assistant.input = t;
            ui.memory_mut(|m| m.request_focus(input));
        }
    }

    /// The settings of the assistant: services, approvals and the MCP endpoint.
    pub(super) fn assistant_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.weak(tr("The assistant uses the AI service you connect, with your own key. Keys are kept in the credential store of the system (Windows) or for this session only; never in the settings or the project."));
        let mut remove = None;
        let mut load = None;
        let mut keys = Vec::new();
        let with_key: Vec<String> = self.assistant.settings.providers.iter().filter(|p| self.assistant.has_key(&p.id)).map(|p| p.id.clone()).collect();
        for p in self.assistant.settings.providers.iter_mut() {
            ui.add_space(6.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.assistant.settings.current, p.id.clone(), "");
                    ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(200.0));
                    ui.weak(tr(p.kind.title()));
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        remove = Some(p.id.clone());
                    }
                });
                egui::Grid::new(("assistant_provider", &p.id)).num_columns(2).show(ui, |ui| {
                    ui.label(tr("Address"));
                    ui.add(egui::TextEdit::singleline(&mut p.url).desired_width(320.0));
                    ui.end_row();
                    ui.label(tr("Model"));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("assistant_models", &p.id)).selected_text(p.model.clone()).width(220.0).show_ui(ui, |ui| {
                            for m in p.models.clone() {
                                ui.selectable_value(&mut p.model, m.clone(), m);
                            }
                        });
                        ui.add(egui::TextEdit::singleline(&mut p.model).desired_width(160.0));
                        let loading = self.assistant.models_loading.contains(&p.id);
                        if ui.add_enabled(!loading, egui::Button::new(tr("Load models"))).clicked() {
                            load = Some(p.id.clone());
                        }
                        if loading {
                            ui.spinner();
                        }
                    });
                    ui.end_row();
                    if !p.kind.local() || p.kind == Kind::Custom {
                        ui.label(tr("Key"));
                        ui.horizontal(|ui| {
                            let has = with_key.contains(&p.id);
                            let (typed, keep) = self.assistant.key_edit.entry(p.id.clone()).or_insert_with(|| (String::new(), openecraft_client::assistant_keys::available()));
                            let hint = if has { tr("(set, type to replace)") } else { tr("API key of the service") };
                            ui.add(egui::TextEdit::singleline(typed).password(true).hint_text(hint).desired_width(220.0));
                            ui.add_enabled(openecraft_client::assistant_keys::available(), egui::Checkbox::new(keep, tr("Keep")))
                                .on_hover_text(tr("Keep the key in the credential store of the system; otherwise it lasts until the editor closes"));
                            if ui.button(tr("Use key")).clicked() {
                                keys.push((p.id.clone(), std::mem::take(typed), *keep));
                            }
                        });
                        ui.end_row();
                    }
                });
                if let Some(e) = self.assistant.models_error.get(&p.id) {
                    ui.label(RichText::new(e).color(crate::style::error()));
                }
                if let Some(problem) = p.problem() {
                    ui.weak(problem);
                }
            });
        }
        for (id, key, keep) in keys {
            self.assistant.set_key(&id, key, keep);
            load = Some(id);
        }
        if let Some(e) = &self.assistant.key_error {
            ui.label(RichText::new(e).color(crate::style::error()));
        }
        if let Some(id) = remove {
            self.assistant.forget_provider(&id);
        }
        if let Some(id) = load {
            self.assistant.load_models(&ctx, &id);
        }
        ui.menu_button(tr("Add an AI service"), |ui| {
            for kind in Kind::ALL {
                if ui.button(tr(kind.title())).clicked() {
                    let id = self.assistant.settings.add(kind);
                    if kind.local() {
                        self.assistant.load_models(&ctx, &id);
                    }
                    ui.close();
                }
            }
        });
        ui.weak(tr("In the browser only services that allow requests from web pages work (Anthropic does; for Ollama set OLLAMA_ORIGINS)."));

        ui.add_space(10.0);
        ui.strong(tr("Changes"));
        let approvals = &mut self.assistant.settings.approvals;
        ui.checkbox(&mut approvals.everything, tr("Run every change of the assistant without asking"))
            .on_hover_text(tr("Each request can still be taken back with one undo or Restore"));
        if !approvals.always.is_empty() {
            ui.weak(tr("Always allowed:"));
            let mut drop = None;
            ui.horizontal_wrapped(|ui| {
                for t in &approvals.always {
                    if ui.small_button(format!("{} ×", openecraft_api::title(t))).on_hover_text(tr("Ask again before this change")).clicked() {
                        drop = Some(t.clone());
                    }
                }
            });
            if let Some(t) = drop {
                approvals.always.remove(&t);
            }
        }

        if !openecraft_ui::io::has_file_system() {
            return;
        }
        ui.add_space(10.0);
        ui.strong(tr("AI agents on this computer (MCP)"));
        ui.weak(tr("Claude Code, Claude Desktop, VS Code, Cursor and other agents can use the project open in the editor through the Model Context Protocol. Only programs on this computer with the token reach it."));
        let s = &mut self.assistant.settings;
        let before = (s.endpoint, s.port);
        ui.checkbox(&mut s.endpoint, tr("Let AI agents use the open project"));
        ui.horizontal(|ui| {
            ui.label(tr("Port"));
            ui.add(egui::DragValue::new(&mut s.port).range(1024..=65535).clamp_existing_to_range(false));
            if s.port != DEFAULT_PORT && ui.small_button(tr("Default")).clicked() {
                s.port = DEFAULT_PORT;
            }
        });
        ui.checkbox(&mut s.endpoint_trusted, tr("Changes of agents run without asking"));
        if before != (s.endpoint, s.port) {
            self.assistant.endpoint_error = None;
        }
        if let Some(e) = &self.assistant.endpoint_error {
            ui.label(RichText::new(tr_fmt!("The endpoint cannot start: {}", e)).color(crate::style::error()));
        }
        let Some(endpoint) = &self.assistant.endpoint else { return };
        let (url, token) = (endpoint.url(), self.assistant.token.clone());
        ui.label(RichText::new(tr_fmt!("Listening on {}", url)).color(crate::style::ok()));
        let snippets = [
            ("Claude Code", format!("claude mcp add --transport http openecraft {url} --header \"Authorization: Bearer {token}\"")),
            ("VS Code, Cursor (mcp.json)", format!("{{ \"servers\": {{ \"openecraft\": {{ \"type\": \"http\", \"url\": \"{url}\", \"headers\": {{ \"Authorization\": \"Bearer {token}\" }} }} }} }}")),
            (tr("Agents that start a program (Claude Desktop)"), format!("openecraft-cli mcp --attach {url} --token {token}")),
        ];
        for (title, text) in snippets {
            ui.horizontal(|ui| {
                if icons::button(ui, Icon::Copy, tr("Copy")).clicked() {
                    ctx.copy_text(text.clone());
                }
                ui.label(title);
            });
        }
        if ui.button(tr("New token")).on_hover_text(tr("Agents set up with the old token lose access")).clicked() {
            self.assistant.new_token();
        }
    }
}

/// Allow once, for the chat (or the session), always, or skip.
fn allow_buttons(ui: &mut egui::Ui, chat: &str) -> Option<Allow> {
    let mut allow = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Allow")).clicked() {
            allow = Some(Allow::Once);
        }
        if ui.button(chat).clicked() {
            allow = Some(Allow::Chat);
        }
        if ui.button(tr("Always allow")).clicked() {
            allow = Some(Allow::Always);
        }
        if ui.button(tr("Skip")).clicked() {
            allow = Some(Allow::Skip);
        }
    });
    allow
}
