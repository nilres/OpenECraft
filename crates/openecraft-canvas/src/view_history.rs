//! The views the page editor showed (View › Back, View › Forward): page, zoom and pan.
//! A deliberate change of the view (fit, a jump to another page or to an item) keeps
//! the view it leaves; wheel zoom and panning are one entry until they pause. View state
//! like the zoom: not saved, not undone. No UI code: the editor records and applies.

/// A view of the page editor: the page (id), pixels per millimetre and the screen
/// offset of the page origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub page: u64,
    pub zoom: f32,
    pub offset: [f32; 2],
}

/// How the view changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Fit, a jump to another page or to an item.
    Jump,
    /// A wheel tick, a pinch, a pan, a zoom step: grouped until a pause.
    Continuous,
}

/// Views kept back and forward.
pub const DEPTH: usize = 50;
/// Seconds without a continuous change that close its entry.
pub const PAUSE: f64 = 0.8;

#[derive(Clone, Debug, Default)]
pub struct ViewHistory {
    back: Vec<View>,
    forward: Vec<View>,
    /// When the continuous change under way changed the view last.
    last_continuous: Option<f64>,
}

impl ViewHistory {
    /// The view changed at `now` (seconds) from `left`: a jump keeps `left`, so does the
    /// first continuous change after a pause or a jump.
    pub fn record(&mut self, left: View, change: Change, now: f64) {
        let grouped = change == Change::Continuous && self.last_continuous.is_some_and(|t| now - t < PAUSE);
        self.last_continuous = (change == Change::Continuous).then_some(now);
        if grouped {
            return;
        }
        self.forward.clear();
        if self.back.last() != Some(&left) {
            self.back.push(left);
        }
        if self.back.len() > DEPTH {
            self.back.remove(0);
        }
    }

    /// There is a view of a page that `exists` to go back to.
    pub fn can_back(&self, exists: impl Fn(u64) -> bool) -> bool {
        self.back.iter().any(|v| exists(v.page))
    }

    /// There is a view of a page that `exists` to go forward to.
    pub fn can_forward(&self, exists: impl Fn(u64) -> bool) -> bool {
        self.forward.iter().any(|v| exists(v.page))
    }

    /// The view before `current`; views of pages that no longer exist are dropped.
    pub fn back(&mut self, current: View, exists: impl Fn(u64) -> bool) -> Option<View> {
        step(&mut self.back, &mut self.forward, current, exists, &mut self.last_continuous)
    }

    /// The view after `current` (after going back); views of deleted pages are dropped.
    pub fn forward(&mut self, current: View, exists: impl Fn(u64) -> bool) -> Option<View> {
        step(&mut self.forward, &mut self.back, current, exists, &mut self.last_continuous)
    }

    /// Forgets every view (another project).
    pub fn clear(&mut self) {
        *self = ViewHistory::default();
    }
}

fn step(from: &mut Vec<View>, to: &mut Vec<View>, current: View, exists: impl Fn(u64) -> bool, last: &mut Option<f64>) -> Option<View> {
    while let Some(v) = from.pop() {
        if exists(v.page) {
            *last = None;
            to.push(current);
            if to.len() > DEPTH {
                to.remove(0);
            }
            return Some(v);
        }
    }
    None
}

#[cfg(test)]
mod tests;
