//! The symbols of a source as user symbols of the project.

use crate::model::{Definition, Domain, Function, Graphic, Point};
use openecraft_core::geom::{p, P};
use openecraft_core::render::{baseline, VAnchor};
use openecraft_core::symlib::{UserPin, UserSymbol};
use openecraft_core::symbols::{Anchor, Dash, FieldKind, Func, Paint, Prim, SymbolDomain};
use serde_json::Value;

/// To a hundredth of a millimetre.
pub fn round(v: f64) -> f32 {
    let text = format!("{v:.2}");
    text.parse::<f32>().unwrap_or(0.0) + 0.0
}

pub fn point(at: Point) -> P {
    p(round(at.0), round(at.1))
}

/// Where the project has a text whose first line stands on `at`: it draws the baseline somewhat below the place of a text.
pub(crate) fn above(at: Point, size: f64, angle: f64) -> Point {
    let up = f64::from(baseline(VAnchor::Middle)) * size;
    let (sin, cos) = angle.to_radians().sin_cos();
    (at.0 - up * sin, at.1 - up * cos)
}

/// The key of the symbol of definition `key`.
pub fn key(key: &str) -> String {
    format!("user:{key}")
}

/// `d` as a symbol of library `library`.
pub fn symbol(d: &Definition, library: &str) -> UserSymbol {
    let mut prims: Vec<Prim> = d.graphics.iter().filter_map(prim).collect();
    if d.function == Function::BlackBox {
        prims.extend(outline(d));
    }
    let labelled = matches!(d.function, Function::Terminal | Function::Interruption | Function::Plc);
    if labelled && !d.shows_label && d.plc_channels.is_empty() && !d.graphics.iter().any(|g| matches!(g, Graphic::Field { kind: FieldKind::Label, .. })) {
        prims.push(Prim::Field { kind: FieldKind::Label, pos: p(1.0, -1.0), size: 1.8, anchor: Anchor::Left, angle: None });
    }
    let mut source = d.source.clone();
    if d.replacement {
        source.insert("replacement".into(), Value::Bool(true));
    }
    UserSymbol {
        key: key(&d.key),
        name: d.name.clone(),
        library: library.into(),
        letter: d.letter.clone(),
        func: func(d.function),
        domain: match d.domain {
            Domain::Electrical => SymbolDomain::Electrical,
            Domain::Fluid => SymbolDomain::Fluid,
            Domain::Process => SymbolDomain::Process,
        },
        plc_point: d.plc_point.filter(|_| d.function == Function::Plc),
        plc_channels: d.plc_channels.clone(),
        show_tag: d.show_tag.unwrap_or(matches!(d.function, Function::Main | Function::Coil | Function::Auxiliary | Function::Contact(_) | Function::Plug(_) | Function::BlackBox | Function::Plc)),
        show_pin_labels: false,
        auto_number: false,
        prims,
        pins: d.pins.iter().map(|x| UserPin { pos: point(x.at), label: x.name.clone(), ..Default::default() }).collect(),
        fluid_ports: d.pins.iter().enumerate().filter_map(|(i, x)| Some((i, x.port?))).collect(),
        bridges: d.bridges.clone(),
        source_data: (!source.is_empty()).then(|| Value::Object(source.into_iter().collect()).into()),
        ..Default::default()
    }
}

pub fn func(f: Function) -> Func {
    match f {
        // A device box is a main function with an outline.
        Function::Main | Function::BlackBox => Func::Main { mirror: false },
        Function::Coil => Func::Main { mirror: true },
        Function::Auxiliary => Func::Auxiliary,
        Function::Contact(kind) => Func::Aux(kind),
        Function::Terminal => Func::Terminal,
        Function::Plug(kind) => Func::Plug(kind),
        Function::Junction => Func::Junction,
        Function::Potential => Func::Potential,
        Function::Interruption => Func::Interruption,
        Function::Graphic => Func::Graphic,
        Function::Connection => Func::Connection,
        Function::Plc => Func::Plc,
    }
}

/// `None` for a graphic that draws nothing.
pub(crate) fn prim(g: &Graphic) -> Option<Prim> {
    let angle = |a: f64| (a != 0.0).then(|| round(a));
    let left = |a: &Option<Anchor>| a.unwrap_or(Anchor::Left);
    match g {
        Graphic::Path { points, .. } if points.len() < 2 => None,
        Graphic::Path { points, closed, filled, dashed, width, color } => {
            let width = round(if *width == 0.0 { 0.25 } else { *width });
            let dashed = if *dashed { Dash::Dashed } else { Dash::Solid };
            Some(Prim::Path { pts: points.iter().copied().map(point).collect(), closed: *closed, fill: *filled, color: *color, width, dashed, paint: Paint::default() })
        }
        Graphic::Circle { center, radius, filled, color } => Some(Prim::Circle { c: point(*center), r: round(*radius), fill: *filled, color: *color, width: 0.0, dashed: Dash::Solid, paint: Paint::default() }),
        Graphic::Text { text, .. } if text.trim().is_empty() => None,
        Graphic::Text { at, text, size, angle: a, anchor, color } => Some(Prim::Text { pos: point(above(*at, size.max(0.8), *a)), text: text.clone(), size: round(size.max(0.8)), anchor: left(anchor), angle: angle(*a), color: *color, width_factor: 1.0 }),
        Graphic::Field { kind, at, size, angle: a, anchor } => Some(Prim::Field { kind: *kind, pos: point(above(*at, *size, *a)), size: round(*size), anchor: left(anchor), angle: angle(*a) }),
        Graphic::Image { data, .. } if data.is_empty() => None,
        Graphic::Image { name, data, corners } => Some(Prim::Image { name: name.clone(), data: data.clone().into(), corners: corners.map(point) }),
    }
}

/// The outline of a device box whose graphic has none: 2 mm around its graphic and points.
fn outline(d: &Definition) -> Option<Prim> {
    let mut around: Vec<Point> = d.pins.iter().map(|x| x.at).collect();
    for g in &d.graphics {
        match g {
            Graphic::Path { closed: true, .. } => return None,
            Graphic::Path { points, .. } => around.extend(points),
            Graphic::Circle { center, .. } => around.push(*center),
            Graphic::Text { at, .. } => around.push(*at),
            Graphic::Field { .. } | Graphic::Image { .. } => {}
        }
    }
    let first = *around.first()?;
    let (a, b) = around.iter().fold((first, first), |(a, b), q| ((a.0.min(q.0), a.1.min(q.1)), (b.0.max(q.0), b.1.max(q.1))));
    let (a, b) = ((a.0 - 2.0, a.1 - 2.0), (b.0 + 2.0, b.1 + 2.0));
    prim(&Graphic::Path { points: vec![a, (b.0, a.1), b, (a.0, b.1)], closed: true, filled: false, dashed: false, width: 0.25, color: None })
}

#[cfg(test)]
mod tests;
