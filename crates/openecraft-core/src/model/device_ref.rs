//! The reference of an object to a device or a cable by hidden id (roadmap 2.2b PR 3, plan 2.2
//! decision 6): [`DeviceRef`] and [`CableRef`] are kept in memory beside the tag text, which is
//! derived from the row of the id (`Project::names`, `Project::cables`) and set only through the
//! setters of the holder ([`crate::model::SymbolInst::set_tag`], [`crate::model::panel::PanelItem::set_tag`] and
//! `set_owner_device`, [`crate::model::panel::Enclosure::set_device_tag`] and `set_owner_device`, the `set_cable`
//! of the cable holders).
//!
//! A reference is *bound* when it holds the id of the device or cable whose tag the holder shows,
//! *unbound* (0) when the text was set and the id not looked up yet. [`crate::Project::bind_devices`]
//! binds every holder by its tag text, so that entering a tag that exists joins that
//! device and a new tag gets a row. A reference takes no part in `==` or in a written form:
//! two holders are equal when their texts are, and the id comes from the project again
//! when a file is read. That text and id agree is the check of [`crate::Project::refs_agree`]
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

/// The id of the cable (`Cable::id` in `Project::cables`) a cable symbol, a wire, a connection
/// definition or a cable definition names, 0 when it is not bound. It works as [`DeviceRef`]:
/// derived from the text, no part of `==` or of a written form, set to 0 by the setters of the
/// holder (`SymbolInst::set_tag`, `Wire::set_cable`, `ConnDef::set_cable`, `CableDef::set_cable`)
/// and looked up again by
/// [`crate::Project::bind_devices`]. It never names a device, so a device and a cable that
/// share one tag stay apart.
#[derive(Clone, Copy, Debug, Default)]
pub struct CableRef(pub u64);

impl CableRef {
    /// The id, `None` when not bound.
    pub fn id(self) -> Option<u64> {
        (self.0 != 0).then_some(self.0)
    }
}

impl PartialEq for CableRef {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for CableRef {}

#[cfg(test)]
mod tests;
