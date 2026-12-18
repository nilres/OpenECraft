use super::*;

#[test]
fn every_font_draws_the_same_capitals_for_a_size() {
    for cap in [HELVETICA_CAP, ARIAL_CAP, COURIER_CAP, COURIER_NEW_CAP, UBUNTU_LIGHT_CAP, HACK_CAP] {
        assert!((em(2.5, cap) * cap - 2.5).abs() < 1e-5, "{cap}");
    }
    // Helvetica: 1.8 mm capitals are a font of 2.507 mm, 11 % more than the 1.25 of before.
    assert!((em(1.8, HELVETICA_CAP) - 2.507).abs() < 1e-3);
    assert!((EM / 1.25 - 1.114).abs() < 1e-3);
}

#[test]
fn an_em_size_is_the_em_of_the_reference_font() {
    assert_eq!(Basis::parse(""), Basis::Iso3098);
    assert_eq!(Basis::parse("iso3098"), Basis::Iso3098);
    assert_eq!(Basis::parse(" EM "), Basis::Em);
    assert_eq!(Basis::Iso3098.scale(), 1.0);
    // A size of 2.5 as em: capitals 1.795 mm, drawn in Helvetica at an em of 2.5.
    let h = 2.5 * Basis::Em.scale();
    assert!((h - 1.795).abs() < 1e-4);
    assert!((em(h, HELVETICA_CAP) - 2.5).abs() < 1e-5);
}
