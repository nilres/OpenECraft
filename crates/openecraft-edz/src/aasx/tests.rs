use super::*;
use crate::drawing::{dxf, rectangle};
use crate::zipped::{read, Format};
use openecraft_core::zip::ZipWriter;

const RELS: &[u8] = br#"<Relationships><Relationship Type="http://admin-shell.io/aasx/relationships/aas-spec" Target="../shell/data.xml"/></Relationships>"#;

fn package(name: &str, shell: &str, rels: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new("2026-01-01T00:00:00Z");
    zip.add("[Content_Types].xml", b"<Types/>");
    zip.add("aasx/aasx-origin", b"");
    zip.add("aasx/_rels/aasx-origin.rels", rels.as_bytes());
    zip.add(name, shell.as_bytes());
    zip.add("aasx/files/sheet.pdf", b"%PDF-1.4");
    zip.add("aasx/files/view_2D.dxf", &dxf("", &rectangle(0.0, 0.0, 22.5, 90.0)));
    zip.finish()
}

const XML: &str = r#"<aas:environment xmlns:aas="x"><aas:submodels>
<aas:submodel><aas:idShort>Nameplate</aas:idShort><aas:submodelElements>
 <aas:multiLanguageProperty><aas:idShort>ManufacturerName</aas:idShort><aas:value><aas:langStringTextType><aas:language>en</aas:language><aas:text>Maker &amp; Sons</aas:text></aas:langStringTextType></aas:value></aas:multiLanguageProperty>
 <aas:property><aas:idShort>Code</aas:idShort><aas:semanticId><aas:keys><aas:key><aas:value>0173-1#02-AAO227#002</aas:value></aas:key></aas:keys></aas:semanticId><aas:value>4711</aas:value></aas:property>
 <aas:property><aas:idShort>ManufacturerProductType</aas:idShort><aas:value>T 5</aas:value></aas:property>
</aas:submodelElements></aas:submodel>
<aas:submodel><aas:idShort>TechnicalData</aas:idShort><aas:submodelElements>
 <aas:submodelElementCollection><aas:idShort>Input</aas:idShort><aas:value><aas:range><aas:idShort>Voltage</aas:idShort><aas:min>18</aas:min><aas:max>30</aas:max></aas:range></aas:value></aas:submodelElementCollection>
 <aas:submodelElementCollection><aas:idShort>Output</aas:idShort><aas:value><aas:property><aas:idShort>Voltage</aas:idShort><aas:value>24</aas:value></aas:property></aas:value></aas:submodelElementCollection>
 <aas:submodelElementCollection><aas:idShort>Associated_part</aas:idShort><aas:value><aas:property><aas:idShort>ManufacturerArticleNumber</aas:idShort><aas:value>99</aas:value></aas:property></aas:value></aas:submodelElementCollection>
 <aas:file><aas:idShort>Sheet</aas:idShort><aas:value>/aasx/files/sheet.pdf</aas:value><aas:contentType>application/pdf</aas:contentType></aas:file>
 <aas:file><aas:idShort>Lost</aas:idShort><aas:value>/aasx/files/lost.pdf</aas:value></aas:file>
 <aas:file><aas:idShort>Online</aas:idShort><aas:value>https://example.com/a.pdf</aas:value></aas:file>
</aas:submodelElements></aas:submodel></aas:submodels></aas:environment>"#;

const JSON: &str = r#"{"submodels":[{"idShort":"Nameplate","submodelElements":[
 {"modelType":"MultiLanguageProperty","idShort":"ManufacturerName","value":[{"language":"en","text":"Maker & Sons"}]},
 {"modelType":"Property","idShort":"Code","semanticId":{"keys":[{"value":"0173-1#02-AAO227#002"}]},"value":"4711"},
 {"modelType":{"name":"Property"},"idShort":"ManufacturerProductType","value":"T 5"}]},
 {"idShort":"TechnicalData","submodelElements":[
 {"modelType":"SubmodelElementCollection","idShort":"Input","value":[{"modelType":"Range","idShort":"Voltage","min":"18","max":"30"}]},
 {"modelType":"SubmodelElementCollection","idShort":"Output","value":[{"submodelElement":{"modelType":"Property","idShort":"Voltage","value":24}}]},
 {"modelType":"SubmodelElementCollection","idShort":"Associated_part","value":[{"modelType":"Property","idShort":"ManufacturerArticleNumber","value":"99"}]},
 {"modelType":"File","idShort":"Sheet","value":"/aasx/files/sheet.pdf","contentType":"application/pdf"},
 {"modelType":"File","idShort":"Lost","value":"/aasx/files/lost.pdf"},
 {"modelType":"File","idShort":"Online","value":"https://example.com/a.pdf"}]}]}"#;

#[test]
fn a_shell_is_the_same_part_in_xml_and_json() {
    let rels = String::from_utf8(RELS.to_vec()).unwrap();
    let xml = package("shell/data.xml", XML, &rels);
    assert_eq!(Format::of_archive(&xml), Some(Format::Shell));
    let (a, b) = (read(&xml, None, &[], &openecraft_parts::BUILT_IN).unwrap(), read(&package("shell/data.json", JSON, &rels.replace(".xml\"", ".json\"")), None, &[], &openecraft_parts::BUILT_IN).unwrap());
    let part = &a.parts[0];
    assert_eq!((part.number.as_str(), part.order_number.as_str(), part.type_number.as_str(), part.manufacturer.as_str()), ("MAKER.4711", "4711", "T 5", "Maker & Sons"));
    assert_eq!(part.tech_data, "ManufacturerName: Maker & Sons\nCode: 4711\nManufacturerProductType: T 5\nInput/Voltage: 18 … 30\nOutput/Voltage: 24\nManufacturerArticleNumber: 99");
    assert_eq!(part.accessories, ["MAKER.99"]);
    assert_eq!(part.datasheet, "https://example.com/a.pdf");
    assert_eq!(part.model_2d.as_ref().map(|m| (m.width, m.height)), Some((22.5, 90.0)));
    assert_eq!(part.eplan_variants.iter().map(|v| v["source"].as_str().unwrap()).collect::<Vec<_>>(), ["/aasx/files/lost.pdf"]);
    assert_eq!(a.files.iter().map(|f| (f.name.as_str(), f.kind)).collect::<Vec<_>>(), [("sheet.pdf", AttachmentKind::Datasheet), ("view_2D.dxf", AttachmentKind::Drawing)]);
    let plain = |p: &Part| Part { source_data: None, ..p.clone() };
    assert_eq!(plain(part), plain(&b.parts[0]));
}

#[test]
fn a_shell_without_a_number_is_no_part() {
    let shell = r#"{"submodels":[{"idShort":"Nameplate","submodelElements":[{"modelType":"Property","idShort":"Color","value":"grey"}]}]}"#;
    assert!(read(&package("shell/data.json", shell, "<Relationships/>"), None, &[], &openecraft_parts::BUILT_IN).is_err());
}
