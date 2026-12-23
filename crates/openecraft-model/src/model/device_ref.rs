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

/// The id a [`RefText`] keeps beside its text: [`DeviceRef`] or [`CableRef`].
pub trait Reference: Copy + Default {
    /// The id, `None` when not bound.
    fn id(self) -> Option<u64>;

    /// The text that waits for the tags of the ids of the key `key` of the store form ([`key_id`])
    /// and the reference to them; none when `key` is a text.
    fn of_key(key: &str) -> Option<(String, Self)>;

    /// The id and pin the store form writes for the text `text` bound to `self`
    /// ([`super::structure_refs::stored_ref`]); none: the text, or the key of [`Reference::stored_key`].
    fn stored(self, _text: &str) -> Option<(u64, Option<&str>)> {
        None
    }

    /// The key the store form writes for the text `text` bound to `self` where [`Reference::stored`]
    /// has no id: a route key by the ids of its devices or its cable (roadmap 2.2b PR 5d); none: the text.
    fn stored_key(self, _text: &str) -> Option<String> {
        None
    }
}

impl Reference for DeviceRef {
    fn id(self) -> Option<u64> {
        DeviceRef::id(self)
    }

    fn of_key(key: &str) -> Option<(String, Self)> {
        key_id(key).map(|(id, pin)| (waiting_text(id, pin), DeviceRef(id)))
    }

    fn stored(self, text: &str) -> Option<(u64, Option<&str>)> {
        super::structure_refs::stored_ref(false, self.id(), text)
    }
}

impl Reference for CableRef {
    fn id(self) -> Option<u64> {
        CableRef::id(self)
    }

    fn of_key(key: &str) -> Option<(String, Self)> {
        key_id(key).filter(|(_, pin)| pin.is_none()).map(|(id, _)| (waiting_text(id, None), CableRef(id)))
    }

    fn stored(self, text: &str) -> Option<(u64, Option<&str>)> {
        super::structure_refs::stored_ref(true, self.id(), text)
    }
}

/// Marks a key of the store form that names a device or a cable by its id (roadmap 2.2b PR 5): `~17`,
/// a connection point `~17:A1`. No device tag starts with it (`check_tag`: a tag starts with its prefix).
pub const ID_MARK: char = '~';

/// The key of the store form of the device or cable `id`, with the pin of a connection point: `~17`, `~17:A1`.
pub fn id_key(id: u64, pin: Option<&str>) -> String {
    pin.map_or_else(|| format!("{ID_MARK}{id}"), |pin| format!("{ID_MARK}{id}:{pin}"))
}

/// The id and the pin of a key of the store form ([`id_key`]); none for a text: only digits
/// between the mark and the pin, and not 0.
pub fn key_id(key: &str) -> Option<(u64, Option<&str>)> {
    let rest = key.strip_prefix(ID_MARK)?;
    let (digits, pin) = rest.split_once(':').map_or((rest, None), |(d, pin)| (d, Some(pin)));
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|id| *id != 0).map(|id| (id, pin))
}

/// The text of a key by id until the project is read: `?17`, `?17:A1`; [`crate::Project::refresh_device_tags`]
/// puts the tag of the id in place of `?17`, an id the project lacks keeps it (`verify` reports it).
fn waiting_text(id: u64, pin: Option<&str>) -> String {
    let text = super::structure_refs::missing_row_text(id);
    pin.map_or_else(|| text.clone(), |pin| format!("{text}:{pin}"))
}

thread_local! {
    /// A key by id was read ([`RefText`], the keys of `ByDevice`): the project read resolves them.
    static READ_IDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a key by id was read since the last call.
pub(crate) fn take_read_ids() -> bool {
    READ_IDS.with(|r| r.replace(false))
}

/// The tag a row of a table by device is read under: its key, or for a key by id (`~17`) the text
/// that waits for the tag of the id (`?17`, `ByDevice::resolve_keys`).
pub(crate) fn read_key(key: String) -> String {
    match key_id(&key) {
        Some((id, None)) => {
            READ_IDS.with(|r| r.set(true));
            waiting_text(id, None)
        }
        _ => key,
    }
}

/// An element of a list that names a device: its text (a device tag, or a connection point
/// `tag:pin` whose tag part is the device: wiring marks, terminations, connection sources, harness connections) and the [`DeviceRef`] of that device, in memory only.
pub type DeviceText = RefText<DeviceRef>;

/// A field of a side table that names a cable (a bus connection, a field route, a cable
/// accessory): its text and the [`CableRef`] of that cable, in memory only (roadmap 2.2b PR 4).
pub type CableText = RefText<CableRef>;

/// The ids a route key names ([`RouteText`]): the devices of the two connection points of a wire
/// (`a|b`) or a tube (`hose:a|b`), or the cable of a cable route (its tag). In memory only.
#[derive(Clone, Copy, Debug, Default)]
pub struct RouteRef {
    pub ends: [DeviceRef; 2],
    pub cable: CableRef,
}

impl PartialEq for RouteRef {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for RouteRef {}

impl Reference for RouteRef {
    fn id(self) -> Option<u64> {
        self.cable.id().or(self.ends[0].id()).or(self.ends[1].id())
    }

    /// `~17:A1|~23:B2`, `hose:~17:A1|~23:B2` (an end may be a text) or the cable route `~9`.
    fn of_key(key: &str) -> Option<(String, Self)> {
        let (hose, rest) = key.strip_prefix("hose:").map_or(("", key), |rest| ("hose:", rest));
        let Some((a, b)) = rest.split_once('|') else {
            return CableRef::of_key(key).map(|(text, cable)| (text, RouteRef { cable, ..Default::default() }));
        };
        let end = |t: &str| DeviceRef::of_key(t).unwrap_or_else(|| (t.to_string(), DeviceRef::default()));
        let ((ta, ra), (tb, rb)) = (end(a), end(b));
        (ra.id().is_some() || rb.id().is_some()).then(|| (format!("{hose}{ta}|{tb}"), RouteRef { ends: [ra, rb], cable: CableRef::default() }))
    }

    /// The key [`RouteRef::of_key`] reads: each end the project names by id (`~17:A1`), the others as
    /// their text; a cable route by the id of its cable (`~9`).
    fn stored_key(self, text: &str) -> Option<String> {
        let (hose, rest) = text.strip_prefix("hose:").map_or(("", text), |rest| ("hose:", rest));
        let Some((a, b)) = rest.split_once('|') else {
            return self.cable.stored(text).map(|(id, _)| id_key(id, None));
        };
        let end = |t: &str, r: DeviceRef| r.stored(t).map(|(id, pin)| id_key(id, pin));
        match (end(a, self.ends[0]), end(b, self.ends[1])) {
            (None, None) => None,
            (ka, kb) => Some(format!("{hose}{}|{}", ka.as_deref().unwrap_or(a), kb.as_deref().unwrap_or(b))),
        }
    }
}

/// The key of a route (frozen routes, control points, layings; `routing3d::RoutedItem::key`): its
/// text and the [`RouteRef`] of the devices of its ends or of its cable, in memory only (roadmap
/// 2.2b PR 4). The pins of the ends stay text: a connection point id is one of a symbol, not of a device.
pub type RouteText = RefText<RouteRef>;

/// A text that names a device or a cable and its reference `R`, in memory only ([`DeviceText`],
/// [`CableText`], [`RouteText`]).
/// The exchange form writes the text alone; the store form writes a bound one by the id
/// ([`Reference::stored`]: `{"id": 17}`, `{"id": 17, "pin": "A1"}`). A new
/// one is unbound, so elements pushed, removed or moved in a list never take the id of another.
/// It is read as a text or as the store form by id (roadmap 2.2b PR 5): `{"id": 17}`,
/// `{"id": 17, "pin": "A1"}` or a key of [`Reference::of_key`] (`~17`, also as a map key), bound to
/// the id with a text that waits for its tag until the project is read.
/// The text is set with [`RefText::set`] (the walks of `identity.rs` and `tag_fields.rs`
/// borrow both through [`RefText::parts_mut`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefText<R: Reference> {
    text: String,
    reference: R,
}

impl<R: Reference> RefText<R> {
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The id of the device or cable, `None` when not bound.
    pub fn id(&self) -> Option<u64> {
        self.reference.id()
    }

    /// The reference beside the text.
    pub fn reference(&self) -> R {
        self.reference
    }

    /// Sets the text; the element is unbound until [`crate::Project::bind_devices`] looks it up.
    pub fn set(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.reference = R::default();
    }

    /// A text read: bound to the ids of a key of the store form, else unbound.
    fn read(text: String) -> Self {
        match R::of_key(&text) {
            Some((text, reference)) => {
                READ_IDS.with(|r| r.set(true));
                RefText { text, reference }
            }
            None => text.into(),
        }
    }

    /// The key of a map keyed by it as the store form writes it: by the ids ([`Reference::stored`],
    /// [`Reference::stored_key`]: `~17`, `~17:A1`, `~17:A1|~23:B2`), else its text.
    pub fn key(&self) -> std::borrow::Cow<'_, str> {
        match self.reference.stored(&self.text) {
            Some((id, pin)) => id_key(id, pin).into(),
            None => self.reference.stored_key(&self.text).map_or(std::borrow::Cow::Borrowed(self.text.as_str()), std::borrow::Cow::Owned),
        }
    }

    /// The text and the reference, for the walks that bind, refresh and rename them.
    pub(crate) fn parts_mut(&mut self) -> (&mut String, &mut R) {
        (&mut self.text, &mut self.reference)
    }
}

impl<R: Reference> serde::Serialize for RefText<R> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.reference.stored(&self.text) {
            Some((id, pin)) => IdForm { id, pin }.serialize(s),
            None => match self.reference.stored_key(&self.text) {
                Some(key) => s.serialize_str(&key),
                None => s.serialize_str(&self.text),
            },
        }
    }
}

/// The store form of a reference by id: `{"id": 17}`, `{"id": 17, "pin": "A1"}`.
#[derive(serde::Serialize)]
struct IdForm<'a> {
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pin: Option<&'a str>,
}

/// `serialize_with` of a map keyed by references: the store form writes each key by its ids
/// ([`RefText::key`], roadmap 2.2b PR 5d) in the order of the keys written, so that a rename changes
/// no entry; the exchange form by its text.
pub fn keyed_by_id<R: Reference, V: serde::Serialize, S: serde::Serializer>(map: &std::collections::BTreeMap<RefText<R>, V>, s: S) -> Result<S::Ok, S::Error> {
    let mut entries: Vec<_> = map.iter().map(|(key, value)| (key.key(), value)).collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    s.collect_map(entries)
}

/// The key of a row of a table by device tag (`ByDevice`) as the store form writes it: `~17` for a
/// device the project names by id ([`super::structure_refs::stored_ref`]; bound to `id`), else the tag.
pub fn device_key(tag: &str, id: Option<u64>) -> std::borrow::Cow<'_, str> {
    match super::structure_refs::holders_scope(|| super::structure_refs::stored_ref(false, id, tag)) {
        Some((id, None)) => id_key(id, None).into(),
        _ => tag.into(),
    }
}

/// Writes a field of the project whose references are no holders of its devices (`Project::bind_devices` does not
/// walk them: the 3D macros of the layout) as texts: reading would not find the tags of their ids.
pub fn by_text<T: serde::Serialize, S: serde::Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
    super::structure_refs::nested(|| value.serialize(s))
}

impl<'de, R: Reference> serde::Deserialize<'de> for RefText<R> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Form<R>(std::marker::PhantomData<R>);

        impl<'de, R: Reference> serde::de::Visitor<'de> for Form<R> {
            type Value = RefText<R>;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a text or a reference by id")
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<RefText<R>, E> {
                Ok(RefText::read(v.to_string()))
            }

            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<RefText<R>, E> {
                Ok(RefText::read(v))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<RefText<R>, A::Error> {
                let (mut id, mut pin) = (None, None);
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "id" => id = Some(map.next_value::<u64>()?),
                        "pin" => pin = Some(map.next_value::<String>()?),
                        _ => {
                            map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                let id = id.ok_or_else(|| serde::de::Error::missing_field("id"))?;
                let read = RefText::read(id_key(id, pin.as_deref()));
                read.id().map(|_| read).ok_or_else(|| serde::de::Error::custom(format!("no reference by id {id}")))
            }
        }

        d.deserialize_any(Form(std::marker::PhantomData))
    }
}

impl<R: Reference> From<String> for RefText<R> {
    fn from(text: String) -> Self {
        RefText { text, reference: R::default() }
    }
}

impl<R: Reference> From<&str> for RefText<R> {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

impl<R: Reference> std::ops::Deref for RefText<R> {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

/// Ordered as its text, so maps keyed by it keep the order of their texts.
impl<R: Reference + Eq> PartialOrd for RefText<R> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<R: Reference + Eq> Ord for RefText<R> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.text.cmp(&other.text)
    }
}

impl<R: Reference> PartialEq<RefText<R>> for String {
    fn eq(&self, other: &RefText<R>) -> bool {
        *self == other.text
    }
}

impl<R: Reference> PartialEq<RefText<R>> for str {
    fn eq(&self, other: &RefText<R>) -> bool {
        self == other.text
    }
}

/// Equal as its text, so lists of them join like lists of tags.
impl<R: Reference> std::borrow::Borrow<str> for RefText<R> {
    fn borrow(&self) -> &str {
        &self.text
    }
}

impl<R: Reference> std::fmt::Display for RefText<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl<R: Reference> PartialEq<String> for RefText<R> {
    fn eq(&self, other: &String) -> bool {
        self.text == *other
    }
}

impl<R: Reference> PartialEq<str> for RefText<R> {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl<R: Reference> PartialEq<&str> for RefText<R> {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

/// Makes `list` show `texts` in their order: an element whose text stays keeps its id, a new text is
/// unbound until [`crate::Project::bind_devices`] (an edit of a list of tags in a form or a command).
pub fn set_texts(list: &mut Vec<DeviceText>, texts: impl IntoIterator<Item = String>) {
    let mut old = std::mem::take(list);
    *list = texts.into_iter().map(|t| old.iter().position(|o| o.text == t).map_or_else(|| t.into(), |i| old.remove(i))).collect();
}

/// The device tag of a connection point `tag:pin` (the whole text without a pin): a device tag
/// holds no `:` ([`crate::ops::check_tag`]).
pub fn point_tag(point: &str) -> &str {
    point.split_once(':').map_or(point, |(tag, _)| tag)
}

/// The holders that keep the text of a device or a cable as a `String` beside its reference
/// (symbols, wires, connection and cable definitions, enclosures, panel items, harness ends, cable
/// accessories): their texts are written as [`RefText`] writes its text, by the id in the store form
/// (roadmap 2.2b PR 5c). A field sees no other, so the holder ([`ref_pairs`]) puts the ids of its
/// pairs here while it is written, and takes the ids read after it was read.
pub mod pair {
    use super::{CableRef, DeviceRef, DeviceText, IdForm, Reference};
    use serde::{Deserialize, Serialize};
    use std::cell::Cell;

    thread_local! {
        /// The ids of the first and second pair of the holder being written or read (0: a text).
        static IDS: Cell<[u64; 2]> = const { Cell::new([0; 2]) };
    }

    /// The id the store form writes for `text` bound to `r` (0: the text).
    pub fn device(r: DeviceRef, text: &str) -> u64 {
        r.stored(text).filter(|(_, pin)| pin.is_none()).map_or(0, |(id, _)| id)
    }

    /// [`device`] for a cable.
    pub fn cable(r: CableRef, text: &str) -> u64 {
        r.stored(text).map_or(0, |(id, _)| id)
    }

    /// Writes a holder (`work`) whose pairs are written as `ids`.
    pub fn writing<T>(ids: [u64; 2], work: impl FnOnce() -> T) -> T {
        let before = IDS.with(|c| c.replace(ids));
        let written = work();
        IDS.with(|c| c.set(before));
        written
    }

    /// Reads a holder (`work`) and the ids its pairs were read with (0: a text).
    pub fn reading<T, E>(work: impl FnOnce() -> Result<T, E>) -> Result<(T, [u64; 2]), E> {
        let before = IDS.with(|c| c.replace([0; 2]));
        let read = work();
        let ids = IDS.with(|c| c.replace(before));
        read.map(|holder| (holder, ids))
    }

    fn write<S: serde::Serializer>(i: usize, text: &str, s: S) -> Result<S::Ok, S::Error> {
        match IDS.with(Cell::get)[i] {
            0 => s.serialize_str(text),
            id => IdForm { id, pin: None }.serialize(s),
        }
    }

    fn read<'de, D: serde::Deserializer<'de>>(i: usize, d: D) -> Result<String, D::Error> {
        let read = DeviceText::deserialize(d)?;
        if let Some(id) = read.id() {
            IDS.with(|c| {
                let mut ids = c.get();
                ids[i] = id;
                c.set(ids);
            });
        }
        Ok(read.text)
    }

    /// `serialize_with` of the text of the first pair.
    pub fn first<S: serde::Serializer>(text: &str, s: S) -> Result<S::Ok, S::Error> {
        write(0, text, s)
    }

    /// `serialize_with` of the text of the second pair.
    pub fn second<S: serde::Serializer>(text: &str, s: S) -> Result<S::Ok, S::Error> {
        write(1, text, s)
    }

    /// `deserialize_with` of the text of the first pair.
    pub fn read_first<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        read(0, d)
    }

    /// `deserialize_with` of the text of the second pair.
    pub fn read_second<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        read(1, d)
    }
}

/// `Serialize` and `Deserialize` of a holder of [`pair`]s, whose derived ones are its inherent
/// functions (`#[serde(remote = "Self")]`): `|holder| ids` the ids its pairs are written by
/// ([`pair::device`], [`pair::cable`]), `|holder, ids| …` binds the ids read.
macro_rules! ref_pairs {
    ($ty:ty, |$w:ident| $write:expr, |$r:ident, $ids:pat_param| $read:expr) => {
        impl serde::Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let $w = self;
                $crate::model::device_ref::pair::writing($write, || <$ty>::serialize(self, s))
            }
        }

        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                #[allow(unused_mut)]
                let (mut $r, $ids) = $crate::model::device_ref::pair::reading(|| <$ty>::deserialize(d))?;
                $read;
                Ok($r)
            }
        }
    };
}
pub(crate) use ref_pairs;

#[cfg(test)]
mod tests;
