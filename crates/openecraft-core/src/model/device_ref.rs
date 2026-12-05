//! The reference of an object to a device by hidden id (roadmap 2.2b PR 3, plan 2.2
//! decision 6): [`DeviceRef`] is kept in memory beside the tag text, which is derived from the
//! name row of the id (`Project::names`) and set only through the setters of the holder
//! ([`crate::model::SymbolInst::set_tag`]).
//!
//! A reference is *bound* when it holds the id of the device whose tag the holder shows,
//! *unbound* (0) when the text was set and the id not looked up yet. [`crate::Project::bind_devices`]
//! binds every holder by its tag text, so that entering a tag that exists joins that
//! device and a new tag gets a row. A reference takes no part in `==` or in a written form:
//! two holders are equal when their texts are, and the id comes from the project again
//! when a file is read. That text and id agree is the check of [`crate::Project::device_refs_agree`]
//! (`verify`).

/// The id of the device a holder names, 0 when it is not bound.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeviceRef(pub u64);

impl DeviceRef {
    /// The id, `None` when not bound.
    pub fn id(self) -> Option<u64> {
        (self.0 != 0).then_some(self.0)
    }
}

impl PartialEq for DeviceRef {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for DeviceRef {}

#[cfg(test)]
mod tests;
