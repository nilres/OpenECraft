use super::*;

/// An IFC4 file of the entities `data`.
fn file(data: &str) -> String {
    format!("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n")
}

/// Properties `values` of one motor -M1, in a file whose power is in kW and lengths in mm.
fn motor(values: &[&str]) -> BTreeMap<String, IfcProperty> {
    let list: Vec<String> = (0..values.len()).map(|i| format!("#{}", 50 + i)).collect();
    let mut data = format!(
        "#1=IFCUNITASSIGNMENT((#2,#3,#4));\n#2=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#3=IFCSIUNIT(*,.POWERUNIT.,.KILO.,.WATT.);\n\
         #4=IFCCONVERSIONBASEDUNIT(#9,.PRESSUREUNIT.,'PSI',#9);\n#5=IFCSIUNIT(*,.ELECTRICCURRENTUNIT.,$,.AMPERE.);\n\
         #10=IFCELECTRICMOTOR('0YvctVUKr0kugbFTf53O9L',$,'Pump',$,$,$,$,'-M1',$);\n\
         #11=IFCPROPERTYSET('1YvctVUKr0kugbFTf53O9L',$,'Pset_Test',$,({}));\n#12=IFCRELDEFINESBYPROPERTIES('2YvctVUKr0kugbFTf53O9L',$,$,$,(#10),#11);\n",
        list.join(",")
    );
    for (i, v) in values.iter().enumerate() {
        data.push_str(&format!("#{}={v};\n", 50 + i));
    }
    let (elements, _) = parse_properties(file(&data).as_bytes()).unwrap();
    assert_eq!((elements[0].tag.as_str(), elements[0].name.as_str(), elements[0].class.as_str()), ("-M1", "Pump", "IFCELECTRICMOTOR"));
    elements[0].properties.iter().map(|((_, name), v)| (name.clone(), v.clone())).collect()
}

fn value(value: &str, unit: &str) -> IfcProperty {
    IfcProperty { value: value.into(), unit: unit.into(), unknown_unit: false }
}

#[test]
fn a_value_has_its_own_unit_else_that_of_the_file() {
    let p = motor(&[
        "IFCPROPERTYSINGLEVALUE('Power',$,IFCPOWERMEASURE(5.5),$)",
        "IFCPROPERTYSINGLEVALUE('Shaft',$,IFCPOSITIVELENGTHMEASURE(38.),$)",
        "IFCPROPERTYSINGLEVALUE('Current',$,IFCELECTRICCURRENTMEASURE(11.2),#5)",
        "IFCPROPERTYSINGLEVALUE('Poles',$,IFCINTEGER(4),$)",
        "IFCPROPERTYSINGLEVALUE('Brake',$,IFCBOOLEAN(.T.),$)",
        "IFCPROPERTYSINGLEVALUE('Class',$,IFCLABEL('IE3'),$)",
    ]);
    assert_eq!(p["Power"], value("5.5", "kW"));
    assert_eq!(p["Shaft"], value("38", "mm"));
    assert_eq!(p["Current"], value("11.2", "A"));
    assert_eq!((&p["Poles"], &p["Brake"], &p["Class"]), (&value("4", ""), &value("true", ""), &value("IE3", "")));
}

#[test]
fn a_measure_without_a_known_unit_is_marked() {
    // The file states no unit for voltages, and one for pressures that is no SI unit.
    let p = motor(&["IFCPROPERTYSINGLEVALUE('Voltage',$,IFCELECTRICVOLTAGEMEASURE(400.),$)", "IFCPROPERTYSINGLEVALUE('Pressure',$,IFCPRESSUREMEASURE(30.),$)"]);
    assert!(p["Voltage"].unknown_unit && p["Pressure"].unknown_unit);
}

#[test]
fn empty_and_unknown_values_are_no_properties() {
    let p = motor(&["IFCPROPERTYSINGLEVALUE('A',$,$,$)", "IFCPROPERTYSINGLEVALUE('B',$,IFCLOGICAL(.U.),$)", "IFCPROPERTYSINGLEVALUE('C',$,IFCLABEL(' '),$)", "IFCPROPERTYSINGLEVALUE('D',$,IFCLABEL('d'),$)"]);
    assert_eq!(p.keys().collect::<Vec<_>>(), ["D"]);
}

#[test]
fn the_properties_of_the_type_count_where_the_element_has_none() {
    let data = "#10=IFCELECTRICMOTOR('a',$,'M',$,$,$,$,'-M1',$);\n#20=IFCELECTRICMOTORTYPE('t',$,'T',$,$,(#21),$,$,$,$);\n\
        #21=IFCPROPERTYSET('s',$,'P',$,(#22,#23));\n#22=IFCPROPERTYSINGLEVALUE('Maker',$,IFCLABEL('ACME'),$);\n#23=IFCPROPERTYSINGLEVALUE('Class',$,IFCLABEL('IE2'),$);\n\
        #30=IFCPROPERTYSET('o',$,'P',$,(#31,#32));\n#31=IFCPROPERTYSINGLEVALUE('Class',$,IFCLABEL('IE3'),$);\n#32=IFCPROPERTYENUMERATEDVALUE('Kind',$,(IFCLABEL('x')),$);\n\
        #40=IFCRELDEFINESBYPROPERTIES('r',$,$,$,(#10),#30);\n#41=IFCRELDEFINESBYTYPE('u',$,$,$,(#10),#20);";
    let (elements, not_read) = parse_properties(file(data).as_bytes()).unwrap();
    let of = |name: &str| elements[0].properties[&("P".to_string(), name.to_string())].value.clone();
    assert_eq!((of("Maker"), of("Class"), not_read), ("ACME".into(), "IE3".into(), 1));
}

#[test]
fn coded_characters_are_read() {
    let p = motor(&[r"IFCPROPERTYSINGLEVALUE('Text',$,IFCLABEL('K\X2\00FC\X0\hler \X\E4 \S\d C:\\x it''s'),$)"]);
    assert_eq!(p["Text"].value, "Kühler ä ä C:\\x it's");
}

#[test]
fn another_file_is_refused() {
    assert!(parse_properties(b"solid x").is_err());
}
