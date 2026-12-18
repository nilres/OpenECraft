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

