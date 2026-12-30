//! The container of an `.epr` file: a tree of tagged chunks (`docs/epr-format.md`).

use openecraft_i18n::tr;

/// Versions 6.1 and 6.4.
const SIGNATURES: [&[u8]; 2] = [b"EP11", b"EP16"];
const MARK: u8 = 0x99;
/// Deeper trees than the program writes are refused.
const MAX_DEPTH: usize = 12;

/// A chunk with its payload and the chunks inside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Chunk {
    pub tag: [u8; 3],
    pub data: Vec<u8>,
    pub children: Vec<Chunk>,
}

impl Chunk {
    pub fn is(&self, tag: &str) -> bool {
        self.tag == tag.as_bytes()
    }

    pub fn child(&self, tag: &str) -> Option<&Chunk> {
        self.children.iter().find(|c| c.is(tag))
    }

    pub fn all<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Chunk> + 'a {
        self.children.iter().filter(move |c| c.is(tag))
    }

    fn bytes<const N: usize>(&self, at: usize) -> [u8; N] {
        let mut out = [0; N];
        if let Some(b) = self.data.get(at..at + N) {
            out.copy_from_slice(b);
        }
        out
    }

    /// The fields of a record; what lies behind its end reads as zero.
    pub fn u8(&self, at: usize) -> u8 {
        self.data.get(at).copied().unwrap_or(0)
    }

    pub fn flag(&self, at: usize) -> bool {
        self.u8(at) != 0
    }

    pub fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes(self.bytes(at))
    }

    pub fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.bytes(at))
    }

    pub fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.bytes(at))
    }

    pub fn f32(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.bytes(at))
    }

    pub fn f64(&self, at: usize) -> f64 {
        f64::from_le_bytes(self.bytes(at))
    }

    /// The id of an object: the bits of its time stamp; 0 = none.
    pub fn id(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.bytes(at))
    }

    /// A point in tenths of a millimetre.
    pub fn point(&self, at: usize) -> (i32, i32) {
        (self.i32(at), self.i32(at + 4))
    }

    /// The text in a field of `len` bytes, up to its zero byte.
    pub fn text(&self, at: usize, len: usize) -> String {
        let end = (at + len).min(self.data.len());
        text(self.data.get(at..end).unwrap_or(&[]))
    }

    /// The payload as one text.
    pub fn string(&self) -> String {
        text(&self.data)
    }

    /// The payload as texts that each end with a zero byte.
    pub fn strings(&self) -> Vec<String> {
        let mut parts: Vec<&[u8]> = self.data.split(|b| *b == 0).collect();
        if parts.last().is_some_and(|p| p.is_empty()) {
            parts.pop();
        }
        parts.into_iter().map(decode).collect()
    }
}

/// Windows-1252 characters of the bytes 0x80 to 0x9F.
const HIGH: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
    0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
];

fn decode(bytes: &[u8]) -> String {
    let high = |b: u8| char::from_u32(HIGH[(b - 0x80) as usize] as u32).unwrap_or('?');
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { high(b) } else { b as char }).collect()
}

fn text(bytes: &[u8]) -> String {
    decode(bytes.split(|b| *b == 0).next().unwrap_or(&[]))
}

pub(super) fn is_epr(bytes: &[u8]) -> bool {
    SIGNATURES.iter().any(|s| bytes.starts_with(s))
}

fn broken() -> String {
    tr("The file is damaged or not a project of Elektroplanung").into()
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or_else(broken)?;
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// The tag of the chunk that starts here.
    fn tag(&mut self) -> Result<[u8; 3], String> {
        let b = self.take(4)?;
        if b[0] != MARK {
            return Err(broken());
        }
        Ok([b[1], b[2], b[3]])
    }

    /// The length field: the length and its complement.
    fn length(&mut self) -> Result<usize, String> {
        let (len, inverse) = (self.u16()?, self.u16()?);
        if len ^ inverse != 0xFFFF {
            return Err(broken());
        }
        Ok(len as usize)
    }

    /// The payload behind a tag; a long one comes in parts with the same tag.
    fn payload(&mut self, tag: [u8; 3]) -> Result<Vec<u8>, String> {
        let len = self.length()?;
        if len != 0xFFFF {
            let data = self.take(len)?.to_vec();
            self.take(4)?;
            return Ok(data);
        }
        let mut data = Vec::new();
        let mut len = len;
        loop {
            let head = self.take(4)?;
            let (part, parts) = (head[0], head[1]);
            data.extend_from_slice(self.take(len)?);
            self.take(4)?;
            if part >= parts {
                return Ok(data);
            }
            if self.tag()? != tag {
                return Err(broken());
            }
            len = self.length()?;
        }
    }

    /// The chunks up to the end mark of their parent.
    fn chunks(&mut self, depth: usize) -> Result<Vec<Chunk>, String> {
        if depth > MAX_DEPTH {
            return Err(broken());
        }
        let mut out = Vec::new();
        loop {
            let tag = self.tag()?;
            if &tag == b"END" {
                return Ok(out);
            }
            let data = self.payload(tag)?;
            let children = self.chunks(depth + 1)?;
            out.push(Chunk { tag, data, children });
        }
    }
}

/// The project chunk (`PRJ`) of a file.
pub(super) fn read(bytes: &[u8]) -> Result<Chunk, String> {
    if !is_epr(bytes) {
        return Err(tr("Not a project of Elektroplanung (.epr)").into());
    }
    let mut r = Reader { bytes, pos: SIGNATURES[0].len() };
    let tag = r.tag()?;
    if &tag != b"PRJ" {
        return Err(broken());
    }
    let data = r.payload(tag)?;
    let children = r.chunks(1)?;
    Ok(Chunk { tag, data, children })
}

#[cfg(test)]
mod tests;
