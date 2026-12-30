use super::*;

const PAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 420 297"><title>=A/1</title>
<style>.C1 { stroke: #ff0000; stroke-width: 0.5; stroke-dasharray: 4 1 1 1 } text.T1 { font-size: 3.105px; text-anchor: middle; font-weight: 700 }</style>
<g id="transformation" transform="matrix(1 0 0 -1 0 297)">
<path class="C1" d="M10 20L30 20"/><path d="m1 1 2 0 0 2z"/>
<g><desc>Frame</desc><rect x="0" y="0" width="420" height="297"/></g>
<g id="Id17_5"><title>=A+B-K1</title><circle cx="50" cy="60" r="2"/><text class="T1" transform="translate(50 70) rotate(90) scale(1,-1)">K&amp;1</text></g>
<g id="Id70_7"><title>L1</title><a xlink:href="javascript:jumpToFunction(1,'Id70_7','Id70_9',2)"><line x1="1" y1="2" x2="3" y2="x"/></a></g>
</g></svg>"##;

#[test]
fn a_page_is_read_with_its_groups() {
    let s = read(PAGE.as_bytes()).unwrap();
    assert_eq!((s.width, s.height, s.title.as_str(), s.unreadable), (420.0, 297.0, "=A/1", 1));
    let wire = &s.free.lines[0];
    assert_eq!((&wire.points[..], wire.closed), (&[[10.0, 20.0], [30.0, 20.0]][..], false));
    assert_eq!(wire.style, Style { width: 0.5, dash: Some("DashDotted"), colour: Some([255, 0, 0]), filled: false });
    assert_eq!((&s.free.lines[1].points[..], s.free.lines[1].closed), (&[[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 1.0]][..], true));
    assert_eq!((s.frame.lines.len(), s.groups.len()), (1, 2));
    let k = &s.groups[0];
    assert_eq!((k.id, k.title.as_str(), k.drawing.circles[0].centre), ((17, 5), "=A+B-K1", [50.0, 60.0]));
    let t = &k.drawing.texts[0];
    assert_eq!((t.text.as_str(), t.at, t.angle, t.height, t.h_anchor, t.bold), ("K&1", [50.0, 70.0], 90.0, 2.5, "Center", true));
    assert_eq!(s.groups[1].target, Some((70, 9)));
}

#[test]
fn an_arc_ends_where_it_says() {
    let strokes = path("M0 0A5 5 0 0 1 10 0");
    let points = &strokes[0].0;
    assert_eq!(points.last(), Some(&[10.0, 0.0]));
    assert!(points.iter().all(|p| ((p[0] - 5.0).hypot(p[1]) - 5.0).abs() < 1e-9 && p[1] <= 1e-9));
    // Broken off: what comes before.
    assert_eq!(path("M0 0L1 0L2"), [(vec![[0.0, 0.0], [1.0, 0.0]], false)]);
}
