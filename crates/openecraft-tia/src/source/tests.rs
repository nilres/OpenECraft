use crate::source::source;
use crate::tags::Address;
use openecraft_base::{xlsx, zip::ZipWriter};
use openecraft_core::simulation::st::{Memory, Program, Value};
use openecraft_import::model::{LossKind, Source};

const START: &str = r#"<Access Scope="GlobalVariable" UId="1"><Symbol><Component Name="Start"/></Symbol></Access>"#;
const STOP: &str = r#"<Access Scope="GlobalVariable" UId="2"><Symbol><Component Name="Stop"/></Symbol></Access>"#;
const MOTOR: &str = r#"<Access Scope="GlobalVariable" UId="3"><Symbol><Component Name="Motor"/></Symbol></Access>"#;
const LAMP: &str = r#"<Access Scope="GlobalVariable" UId="4"><Symbol><Component Name="Lamp"/></Symbol></Access>"#;

/// A block with these networks, each its parts and its wires.
fn block(name: &str, interface: &str, networks: &[(String, &str)]) -> String {
    let units: String = networks.iter().map(|(parts, wires)| format!(
        r#"<SW.Blocks.CompileUnit ID="1"><AttributeList><NetworkSource><FlgNet><Parts>{parts}</Parts><Wires>{wires}</Wires></FlgNet></NetworkSource><ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList></SW.Blocks.CompileUnit>"#)).collect();
    format!(r#"<Document><SW.Blocks.FC ID="0"><AttributeList><Interface><Sections>{interface}</Sections></Interface><Name>{name}</Name></AttributeList><ObjectList>{units}</ObjectList></SW.Blocks.FC></Document>"#)
}

fn read(text: &str) -> Source {
    source(text.as_bytes(), "Test").unwrap()
}

fn told(src: &Source, kind: LossKind, text: &str) -> bool {
    src.losses.iter().any(|l| l.kind == kind && (l.text.contains(text) || l.place.contains(text)))
}

struct Plc(Program, Memory, f64);

impl Plc {
    fn new(src: &Source) -> Plc {
        let program = Program::compile(&src.program, &[]).unwrap_or_else(|e| panic!("line {}: {}\n{}", e.line, e.message, src.program));
        let memory = program.memory();
        Plc(program, memory, 0.0)
    }

    fn scan(&mut self, set: &[(&str, bool)]) {
        for (name, value) in set {
            self.1.values[self.0.var(name).unwrap()] = Value::Bool(*value);
        }
        self.2 += 1.0;
        self.0.scan(&mut self.1, self.2).unwrap();
    }

    fn on(&self, name: &str) -> bool {
        self.1.values[self.0.var(name).unwrap()].truth()
    }

    fn number(&self, name: &str) -> f64 {
        self.1.values[self.0.var(name).unwrap()].number()
    }
}

#[test]
fn addresses_in_every_spelling() {
    for (written, is) in [
        ("%I0.0", "%I0.0"), ("E 50.0", "%I50.0"), ("A1.3", "%Q1.3"), ("%IW64", "%IW64"), ("PEW256", "%IW256"), ("PAW4", "%QW4"), ("PIW8", "%IW8"), ("PQD12", "%QD12"),
        ("%IW256:P", "%IW256"), ("%I1.0:P", "%I1.0"), ("AB3", "%QB3"), ("%IX2.1", "%I2.1"), ("%MW10", "%MW10"), ("M0.0", "%M0.0"),
    ] {
        assert_eq!(Address::read(written).map(|a| a.text).as_deref(), Some(is), "{written}");
    }
    // Names of channels, data blocks, peripheral markers and halves of addresses are none.
    for written in ["E0", "%IX0", "%IW4.1", "DB1.DBX0.0", "DI3", "", "PMW4", "%I0.8", "%I0.10", "%IW123456", "Ä1.0"] {
        assert_eq!(Address::read(written), None, "{written}");
    }
    assert!(Address::read("PEW256").unwrap().direct && Address::read("%I1.0:P").unwrap().direct && !Address::read("%IW256").unwrap().direct);
}

fn workbook() -> Vec<u8> {
    let sheet = |name: &str, rows: &[&[&str]]| (name.to_owned(), rows.iter().map(|r| r.iter().map(|c| (*c).to_owned()).collect()).collect());
    xlsx::write_exact(&[
        sheet("Notes", &[&["something else"]]),
        sheet("PLC Tags", &[
            &["Name", "Path", "Data Type", "Logical Address", "Comment"],
            &["Motor ein", "Table", "Bool", "%Q0.0", "ends *) here"],
            &["Speed", "Table", "Int", "%MW10", ""],
            &["Text", "Table", "String", "%MD20", ""],
            &["Again", "Table", "Bool", "%Q0.0", ""],
            &["End_If", "Table", "Bool", "", ""],
        ]),
        sheet("Constants", &[&["Name", "Path", "Data Type", "Value"], &["Limit", "Table", "Int", "100"]]),
    ])
}

#[test]
fn a_workbook_of_tags() {
    let src = source(&workbook(), "Test").unwrap();
    assert!(src.program.contains("Motor_ein : BOOL; (* AT %Q0.0 *) (* ends * ) here; also Again *)"), "{}", src.program);
    assert!(src.program.contains("Speed AT %MW10 : INT;") && src.program.contains("End_If_ : BOOL;"), "{}", src.program);
    assert!(src.program.contains("(* Constant Limit : Int := 100 *)"));
    Plc::new(&src);
    assert!(told(&src, LossKind::Missing, "Notes") && told(&src, LossKind::Missing, "Text : String") && told(&src, LossKind::Different, "AT needs PLC cards"));
    assert_eq!(src.pages.len(), 1);
    assert!(src.pages[0].texts.iter().any(|t| t.text == "Motor ein"));
    let other = xlsx::write_exact(&[("Any".into(), vec![vec!["Name".into(), "Price".into()]])]);
    assert!(source(&other, "Test").is_err());
}

#[test]
fn a_seal_in_circuit_runs() {
    let parts = format!(r#"{START}{STOP}{MOTOR}<Part Name="Contact" UId="10"/><Part Name="Contact" UId="11"/><Part Name="O" UId="12"/><Part Name="Contact" UId="13"><Negated Name="operand"/></Part><Part Name="Coil" UId="14"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="in"/><NameCon UId="11" Name="in"/></Wire>
        <Wire><IdentCon UId="1"/><NameCon UId="10" Name="operand"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire>
        <Wire><NameCon UId="10" Name="out"/><NameCon UId="12" Name="in1"/></Wire><Wire><NameCon UId="11" Name="out"/><NameCon UId="12" Name="in2"/></Wire>
        <Wire><NameCon UId="12" Name="out"/><NameCon UId="13" Name="in"/></Wire><Wire><IdentCon UId="2"/><NameCon UId="13" Name="operand"/></Wire>
        <Wire><NameCon UId="13" Name="out"/><NameCon UId="14" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="14" Name="operand"/></Wire>"#;
    let src = read(&block("Drive", "", &[(parts, wires)]));
    assert!(src.program.contains("Motor := (Start OR Motor) AND NOT Stop;"), "{}", src.program);
    let mut plc = Plc::new(&src);
    plc.scan(&[("Start", true)]);
    plc.scan(&[("Start", false)]);
    assert!(plc.on("Motor"));
    plc.scan(&[("Stop", true)]);
    assert!(!plc.on("Motor"));
}

/// The second coil gets the value the contact had before the first coil wrote its variable.
#[test]
fn a_value_is_the_one_before_a_coil_changes_it() {
    let parts = format!(r#"{MOTOR}{LAMP}<Part Name="Contact" UId="10"><Negated Name="operand"/></Part><Part Name="Coil" UId="11"/><Part Name="Coil" UId="12"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="10" Name="operand"/></Wire>
        <Wire><NameCon UId="10" Name="out"/><NameCon UId="11" Name="in"/><NameCon UId="12" Name="in"/></Wire>
        <Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire><Wire><IdentCon UId="4"/><NameCon UId="12" Name="operand"/></Wire>"#;
    let mut plc = Plc::new(&read(&block("Blink", "", &[(parts, wires)])));
    for on in [true, false, true] {
        plc.scan(&[]);
        assert_eq!((plc.on("Motor"), plc.on("Lamp")), (on, on));
    }
}

/// The wire in front of an edge contact ends at `pre`; its memory is the operand at `bit`.
#[test]
fn an_edge_contact_with_its_memory() {
    let parts = format!(r#"{START}{STOP}{LAMP}<Access Scope="GlobalVariable" UId="5"><Symbol><Component Name="Edge"><Access Scope="LiteralConstant"><Constant><ConstantValue>0</ConstantValue></Constant></Access></Component></Symbol></Access>
        <Part Name="Contact" UId="10"/><Part Name="PContact" UId="11"/><Part Name="Coil" UId="12"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="in"/></Wire><Wire><IdentCon UId="2"/><NameCon UId="10" Name="operand"/></Wire>
        <Wire><NameCon UId="10" Name="out"/><NameCon UId="11" Name="pre"/></Wire><Wire><IdentCon UId="1"/><NameCon UId="11" Name="operand"/></Wire><Wire><IdentCon UId="5"/><NameCon UId="11" Name="bit"/></Wire>
        <Wire><NameCon UId="11" Name="out"/><NameCon UId="12" Name="in"/></Wire><Wire><IdentCon UId="4"/><NameCon UId="12" Name="operand"/></Wire>"#;
    let src = read(&block("Edges", "", &[(parts, wires)]));
    assert!(told(&src, LossKind::Different, "Edge[0] -> Edge_0"));
    let mut plc = Plc::new(&src);
    plc.scan(&[("Start", true), ("Stop", true)]);
    assert!(plc.on("Lamp") && plc.on("Edge_0"));
    plc.scan(&[]);
    assert!(!plc.on("Lamp"));
    plc.scan(&[("Start", false)]);
    plc.scan(&[("Start", true), ("Stop", false)]);
    assert!(!plc.on("Lamp"));
}

const TIMER: &str = r#"<Wire><IdentCon UId="1"/><NameCon UId="10" Name="IN"/></Wire><Wire><IdentCon UId="6"/><NameCon UId="10" Name="PT"/></Wire>
    <Wire><NameCon UId="10" Name="Q"/><NameCon UId="11" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire>"#;

fn timer(scope: &str) -> String {
    format!(r#"{START}{MOTOR}<Access Scope="TypedConstant" UId="6"><Constant><ConstantValue>T#2S</ConstantValue></Constant></Access>
        <Part Name="TON" UId="10"><Instance Scope="{scope}"><Component Name="Delay"/></Instance></Part><Part Name="Coil" UId="11"/>"#)
}

#[test]
fn a_timer_and_its_output_elsewhere() {
    let parts = format!(r#"<Access Scope="GlobalVariable" UId="5"><Symbol><Component Name="Delay"/><Component Name="Q"/></Symbol></Access>{LAMP}<Part Name="Contact" UId="10"/><Part Name="Coil" UId="11"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="in"/></Wire><Wire><IdentCon UId="5"/><NameCon UId="10" Name="operand"/></Wire>
        <Wire><NameCon UId="10" Name="out"/><NameCon UId="11" Name="in"/></Wire><Wire><IdentCon UId="4"/><NameCon UId="11" Name="operand"/></Wire>"#;
    let mut plc = Plc::new(&read(&block("Times", "", &[(parts, wires), (timer("GlobalVariable"), TIMER)])));
    plc.scan(&[("Start", true)]);
    plc.scan(&[]);
    assert!(!plc.on("Motor"));
    plc.scan(&[]);
    assert!(plc.on("Motor") && !plc.on("Lamp"));
    plc.scan(&[]);
    assert!(plc.on("Lamp"));
}

/// Three summands, a condition that the box itself changes, and a local variable with its first value.
#[test]
fn a_box_that_is_enabled_by_what_it_writes() {
    let interface = r#"<Section Name="Static"><Member Name="Count" Datatype="Int"><StartValue>3</StartValue></Member></Section><Section Name="Return"><Member Name="Ret_Val" Datatype="Void"/></Section>
        <Section Name="Constant"><Member Name="STEP" Datatype="Int"><StartValue>4</StartValue></Member></Section>"#;
    let parts = format!(r#"{LAMP}<Access Scope="LocalVariable" UId="5"><Symbol><Component Name="Count"/></Symbol></Access><Access Scope="LocalConstant" UId="6"><Constant Name="Step"/></Access>
        <Access Scope="LiteralConstant" UId="7"><Constant><ConstantValue>-1</ConstantValue></Constant></Access><Access Scope="LiteralConstant" UId="8"><Constant><ConstantValue>5</ConstantValue></Constant></Access>
        <Part Name="Lt" UId="10"/><Part Name="Add" UId="11"/><Part Name="Coil" UId="12"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="pre"/></Wire><Wire><IdentCon UId="5"/><NameCon UId="10" Name="in1"/></Wire><Wire><IdentCon UId="8"/><NameCon UId="10" Name="in2"/></Wire>
        <Wire><NameCon UId="10" Name="out"/><NameCon UId="11" Name="en"/></Wire><Wire><IdentCon UId="5"/><NameCon UId="11" Name="in1"/></Wire><Wire><IdentCon UId="6"/><NameCon UId="11" Name="in2"/></Wire>
        <Wire><IdentCon UId="7"/><NameCon UId="11" Name="in3"/></Wire><Wire><NameCon UId="11" Name="out"/><IdentCon UId="5"/></Wire>
        <Wire><NameCon UId="11" Name="eno"/><NameCon UId="12" Name="in"/></Wire><Wire><IdentCon UId="4"/><NameCon UId="12" Name="operand"/></Wire>"#;
    let src = read(&block("Sum", interface, &[(parts, wires)]));
    assert!(!src.program.contains("Ret_Val"));
    let mut plc = Plc::new(&src);
    plc.scan(&[]);
    assert_eq!((plc.number("Count"), plc.on("Lamp")), (6.0, true));
    plc.scan(&[]);
    assert_eq!((plc.number("Count"), plc.on("Lamp")), (6.0, false));
}

/// Nothing is guessed: the coil behind a call or a byte of a word is not written, nor a single bit of a word.
#[test]
fn what_depends_on_the_unknown_is_left_out() {
    let call = format!(r#"{MOTOR}{LAMP}{START}<Call UId="10"><CallInfo Name="Pump" BlockType="FC"/></Call><Part Name="Coil" UId="11"/><Part Name="Coil" UId="12"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="en"/></Wire><Wire><NameCon UId="10" Name="eno"/><NameCon UId="11" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire>
        <Wire><IdentCon UId="1"/><NameCon UId="12" Name="in"/></Wire><Wire><IdentCon UId="4"/><NameCon UId="12" Name="operand"/></Wire>"#;
    let slice = format!(r#"<Access Scope="GlobalVariable" UId="1"><Symbol><Component Name="Word" SliceAccessModifier="b1"/></Symbol></Access>{MOTOR}<Part Name="Coil" UId="11"/>"#);
    let coil = r#"<Wire><IdentCon UId="1"/><NameCon UId="11" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire>"#;
    let src = read(&block("Calls", "", &[(call, wires), (slice, coil)]));
    assert!(!src.program.contains("Motor :=") && src.program.contains("Lamp := Start;"), "{}", src.program);
    assert!(told(&src, LossKind::Missing, "a call of a block, 1 statements that depend on it") && told(&src, LossKind::Missing, "single bits or bytes of Word"));
    let written = format!(r#"{START}<Access Scope="GlobalVariable" UId="3"><Symbol><Component Name="Word" SliceAccessModifier="x3"/></Symbol></Access><Part Name="Coil" UId="11"/>"#);
    let src = read(&block("Bits", "", &[(written, coil)]));
    assert!(!src.program.contains("Word :=") && told(&src, LossKind::Missing, "single bits or bytes of Word"), "{}", src.program);
}

#[test]
fn a_single_bit_of_a_word_is_read() {
    let bit = |name: &str| format!(r#"<Access Scope="GlobalVariable" UId="1"><Symbol><Component Name="Word" SliceAccessModifier="{name}"/></Symbol></Access>{MOTOR}<Part Name="Coil" UId="11"/>"#);
    let coil = r#"<Wire><IdentCon UId="1"/><NameCon UId="11" Name="in"/></Wire><Wire><IdentCon UId="3"/><NameCon UId="11" Name="operand"/></Wire>"#;
    for (name, number) in [("x0", 0), ("x3", 3), ("x15", 15)] {
        let mut plc = Plc::new(&read(&block("Bits", "", &[(bit(name), coil)])));
        for word in [0, 1, 7, 8, 32768, 65535, -1] {
            let i = plc.0.var("Word").unwrap();
            plc.1.values[i] = Value::Int(word);
            plc.scan(&[]);
            assert_eq!(plc.on("Motor"), word >> number & 1 == 1, "{word} {name}");
        }
    }
}

/// A statement the program language refuses takes its network with it, not the program.
#[test]
fn a_network_the_program_refuses() {
    let interface = r#"<Section Name="Static"><Member Name="Pause" Datatype="Time"/><Member Name="Level" Datatype="Int"/></Section>"#;
    let parts = r#"<Access Scope="LocalVariable" UId="1"><Symbol><Component Name="Pause"/></Symbol></Access><Access Scope="LocalVariable" UId="2"><Symbol><Component Name="Level"/></Symbol></Access><Part Name="Move" UId="10"/>"#;
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="en"/></Wire><Wire><IdentCon UId="1"/><NameCon UId="10" Name="in"/></Wire><Wire><NameCon UId="10" Name="out1"/><IdentCon UId="2"/></Wire>"#;
    let src = read(&block("Mixed", interface, &[(parts.into(), wires)]));
    Plc::new(&src);
    assert!(src.program.contains("(* Level := Pause; *)") && told(&src, LossKind::Missing, "the whole network"), "{}", src.program);
}

#[test]
fn an_archive_of_exports() {
    let table = r#"<Document><SW.Tags.PlcTagTable ID="0"><AttributeList><Name>Inputs</Name></AttributeList><ObjectList><SW.Tags.PlcTag ID="1"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.0</LogicalAddress><Name>Start</Name></AttributeList>
        <ObjectList><MultilingualText CompositionName="Comment"><ObjectList><MultilingualTextItem><AttributeList><Culture>en-US</Culture><Text>go</Text></AttributeList></MultilingualTextItem>
        <MultilingualTextItem><AttributeList><Culture>de-DE</Culture><Text>los</Text></AttributeList></MultilingualTextItem></ObjectList></MultilingualText></ObjectList></SW.Tags.PlcTag></ObjectList></SW.Tags.PlcTagTable></Document>"#;
    let own = r#"<Section Name="Static"><Member Name="Delay" Datatype="TON_TIME"/></Section>"#;
    let mut z = ZipWriter::new("2026-01-01");
    z.add("tags/inputs.xml", table.as_bytes());
    z.add("one.xml", block("One", own, &[(timer("LocalVariable"), TIMER)]).as_bytes());
    z.add("two.xml", block("Two", own, &[(timer("LocalVariable"), TIMER)]).as_bytes());
    z.add("readme.txt", b"nothing");
    let src = source(&z.finish(), "Test").unwrap();
    assert!(src.program.contains("Start : BOOL; (* AT %I0.0 *) (* los *)"), "{}", src.program);
    // The timer of each block is its own.
    assert!(src.program.contains("    Delay : TON;") && src.program.contains("    Two_Delay : TON;") && src.program.contains("Two_Delay(IN := Start"), "{}", src.program);
    assert!(told(&src, LossKind::Missing, "readme.txt") && !told(&src, LossKind::Missing, "TON_TIME"));
    assert_eq!(src.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["PLC1", "FC One", "FC Two"]);
    let mut z = ZipWriter::new("2026-01-01");
    z.add("readme.txt", b"nothing");
    assert!(source(&z.finish(), "Test").is_err());
}

/// A constant with a name stands with its value; one with two values, or none of its type, is not guessed.
#[test]
fn constants_with_a_name() {
    let parts = format!(r#"{MOTOR}<Access Scope="GlobalConstant" UId="1"><Constant Name="Limit"/></Access><Part Name="Move" UId="10"/>"#);
    let wires = r#"<Wire><Powerrail/><NameCon UId="10" Name="en"/></Wire><Wire><IdentCon UId="1"/><NameCon UId="10" Name="in"/></Wire><Wire><NameCon UId="10" Name="out1"/><IdentCon UId="3"/></Wire>"#;
    let read = |tables: &[(&str, &str)]| {
        let mut z = ZipWriter::new("2026-01-01");
        z.add("block.xml", block("B", "", &[(parts.clone(), wires)]).as_bytes());
        for (i, (kind, value)) in tables.iter().enumerate() {
            z.add(&format!("tags{i}.xml"), format!(r#"<Document><SW.Tags.PlcTagTable><AttributeList><Name>T</Name></AttributeList><ObjectList><SW.Tags.PlcUserConstant><AttributeList>
                <DataTypeName>{kind}</DataTypeName><Name>LIMIT</Name><Value>{value}</Value></AttributeList></SW.Tags.PlcUserConstant></ObjectList></SW.Tags.PlcTagTable></Document>"#).as_bytes());
        }
        let src = source(&z.finish(), "Test").unwrap();
        let line = src.program.lines().find(|l| l.trim_start().starts_with("Motor :=")).map(|l| l.trim().to_owned());
        (line, told(&src, LossKind::Missing, "the constant Limit"))
    };
    for (kind, value, is) in [("Int", "12", "12"), ("Int", "-4", "(-4)"), ("Real", "3", "3.0"), ("Real", "2.5", "2.5"), ("Time", "T#5S", "T#5s")] {
        assert_eq!(read(&[(kind, value)]), (Some(format!("Motor := {is};")), false), "{kind} {value}");
    }
    assert!(!read(&[("Int", "7"), ("Int", "7")]).1);
    for tables in [&[("Int", "1"), ("Int", "2")][..], &[("Int", "2.5")], &[]] {
        assert_eq!(read(tables), (None, true), "{tables:?}");
    }
}
