//! Data of `crate::potentials` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use super::options::Item;
use super::Project;
use openecraft_i18n::tr;

/// Colour and cross-section of wires whose net has no defined potential, and the wire
/// colour codes the project adds to those of IEC 60757.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WireDefaults {
    pub color: String,
    pub cross_section: String,
    /// Wire type (conductor construction), e.g. `H07V-K`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// How the wires are terminated where nothing is chosen at their end.
    #[serde(skip_serializing_if = "EndDefault::is_unset")]
    pub ends: EndDefault,
    /// The defaults also reach the connections of a defined potential, for each value the potential does not
    /// set (decision D-06-1): on in new projects, off where the file does not have it, so that a project
    /// from before shows what it did.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub through_potentials: bool,
    /// The layers the connections of a type of potential are drawn as where neither the potential nor a definition
    /// point names one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub type_layers: Vec<TypeLayer>,
    /// The cross-sections to choose from, as they are written at a wire (`1.5 mm²`, `14 AWG`); empty: the usual ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cross_sections: Vec<String>,
    /// Colour codes of the project (`LBU` light blue, `DBU` dark blue), accepted wherever a
    /// wire colour is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ColorCode>,
}

/// The layer of the connections of one type of potential.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TypeLayer {
    pub kind: PotentialKind,
    pub layer: String,
}

/// A wire colour code the project defines: its code (upper case letters), its name and the
/// colour it is drawn in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ColorCode {
    pub code: String,
    pub name: String,
    pub rgb: [u8; 3],
}

/// The termination and the stripping length a level of the defaults (connection class, potential, project) gives to wire ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EndDefault {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<super::panel::Termination>,
    /// Stripping length, mm (0: that of the termination).
    #[serde(skip_serializing_if = "is_zero")]
    pub strip: f32,
}

impl EndDefault {
    pub fn is_unset(&self) -> bool {
        self.kind.is_none() && self.strip == 0.0
    }

    /// With what the level `below` adds: a termination, and a stripping length unless this level names a termination, whose
    /// own length then counts.
    pub fn or(self, below: EndDefault) -> EndDefault {
        match self.kind {
            Some(_) => self,
            None => EndDefault { kind: below.kind, strip: if self.strip > 0.0 { self.strip } else { below.strip } },
        }
    }
}

/// The highest frequency a potential can be given, in Hz.
pub const MAX_FREQUENCY: f32 = 100_000.0;

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PotentialDef {
    /// Potential name as on the potential connection points, e.g. `L1`.
    pub name: String,
    /// The potential this name is a signal of (`1L1` behind the breaker of `L1`): what the signal does not
    /// set itself it takes from there ([`Project::potential`]). Empty: a potential.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signal_of: String,
    pub kind: PotentialKind,
    /// e.g. "400 V AC".
    pub voltage: String,
    /// In Hz; 0: not set.
    #[serde(skip_serializing_if = "is_zero")]
    pub frequency: f32,
    /// The potentials a consumer on this one may also be connected to (`N`, `L2`, `L3` for `L1`). Empty: not stated,
    /// nothing is checked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<String>,
    /// Wire colour (IEC 60757 code, e.g. "BK", or one of [`WireDefaults::colors`]).
    pub color: String,
    /// e.g. "2.5 mm²".
    pub cross_section: String,
    /// Wire type (conductor construction), e.g. `H07V-K`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// How the wires are terminated where nothing is chosen at their end.
    #[serde(skip_serializing_if = "EndDefault::is_unset")]
    pub ends: EndDefault,
    pub description: String,
    /// Layer whose colour, line type and line weight its connections are drawn with
    /// (`openecraft_model::graphics::Look`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
}

/// A connection class (`Control 24 V`, `Safety` …): the colour, cross-section and wire type
/// that the wires referring to it by name take unless set on the wire. Wires of one class
/// stay electrically separate; the class only gives values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConnectionClass {
    pub name: String,
    /// Wire colour (IEC 60757 code, e.g. "BU").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// e.g. "0.75 mm²".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cross_section: String,
    /// Conductor construction / type, e.g. H07V-K.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// How the wires are terminated where nothing is chosen at their end.
    #[serde(skip_serializing_if = "EndDefault::is_unset")]
    pub ends: EndDefault,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PotentialKind {
    /// Phase conductor.
    L,
    N,
    Pe,
    DcPlus,
    DcMinus,
    Signal,
    #[default]
    Other,
}

impl WireDefaults {
    pub fn is_default(&self) -> bool {
        *self == WireDefaults::default()
    }

    /// The layer of the potentials of the type `kind`; empty: none.
    pub fn type_layer(&self, kind: PotentialKind) -> &str {
        self.type_layers.iter().find(|t| t.kind == kind).map_or("", |t| t.layer.as_str())
    }

    /// Gives the potentials of the type `kind` the layer `layer` (empty: none).
    pub fn set_type_layer(&mut self, kind: PotentialKind, layer: &str) {
        self.type_layers.retain(|t| t.kind != kind);
        if !layer.is_empty() {
            self.type_layers.push(TypeLayer { kind, layer: layer.to_string() });
            self.type_layers.sort_by_key(|t| PotentialKind::ALL.iter().position(|k| *k == t.kind));
        }
    }
}

impl PotentialKind {
    pub const ALL: [PotentialKind; 7] = [
        PotentialKind::L,
        PotentialKind::N,
        PotentialKind::Pe,
        PotentialKind::DcPlus,
        PotentialKind::DcMinus,
        PotentialKind::Signal,
        PotentialKind::Other,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PotentialKind::L => tr("Phase (L)"),
            PotentialKind::N => tr("Neutral (N)"),
            PotentialKind::Pe => tr("Protective earth (PE)"),
            PotentialKind::DcPlus => tr("DC +"),
            PotentialKind::DcMinus => tr("DC -"),
            PotentialKind::Signal => tr("Signal"),
            PotentialKind::Other => tr("Other"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// IEC 60204-1 (machinery): power circuits black, DC control blue.
    Iec60204,
    /// IEC 60445 phase colours: L1 brown, L2 black, L3 grey.
    Iec60445,
}

impl Preset {
    pub const ALL: [Preset; 2] = [Preset::Iec60204, Preset::Iec60445];

    pub fn title(self) -> &'static str {
        match self {
            Preset::Iec60204 => tr("IEC 60204-1 (machinery: phases BK, DC control BU)"),
            Preset::Iec60445 => tr("IEC 60445 (phases BN, BK, GY)"),
        }
    }

    pub fn defs(self) -> Vec<PotentialDef> {
        let phases = match self {
            Preset::Iec60204 => ["BK", "BK", "BK"],
            Preset::Iec60445 => ["BN", "BK", "GY"],
        };
        let def = |name: &str, kind, voltage: &str, color: &str, cs: &str| PotentialDef {
            name: name.into(),
            kind,
            voltage: voltage.into(),
            color: color.into(),
            cross_section: cs.into(),
            ..Default::default()
        };
        vec![
            def("L1", PotentialKind::L, "400 V AC", phases[0], "2.5 mm²"),
            def("L2", PotentialKind::L, "400 V AC", phases[1], "2.5 mm²"),
            def("L3", PotentialKind::L, "400 V AC", phases[2], "2.5 mm²"),
            def("N", PotentialKind::N, "230 V AC", "BU", "2.5 mm²"),
            def("PE", PotentialKind::Pe, "", "GNYE", "2.5 mm²"),
            def("+24V", PotentialKind::DcPlus, "24 V DC", "BU", "0.75 mm²"),
            def("0V", PotentialKind::DcMinus, "24 V DC", "BU", "0.75 mm²"),
        ]
    }

    /// Default for wires without a defined potential (DC control circuits).
    pub fn wire_defaults(self) -> WireDefaults {
        WireDefaults { color: "BU".into(), cross_section: "0.75 mm²".into(), ..Default::default() }
    }
}

/// Gives the signals of the potential `old` in `potentials` and the counter potentials that name it its new name.
pub fn rename_references(potentials: &mut [PotentialDef], old: &str, new: &str) {
    if !old.is_empty() {
        potentials.iter_mut().flat_map(|d| std::iter::once(&mut d.signal_of).chain(&mut d.counters)).filter(|n| *n == old).for_each(|n| *n = new.to_string());
    }
}

impl Project {
    /// The definition of the potential or signal `name`; a signal with the values it does not set itself
    /// taken from its potential ([`Project::potential_of`]). What it sets itself: [`Project::potentials`].
    pub fn potential(&self, name: &str) -> Option<Cow<'_, PotentialDef>> {
        let d = self.potentials.iter().find(|p| p.name == name)?;
        let Some(of) = self.potential_of(d) else { return Some(Cow::Borrowed(d)) };
        let mut d = d.clone();
        if d.kind == PotentialKind::Other {
            d.kind = of.kind;
        }
        if d.frequency == 0.0 {
            d.frequency = of.frequency;
        }
        if d.counters.is_empty() {
            d.counters.clone_from(&of.counters);
        }
        d.ends = d.ends.or(of.ends);
        for (own, given) in [(&mut d.voltage, &of.voltage), (&mut d.color, &of.color), (&mut d.cross_section, &of.cross_section), (&mut d.wire_type, &of.wire_type), (&mut d.part, &of.part), (&mut d.layer, &of.layer)] {
            if own.is_empty() {
                own.clone_from(given);
            }
        }
        Some(Cow::Owned(d))
    }

    /// The definition of the potential the definition `d` is a signal of; none for a potential, and
    /// where the name it states is unknown or that of a signal.
    pub fn potential_of(&self, d: &PotentialDef) -> Option<&PotentialDef> {
        self.potentials.iter().find(|p| !d.signal_of.is_empty() && p.name == d.signal_of && p.signal_of.is_empty() && p.name != d.name)
    }

    /// The name of the potential of `name`: that of its potential for a signal, else itself.
    pub fn potential_root<'a>(&'a self, name: &'a str) -> &'a str {
        self.potentials.iter().find(|p| p.name == name).and_then(|d| self.potential_of(d)).map_or(name, |p| p.name.as_str())
    }

    /// Gives the signals of the potential `old` and the counter potentials that name it its new name.
    pub fn rename_signal_potential(&mut self, old: &str, new: &str) {
        rename_references(&mut self.potentials, old, new);
    }

    /// The connection class `name`; none for an empty or unknown name.
    pub fn connection_class(&self, name: &str) -> Option<&ConnectionClass> {
        (!name.is_empty()).then(|| self.connection_classes.iter().find(|c| c.name == name)).flatten()
    }

    /// The locked pages whose wires or connection definition points refer to the class `name`:
    /// renaming or removing it would change them.
    pub fn class_released(&self, name: &str) -> super::released::Refusal {
        let off = |item: &Item| match item {
            Item::Wire(w) => w.class == name,
            Item::ConnDef(c) => c.class == name,
            _ => false,
        };
        let uses = |pg: &&super::Page| pg.wires.iter().any(|w| w.class == name) || pg.conn_defs.iter().any(|c| c.class == name) || pg.switched_off_items().iter().any(|s| off(&s.item));
        super::released::Refusal::of(self, self.pages.iter().filter(uses).map(|pg| pg.id))
    }

    /// Gives the wires and connection definition points of class `from` the class `to`
    /// (none for an empty `to`), refused when that would change a released page
    /// ([`Project::class_released`]). Returns the number of wires changed.
    pub fn move_class_references(&mut self, from: &str, to: &str) -> Result<usize, String> {
        let released = self.class_released(from);
        if !released.is_empty() {
            return Err(released.refuse());
        }
        Ok(self.rename_class_references(from, to))
    }

    /// Gives the wires and connection definition points of class `from` the class `to`
    /// (none for an empty `to`), locked pages and switched-off content too. Returns the number of wires changed.
    pub fn rename_class_references(&mut self, from: &str, to: &str) -> usize {
        let mut n = 0;
        for pg in self.whole_pages_mut_if(|pg| pg.wires.iter().any(|w| w.class == from) || pg.conn_defs.iter().any(|c| c.class == from)) {
            for w in pg.wires.iter_mut().filter(|w| w.class == from) {
                w.class = to.to_string();
                n += 1;
            }
            for c in pg.conn_defs.iter_mut().filter(|c| c.class == from) {
                c.class = to.to_string();
            }
        }
        self.each_switched_off_mut(&mut |item| match item {
            Item::Wire(w) if w.class == from => {
                w.class = to.to_string();
                n += 1;
            }
            Item::ConnDef(c) if c.class == from => c.class = to.to_string(),
            _ => {}
        });
        n
    }

    /// Starts the potential definitions of a new project.
    pub fn apply_preset(&mut self, preset: Preset) {
        for d in preset.defs() {
            match self.potentials.iter_mut().find(|p| p.name == d.name) {
                // It names nothing else: that stays.
                Some(p) => *p = PotentialDef { signal_of: std::mem::take(&mut p.signal_of), frequency: p.frequency, counters: std::mem::take(&mut p.counters), wire_type: std::mem::take(&mut p.wire_type), part: std::mem::take(&mut p.part), layer: std::mem::take(&mut p.layer), ends: p.ends, ..d },
                None => self.potentials.push(d),
            }
        }
        // A preset names a colour and a cross-section only.
        let WireDefaults { color, cross_section, .. } = preset.wire_defaults();
        self.wire_defaults = WireDefaults { color, cross_section, ..std::mem::take(&mut self.wire_defaults) };
    }

    /// A new, empty project with the default potential definitions.
    pub fn new_default() -> Project {
        let mut prj = Project::default();
        prj.apply_preset(Preset::Iec60204);
        prj
    }

    /// A new project of a user: [`Project::new_default`] with an ID of its own.
    pub fn new_with_id() -> Project {
        let mut prj = Project::new_default();
        prj.info.id = crate::uuid::v7();
        prj.wire_defaults.through_potentials = true;
        prj
    }

    /// Gives the project a new ID: a project of its own, whose objects have other GUIDs in
    /// exchange files.
    pub fn renew_id(&mut self) {
        self.info.id = crate::uuid::v7();
    }

    /// The GUID of the object `id` in exchange files ([`crate::objectid::guid`]).
    pub fn guid(&self, id: u64) -> String {
        crate::objectid::guid(&self.info.id, id)
    }
}
