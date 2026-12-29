//! What a preview changes of the scene kept of a page: the drawing of the items that move is left out of the
//! scene ([`Scene::leave_out`]) and drawn over it as it is now ([`Change::draw`]).

use super::*;
use std::collections::HashSet;

/// The calls of a recorded page by owner, the owners in the order they first draw.
#[derive(Debug, Default)]
pub struct ByOwner {
    order: Vec<Owner>,
    calls: HashMap<Owner, Vec<Call>>,
}

impl SceneBuilder {
    /// What was recorded, by owner.
    pub fn by_owner(self) -> ByOwner {
        let mut out = ByOwner::default();
        for (Key { owner, .. }, mut calls) in self.chunks {
            out.calls.entry(owner).or_insert_with(|| {
                out.order.push(owner);
                Vec::new()
            }).append(&mut calls);
        }
        out
    }
}

/// The difference between two recordings of a page: whole owners, and single calls of the page itself (its dots).
#[derive(Debug, Default)]
pub struct Change {
    owners: HashSet<Owner>,
    gone: Vec<Call>,
    drawn: Vec<Call>,
}

impl Change {
    pub fn between(before: &ByOwner, now: &ByOwner) -> Change {
        let mut out = Change::default();
        for owner in now.order.iter().filter(|o| **o != Owner::Page) {
            let calls = &now.calls[owner];
            if before.calls.get(owner) != Some(calls) {
                out.owners.insert(*owner);
                out.drawn.extend(calls.iter().cloned());
            }
        }
        out.owners.extend(before.order.iter().filter(|o| **o != Owner::Page && !now.calls.contains_key(o)));
        let page = |of: &ByOwner| of.calls.get(&Owner::Page).cloned().unwrap_or_default();
        let (before, now) = (page(before), page(now));
        out.gone = before.iter().filter(|c| !now.contains(c)).cloned().collect();
        out.drawn.extend(now.into_iter().filter(|c| !before.contains(c)));
        out
    }

    /// Whether both leave the same out of a scene.
    fn leaves_out_as(&self, other: &Change) -> bool {
        self.owners == other.owners && self.gone == other.gone
    }

    fn leaves_out(&self, owner: Owner, call: &Call) -> bool {
        if owner == Owner::Page { self.gone.contains(call) } else { self.owners.contains(&owner) }
    }

    /// Draws what changed as it is now.
    pub fn draw(&self, d: &mut dyn Draw) {
        for c in &self.drawn {
            match c {
                Call::Line(a, b, width, ink, dashed) => d.line(*a, *b, *width, *ink, *dashed),
                Call::Poly(pts, closed, width, ink, fill) => d.poly(pts, *closed, *width, *ink, *fill),
                Call::Circle(c, r, width, ink, fill) => d.circle(*c, *r, *width, *ink, *fill),
                Call::Text(pos, text, style, ink) => d.styled_text(*pos, text, style, *ink),
                Call::Image(img) => d.image(img),
                Call::ImageQuad(img, corners) => d.image_quad(img, corners),
                Call::Detail(_) => {}
            }
        }
    }
}

impl Scene {
    /// Leaves out what `change` replaces; none: the scene is whole again. Looks only at the chunks of what was
    /// or is left out.
    pub fn leave_out(&mut self, change: Option<&Arc<Change>>) {
        let same = match (&self.without, change) {
            (Some(a), Some(b)) => a.leaves_out_as(b),
            (None, None) => true,
            (None, Some(c)) | (Some(c), None) => c.owners.is_empty() && c.gone.is_empty(),
        };
        let before = std::mem::replace(&mut self.without, change.cloned());
        if same {
            return;
        }
        let of_owner = self.of_owner.get_or_init(|| {
            let mut out: HashMap<Owner, Vec<usize>> = HashMap::new();
            for (i, c) in self.chunks.iter().enumerate() {
                out.entry(c.key.owner).or_default().push(i);
            }
            out
        });
        let owners = |c: &Change| c.owners.iter().copied().chain((!c.gone.is_empty()).then_some(Owner::Page)).collect::<Vec<_>>();
        let touched: HashSet<Owner> = [before.as_deref(), change.map(|c| &**c)].into_iter().flatten().flat_map(owners).collect();
        for i in touched.iter().filter_map(|o| of_owner.get(o)).flatten() {
            let c = &mut self.chunks[*i];
            let left_out = |call: &Call| change.is_some_and(|ch| ch.leaves_out(c.key.owner, call));
            let any = c.whole.as_ref().map_or(&c.calls, |w| &w.calls).iter().any(left_out);
            if !any && c.whole.is_none() {
                continue;
            }
            let whole = c.whole.take().unwrap_or_else(|| Box::new(Whole { hash: c.hash, calls: std::mem::take(&mut c.calls) }));
            if any {
                c.calls = whole.calls.iter().filter(|call| !left_out(call)).cloned().collect();
                c.hash = hash_calls(&c.calls);
                c.whole = Some(whole);
            } else {
                (c.hash, c.calls) = (whole.hash, whole.calls);
            }
            (c.geometry, c.texts, c.laid) = (Arc::new(tessellate(&c.calls, None)), texts::extent(&c.calls), None);
            self.changed = true;
        }
    }
}

#[cfg(test)]
mod tests;
