use super::*;

#[test]
fn profile_is_a_well_formed_srgb_icc_profile() {
    let p = profile();
    assert_eq!(u32::from_be_bytes(p[0..4].try_into().unwrap()) as usize, p.len());
    assert_eq!(&p[12..24], b"mntrRGB XYZ ");
    assert_eq!(&p[36..40], b"acsp");
    let n = u32::from_be_bytes(p[128..132].try_into().unwrap()) as usize;
    assert_eq!(n, TAGS);
    for i in 0..n {
        let e = 132 + 12 * i;
        let (at, len) = (u32::from_be_bytes(p[e + 4..e + 8].try_into().unwrap()) as usize, u32::from_be_bytes(p[e + 8..e + 12].try_into().unwrap()) as usize);
        assert!(at % 4 == 0 && at + len <= p.len(), "tag {i}");
    }
    // The curve ends at white.
    assert_eq!(&p[p.len() - 2..], &[0xFF, 0xFF]);
}
