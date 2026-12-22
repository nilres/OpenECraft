use super::*;
use openecraft_core::plotstyle::OutputMode;
use openecraft_core::{sample, xml, zip};

#[test]
fn exports_valid_multipage_vsdx_and_roundtrips_back() {
    let prj = sample::demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let sel: Vec<usize> = (0..prj.pages.len().min(2)).collect();
    let vsdx = export_pages(&prj, &an, &sel, OutputMode::Colour);

    // Valid ZIP archive with required Visio OPC parts
    assert!(vsdx.starts_with(b"PK\x03\x04"));
    let entries = zip::read_zip(&vsdx).expect("valid ZIP");
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    for required in [
        "[Content_Types].xml",
        "_rels/.rels",
        "visio/document.xml",
        "visio/_rels/document.xml.rels",
        "visio/pages/pages.xml",
        "visio/pages/_rels/pages.xml.rels",
        "visio/pages/page1.xml",
    ] {
        assert!(names.contains(&required), "missing {required} in {names:?}");
    }

    // Every XML entry must parse cleanly and contain grouped symbols
    for (name, data) in &entries {
        let txt = std::str::from_utf8(data).expect("utf-8 xml");
        xml::parse(txt).unwrap_or_else(|e| panic!("invalid XML in {name}: {e}"));
    }
    let page2 = String::from_utf8(entries.iter().find(|(n, _)| n == "visio/pages/page2.xml").unwrap().1.clone()).unwrap();
    assert!(page2.contains("Type=\"Group\""), "expected grouped symbols in exported Visio schematic page");

    // Round-trip: import the exported VSDX back into an OpenECraft Project
    let imported = import(&vsdx).expect("round-trip VSDX import");
    assert_eq!(imported.project.pages.len(), sel.len());
    assert!(!imported.project.pages[1].graphics().shapes().is_empty());
    assert!(!imported.project.pages[1].texts.is_empty());
}

#[test]
fn imports_vdx_xml_with_group_connector_ellipse_and_text() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="1" Name="Main Circuit">
      <PageSheet>
        <PageProps>
          <PageWidth>16.5354</PageWidth>
          <PageHeight>11.6929</PageHeight>
        </PageProps>
      </PageSheet>
      <Shapes>
        <Shape ID="1" Type="Group" Name="-K1">
          <XForm>
            <PinX>4.0</PinX>
            <PinY>6.0</PinY>
            <Width>2.0</Width>
            <Height>1.0</Height>
            <LocPinX>1.0</LocPinX>
            <LocPinY>0.5</LocPinY>
          </XForm>
          <Shapes>
            <Shape ID="2" Type="Shape">
              <XForm><PinX>1.0</PinX><PinY>0.5</PinY><Width>1.0</Width><Height>1.0</Height><LocPinX>0.5</LocPinX><LocPinY>0.5</LocPinY></XForm>
              <Line><LineWeight>0.01</LineWeight><LineColor>#0000ff</LineColor><LinePattern>1</LinePattern></Line>
              <Geom><Ellipse><X>0.5</X><Y>0.5</Y><A>1.0</A><B>0.5</B><C>0.5</C><D>1.0</D></Ellipse></Geom>
              <Text>-K1</Text>
            </Shape>
          </Shapes>
        </Shape>
        <Shape ID="3" Type="Shape">
          <XForm1D><BeginX>1.0</BeginX><BeginY>6.0</BeginY><EndX>3.0</EndX><EndY>6.0</EndY></XForm1D>
          <Line><LineWeight>0.015</LineWeight><LineColor>#cc0000</LineColor><LinePattern>2</LinePattern></Line>
        </Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;

    let imported = import(vdx.as_bytes()).expect("VDX import");
    assert_eq!(imported.project.pages.len(), 1);
    let page = &imported.project.pages[0];
    assert_eq!(page.description, "Main Circuit");
    assert_eq!(page.graphics().shapes().len(), 2);
    assert_eq!(page.texts.len(), 1);
    assert_eq!(page.texts[0].text, "-K1");
    assert!(page.graphics().shapes().iter().any(|s| s.kind == openecraft_core::model::ShapeKind::Circle));
    assert!(page.graphics().shapes().iter().any(|s| s.kind == openecraft_core::model::ShapeKind::Line && s.dashed));
}

#[test]
fn places_connector_label_at_midpoint_and_honours_txt_pin() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="1" Name="Labels">
      <PageSheet><PageProps><PageWidth>10.0</PageWidth><PageHeight>10.0</PageHeight></PageProps></PageSheet>
      <Shapes>
        <Shape ID="1" Type="Shape">
          <XForm1D><BeginX>2.0</BeginX><BeginY>4.0</BeginY><EndX>6.0</EndX><EndY>4.0</EndY></XForm1D>
          <Line><LinePattern>1</LinePattern><LineColor>#ef4444</LineColor></Line>
          <Text>+24V</Text>
        </Shape>
        <Shape ID="2" Type="Shape">
          <XForm><PinX>5.0</PinX><PinY>7.0</PinY><Width>2.0</Width><Height>2.0</Height><LocPinX>1.0</LocPinX><LocPinY>1.0</LocPinY></XForm>
          <TextXForm><TxtPinX>1.0</TxtPinX><TxtPinY>2.5</TxtPinY></TextXForm>
          <Geom><MoveTo><X>0</X><Y>0</Y></MoveTo><LineTo><X>2</X><Y>0</Y></LineTo><LineTo><X>2</X><Y>2</Y></LineTo><LineTo><X>0</X><Y>2</Y></LineTo><LineTo><X>0</X><Y>0</Y></LineTo></Geom>
          <Text>F1</Text>
        </Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;
    let imported = import(vdx.as_bytes()).expect("import");
    let page = &imported.project.pages[0];
    let t_wire = page.texts.iter().find(|t| t.text == "+24V").unwrap();
    let t_f1 = page.texts.iter().find(|t| t.text == "F1").unwrap();
    // +24V must be near the midpoint x = 4 in (~101.6 mm), NOT at x = 0!
    assert!(t_wire.pos.x > 80.0, "+24V landed at wrong x: {:?}", t_wire.pos);
    // F1 TxtPinY = 2.5 is ABOVE the shape centre (y=7.0 -> y_mm smaller than centre)
    assert!(t_f1.pos.y < t_wire.pos.y, "F1 label should sit above wire: {:?} vs {:?}", t_f1.pos, t_wire.pos);
}

#[test]
fn refuses_garbage_bytes_cleanly() {
    assert!(import(b"not a visio file").is_err());
}
