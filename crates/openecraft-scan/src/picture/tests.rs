use super::*;
use openecraft_core::raster::luma;

#[test]
fn pictures_are_read_in_grey() {
    let img = image::RgbaImage::from_fn(3, 2, |x, _| if x == 0 { image::Rgba([0, 0, 0, 255]) } else if x == 1 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 0, 0]) });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let sheets = read("plan.png", &png).unwrap();
    assert_eq!(sheets.len(), 1);
    let s = &sheets[0];
    assert_eq!((s.img.w, s.img.h), (3, 2));
    assert_eq!(s.img.px[..3], [0, luma(255, 0, 0), 255]);
    assert!((s.paper - 25.4 / 150.0).abs() < 1e-6);
}

#[test]
fn other_files_are_refused() {
    let e = read("notes.txt", b"just text").unwrap_err();
    assert!(e.contains("notes.txt"));
}

/// The start of a GIF file of this size, without its pixels.
fn gif(w: u16, h: u16) -> Vec<u8> {
    let (w, h) = (w.to_le_bytes(), h.to_le_bytes());
    [b"GIF89a".as_slice(), &w, &h, &[0, 0, 0], b",", &[0; 4], &w, &h, &[0, 2, 0], b";"].concat()
}

/// The start of a BMP file of this size (24 bits a pixel), without its pixels.
fn bmp(w: i32, h: i32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for v in [54u32, 0, 54, 40, w as u32, h as u32, 1 | 24 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[test]
fn pictures_with_an_absurd_size_are_refused_by_their_header() {
    for file in [gif(60_000, 60_000), bmp(60_000, 60_000)] {
        let e = read("plan", &file).unwrap_err();
        assert!(e.contains("60000 × 60000"), "{e}");
    }
    let e = read("plan.gif", &gif(0, 10)).unwrap_err();
    assert!(e.contains("0 × 10"), "{e}");
}

#[test]
fn the_limit_of_pixels() {
    assert!(fits(10_000, 10_000));
    assert!(!fits(10_000, 10_001));
    assert!(!fits(0, 10) && !fits(10, 0));
    assert!(!fits(usize::MAX, 2) && !fits(1 << (usize::BITS / 2), 1 << (usize::BITS / 2)));
}
