//! Links that open: web and e-mail addresses in the browser, and `document:<name>`, a file collected in the open
//! project, where the application has a project ([`offer`]). A view asks for such a file with [`open`]; the
//! application takes what was asked for with [`take`] and shows it, as a view may not know the project.

use egui::{Context, Response, Ui};
use openecraft_parts::{api::is_web_link, COLLECTED};

/// The project whose views are drawn, and the files asked for, each with its project.
#[derive(Clone, Default)]
struct Asked {
    /// None where no project is offered, or what is drawn belongs to none ([`without_project`]).
    project: Option<u32>,
    links: Vec<(u32, String)>,
}

fn id() -> egui::Id {
    egui::Id::unique("collected_file_links")
}

/// The links of what is drawn next are of the project `project`, whose collected files the application opens.
pub fn offer(ctx: &Context, project: u32) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Asked>(id()).project = Some(project));
}

/// Draws by `add` what belongs to no project, such as a part of the parts database: a link `document:` there was written
/// in another project, and the open one may have another file of that name, so it stays closed.
pub fn without_project<R>(ctx: &Context, add: impl FnOnce() -> R) -> R {
    let project = |to: Option<u32>| ctx.data_mut(|d| std::mem::replace(&mut d.get_temp_mut_or_default::<Asked>(id()).project, to));
    let before = project(None);
    let out = add();
    project(before);
    out
}

/// The collected files asked for since the last call, with the project of each.
pub fn take(ctx: &Context) -> Vec<(u32, String)> {
    ctx.data_mut(|d| std::mem::take(&mut d.get_temp_mut_or_default::<Asked>(id()).links))
}

fn collected(link: &str) -> bool {
    let link = link.trim();
    link.len() > COLLECTED.len() && link.get(..COLLECTED.len()).is_some_and(|s| s.eq_ignore_ascii_case(COLLECTED))
}

/// Whether [`open`] opens `link`: never a path, which may name a program of this computer.
pub fn opens(ctx: &Context, link: &str) -> bool {
    is_web_link(link) || collected(link) && ctx.data(|d| d.get_temp::<Asked>(id())).is_some_and(|asked| asked.project.is_some())
}

pub fn open(ctx: &Context, link: &str) {
    if is_web_link(link) {
        ctx.open_url(egui::OpenUrl::new_tab(link.trim()));
    } else if opens(ctx, link) {
        ctx.data_mut(|d| {
            let asked = d.get_temp_mut_or_default::<Asked>(id());
            asked.links.extend(asked.project.map(|project| (project, link.trim().into())));
        });
    }
}

/// A text that opens `link`; nothing is drawn for a link that does not open.
pub fn link(ui: &mut Ui, text: &str, link: &str) -> Option<Response> {
    if is_web_link(link) {
        return Some(ui.hyperlink_to(text, link.trim()));
    }
    opens(ui.ctx(), link).then(|| {
        let r = ui.link(text);
        if r.clicked() {
            open(ui.ctx(), link);
        }
        r
    })
}

#[cfg(test)]
mod tests;
