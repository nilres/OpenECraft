//! Undo over the saves of others (roadmap 2.40, #1131): the project server tells with its state who saved
//! what ([`Saved`]), so that a client refuses the undo of a step another user changed since and names them.

use openecraft_core::collab::{Saved, Shared, Snapshot, Target};
use openecraft_core::engine::journal::{utc_time, Line};
use openecraft_core::engine::{diff, replay, ClientId, Object, Op, Origin, Txn, TypedOp, Who, PROJECT, UNKNOWN};
use openecraft_core::model::Project;

/// The saves of others a newer server state brings a client.
pub struct OthersSaves {
    /// The server's project before and after them.
    before: Project,
    after: Project,
    saves: Vec<Saved>,
    /// Whether the server told of every save between.
    all: bool,
}

impl OthersSaves {
    /// What `snapshot` brings `shared`; `own`: it answers a save of `shared`.
    pub fn of(shared: &Shared, snapshot: &Snapshot, own: bool) -> OthersSaves {
        let mut after = snapshot.project.clone();
        after.normalize();
        let mut saves: Vec<Saved> = snapshot.saves.iter().filter(|s| s.revision > shared.revision && s.revision <= snapshot.revision).cloned().collect();
        let all = saves.len() as u64 == snapshot.revision.saturating_sub(shared.revision);
        saves.retain(|s| !(own && s.revision == snapshot.revision && s.user == shared.session.user));
        OthersSaves { before: shared.base.clone(), after, saves, all }
    }

    /// Who made `op`, a change of the project of this client by the newer state: the users who saved its target since;
    /// one without a name when the server did not tell. None when no save of others changed that value (an edit of this
    /// client the server did not take).
    pub fn who(&self, op: &TypedOp) -> Option<(ClientId, Who)> {
        if !replay::differs(op, &self.before, &self.after) {
            return None;
        }
        let target = self.target(op);
        let saves: Vec<&Saved> = self.saves.iter().filter(|s| target.is_none_or(|t| s.targets.contains(&t))).collect();
        let Some(last) = saves.last().filter(|_| self.all) else { return (!self.all).then(|| (UNKNOWN, Who::default())) };
        let mut users: Vec<&str> = Vec::new();
        for s in &saves {
            if !s.user.is_empty() && !users.contains(&s.user.as_str()) {
                users.push(&s.user);
            }
        }
        Some((UNKNOWN, Who { author: users.join(" / "), time: utc_time(last.at * 1000) }))
    }

    /// What a save that made `op` changed; none when the op does not tell (a field of the project may hold values of pages).
    fn target(&self, op: &TypedOp) -> Option<Target> {
        let on = |page: u64| if page == PROJECT { Target::Project } else { Target::Page(page) };
        match op {
            TypedOp::Create { object: Object::Page(_), .. } | TypedOp::Delete { object: Object::Page(_), .. } => Some(Target::Project),
            TypedOp::Create { at, .. } | TypedOp::Delete { at, .. } => Some(on(at.parent)),
            TypedOp::SetProp { object, page: PROJECT, .. } | TypedOp::Update { object, page: PROJECT, .. } if self.after.pages.iter().any(|p| p.id == *object) => Some(Target::Page(*object)),
            TypedOp::SetProp { page, .. } | TypedOp::Update { page, .. } => Some(on(*page)),
            TypedOp::Reorder { parent, .. } => Some(on(*parent)),
            TypedOp::Move { .. } | TypedOp::SetField { .. } => None,
            _ => Some(Target::Project),
        }
    }
}

/// How the states before and after the undo steps take what `sync` makes of `prj` ([`Shared::update`],
/// [`Shared::reopen`]): only the values it changes, so that the steps of this client on pages it no longer has locked
/// stay. What is merged without a lock (review, inspection, counters) is merged with every state; so is all of it where
/// ops do not express the change.
pub fn over_steps(prj: &Project, sync: impl Fn(&Project) -> Project) -> impl Fn(&Project) -> Project {
    let after = sync(prj);
    let line = Line::at(0, 0, "", &Txn::new(ClientId(0), Origin::Editor, "sync", 0, diff(prj, &after).into_iter().map(Op::Typed).collect()), 0);
    let over = move |p: &Project, merged: &Project| {
        let mut p = p.clone();
        replay::replay_theirs(&mut p, &line, &mut replay::Report::default());
        p.review = merged.review.clone();
        p.inspection = merged.inspection.clone();
        p.numbering = merged.numbering.clone();
        p.next_id = merged.next_id;
        p
    };
    let by_ops = over(prj, &after) == after;
    move |p: &Project| {
        let merged = sync(p);
        if by_ops {
            over(p, &merged)
        } else {
            merged
        }
    }
}

#[cfg(test)]
mod tests;
