use super::*;

fn floats(out: &mut Vec<u8>, values: &[f32]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

/// A file with a box of 1 mm for each of `parts`: class and number of its object, where it is and how large.
pub fn boxes(parts: &[(i16, i32, [f32; 3], [f32; 3])]) -> Vec<u8> {
    let turn = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    let mut out = vec![4];
    floats(&mut out, &turn);
    out.extend([0; 12 + 8 + 4 + 4]);
    out.extend(1i32.to_le_bytes());
    // Corners with places only, and a strip over all of them.
    out.push(1);
    out.extend((8 * 12i32).to_le_bytes());
    (0..8).for_each(|k| floats(&mut out, &[0, 1, 2].map(|i| f32::from(k >> i & 1u8))));
    out.extend(1i32.to_le_bytes());
    out.extend([0; 7 + 12]);
    out.push(4);
    out.extend(8i32.to_le_bytes());
    out.push(0);
    out.extend(8i32.to_le_bytes());
    out.extend(0..8);
    out.extend(0i32.to_le_bytes());
    out.extend((parts.len() as i32).to_le_bytes());
    for (class, number, at, size) in parts {
        out.extend(0i16.to_le_bytes());
        floats(&mut out, &[size[0], 0.0, 0.0, 0.0, size[1], 0.0, 0.0, 0.0, size[2], at[0], at[1], at[2]]);
        out.extend([0; 4]);
        out.extend(class.to_le_bytes());
        out.extend(number.to_le_bytes());
        out.extend(0i32.to_le_bytes());
    }
    out
}

#[test]
fn parts_have_their_object_and_box() {
    let bytes = boxes(&[(180, 7, [10.0, 20.0, 30.0], [1.0, 2.0, 3.0])]);
    let m = read(&bytes).unwrap();
    assert_eq!((m.parts[0].object, m.parts[0].bounds), (Some((180, 7)), Some(([10.0, 20.0, 30.0], [11.0, 22.0, 33.0]))));
    assert_eq!((m.meshes[0].corners.len(), m.meshes[0].triangles.len()), (8, 6));
}

#[test]
fn a_file_cut_short_anywhere_is_an_error() {
    let bytes = boxes(&[(180, 7, [0.0; 3], [1.0; 3])]);
    assert!((0..bytes.len()).all(|n| read(&bytes[..n]).is_err()));
    assert!(read(&[bytes, vec![0]].concat()).is_err());
}
