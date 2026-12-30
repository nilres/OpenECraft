//! Tables of PLC tags.

use openecraft_i18n::tr;
use crate::{text, translated};
use openecraft_base::{xlsx, xml::Element};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tag {
    pub name: String,
    pub address: String,
    pub data_type: String,
    pub comment: String,
    pub table: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Constant {
    pub name: String,
    pub data_type: String,
    pub value: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Tables {
    pub tags: Vec<Tag>,
    pub constants: Vec<Constant>,
    /// Sheets of a workbook with neither.
    pub left: Vec<String>,
}

/// The workbook TIA Portal exports: the sheets whose first row names the columns.
pub fn from_xlsx(bytes: &[u8]) -> Result<Tables, String> {
    let mut sheets = xlsx::read(bytes)?;
    let main = |name: &str| name.split_whitespace().collect::<String>().eq_ignore_ascii_case("plctags");
    sheets.sort_by_key(|s| !main(&s.0));
    let mut out = Tables::default();
    let mut found = false;
    for (name, rows) in sheets {
        let Some((head, rows)) = rows.split_first() else { continue };
        let column = |title: &str| head.iter().position(|c| c.trim().eq_ignore_ascii_case(title));
        let of = |row: &Vec<String>, title: &str| column(title).and_then(|i| row.get(i)).map(|v| v.trim().to_owned()).unwrap_or_default();
        let named = || rows.iter().filter(|r| !of(r, "Name").is_empty());
        if column("Name").is_some() && column("Logical Address").is_some() {
            found = true;
            out.tags.extend(named().map(|r| Tag { name: of(r, "Name"), address: of(r, "Logical Address"), data_type: of(r, "Data Type"), comment: of(r, "Comment"), table: of(r, "Path") }));
        } else if column("Name").is_some() && column("Value").is_some() {
            out.constants.extend(named().map(|r| Constant { name: of(r, "Name"), data_type: of(r, "Data Type"), value: of(r, "Value") }));
        } else if head.iter().chain(rows.iter().flatten()).any(|c| !c.trim().is_empty()) {
            out.left.push(name);
        }
    }
    if found { Ok(out) } else { Err(tr("no table of PLC tags: no sheet has the columns Name and Logical Address").into()) }
}

/// The tables of a SimaticML file; `None` where it has none.
pub fn from_xml(root: &Element) -> Option<Tables> {
    let tables = root.descendants("SW.Tags.PlcTagTable");
    let mut out = Tables::default();
    for table in &tables {
        let name = text(table.child("AttributeList"), "Name");
        for tag in table.descendants("SW.Tags.PlcTag") {
            let of = |k| text(tag.child("AttributeList"), k).to_owned();
            out.tags.push(Tag { name: of("Name"), address: of("LogicalAddress"), data_type: of("DataTypeName"), comment: translated(tag, "Comment").into(), table: name.into() });
        }
        for constant in table.descendants("SW.Tags.PlcUserConstant") {
            let of = |k| text(constant.child("AttributeList"), k).to_owned();
            out.constants.push(Constant { name: of("Name"), data_type: of("DataTypeName"), value: of("Value") });
        }
    }
    (!tables.is_empty()).then_some(out)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    /// `%I0.0`, `%QW4`, `%MD10`.
    pub text: String,
    /// The input or output itself, past the process image (`%IW256:P`, `PEW256`).
    pub direct: bool,
}

impl Address {
    /// An absolute address, also with the German letters E and A. A bit has no size and a size no bit: `E0` is the name
    /// of a channel.
    pub fn read(written: &str) -> Option<Address> {
        let s: String = written.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        let s = s.strip_prefix('%').unwrap_or(&s);
        let (s, suffix) = s.strip_suffix(":P").map_or((s, false), |s| (s, true));
        let (s, prefix) = s.strip_prefix('P').map_or((s, false), |s| (s, true));
        let mut chars = s.chars();
        let area = match chars.next()? {
            'I' | 'E' => 'I',
            'Q' | 'A' => 'Q',
            'M' if !prefix => 'M',
            _ => return None,
        };
        let rest = chars.as_str();
        let (size, rest) = match rest.chars().next()? {
            c @ ('X' | 'B' | 'W' | 'D') => (Some(c), &rest[1..]),
            _ => (None, rest),
        };
        let number = |s: &str| if s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<u32>().ok() } else { None };
        let text = match (size, rest.split_once('.')) {
            (None | Some('X'), Some((byte, bit))) if bit.len() == 1 => format!("%{area}{}.{}", number(byte)?, number(bit).filter(|b| *b < 8)?),
            (Some(size), None) if size != 'X' => format!("%{area}{size}{}", number(rest)?),
            _ => return None,
        };
        Some(Address { text, direct: suffix || prefix })
    }

    /// The PLC has inputs and outputs only with its cards; markers come with the program.
    pub fn is_marker(&self) -> bool {
        self.text.starts_with("%M")
    }
}
