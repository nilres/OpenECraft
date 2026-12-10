use super::*;

#[test]
fn every_icon_parses_and_stays_on_the_grid() {
    for icon in Icon::ALL {
        let prims = parse(icon.path()).unwrap_or_else(|| panic!("{icon:?} cannot be read"));
        for prim in prims {
            let pts = match prim {
                Prim::Lines(p, _) | Prim::Fill(p) => p,
                Prim::Circle(c, r, _) => vec![c - vec2(r, r), c + vec2(r, r)],
            };
            for p in pts {
                assert!((-0.5..=16.5).contains(&p.x) && (-0.5..=16.5).contains(&p.y), "{icon:?} leaves the grid at {p:?}");
            }
        }
    }
}

#[test]
fn icons_are_distinct() {
    for (i, a) in Icon::ALL.iter().enumerate() {
        assert_eq!(Icon::ALL.iter().filter(|b| *b == a).count(), 1, "{a:?} twice in ALL");
        for b in &Icon::ALL[i + 1..] {
            assert_ne!(a.path(), b.path(), "{a:?} and {b:?} look the same");
        }
    }
}

#[test]
fn shapes_are_read() {
    assert_eq!(parse("M 0 0 1 1"), Some(vec![Prim::Lines(vec![pos2(0.0, 0.0), pos2(1.0, 1.0)], false)]));
    assert_eq!(parse("D 8 8 2"), Some(vec![Prim::Circle(pos2(8.0, 8.0), 2.0, true)]));
    assert!(matches!(parse("R 1 1 2 2").as_deref(), Some([Prim::Lines(p, true)]) if p.len() == 4));
    assert_eq!(parse("M 0 0 1"), None);
    assert_eq!(parse("X 1 2"), None);
    assert_eq!(parse(""), None);
    // A closed ellipse does not repeat its first point.
    let prims = parse("E 8 8 4 2").unwrap();
    let [Prim::Lines(p, true)] = prims.as_slice() else { panic!("no ellipse: {prims:?}") };
    assert!(p[0].distance(p[p.len() - 1]) > 0.1, "{:?} … {:?}", p[0], p[p.len() - 1]);
}

#[test]
fn strokes_stay_inside_the_icon() {
    // egui's tessellator, with the feathering of the screen: a degenerate segment once
    // drew a long line through the bug icon.
    for pixels_per_point in [1.0, 1.25, 2.0] {
        let mut tessellator = egui::epaint::Tessellator::new(pixels_per_point, Default::default(), [1, 1], Vec::new());
        for icon in Icon::ALL {
            for (x, y, size) in [(0.0, 0.0, 12.0), (713.37, 3.61, 12.0), (101.5, 47.25, 13.33), (1530.8, 2.4, 22.0)] {
                let rect = Rect::from_min_size(pos2(x, y), Vec2::splat(size));
                let mut mesh = egui::epaint::Mesh::default();
                for shape in shapes(rect, icon, Color32::BLACK) {
                    tessellator.tessellate_shape(shape, &mut mesh);
                }
                for v in &mesh.vertices {
                    assert!(rect.distance_to_pos(v.pos) <= 2.0, "{icon:?} in {rect:?} at {pixels_per_point}x: {:?} sticks out", v.pos);
                }
            }
        }
    }
}

#[test]
fn the_close_button_reaches_the_corner_of_the_window() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    let input = || egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut rects = Vec::new();
    for _ in 0..2 {
        rects.clear();
        let mut out = ctx.run_ui(input(), |ui| {
            egui::Panel::top("title").show(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    rects.push(caption_button(ui, Icon::Close, "Close", true).interact_rect);
                    rects.push(caption_button(ui, Icon::WindowMinimize, "Minimize", false).interact_rect);
                });
            });
        });
        out.textures_delta.clear();
    }
    let (close, minimize) = (rects[0], rects[1]);
    assert_eq!((close.top(), close.right()), (0.0, 800.0), "a pointer in the corner closes");
    assert_eq!(minimize.top(), 0.0);
    assert!(minimize.right() <= close.left() + 0.5, "{minimize:?} {close:?}");
}

#[test]
fn pens_are_read() {
    let pens = parse_pens("Fy 0 0 1 1 2 2 ; m 0 0 1 1 ; Mb 0 0 1 1 ; Dw 8 8 2 ; ck 8 8 2").unwrap();
    let pens: Vec<Pen> = pens.into_iter().map(|(_, pen)| pen).collect();
    assert_eq!(
        pens,
        [
            Pen { tone: Tone::Amber, thin: false },
            Pen { tone: Tone::Text, thin: true },
            Pen { tone: Tone::Blue, thin: false },
            Pen { tone: Tone::Background, thin: false },
            Pen { tone: Tone::White, thin: true },
        ]
    );
    // Fills have no stroke to thin, and unknown colours are refused.
    assert_eq!(parse_pens("f 0 0 1 1 2 2"), None);
    assert_eq!(parse_pens("d 8 8 2"), None);
    assert_eq!(parse_pens("Mz 0 0 1 1"), None);
}

#[test]
fn disabled_icons_have_no_accent_colours() {
    let color = Color32::from_gray(120);
    let background = Color32::from_gray(30);
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(24.0));
    let colors = |accents| {
        let mut out = std::collections::BTreeSet::new();
        for shape in shapes_in(rect, Icon::PageDelete, Ink { color, background, accents }) {
            match shape {
                Shape::Path(p) => {
                    if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                        out.insert(c.to_array());
                    }
                    out.insert(p.fill.to_array());
                }
                Shape::Circle(c) => {
                    out.insert(c.fill.to_array());
                    out.insert(c.stroke.color.to_array());
                }
                Shape::Mesh(m) => {
                    out.extend(m.vertices.iter().map(|v| v.color.to_array()));
                }
                _ => {}
            }
        }
        out.remove(&Color32::TRANSPARENT.to_array());
        out
    };
    assert!(colors(true).contains(&Color32::from_rgb(0xE0, 0x45, 0x3F).to_array()), "the badge of delete is red");
    let allowed = [color, color.gamma_multiply(0.09), background].map(|c| c.to_array());
    assert!(colors(false).iter().all(|c| allowed.contains(c)), "{:?}", colors(false));
}

#[test]
fn strokes_stay_about_a_point_wide() {
    assert_eq!(stroke_width(15.0, false), 1.0);
    assert!(stroke_width(15.0, true) < 1.0);
    let large = stroke_width(24.0, false);
    assert!(large > 1.0 && large < 1.5, "{large}");
}
