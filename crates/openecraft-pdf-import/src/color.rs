//! The colour spaces of a PDF file, as red, green and blue.

use crate::page::Rgb;
use openecraft_scan::pdf::{Dict, File, Obj};

#[derive(Clone, Debug, Default)]
pub enum Space {
    #[default]
    Gray,
    Rgb,
    Cmyk,
    Lab,
    Indexed {
        base: Box<Space>,
        table: Vec<u8>,
        last: usize,
    },
    /// Named inks: their number, the colour space of the substitute and the colours without and with full ink.
    Inks {
        count: usize,
        base: Box<Space>,
        ends: Option<(Vec<f64>, Vec<f64>, f64)>,
    },
    /// A pattern, with the colour space of its own colour if it has none itself.
    Pattern(Option<Box<Space>>),
}

fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Space {
    /// `own`: the colour spaces the page names.
    pub fn read(file: &File, o: &Obj, own: Option<&Dict>) -> Space {
        Space::nested(file, o, own, 0)
    }

    fn nested(file: &File, o: &Obj, own: Option<&Dict>, depth: usize) -> Space {
        if depth > 8 {
            return Space::Gray;
        }
        let list = match file.get(o) {
            Obj::Name(n) => match n.as_str() {
                "DeviceGray" | "G" | "CalGray" => return Space::Gray,
                "DeviceRGB" | "RGB" | "CalRGB" => return Space::Rgb,
                "DeviceCMYK" | "CMYK" => return Space::Cmyk,
                "Pattern" => return Space::Pattern(None),
                n => return own.and_then(|d| d.get(n)).map_or(Space::Gray, |o| Space::nested(file, o, None, depth + 1)),
            },
            Obj::Array(v) => v,
            _ => return Space::Gray,
        };
        let at = |k: usize| list.get(k).map_or(&Obj::Null, |o| file.get(o));
        let base = |k: usize| Box::new(Space::nested(file, at(k), own, depth + 1));
        match at(0).name().unwrap_or_default() {
            "ICCBased" => match at(1).dict().and_then(|d| file.num(d, "N")).unwrap_or(3.0) as u32 {
                1 => Space::Gray,
                4 => Space::Cmyk,
                _ => Space::Rgb,
            },
            "Lab" => Space::Lab,
            "CalGray" | "DeviceGray" | "G" => Space::Gray,
            "DeviceCMYK" | "CMYK" => Space::Cmyk,
            "Indexed" | "I" => Space::Indexed {
                base: base(1),
                last: at(2).num().unwrap_or(0.0) as usize,
                table: match at(3) {
                    Obj::Str(b) => b.clone(),
                    s => file.decoded(s).unwrap_or_default(),
                },
            },
            "Separation" | "DeviceN" => {
                let count = if let Obj::Array(names) = at(1) { names.len() } else { 1 };
                let ends = at(3).dict().filter(|d| file.num(d, "FunctionType") == Some(2.0)).map(|d| {
                    let list = |k: &str, or: f64| match file.key(d, k) {
                        Obj::Array(v) => v.iter().filter_map(|v| file.get(v).num()).collect(),
                        _ => vec![or],
                    };
                    (list("C0", 0.0), list("C1", 1.0), file.num(d, "N").unwrap_or(1.0))
                });
                Space::Inks { count, base: base(2), ends }
            }
            "Pattern" => Space::Pattern((list.len() > 1).then(|| base(1))),
            _ => Space::Rgb,
        }
    }

    pub fn components(&self) -> usize {
        match self {
            Space::Gray | Space::Indexed { .. } => 1,
            Space::Rgb | Space::Lab => 3,
            Space::Cmyk => 4,
            Space::Inks { count, .. } => *count,
            Space::Pattern(_) => 0,
        }
    }

    pub fn rgb(&self, v: &[f64]) -> Rgb {
        let at = |k: usize| v.get(k).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        match self {
            Space::Gray => [byte(at(0)); 3],
            Space::Rgb => [byte(at(0)), byte(at(1)), byte(at(2))],
            Space::Cmyk => [byte(1.0 - at(0) - at(3)), byte(1.0 - at(1) - at(3)), byte(1.0 - at(2) - at(3))],
            Space::Lab => [byte(v.first().copied().unwrap_or(0.0) / 100.0); 3],
            Space::Indexed { base, table, .. } => {
                let (k, n) = (v.first().copied().unwrap_or(0.0) as usize, base.components());
                let part: Vec<f64> = table.iter().skip(k * n).take(n).map(|b| f64::from(*b) / 255.0).collect();
                base.rgb(&part)
            }
            Space::Inks { base, ends: Some((none, full, n)), .. } => {
                let t = at(0).powf(*n);
                base.rgb(&none.iter().zip(full).map(|(a, b)| a + t * (b - a)).collect::<Vec<_>>())
            }
            Space::Inks { .. } => [byte(1.0 - v.iter().copied().fold(0.0, f64::max)); 3],
            Space::Pattern(_) => [128; 3],
        }
    }
}
