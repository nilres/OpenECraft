use super::*;
use egui::{Event, Modifiers, RawInput, Rect};

#[test]
fn trim_canvas_colors_only_the_span_that_the_click_removes() {
    let ctx = egui::Context::default();
    let mut editor = SymbolEditor {
        tool: SymTool::Trim,
        zoom: 10.0,
        ..Default::default()
    };
    let line = |a, b| Prim::Line {
        a,
        b,
        dashed: false,
    };
    let mut symbol = UserSymbol {
        prims: vec![
            line(p(-8.0, 0.0), p(8.0, 0.0)),
            line(p(-3.0, -4.0), p(-3.0, 4.0)),
            line(p(3.0, -4.0), p(3.0, 4.0)),
        ],
        ..Default::default()
    };
    let original = symbol.clone();
    let frame = |editor: &mut SymbolEditor, symbol: &mut UserSymbol, events| {
        let mut origin = Pos2::ZERO;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 450.0)));
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect,
                events,
                ..Default::default()
            },
            |ui| {
                origin = ui.next_widget_position() + vec2(200.0, 170.0);
                canvas(ui, editor, symbol);
            },
        );
        output.textures_delta.clear();
        (origin, output.shapes)
    };
    let (at, _) = frame(&mut editor, &mut symbol, vec![]);
    let (_, hover) = frame(&mut editor, &mut symbol, vec![Event::PointerMoved(at)]);
    let red = Palette::new(ctx.style_of(ctx.theme()).visuals.dark_mode).error;
    let mut lines = hover.iter().filter_map(|s| match s.shape {
        egui::Shape::LineSegment { points, stroke } if stroke.color == red => Some(points),
        _ => None,
    });
    assert_eq!(
        lines.next(),
        Some([at - vec2(30.0, 0.0), at + vec2(30.0, 0.0)])
    );
    assert_eq!(lines.next(), None);
    assert!(!hover
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.stroke.color == red)));
    assert_eq!(symbol, original, "hover does not edit");
    for pressed in [true, false] {
        frame(
            &mut editor,
            &mut symbol,
            vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    assert_eq!(
        symbol.prims[..2],
        [
            line(p(-8.0, 0.0), p(-3.0, 0.0)),
            line(p(3.0, 0.0), p(8.0, 0.0)),
        ]
    );
    assert_eq!(symbol.prims[2..], original.prims[1..]);
    assert_eq!(editor.tool, SymTool::Trim);
}
