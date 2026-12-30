//! The fonts of a PDF file as far as reading needs them: which characters the codes of a text mean and
//! how far each moves the pen.

use openecraft_scan::pdf::{Dict, File, Lexer, Obj};
use std::collections::{HashMap, HashSet};

/// Widths of Helvetica for the codes 32 … 126, for fonts that bring none.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 222, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611,
    278, 278, 278, 469, 556, 222, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Glyph names whose character does not follow from the name.
#[rustfmt::skip]
const GLYPHS: &[(&str, &str)] = &[
    ("space", " "), ("exclam", "!"), ("quotedbl", "\""), ("numbersign", "#"), ("dollar", "$"), ("percent", "%"), ("ampersand", "&"), ("quotesingle", "'"), ("quoteright", "’"), ("parenleft", "("), ("parenright", ")"),
    ("asterisk", "*"), ("plus", "+"), ("comma", ","), ("hyphen", "-"), ("period", "."), ("slash", "/"), ("colon", ":"), ("semicolon", ";"), ("less", "<"), ("equal", "="), ("greater", ">"), ("question", "?"), ("at", "@"),
    ("bracketleft", "["), ("backslash", "\\"), ("bracketright", "]"), ("asciicircum", "^"), ("underscore", "_"), ("grave", "`"), ("quoteleft", "‘"), ("braceleft", "{"), ("bar", "|"), ("braceright", "}"), ("asciitilde", "~"),
    ("zero", "0"), ("one", "1"), ("two", "2"), ("three", "3"), ("four", "4"), ("five", "5"), ("six", "6"), ("seven", "7"), ("eight", "8"), ("nine", "9"), ("bullet", "•"), ("endash", "–"), ("emdash", "—"), ("ellipsis", "…"),
    ("degree", "°"), ("plusminus", "±"), ("multiply", "×"), ("divide", "÷"), ("mu", "µ"), ("micro", "µ"), ("paragraph", "¶"), ("section", "§"), ("copyright", "©"), ("registered", "®"), ("trademark", "™"), ("germandbls", "ß"),
    ("ae", "æ"), ("AE", "Æ"), ("oe", "œ"), ("OE", "Œ"), ("quotedblleft", "“"), ("quotedblright", "”"), ("quotesinglbase", "‚"), ("quotedblbase", "„"), ("guillemotleft", "«"), ("guillemotright", "»"), ("guilsinglleft", "‹"),
    ("guilsinglright", "›"), ("dagger", "†"), ("daggerdbl", "‡"), ("perthousand", "‰"), ("Euro", "€"), ("cent", "¢"), ("sterling", "£"), ("yen", "¥"), ("currency", "¤"), ("brokenbar", "¦"), ("dieresis", "¨"), ("macron", "¯"),
    ("acute", "´"), ("cedilla", "¸"), ("ordfeminine", "ª"), ("ordmasculine", "º"), ("logicalnot", "¬"), ("sfthyphen", "\u{ad}"), ("onesuperior", "¹"), ("twosuperior", "²"), ("threesuperior", "³"), ("onequarter", "¼"),
    ("onehalf", "½"), ("threequarters", "¾"), ("questiondown", "¿"), ("exclamdown", "¡"), ("periodcentered", "·"), ("Eth", "Ð"), ("eth", "ð"), ("Thorn", "Þ"), ("thorn", "þ"), ("dotlessi", "ı"), ("minus", "−"), ("fi", "ﬁ"),
    ("fl", "ﬂ"), ("florin", "ƒ"), ("circumflex", "ˆ"), ("tilde", "˜"), ("ring", "˚"), ("caron", "ˇ"), ("breve", "˘"), ("dotaccent", "˙"), ("hungarumlaut", "˝"), ("ogonek", "˛"), ("nbspace", "\u{a0}"), ("Omega", "Ω"),
    ("Ohm", "Ω"), ("Delta", "Δ"), ("increment", "∆"), ("lozenge", "◊"), ("partialdiff", "∂"), ("summation", "∑"), ("product", "∏"), ("radical", "√"), ("infinity", "∞"), ("integral", "∫"), ("approxequal", "≈"), ("notequal", "≠"),
    ("lessequal", "≤"), ("greaterequal", "≥"), ("arrowright", "\u{2192}"), ("arrowleft", "\u{2190}"), ("arrowup", "\u{2191}"), ("arrowdown", "\u{2193}"),
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("iota", "ι"), ("kappa", "κ"), ("lamda", "λ"), ("lambda", "λ"), ("nu", "ν"), ("xi", "ξ"), ("omicron", "ο"),
    ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"),
];

/// Letters with an accent: the ending of the glyph name, then each plain letter and the accented one.
const ACCENTS: &[(&str, &str)] = &[
    ("dieresis", "AÄaäEËeëIÏiïOÖoöUÜuüYŸyÿ"),
    ("acute", "AÁaáCĆcćEÉeéIÍiíLĹlĺNŃnńOÓoóRŔrŕSŚsśUÚuúYÝyýZŹzź"),
    ("grave", "AÀaàEÈeèIÌiìOÒoòUÙuù"),
    ("circumflex", "AÂaâCĈcĉEÊeêIÎiîOÔoôUÛuûWŴwŵYŶyŷ"),
    ("tilde", "AÃaãIĨiĩNÑnñOÕoõUŨuũ"),
    ("ring", "AÅaåUŮuů"),
    ("cedilla", "CÇcçSŞsşTŢtţ"),
    ("caron", "CČcčDĎdďEĚeěNŇnňRŘrřSŠsšTŤtťZŽzž"),
    ("breve", "AĂaăGĞgğUŬuŭ"),
    ("macron", "AĀaāEĒeēIĪiīOŌoōUŪuū"),
    ("ogonek", "AĄaąEĘeęIĮiįUŲuų"),
    ("dotaccent", "CĊcċEĖeėGĠgġIİZŻzż"),
    ("hungarumlaut", "OŐoőUŰuű"),
    ("slash", "DĐdđHĦhħLŁlłOØoøTŦtŧ"),
];

const CP1252: &str = "€\u{0}‚ƒ„…†‡ˆ‰Š‹Œ\u{0}Ž\u{0}\u{0}‘’“”•–—˜™š›œ\u{0}žŸ";
const MAC_ROMAN: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
const SYMBOL_LETTERS: &str = "ΑΒΧΔΕΦΓΗΙ\u{3d1}ΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ";

/// The characters a glyph name stands for.
fn glyph(name: &str) -> Option<String> {
    let name = name.split('.').next().unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    if name.len() > 1 && name.contains('_') {
        return name.split('_').map(glyph).collect::<Option<Vec<_>>>().map(|v| v.concat());
    }
    if let Some((_, c)) = GLYPHS.iter().find(|(n, _)| *n == name) {
        return Some((*c).to_string());
    }
    if name.chars().count() == 1 {
        return Some(name.to_string());
    }
    if let Some(hex) = name.strip_prefix("uni").filter(|h| h.len() % 4 == 0 && !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit())) {
        return (0..hex.len() / 4).map(|k| u32::from_str_radix(&hex[4 * k..4 * k + 4], 16).ok().and_then(char::from_u32)).collect();
    }
    if let Some(hex) = name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit())) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(String::from);
    }
    let first = name.chars().next()?;
    let (_, letters) = ACCENTS.iter().find(|(a, _)| name.len() == a.len() + 1 && name.ends_with(a))?;
    let letters: Vec<char> = letters.chars().collect();
    letters.chunks(2).find(|p| p[0] == first).map(|p| p[1].to_string())
}

/// The characters of the 256 codes of a named encoding.
fn encoding(name: &str) -> Vec<Option<String>> {
    let upper: Vec<char> = if name == "MacRomanEncoding" { MAC_ROMAN.chars().collect() } else { CP1252.chars().chain((0xa0..=0xffu32).filter_map(char::from_u32)).collect() };
    let mut table: Vec<Option<String>> = (0..256usize)
        .map(|k| match k {
            0..=31 => None,
            32..=127 => Some((k as u8 as char).to_string()),
            _ => upper.get(k - 128).filter(|c| **c != '\0').map(char::to_string),
        })
        .collect();
    if name == "StandardEncoding" {
        table[0x27] = Some("’".to_string());
        table[0x60] = Some("‘".to_string());
        table[0x80..].fill(None);
    }
    table
}

fn be(data: &[u8], at: usize, n: usize) -> Option<u32> {
    Some(data.get(at..at + n)?.iter().fold(0, |v, b| v << 8 | u32::from(*b)))
}

/// The characters of the glyphs of an embedded TrueType font, by its `cmap` table.
fn truetype(data: &[u8]) -> HashMap<u32, char> {
    let mut out = HashMap::new();
    let mut read = || -> Option<()> {
        let tables = be(data, 4, 2)?.min(64) as usize;
        let cmap = (0..tables).find(|k| data.get(12 + 16 * k..16 + 16 * k) == Some(b"cmap")).and_then(|k| be(data, 20 + 16 * k, 4))? as usize;
        let mut parts = Vec::new();
        for k in 0..be(data, cmap + 2, 2)?.min(32) as usize {
            let at = cmap + 4 + 8 * k;
            let id = (be(data, at, 2)?, be(data, at + 2, 2)?);
            if matches!(id, (3, 10 | 1) | (0, 0 | 1 | 3 | 4 | 6)) {
                parts.push((id != (3, 10), cmap + be(data, at + 4, 4)? as usize));
            }
        }
        parts.sort_unstable();
        for (_, t) in parts {
            match be(data, t, 2)? {
                4 => {
                    let n = be(data, t + 6, 2)? as usize / 2;
                    let (ends, starts) = (t + 14, t + 16 + 2 * n);
                    let (deltas, ranges) = (starts + 2 * n, starts + 4 * n);
                    for k in 0..n {
                        let (start, end) = (be(data, starts + 2 * k, 2)?, be(data, ends + 2 * k, 2)?);
                        let (delta, range) = (be(data, deltas + 2 * k, 2)?, be(data, ranges + 2 * k, 2)? as usize);
                        for c in start..=end.min(0xfffe) {
                            let mut g = c;
                            if range != 0 {
                                g = be(data, ranges + 2 * k + range + 2 * (c - start) as usize, 2).unwrap_or(0);
                                if g == 0 {
                                    continue;
                                }
                            }
                            let g = (g + delta) & 0xffff;
                            if let Some(c) = char::from_u32(c).filter(|_| g != 0) {
                                out.entry(g).or_insert(c);
                            }
                        }
                    }
                }
                12 => {
                    for k in 0..be(data, t + 12, 4)?.min(1 << 17) as usize {
                        let (a, b, g) = (be(data, t + 16 + 12 * k, 4)?, be(data, t + 20 + 12 * k, 4)?, be(data, t + 24 + 12 * k, 4)?);
                        if b > 0x10ffff || b.saturating_sub(a) > 1 << 17 {
                            continue;
                        }
                        for c in a..=b {
                            if let Some(ch) = char::from_u32(c) {
                                out.entry(g.wrapping_add(c - a)).or_insert(ch);
                            }
                        }
                    }
                }
                6 => {
                    let first = be(data, t + 6, 2)?;
                    for k in 0..be(data, t + 8, 2)? {
                        let g = be(data, t + 10 + 2 * k as usize, 2)?;
                        if let Some(c) = char::from_u32(first + k).filter(|_| g != 0) {
                            out.entry(g).or_insert(c);
                        }
                    }
                }
                _ => {}
            }
            if !out.is_empty() {
                break;
            }
        }
        Some(())
    };
    read();
    out
}

/// A character map of a font: which codes there are, what they mean and which glyphs they name.
#[derive(Default)]
struct CMap {
    /// Bytes of a code, first and last code.
    spaces: Vec<(usize, u32, u32)>,
    chars: HashMap<u32, String>,
    ranges: Vec<(u32, u32, Vec<u8>)>,
    cids: Vec<(u32, u32, u32)>,
}

enum Token {
    Obj(Obj),
    Word(Vec<u8>),
}

fn code(t: &Token) -> Option<u32> {
    match t {
        Token::Obj(Obj::Str(b)) => Some(b.iter().fold(0, |v, b| v << 8 | u32::from(*b))),
        _ => None,
    }
}

pub fn utf16(b: &[u8]) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect::<Vec<_>>())
}

fn meaning(o: &Obj) -> Option<String> {
    match o {
        Obj::Str(b) if b.len() % 2 == 0 => Some(utf16(b)),
        Obj::Str(b) => Some(b.iter().map(|b| *b as char).collect()),
        Obj::Name(n) => glyph(n),
        _ => None,
    }
}

fn cmap(data: &[u8]) -> CMap {
    let mut lx = Lexer::new(data, 0);
    let mut tokens = Vec::new();
    while tokens.len() < 2_000_000 {
        if let Some(o) = lx.obj(0) {
            tokens.push(Token::Obj(o));
            continue;
        }
        lx.skip();
        let w = lx.word();
        if !w.is_empty() {
            tokens.push(Token::Word(w.to_vec()));
        } else if lx.peek().is_none() {
            break;
        } else {
            lx.at += 1;
        }
    }
    let mut out = CMap::default();
    let mut k = 0;
    while k < tokens.len() {
        let Token::Word(w) = &tokens[k] else {
            k += 1;
            continue;
        };
        k += 1;
        let columns = match w.as_slice() {
            b"begincodespacerange" | b"beginbfchar" | b"begincidchar" => 2,
            b"beginbfrange" | b"begincidrange" => 3,
            _ => continue,
        };
        let end = (k..tokens.len()).find(|&e| matches!(tokens[e], Token::Word(_))).unwrap_or(tokens.len());
        for row in tokens[k..end].chunks_exact(columns) {
            let Some(lo) = code(&row[0]) else { continue };
            match (w.as_slice(), row) {
                (b"begincodespacerange", [Token::Obj(Obj::Str(a)), hi]) => {
                    if let Some(hi) = code(hi) {
                        out.spaces.push((a.len(), lo, hi));
                    }
                }
                (b"beginbfchar", [_, Token::Obj(o)]) => {
                    if let Some(u) = meaning(o) {
                        out.chars.insert(lo, u);
                    }
                }
                (b"begincidchar", [_, Token::Obj(Obj::Num(c))]) => out.cids.push((lo, lo, *c as u32)),
                (b"begincidrange", [_, hi, Token::Obj(Obj::Num(c))]) => {
                    if let Some(hi) = code(hi) {
                        out.cids.push((lo, hi, *c as u32));
                    }
                }
                (b"beginbfrange", [_, hi, Token::Obj(to)]) => {
                    let Some(hi) = code(hi).filter(|hi| *hi >= lo && hi - lo <= 65535) else { continue };
                    match to {
                        Obj::Array(v) => {
                            for (n, o) in v.iter().take((hi - lo + 1) as usize).enumerate() {
                                if let Some(u) = meaning(o) {
                                    out.chars.insert(lo + n as u32, u);
                                }
                            }
                        }
                        Obj::Str(b) if !b.is_empty() => out.ranges.push((lo, hi, b.clone())),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        k = end;
    }
    out
}

/// What an embedded TrueType font without a character map says about its codes.
#[derive(Default)]
struct Glyphs {
    chars: HashMap<u32, char>,
    /// Glyphs of the character identifiers, two bytes each; empty when they are the same.
    by_cid: Vec<u8>,
}

#[derive(Default)]
pub struct Font {
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    /// Codes of more than one byte.
    wide: bool,
    map: CMap,
    codes: CMap,
    glyphs: Option<Glyphs>,
    /// The codes are the characters themselves, as far as one can tell.
    ucs2: bool,
    encoding: Vec<Option<String>>,
    encoding_sure: bool,
    unknown: HashSet<u32>,
    widths: HashMap<u32, f64>,
    default_width: f64,
    /// One of the standard fonts, without widths of its own.
    standard: bool,
    scale: f64,
    seen: std::cell::RefCell<HashMap<u32, (String, bool)>>,
}

impl Font {
    pub fn read(file: &File, d: &Dict, note: &mut dyn FnMut(String)) -> Font {
        let base = file.key(d, "BaseFont").name().unwrap_or_default();
        let name = base.split_once('+').filter(|(p, _)| p.len() == 6 && p.bytes().all(|b| b.is_ascii_uppercase())).map_or(base, |(_, n)| n).to_string();
        let lower = name.to_lowercase();
        let empty = Dict::new();
        let descriptor = file.key(d, "FontDescriptor").dict().unwrap_or(&empty);
        let flags = file.num(descriptor, "Flags").unwrap_or(0.0) as u32;
        let mut f = Font { bold: lower.contains("bold") || lower.contains("black") || flags & 1 << 18 != 0, italic: lower.contains("italic") || lower.contains("oblique") || flags & 64 != 0, name, default_width: 1000.0, scale: 0.001, ..Font::default() };
        let to_unicode = file.key(d, "ToUnicode");
        if matches!(to_unicode, Obj::Stream(..)) {
            match file.decoded(to_unicode) {
                Ok(data) => f.map = cmap(&data),
                Err(e) => note(format!("The character map of a font cannot be read: {}: {e}", f.name)),
            }
        }
        if file.key(d, "Subtype").name() == Some("Type0") {
            f.composite(file, d, to_unicode);
        } else {
            f.simple(file, d, descriptor, flags & 4 != 0 && flags & 32 == 0, &lower);
        }
        f
    }

    fn composite(&mut self, file: &File, d: &Dict, to_unicode: &Obj) {
        self.wide = true;
        let enc = file.key(d, "Encoding");
        if matches!(enc, Obj::Stream(..)) {
            self.codes = file.decoded(enc).map(|data| cmap(&data)).unwrap_or_default();
        }
        let Obj::Array(kids) = file.key(d, "DescendantFonts") else { return };
        let Some(kid) = kids.first().and_then(|k| file.get(k).dict()) else { return };
        self.default_width = file.num(kid, "DW").unwrap_or(1000.0);
        if let Obj::Array(w) = file.key(kid, "W") {
            let mut k = 0;
            while k + 1 < w.len() {
                let first = file.get(&w[k]).num().unwrap_or(0.0) as u32;
                match file.get(&w[k + 1]) {
                    Obj::Array(list) => {
                        for (n, v) in list.iter().enumerate() {
                            if let Some(v) = file.get(v).num() {
                                self.widths.insert(first + n as u32, v);
                            }
                        }
                        k += 2;
                    }
                    last => {
                        if let (Some(last), Some(v)) = (last.num(), w.get(k + 2).and_then(|v| file.get(v).num())) {
                            for c in first..=(last as u32).min(first.saturating_add(65535)) {
                                self.widths.insert(c, v);
                            }
                        }
                        k += 3;
                    }
                }
            }
        }
        let empty = Dict::new();
        let descriptor = file.key(kid, "FontDescriptor").dict().unwrap_or(&empty);
        let flags = file.num(descriptor, "Flags").unwrap_or(0.0) as u32;
        self.bold |= flags & 1 << 18 != 0;
        self.italic |= flags & 64 != 0;
        if !self.map.chars.is_empty() || !self.map.ranges.is_empty() {
            return;
        }
        // Without a character map: the characters of the embedded font's glyphs.
        let program = file.key(descriptor, "FontFile2");
        if matches!(program, Obj::Stream(..)) {
            let chars = file.decoded(program).map(|data| truetype(&data)).unwrap_or_default();
            if !chars.is_empty() {
                let map = file.key(kid, "CIDToGIDMap");
                let by_cid = if matches!(map, Obj::Stream(..)) { file.decoded(map).unwrap_or_default() } else { Vec::new() };
                self.glyphs = Some(Glyphs { chars, by_cid });
            }
        }
        self.ucs2 = self.glyphs.is_none() && to_unicode.name().is_some_and(|n| n.ends_with("Identity-H"));
    }

    fn simple(&mut self, file: &File, d: &Dict, descriptor: &Dict, symbolic: bool, lower: &str) {
        if file.key(d, "Subtype").name() == Some("Type3") {
            if let Obj::Array(m) = file.key(d, "FontMatrix") {
                self.scale = m.first().and_then(|v| file.get(v).num()).unwrap_or(0.001);
            }
        }
        let first = file.num(d, "FirstChar").unwrap_or(0.0) as u32;
        match file.key(d, "Widths") {
            Obj::Array(w) => {
                self.default_width = file.num(descriptor, "MissingWidth").unwrap_or(0.0);
                self.widths = w.iter().enumerate().filter_map(|(k, v)| Some((first + k as u32, file.get(v).num()?))).collect();
            }
            _ => self.standard = true,
        }
        let enc = file.key(d, "Encoding");
        let base = match enc {
            Obj::Name(n) => Some(n.as_str()),
            Obj::Dict(e) => file.key(e, "BaseEncoding").name(),
            _ => None,
        };
        if lower.contains("symbol") && base.is_none() {
            self.encoding = vec![None; 256];
            for (k, c) in SYMBOL_LETTERS.chars().enumerate() {
                self.encoding[65 + k] = Some(c.to_string());
                self.encoding[97 + k] = Some(c.to_lowercase().to_string());
            }
            for (c, u) in [(0xb0, "°"), (0xb1, "±"), (0xb4, "×"), (0xb8, "÷"), (0xa5, "∞"), (0xa3, "≤"), (0xb3, "≥"), (0xb9, "≠"), (0xbb, "≈"), (0xd6, "√"), (0x6d, "μ")] {
                self.encoding[c] = Some(u.to_string());
            }
            self.encoding_sure = true;
        } else {
            self.encoding = encoding(base.unwrap_or("WinAnsiEncoding"));
            self.encoding_sure = !symbolic || base.is_some();
        }
        if let Some(Obj::Array(diff)) = enc.dict().map(|e| file.key(e, "Differences")) {
            let mut code = 0usize;
            for v in diff {
                match file.get(v) {
                    Obj::Num(n) => code = *n as usize,
                    Obj::Name(n) if code < 256 => {
                        self.encoding[code] = glyph(n);
                        if self.encoding[code].is_none() {
                            self.unknown.insert(code as u32);
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
    }

    /// The codes of a text and the bytes each takes.
    pub fn codes(&self, s: &[u8]) -> Vec<(u32, usize)> {
        if !self.wide {
            return s.iter().map(|b| (u32::from(*b), 1)).collect();
        }
        let value = |b: &[u8]| b.iter().fold(0u32, |v, b| v << 8 | u32::from(*b));
        if self.codes.spaces.is_empty() {
            return s.chunks_exact(2).map(|b| (value(b), 2)).collect();
        }
        let mut out = Vec::new();
        let mut k = 0;
        while k < s.len() {
            let found = (1..=4.min(s.len() - k)).find(|n| self.codes.spaces.iter().any(|(l, lo, hi)| l == n && (*lo..=*hi).contains(&value(&s[k..k + n]))));
            let n = found.unwrap_or(2);
            out.push((value(&s[k..(k + n).min(s.len())]), n));
            k += n;
        }
        out
    }

    fn cid(&self, code: u32) -> u32 {
        if self.codes.cids.is_empty() {
            return code;
        }
        self.codes.cids.iter().find(|(lo, hi, _)| (*lo..=*hi).contains(&code)).map_or(0, |(lo, _, c)| c + code - lo)
    }

    /// The characters of a code and whether the file says so.
    pub fn text(&self, code: u32) -> (String, bool) {
        if let Some(t) = self.seen.borrow().get(&code) {
            return t.clone();
        }
        let t = self.look_up(code);
        self.seen.borrow_mut().insert(code, t.clone());
        t
    }

    fn look_up(&self, code: u32) -> (String, bool) {
        if let Some(u) = self.map.chars.get(&code) {
            return (u.clone(), true);
        }
        if let Some((lo, _, to)) = self.map.ranges.iter().find(|(lo, hi, _)| (*lo..=*hi).contains(&code)) {
            // The last characters count on.
            let mut to = to.clone();
            let mut add = code - lo;
            for b in to.iter_mut().rev() {
                add += u32::from(*b);
                *b = add as u8;
                add >>= 8;
            }
            if to.len() % 2 == 0 {
                return (utf16(&to), true);
            }
        }
        if self.wide {
            if let Some(g) = &self.glyphs {
                let cid = self.cid(code);
                let glyph = if g.by_cid.is_empty() { cid } else { be(&g.by_cid, 2 * cid as usize, 2).unwrap_or(0) };
                if let Some(c) = g.chars.get(&glyph) {
                    return (c.to_string(), true);
                }
            }
            let c = char::from_u32(code).filter(|_| self.ucs2 && (32..0xd800).contains(&code));
            return (c.unwrap_or('\u{fffd}').to_string(), false);
        }
        match self.encoding.get(code as usize).cloned().flatten() {
            Some(u) => (u, self.encoding_sure && !self.unknown.contains(&code)),
            None if (32..127).contains(&code) => ((code as u8 as char).to_string(), false),
            None => ("\u{fffd}".to_string(), false),
        }
    }

    /// How far a code moves the pen at a font size of 1.
    pub fn advance(&self, code: u32) -> f64 {
        if self.wide {
            return self.widths.get(&self.cid(code)).copied().unwrap_or(self.default_width) / 1000.0;
        }
        if let Some(w) = self.widths.get(&code) {
            return w * self.scale;
        }
        if !self.standard {
            return self.default_width / 1000.0;
        }
        let w = if self.name.to_lowercase().contains("courier") { 600 } else { (code as usize).checked_sub(32).and_then(|k| HELVETICA.get(k)).copied().unwrap_or(556) };
        f64::from(w) / 1000.0
    }
}
