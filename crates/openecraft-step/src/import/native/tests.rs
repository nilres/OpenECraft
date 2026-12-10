use super::*;

const CUBOID: &str = include_str!("../cuboid_mm.step");

fn size(mesh: &Mesh3d, expected: [f32; 3]) {
    for (actual, expected) in mesh.size().into_iter().zip(expected) {
        assert!((actual - expected).abs() < 0.05, "{:?}", mesh.size());
    }
}

#[test]
fn polyline_edges_are_read() {
    let source = CUBOID.replace(
        "#111 = LINE('', #112, #113);",
        "#111 = POLYLINE('',(#170,#171));",
    );
    assert_ne!(source, CUBOID);
    size(
        &read(source.as_bytes(), &|_| false).unwrap(),
        [10., 20., 30.],
    );
}

#[test]
fn elliptical_face_is_read() {
    let prefix = CUBOID.split("#16 = MANIFOLD_SOLID_BREP").next().unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
#16 = SHELL_BASED_SURFACE_MODEL('',(#17));
#17 = OPEN_SHELL('',(#18));
#18 = ADVANCED_FACE('',(#19),#30,.T.);
#19 = FACE_OUTER_BOUND('',#20,.T.);
#20 = EDGE_LOOP('',(#21));
#21 = ORIENTED_EDGE('',*,*,#22,.T.);
#22 = EDGE_CURVE('',#23,#23,#24,.T.);
#23 = VERTEX_POINT('',#25);
#24 = ELLIPSE('',#26,10.,5.);
#25 = CARTESIAN_POINT('',(10.,0.,0.));
#26 = AXIS2_PLACEMENT_3D('',#27,#28,#29);
#27 = CARTESIAN_POINT('',(0.,0.,0.));
#28 = DIRECTION('',(0.,0.,1.));
#29 = DIRECTION('',(1.,0.,0.));
#30 = PLANE('',#26);
ENDSEC;
END-ISO-10303-21;
"#
    );
    let mesh = read(source.as_bytes(), &|_| false).unwrap();
    size(&mesh, [20., 10., 0.]);
    assert!(mesh.triangles.len() > 12);
}

#[test]
fn inch_conversion_based_units_are_read() {
    let source = CUBOID.replace(
        "#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );",
        "#12 = ( CONVERSION_BASED_UNIT('inch',#990) LENGTH_UNIT() NAMED_UNIT(#992) );\n#990 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#991);\n#991 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );\n#992 = DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);",
    );
    size(
        &read(source.as_bytes(), &|_| false).unwrap(),
        [254., 508., 762.],
    );
}

#[test]
fn missing_face_is_not_silently_dropped() {
    let source = CUBOID.replace("#18 = ADVANCED_FACE('', (#19), #80, .T.);", "");
    assert_ne!(source, CUBOID);
    assert!(read(source.as_bytes(), &|_| false).is_err());
}

#[test]
fn cyclic_units_are_refused() {
    let source = CUBOID.replace("#12 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );", "#12 = ( CONVERSION_BASED_UNIT('cycle',#990) LENGTH_UNIT() NAMED_UNIT(*) );\n#990 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.),#12);");
    assert!(read(source.as_bytes(), &|_| false)
        .unwrap_err()
        .contains("cyclic STEP length unit"));
}

#[test]
#[ignore = "requires OPENECRAFT_WAGO_STEP with the manufacturer's model"]
fn wago_pfc200_elliptical_edges_are_read() {
    let path = std::env::var("OPENECRAFT_WAGO_STEP").unwrap();
    let mesh = read(&std::fs::read(path).unwrap(), &|_| false).unwrap();
    size(&mesh, [100., 71.9, 78.5]);
    assert!(mesh.triangles.len() > 1000);
    assert_eq!(mesh.colors.len(), mesh.triangles.len());
    assert_eq!(
        mesh.colors
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        5
    );
}

#[test]
fn mapped_representations_keep_the_existing_reader() {
    let source = CUBOID.replace(
        "#10 = SHAPE_REPRESENTATION('', (#16), #11);",
        "#10 = SHAPE_REPRESENTATION('', (#995), #11);\n#990 = AXIS2_PLACEMENT_3D('',#993,#994,#997);\n#991 = REPRESENTATION_MAP(#990,#992);\n#992 = SHAPE_REPRESENTATION('body',(#16),#11);\n#993 = CARTESIAN_POINT('',(0.,0.,0.));\n#994 = DIRECTION('',(0.,0.,1.));\n#995 = MAPPED_ITEM('',#991,#990);\n#997 = DIRECTION('',(1.,0.,0.));",
    );
    size(
        &read(source.as_bytes(), &|_| false).unwrap(),
        [10., 20., 30.],
    );
}
