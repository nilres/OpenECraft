//! Structure identifiers (IEC 81346): a device tag such as
//! `==PRD=A1++HALL1+CAB1#S1-U1-K1` names the functional assignment (`==PRD`), the
//! function (`=A1`), the installation site (`++HALL1`), the location (`+CAB1`), an
//! other aspect (`#S1`), the higher-level product (`-U1`) and the device itself (`-K1`).
//! An identifier may have levels separated by `.` (`=A1.P2`), shown as a tree.
//!
//! Tags are stored complete. Pages carry a structure; on a page a tag is shown
//! without the aspects that equal the page's, and aspects missing in an entered tag
//! are taken from the page. Pages also carry a document kind (`&EFS`, IEC 61355) in
//! their full name; the type aspect (`%`, IEC 81346-1:2022) of a device is the type of
//! its part ([`type_designation`]).
//!
//! The structure management of the project ([`Structures`]) holds the defined
//! identifiers with their descriptions, the aspects the pages use (set by a
//! [`Template`]), the work areas that limit the pages and devices shown and the letter
//! codes of the tags (`crate::letter_codes`).

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{P as Pt, R};
use crate::model::{natural_cmp, Page, PageKind, Project, ReportKind};
use std::collections::{BTreeMap, BTreeSet};

impl Aspect {
    pub const ALL: [Aspect; 6] = [Aspect::Assignment, Aspect::Function, Aspect::Installation, Aspect::Location, Aspect::Other, Aspect::Product];

    pub fn prefix(self) -> &'static str {
        match self {
            Aspect::Assignment => "==",
            Aspect::Function => "=",
            Aspect::Installation => "++",
            Aspect::Location => "+",
            Aspect::Other => "#",
            Aspect::Product => "-",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Aspect::Assignment => tr("Functional assignment"),
            Aspect::Function => tr("Function"),
            Aspect::Installation => tr("Installation site"),
            Aspect::Location => tr("Location"),
            Aspect::Other => tr("Other aspect"),
            Aspect::Product => tr("Product"),
        }
    }

    /// Name in files and commands.
    pub fn key(self) -> &'static str {
        match self {
            Aspect::Assignment => "assignment",
            Aspect::Function => "function",
            Aspect::Installation => "installation",
            Aspect::Location => "location",
            Aspect::Other => "other",
            Aspect::Product => "product",
        }
    }

    /// Accepts the key or the prefix sign.
    pub fn from_key(s: &str) -> Option<Aspect> {
        let s = s.trim();
        Aspect::ALL.into_iter().find(|a| a.key() == s.to_lowercase() || a.prefix() == s)
    }

    /// `=A1`, `++HALL1` …
    pub fn format(self, id: &str) -> String {
        format!("{}{id}", self.prefix())
    }
}

impl Dt {
    /// Parses `==PRD=A1++HALL1+CAB1#S1-U1-K1`, `+CAB1-K1`, `-K1` …; the product and
    /// device name start at the first `-`, the last `-` level is the device name.
    pub fn parse(tag: &str) -> Dt {
        let tag = tag.trim();
        let (structure, product) = match tag.find('-') {
            Some(i) => (&tag[..i], &tag[i..]),
            None if tag.starts_with(['=', '+', '#']) => (tag, ""),
            None => ("", tag),
        };
        let mut dt = Dt::default();
        match product.rfind('-') {
            Some(i) if i > 0 => {
                dt.product = product[1..i].to_string();
                dt.name = product[i..].to_string();
            }
            _ => dt.name = product.to_string(),
        }
        let mut aspect = None;
        let mut buf = String::new();
        let mut chars = structure.chars().peekable();
        loop {
            let c = chars.next();
            let next = match c {
                Some('=') if chars.peek() == Some(&'=') => {
                    chars.next();
                    Some(Aspect::Assignment)
                }
                Some('=') => Some(Aspect::Function),
                Some('#') => Some(Aspect::Other),
                Some('+') if chars.peek() == Some(&'+') => {
                    chars.next();
                    Some(Aspect::Installation)
                }
                Some('+') => Some(Aspect::Location),
                Some(c) => {
                    buf.push(c);
                    continue;
                }
                None => None,
            };
            match aspect {
                Some(a) => *dt.get_mut(a) = std::mem::take(&mut buf),
                None => buf.clear(),
            }
            if c.is_none() {
                break;
            }
            aspect = next;
        }
        dt
    }

    /// Parses a structure without device name (`=A1+CAB1-U1-A2`): all `-` levels
    /// belong to the product.
    pub fn parse_structure(s: &str) -> Dt {
        let mut dt = Dt::parse(s);
        if let Some(level) = std::mem::take(&mut dt.name).strip_prefix('-') {
            dt.product = if dt.product.is_empty() { level.to_string() } else { format!("{}-{level}", dt.product) };
        }
        dt
    }

    /// Structure of a page (no device name).
    pub fn of_page(page: &Page) -> Dt {
        Dt {
            assignment: page.assignment.clone(),
            function: page.function.clone(),
            installation: page.installation.clone(),
            location: page.location.clone(),
            other: page.other.clone(),
            product: page.product.clone(),
            name: String::new(),
        }
    }

    /// Sets the structure of a page (cleaned, see [`clean_aspect`]).
    pub fn apply_to(&self, page: &mut Page) {
        for a in Aspect::ALL {
            *page_aspect_mut(page, a) = clean_aspect(self.get(a));
        }
    }

    pub fn get(&self, a: Aspect) -> &str {
        match a {
            Aspect::Assignment => &self.assignment,
            Aspect::Function => &self.function,
            Aspect::Installation => &self.installation,
            Aspect::Location => &self.location,
            Aspect::Other => &self.other,
            Aspect::Product => &self.product,
        }
    }

    pub fn get_mut(&mut self, a: Aspect) -> &mut String {
        match a {
            Aspect::Assignment => &mut self.assignment,
            Aspect::Function => &mut self.function,
            Aspect::Installation => &mut self.installation,
            Aspect::Location => &mut self.location,
            Aspect::Other => &mut self.other,
            Aspect::Product => &mut self.product,
        }
    }

    /// `==PRD=A1++HALL1+CAB1#S1-U1` (empty without structure).
    pub fn structure(&self) -> String {
        Aspect::ALL.into_iter().filter(|a| !self.get(*a).is_empty()).map(|a| a.format(self.get(a))).collect()
    }

    pub fn tag(&self) -> String {
        format!("{}{}", self.structure(), self.name)
    }

    /// The tag with only the aspects `shown` (the device name always).
    pub fn tag_with(&self, shown: impl Fn(Aspect) -> bool) -> String {
        let s: String = Aspect::ALL.into_iter().filter(|a| shown(*a) && !self.get(*a).is_empty()).map(|a| a.format(self.get(a))).collect();
        format!("{s}{}", self.name)
    }

    /// Complete tag of a tag entered in this structure: missing aspects come from it.
    pub fn complete(&self, entered: &str) -> String {
        let mut dt = Dt::parse(entered);
        for a in Aspect::ALL {
            if dt.get(a).is_empty() {
                *dt.get_mut(a) = self.get(a).to_string();
            }
        }
        dt.tag()
    }

    /// Shortest form of a complete tag in this structure: equal aspects are left out.
    pub fn relative(&self, tag: &str) -> String {
        let mut dt = Dt::parse(tag);
        for a in Aspect::ALL {
            if dt.get(a) == self.get(a) {
                dt.get_mut(a).clear();
            }
        }
        dt.tag()
    }
}

/// Removes prefix signs and blanks from an entered aspect (`"=A1 "` → `"A1"`).
pub fn clean_aspect(s: &str) -> String {
    s.trim().trim_start_matches(['=', '+', '-', '#']).replace(' ', "")
}

/// A structure identifier of `aspect` as entered (`CAB1`, `+CAB1`), without its
/// prefix. Blanks and the signs that separate the aspects of a tag are refused
/// instead of dropped; a product may have levels (`U1-A2`).
pub fn check_identifier(aspect: Aspect, s: &str) -> Result<String, String> {
    let id = s.trim().trim_start_matches(['=', '+', '-', '#']);
    let bad = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '=' | '+' | '#' | '&' | '/' | ':') || (c == '-' && aspect != Aspect::Product);
    if id.chars().any(bad) {
        return Err(tr_fmt!("Structure identifier {} must not contain blanks or the signs = + - # & / :", s.trim()));
    }
    Ok(id.to_string())
}

/// The field of a page that holds `aspect`.
pub fn page_aspect_mut(page: &mut Page, aspect: Aspect) -> &mut String {
    match aspect {
        Aspect::Assignment => &mut page.assignment,
        Aspect::Function => &mut page.function,
        Aspect::Installation => &mut page.installation,
        Aspect::Location => &mut page.location,
        Aspect::Other => &mut page.other,
        Aspect::Product => &mut page.product,
    }
}

/// Structure of a page, e.g. `=A1+CAB1`.
pub fn page_structure(page: &Page) -> String {
    Dt::of_page(page).structure()
}

/// The document kind a page of `kind` gets (IEC 61355-1: technical area `E`, then the
/// class of the document), empty where the kind has none.
pub fn default_document_kind(kind: PageKind) -> &'static str {
    match kind {
        PageKind::Cover => "EAA",
        PageKind::Schematic => "EFS",
        PageKind::Overview => "EFA",
        PageKind::Mounting(_) => "ELU",
        PageKind::InstallationPlan(_) => "ELH",
        PageKind::Report(r) => match r.builtin() {
            Some(ReportKind::TableOfContents | ReportKind::RevisionOverview) => "EAB",
            Some(ReportKind::BillOfMaterials) => "EPB",
            Some(ReportKind::DeviceList) => "EPD",
            Some(
                ReportKind::TerminalDiagram
                | ReportKind::TerminalConnections
                | ReportKind::ConnectionList
                | ReportKind::PlugDiagram
                | ReportKind::PinConnections
                | ReportKind::DeviceConnections,
            ) => "EMA",
            Some(ReportKind::CableOverview | ReportKind::CableDiagram | ReportKind::CableConnections) => "EMB",
            Some(ReportKind::PlcAssignment) => "EFP",
            _ => "",
        },
        PageKind::Drilling(_) | PageKind::Graphic | PageKind::Document => "",
    }
}

/// Document kind of a page as entered (`EFS`, `&EFS`), without its `&`; only letters
/// and digits.
pub fn check_document_kind(s: &str) -> Result<String, String> {
    let id = s.trim().trim_start_matches('&');
    if !id.chars().all(|c| c.is_alphanumeric() || c == '.') {
        return Err(tr_fmt!("Document kind {} may only contain letters and digits", s.trim()));
    }
    Ok(id.to_uppercase())
}

/// Gives the pages without a document kind the one of their kind (`on`), or removes
/// the document kinds of all pages; new pages get theirs while it is on. Returns the
/// number of pages changed.
pub fn set_document_kinds(prj: &mut Project, on: bool) -> usize {
    prj.structures.document_kinds = on;
    let mut n = 0;
    for pg in &mut prj.pages {
        let new = if on && pg.document_kind.is_empty() { default_document_kind(pg.kind).to_string() } else if on { pg.document_kind.clone() } else { String::new() };
        if new != pg.document_kind {
            pg.document_kind = new;
            n += 1;
        }
    }
    n
}

/// The type aspect of a device (IEC 81346-1:2022, prefix `%`): the type number of its
/// first part, else its part number; None without a part.
pub fn type_designation(prj: &Project, tag: &str) -> Option<String> {
    let number = &prj.devices.get(tag)?.parts.first()?.number;
    let part = prj.parts.iter().find(|p| p.number == *number);
    let ty = part.map(|p| p.type_number.trim()).filter(|t| !t.is_empty()).unwrap_or(number.as_str());
    (!ty.trim().is_empty()).then(|| format!("%{}", ty.trim()))
}

/// The devices `tags` grouped by their type designation ([`type_designation`]), the
/// types in natural order; devices without a part come last under an empty type.
pub fn type_groups<'a>(prj: &Project, tags: impl IntoIterator<Item = &'a String>) -> Vec<(String, Vec<&'a String>)> {
    let mut groups: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for tag in tags {
        groups.entry(type_designation(prj, tag).unwrap_or_default()).or_default().push(tag);
    }
    let mut v: Vec<(String, Vec<&String>)> = groups.into_iter().collect();
    v.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| natural_cmp(&a.0, &b.0)));
    v
}

/// The levels of an identifier, each with the ones above it: `A1.P2.M` →
/// `A1`, `A1.P2`, `A1.P2.M`; a product also splits at `-` (`U1-A2`).
pub fn levels(aspect: Aspect, id: &str) -> Vec<String> {
    let mut v = Vec::new();
    for (i, c) in id.char_indices() {
        if i > 0 && (c == '.' || (c == '-' && aspect == Aspect::Product)) {
            v.push(id[..i].to_string());
        }
    }
    if !id.is_empty() {
        v.push(id.to_string());
    }
    v
}

/// One step of a structure in a tree: the structure up to this level (`=A1.P2`), the
/// aspect and identifier of the level and its text (`=A1`, `.P2`).
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub structure: String,
    pub aspect: Aspect,
    pub id: String,
    pub label: String,
}

/// The steps of a structure (`=A1.P2+CAB1` → `=A1`, `=A1.P2`, `=A1.P2+CAB1`), aspect
/// by aspect and level by level.
pub fn steps(structure: &str) -> Vec<Step> {
    let dt = Dt::parse_structure(structure);
    let mut above = String::new();
    let mut v = Vec::new();
    for a in Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()) {
        let mut prev = String::new();
        for id in levels(a, dt.get(a)) {
            let label = if prev.is_empty() { a.format(&id) } else { id[prev.len()..].to_string() };
            v.push(Step { structure: format!("{above}{}", a.format(&id)), aspect: a, id: id.clone(), label });
            prev = id;
        }
        above.push_str(&a.format(dt.get(a)));
    }
    v
}

/// Description of an identifier in the structure management; one without its own
/// takes the one of the next level above that has one (`A1.P2` from `A1`).
pub fn description(prj: &Project, aspect: Aspect, id: &str) -> String {
    levels(aspect, id).iter().rev().filter_map(|l| prj.structures.entry(aspect, l)).map(|e| e.description.clone()).find(|d| !d.is_empty()).unwrap_or_default()
}

/// The rows of the structure management as a tree: every identifier after the levels
/// above it, missing levels as rows of their own (`None`), with the depth of each.
pub fn tree_rows(rows: &[Usage]) -> Vec<(usize, Aspect, String, Option<usize>)> {
    let mut out: Vec<(usize, Aspect, String, Option<usize>)> = Vec::new();
    let mut seen: BTreeSet<(Aspect, String)> = BTreeSet::new();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[a].aspect.cmp(&rows[b].aspect).then_with(|| tree_cmp(&rows[a].id, &rows[b].id)));
    for i in order {
        let r = &rows[i];
        let all = levels(r.aspect, &r.id);
        for (depth, l) in all.iter().enumerate() {
            if seen.insert((r.aspect, l.clone())) {
                let own = (*l == r.id).then_some(i).or_else(|| rows.iter().position(|o| o.aspect == r.aspect && o.id == *l));
                out.push((depth, r.aspect, l.clone(), own));
            }
        }
    }
    out
}

/// Order of identifiers in a tree: level by level, naturally (`A1`, `A1.2`, `A1.10`, `A2`).
fn tree_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split(['.', '-']).collect(), b.split(['.', '-']).collect());
    for (x, y) in pa.iter().zip(&pb) {
        match natural_cmp(x, y) {
            std::cmp::Ordering::Equal => {}
            o => return o,
        }
    }
    pa.len().cmp(&pb.len())
}

/// Splits the device name of a tag (`-K12`, `-1CR2`) into the identifying letters
/// (`K`, `CR`); None if it has none.
pub fn letters_of(name: &str) -> Option<String> {
    let s = name.trim_start_matches('-').trim_start_matches(|c: char| c.is_ascii_digit());
    let l: String = s.chars().take_while(|c| c.is_alphabetic()).collect();
    (!l.is_empty()).then_some(l)
}

/// Page name with structure and document kind, e.g. `=A1+CAB1&EFS/3` (just `3`
/// without either).
pub fn page_full_name(page: &Page) -> String {
    let mut s = page_structure(page);
    if !page.document_kind.is_empty() {
        s = format!("{s}&{}", page.document_kind);
    }
    if s.is_empty() {
        page.name.clone()
    } else {
        format!("{s}/{}", page.name)
    }
}

/// The page a name or full name (`=A1+CAB1/3`) names: `Ok(None)` if no page has it.
/// Pages of different structures may share a name (`=A1/1`, `=A2/1`): a name several
/// pages have is refused with their full names instead of taking the first of them,
/// unless it is the full name of one (a page without structure). A full name several
/// pages have (merged or imported projects) is refused too.
pub fn find_page(prj: &Project, name: &str) -> Result<Option<usize>, String> {
    let name = name.trim();
    let named: Vec<usize> = prj.pages.iter().enumerate().filter(|(_, pg)| pg.name == name).map(|(i, _)| i).collect();
    if let [i] = named[..] {
        return Ok(Some(i));
    }
    let mut full = prj.pages.iter().enumerate().filter(|(_, pg)| page_full_name(pg) == name).map(|(i, _)| i);
    if let Some(i) = full.next() {
        if full.next().is_some() {
            return Err(tr_fmt!("Several pages are named {}, rename one of them", name));
        }
        return Ok(Some(i));
    }
    if named.is_empty() {
        return Ok(None);
    }
    let full: Vec<String> = named.iter().map(|&i| page_full_name(&prj.pages[i])).collect();
    Err(tr_fmt!("Several pages are named {}, give the full name: {}", name, full.join(", ")))
}

/// Complete tag of a tag entered on a page: missing aspects come from the page.
pub fn complete(page: &Page, entered: &str) -> String {
    Dt::of_page(page).complete(entered)
}

/// Shortest form of a complete tag on a page: aspects equal to the page's are left out.
pub fn relative(page: &Page, tag: &str) -> String {
    Dt::of_page(page).relative(tag)
}

impl StructureBox {
    pub fn rect(&self) -> R {
        R::from_points(self.a, self.b)
    }

    /// Membership rule: a symbol belongs to the box when its insertion point lies in
    /// the rectangle (edges included).
    pub fn contains(&self, q: Pt) -> bool {
        self.rect().contains(q)
    }

    /// The identifiers the box sets, e.g. `+FIELD` (empty if it sets none).
    pub fn identifiers(&self) -> String {
        self.structure.structure()
    }

    fn area(&self) -> f32 {
        let r = self.rect();
        r.width() * r.height()
    }
}

/// The structure boxes of a page that contain `q`, outermost (largest) first.
pub fn boxes_at(page: &Page, q: Pt) -> Vec<&StructureBox> {
    let mut v: Vec<&StructureBox> = page.structure_boxes.iter().filter(|b| b.contains(q)).collect();
    v.sort_by(|a, b| b.area().total_cmp(&a.area()));
    v
}

/// Structure in effect at `q`: the page's, with the aspects set by the structure
/// boxes containing `q`; of nested boxes the innermost wins.
pub fn scope(page: &Page, q: Pt) -> Dt {
    let mut dt = Dt::of_page(page);
    for b in boxes_at(page, q) {
        for a in Aspect::ALL {
            if !b.structure.get(a).is_empty() {
                *dt.get_mut(a) = b.structure.get(a).to_string();
            }
        }
    }
    dt
}

/// Structure inside a box (not counting the boxes nested in it): the page's with the
/// aspects of the boxes enclosing it and its own.
pub fn box_scope(page: &Page, b: &StructureBox) -> Dt {
    let mut around = page.clone();
    around.structure_boxes.retain(|o| o.id == b.id || (o.rect().contains_rect(&b.rect()) && o.area() > b.area()));
    scope(&around, b.rect().center())
}

/// Structure around a box: [`box_scope`] without the box's own aspects.
pub fn around_box(page: &Page, b: &StructureBox) -> Dt {
    let mut around = page.clone();
    around.structure_boxes.retain(|o| o.id != b.id && o.rect().contains_rect(&b.rect()) && o.area() > b.area());
    scope(&around, b.rect().center())
}

/// The innermost structure box at `q` that sets `aspect`.
pub fn box_for(page: &Page, q: Pt, aspect: Aspect) -> Option<&StructureBox> {
    boxes_at(page, q).into_iter().rev().find(|b| !b.structure.get(aspect).is_empty())
}

/// Complete tag of a tag entered at `q` on a page (see [`scope`]).
pub fn complete_at(page: &Page, q: Pt, entered: &str) -> String {
    scope(page, q).complete(entered)
}

/// Shortest form of a complete tag at `q` on a page: aspects equal to the structure
/// in effect there are left out.
pub fn relative_at(page: &Page, q: Pt, tag: &str) -> String {
    scope(page, q).relative(tag)
}

/// Where an aspect of a device tag comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Inherited from the page structure.
    Page,
    /// Inherited from a structure box (its id).
    Box(u64),
    /// Set on the device itself, differing from the structure around it.
    Device,
}

/// The aspects of a tag placed at `q` with their values and where they come from:
/// an aspect equal to the structure in effect there is inherited, any other is the
/// device's own.
pub fn sources(page: &Page, q: Pt, tag: &str) -> Vec<(Aspect, String, Source)> {
    let (dt, here) = (Dt::parse(tag), scope(page, q));
    Aspect::ALL
        .into_iter()
        .filter(|a| !dt.get(*a).is_empty())
        .map(|a| {
            let source = if dt.get(a) != here.get(a) {
                Source::Device
            } else {
                box_for(page, q, a).map_or(Source::Page, |b| Source::Box(b.id))
            };
            (a, dt.get(a).to_string(), source)
        })
        .collect()
}

/// Pairs of structure boxes of a page that overlap without one lying inside the
/// other: their common area has no clear structure.
pub fn overlapping(page: &Page) -> Vec<(u64, u64)> {
    let boxes = &page.structure_boxes;
    let mut v = Vec::new();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            let (ra, rb) = (a.rect(), b.rect());
            let apart = ra.max.x <= rb.min.x || rb.max.x <= ra.min.x || ra.max.y <= rb.min.y || rb.max.y <= ra.min.y;
            if !apart && !ra.contains_rect(&rb) && !rb.contains_rect(&ra) {
                v.push((a.id, b.id));
            }
        }
    }
    v
}

impl Structures {
    pub fn is_default(&self) -> bool {
        *self == Structures::default()
    }

    /// Aspects shown for pages, in tag order.
    pub fn page_aspects(&self) -> Vec<Aspect> {
        if self.aspects.is_empty() {
            vec![Aspect::Function, Aspect::Location]
        } else {
            Aspect::ALL.into_iter().filter(|a| self.aspects.contains(a)).collect()
        }
    }

    pub fn entry(&self, aspect: Aspect, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.aspect == aspect && e.id == id)
    }

    /// Defines an identifier or changes its description.
    pub fn define(&mut self, aspect: Aspect, id: &str, description: &str) {
        let id = clean_aspect(id);
        match self.entries.iter_mut().find(|e| e.aspect == aspect && e.id == id) {
            Some(e) => e.description = description.to_string(),
            None => self.entries.push(Entry { aspect, id, description: description.to_string() }),
        }
        self.sort();
    }

    pub fn remove(&mut self, aspect: Aspect, id: &str) -> bool {
        let n = self.entries.len();
        self.entries.retain(|e| !(e.aspect == aspect && e.id == id));
        self.entries.len() != n
    }

    fn sort(&mut self) {
        self.entries.sort_by(|a, b| a.aspect.cmp(&b.aspect).then_with(|| natural_cmp(&a.id, &b.id)));
    }

    pub fn work_area(&self, name: &str) -> Option<&WorkArea> {
        self.work_areas.iter().find(|w| w.name == name)
    }

    /// Adds or replaces a work area.
    pub fn set_work_area(&mut self, area: WorkArea) {
        match self.work_areas.iter_mut().find(|w| w.name == area.name) {
            Some(w) => *w = area,
            None => self.work_areas.push(area),
        }
    }

    /// File of a user template: aspects, identifiers and work areas.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Structures, String> {
        serde_json::from_str(text).map_err(|e| tr_fmt!("Not a structure template: {}", e))
    }

    /// Takes the aspects of a template file (if it has any), adds its identifiers
    /// (descriptions of defined ones stay) and work areas. Returns the number of
    /// identifiers added.
    pub fn merge(&mut self, other: &Structures) -> usize {
        if !other.aspects.is_empty() {
            self.aspects = other.aspects.clone();
        }
        let mut n = 0;
        for e in &other.entries {
            if self.entry(e.aspect, &e.id).is_none() {
                self.define(e.aspect, &e.id, &e.description);
                n += 1;
            }
        }
        for w in &other.work_areas {
            if self.work_area(&w.name).is_none() {
                self.work_areas.push(w.clone());
            }
        }
        n
    }
}

impl WorkArea {
    pub fn contains(&self, dt: &Dt) -> bool {
        Aspect::ALL.into_iter().all(|a| matches(self.filter.get(a), dt.get(a)))
    }

    /// Schematic pages in the work area; other pages (cover, reports, mounting
    /// layouts) are always shown.
    pub fn shows_page(&self, page: &Page) -> bool {
        page.kind != PageKind::Schematic || self.contains(&Dt::of_page(page))
    }

    pub fn shows_device(&self, tag: &str) -> bool {
        self.contains(&Dt::parse(tag))
    }
}

/// Identifier pattern (see [`WorkArea::filter`]).
pub fn matches(pattern: &str, id: &str) -> bool {
    let pattern = clean_aspect(pattern);
    if pattern.is_empty() {
        return true;
    }
    if !pattern.contains('*') {
        return id == pattern || id.strip_prefix(pattern.as_str()).is_some_and(|rest| rest.starts_with(['.', '-']));
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = id.strip_prefix(first) else { return false };
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// Built-in structure template: the aspects the pages use and identifiers to start with.
pub struct Template {
    pub name: &'static str,
    pub aspects: &'static [Aspect],
    /// Aspect, identifier, description (translated when applied).
    pub entries: &'static [(Aspect, &'static str, &'static str)],
}

use Aspect::{Assignment as FA, Function as F, Installation as I, Location as L, Other as O, Product as P};
pub use crate::model::structure::{Aspect, BoxCorner, BoxLine, Dt, Entry, StructureBox, Structures, WorkArea};

pub static TEMPLATES: &[Template] = &[
    Template { name: tr_const!("Function and location"), aspects: &[F, L], entries: &[] },
    Template { name: tr_const!("Installation site and location"), aspects: &[I, L], entries: &[] },
    Template { name: tr_const!("Function, installation site and location"), aspects: &[F, I, L], entries: &[] },
    Template { name: tr_const!("All aspects (with product)"), aspects: &[FA, F, I, L, O, P], entries: &[] },
    Template {
        name: tr_const!("Machine (example identifiers)"),
        aspects: &[F, L],
        entries: &[
            (F, "POWER", tr_const!("Power supply")),
            (F, "CTRL", tr_const!("Control")),
            (F, "DRIVE", tr_const!("Drives")),
            (F, "SAFETY", tr_const!("Safety")),
            (L, "CAB1", tr_const!("Control cabinet")),
            (L, "DESK", tr_const!("Operator desk")),
            (L, "FIELD", tr_const!("Field devices")),
        ],
    },
    Template {
        name: tr_const!("Process plant (example identifiers)"),
        aspects: &[F, I, L],
        entries: &[
            (F, "SUPPLY", tr_const!("Supply")),
            (F, "PUMP", tr_const!("Pumps")),
            (F, "TANK", tr_const!("Tanks")),
            (I, "HALL1", tr_const!("Hall 1")),
            (I, "OUTDOOR", tr_const!("Outdoor area")),
            (L, "CAB1", tr_const!("Control cabinet")),
            (L, "FIELD", tr_const!("Field devices")),
        ],
    },
    Template {
        name: tr_const!("Manufacturing line (stations as levels)"),
        aspects: &[F, I, L],
        entries: &[
            (F, "L1", tr_const!("Production line 1")),
            (F, "L1.ST10", tr_const!("Station 10: feeding")),
            (F, "L1.ST20", tr_const!("Station 20: assembly")),
            (F, "L1.ST30", tr_const!("Station 30: testing")),
            (F, "L1.CV", tr_const!("Conveyors")),
            (F, "L1.SAF", tr_const!("Safety")),
            (I, "HALL1", tr_const!("Hall 1")),
            (L, "CAB1", tr_const!("Control cabinet")),
            (L, "OP1", tr_const!("Operator panel")),
            (L, "FIELD", tr_const!("Field devices")),
        ],
    },
    Template {
        name: tr_const!("Power supply system (feeders as levels)"),
        aspects: &[F, I, L],
        entries: &[
            (F, "MV", tr_const!("Medium voltage")),
            (F, "MV.TR1", tr_const!("Transformer 1")),
            (F, "LV", tr_const!("Low voltage main distribution")),
            (F, "LV.F01", tr_const!("Feeder 1")),
            (F, "LV.F02", tr_const!("Feeder 2")),
            (F, "PV", tr_const!("Photovoltaics")),
            (F, "ESS", tr_const!("Battery storage")),
            (F, "MON", tr_const!("Monitoring and protection")),
            (I, "SUB1", tr_const!("Substation 1")),
            (L, "MVS", tr_const!("Medium voltage switchgear")),
            (L, "MSB", tr_const!("Main switchboard")),
            (L, "MSB.P1", tr_const!("Panel 1")),
            (L, "MSB.P2", tr_const!("Panel 2")),
        ],
    },
    Template {
        name: tr_const!("Building (levels and rooms as locations)"),
        aspects: &[F, I, L],
        entries: &[
            (F, "SUP", tr_const!("Supply and metering")),
            (F, "LIGHT", tr_const!("Lighting")),
            (F, "POWER", tr_const!("Socket outlets and power")),
            (F, "HVAC", tr_const!("Heating, ventilation and air conditioning")),
            (F, "COM", tr_const!("Communication and data")),
            (F, "SEC", tr_const!("Safety and security")),
            (I, "B1", tr_const!("Building 1")),
            (L, "L00", tr_const!("Ground floor")),
            (L, "L00.R001", tr_const!("Room 001")),
            (L, "L00.R002", tr_const!("Room 002")),
            (L, "L01", tr_const!("First floor")),
            (L, "L01.R101", tr_const!("Room 101")),
            (L, "DB1", tr_const!("Main distribution board")),
        ],
    },
];

pub fn template(name: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.name == name || tr(t.name) == name)
}

/// Sets the aspects of a template and adds its identifiers. Returns the number of
/// identifiers added.
pub fn apply_template(s: &mut Structures, t: &Template) -> usize {
    let other = Structures {
        aspects: t.aspects.to_vec(),
        entries: t.entries.iter().map(|(aspect, id, d)| Entry { aspect: *aspect, id: id.to_string(), description: tr(d).to_string() }).collect(),
        ..Default::default()
    };
    s.merge(&other)
}

/// Every device tag of the project (symbols, cables, harnesses, panel layout, device data).
pub fn device_tags(prj: &Project) -> BTreeSet<String> {
    let mut tags: BTreeSet<String> = prj.all_tags().into_iter().collect();
    tags.extend(prj.cables.iter().map(|c| c.tag.clone()));
    tags.extend(prj.harnesses.iter().map(|h| h.tag.clone()));
    tags.extend(prj.layout.enclosures.iter().flat_map(|e| e.items.iter()).map(|i| i.tag.clone()));
    tags.extend(prj.devices.keys().cloned());
    tags.remove("");
    tags
}

/// An identifier of the structure management: defined, used or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub aspect: Aspect,
    pub id: String,
    pub description: String,
    pub defined: bool,
    /// Pages and structure boxes with this identifier.
    pub pages: usize,
    /// Devices with this identifier.
    pub devices: usize,
}

/// Defined and used identifiers, sorted by aspect and identifier.
pub fn overview(prj: &Project) -> Vec<Usage> {
    let mut rows: Vec<Usage> = prj
        .structures
        .entries
        .iter()
        .map(|e| Usage { aspect: e.aspect, id: e.id.clone(), description: e.description.clone(), defined: true, pages: 0, devices: 0 })
        .collect();
    let mut row = |a: Aspect, id: &str| -> usize {
        match rows.iter().position(|r| r.aspect == a && r.id == id) {
            Some(i) => i,
            None => {
                rows.push(Usage { aspect: a, id: id.to_string(), description: String::new(), defined: false, pages: 0, devices: 0 });
                rows.len() - 1
            }
        }
    };
    let mut counts = Vec::new();
    for pg in &prj.pages {
        for dt in std::iter::once(Dt::of_page(pg)).chain(pg.structure_boxes.iter().map(|b| b.structure.clone())) {
            for a in Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()) {
                counts.push((row(a, dt.get(a)), true));
            }
        }
    }
    for tag in device_tags(prj) {
        let dt = Dt::parse(&tag);
        for a in Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()) {
            counts.push((row(a, dt.get(a)), false));
        }
    }
    for (i, page) in counts {
        if page {
            rows[i].pages += 1;
        } else {
            rows[i].devices += 1;
        }
    }
    rows.sort_by(|a, b| a.aspect.cmp(&b.aspect).then_with(|| natural_cmp(&a.id, &b.id)));
    rows
}

/// Defines every identifier in use that is not defined yet. Returns their number.
pub fn define_used(prj: &mut Project) -> usize {
    let new: Vec<Usage> = overview(prj).into_iter().filter(|u| !u.defined).collect();
    for u in &new {
        prj.structures.define(u.aspect, &u.id, "");
    }
    new.len()
}

/// Removes the definitions of identifiers no page or device uses. Returns their number.
pub fn remove_unused(prj: &mut Project) -> usize {
    let unused: Vec<Usage> = overview(prj).into_iter().filter(|u| u.defined && u.pages == 0 && u.devices == 0).collect();
    for u in &unused {
        prj.structures.remove(u.aspect, &u.id);
    }
    unused.len()
}

/// Renames an identifier and the levels below it (`A1` → `B1` also makes `A1.P2`
/// `B1.P2`) in the whole project: pages, structure boxes, device tags (with all their
/// data, see [`crate::ops::rename_device`]), cables, harnesses, definitions and work
/// areas. Returns the number of renamed pages and devices; fails without changes
/// when a renamed device tag exists already.
pub fn rename(prj: &mut Project, aspect: Aspect, old: &str, new: &str) -> Result<usize, String> {
    let (old, new) = (clean_aspect(old), clean_aspect(new));
    if old.is_empty() || new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    if old == new {
        return Ok(0);
    }
    let existing = device_tags(prj);
    let mut renames = Vec::new();
    for tag in &existing {
        let mut dt = Dt::parse(tag);
        if let Some(id) = renamed(aspect, dt.get(aspect), &old, &new) {
            *dt.get_mut(aspect) = id;
            let to = dt.tag();
            if existing.contains(&to) {
                return Err(tr_fmt!("{} exists already", to));
            }
            renames.push((tag.clone(), to));
        }
    }
    let mut n = renames.len();
    for pg in &mut prj.pages {
        let mut dt = Dt::of_page(pg);
        if let Some(id) = renamed(aspect, dt.get(aspect), &old, &new) {
            *dt.get_mut(aspect) = id;
            dt.apply_to(pg);
            n += 1;
        }
        for b in &mut pg.structure_boxes {
            if let Some(id) = renamed(aspect, b.structure.get(aspect), &old, &new) {
                *b.structure.get_mut(aspect) = id;
            }
        }
    }
    for (from, to) in &renames {
        crate::ops::rename_device(prj, from, to);
        if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == *from) {
            c.tag = to.clone();
            crate::ops::rename_cable(prj, from, to);
        }
        for h in prj.harnesses.iter_mut().filter(|h| h.tag == *from) {
            h.tag = to.clone();
        }
    }
    let s = &mut prj.structures;
    let moved: Vec<(String, String)> = s.entries.iter().filter(|e| e.aspect == aspect).filter_map(|e| renamed(aspect, &e.id, &old, &new).map(|to| (e.id.clone(), to))).collect();
    for (from, to) in moved {
        if let Some(e) = s.entries.iter().position(|e| e.aspect == aspect && e.id == from) {
            let e = s.entries.remove(e);
            if s.entry(aspect, &to).is_none() {
                s.define(aspect, &to, &e.description);
            }
        }
    }
    for w in &mut s.work_areas {
        if let Some(id) = renamed(aspect, w.filter.get(aspect), &old, &new) {
            *w.filter.get_mut(aspect) = id;
        }
    }
    Ok(n)
}

/// `id` with its level `old` and the levels below renamed to `new` (`A1.P2` with `A1`
/// → `B1` is `B1.P2`); None if `id` is not `old` or below it.
fn renamed(aspect: Aspect, id: &str, old: &str, new: &str) -> Option<String> {
    if id == old {
        return Some(new.to_string());
    }
    let rest = id.strip_prefix(old)?;
    (rest.starts_with('.') || (aspect == Aspect::Product && rest.starts_with('-'))).then(|| format!("{new}{rest}"))
}

/// Identifiers in use that the structure management does not define (only checked
/// once it defines any).
pub fn problems(prj: &Project) -> Vec<String> {
    if prj.structures.entries.is_empty() {
        return Vec::new();
    }
    overview(prj)
        .into_iter()
        .filter(|u| !u.defined)
        .map(|u| tr_fmt!("Structure identifier {} is not defined in the structure management", u.aspect.format(&u.id)))
        .collect()
}

#[cfg(test)]
mod tests;
