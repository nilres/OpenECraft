use super::*;

#[test]
fn base64_goes_there_and_back() {
    for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0xff, 0xfe, 0x00, 0x80]] {
        let text = encode(bytes);
        assert!(text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "{text}");
        assert_eq!(decode(&text).as_deref(), Some(bytes));
    }
    assert_eq!(encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(encode(b"\xfb\xff"), "-_8");
    assert_eq!(decode("Zm9v!"), None);
}

#[test]
fn a_link_holds_the_project() {
    let prj = (crate::sample::EXAMPLES[1].build)();
    let link = link("https://editor.example.com/app/#wiring", &prj).unwrap();
    assert!(link.starts_with("https://editor.example.com/app/#project="), "{}", &link[..60]);
    let back = project(code_of(&link).unwrap()).unwrap();
    assert_eq!(back.pages.len(), prj.pages.len());
    assert_eq!(back.to_json(), prj.to_json());
    // A small example fits where addresses are cut: its parts are those of the library.
    assert!(link.len() < LONG, "{} characters", link.len());
    let own = Project { parts: vec![crate::model::Part { number: "OWN-1".into(), ..Default::default() }], ..prj.clone() };
    assert_eq!(project(&code(&own).unwrap()).unwrap().parts[0].number, "OWN-1", "a part of its own comes whole");
}

#[test]
fn a_bigger_project_comes_back_whole() {
    let prj = crate::sample::demo_project();
    assert_eq!(project(&code(&prj).unwrap()).unwrap().to_json(), prj.to_json());
}

#[test]
fn the_code_is_found_in_the_address() {
    assert_eq!(code_of("#project=abc"), Some("abc"));
    assert_eq!(code_of("project=abc"), Some("abc"));
    assert_eq!(code_of("https://x/#wiring&project=abc"), Some("abc"));
    assert_eq!(code_of("#wiring"), None);
    assert_eq!(code_of("#project="), None);
    assert_eq!(code_of("#projects=abc"), None);
}

#[test]
fn a_broken_code_is_refused() {
    assert!(project("!!").is_err());
    assert!(project("Zm9vYmFy").is_err(), "not deflated");
    assert!(project(&encode(&miniz_oxide::deflate::compress_to_vec(b"{\"pages\": 3}", 6))).is_err(), "not a project");
}



#[test]
fn a_server_project_is_found_in_the_address() {
    let found = |server: &str, name: &str| Some((server.to_string(), name.to_string()));
    assert_eq!(server_project_of("#wiring&server=/projects&open=1E62"), found("/projects", "1E62"));
    assert_eq!(server_project_of("https://x/#open=1E62&server=https%3A%2F%2Fsrv%3A8091"), found("https://srv:8091", "1E62"));
    assert_eq!(server_project_of("server=/p&open=Cabinet%20A%2B"), found("/p", "Cabinet A+"));
    // Both parts are needed; nothing is guessed from a remembered server.
    assert_eq!(server_project_of("#wiring&open=1E62"), None);
    assert_eq!(server_project_of("#wiring&server=/projects"), None);
    assert_eq!(server_project_of("#server=&open=1E62"), None);
    assert_eq!(server_project_of("#server=/projects&open=%20"), None);
    assert_eq!(server_project_of("#servers=/p&opened=1E62"), None);
    // A broken escape is no name.
    assert_eq!(server_project_of("#server=/p&open=%E2%28"), None);
    assert_eq!(server_project_of("#server=/p&open=%G1"), None);
    assert_eq!(server_project_of("#server=/p&open=%+1"), None, "a sign is no hex digit");
    assert_eq!(server_project_of("#server=/p&open=%4"), None);
}

#[test]
fn a_share_code_and_a_server_project_are_told_apart() {
    let fragment = "#wiring&server=/projects&open=1E62&project=abc";
    assert_eq!(code_of(fragment), Some("abc"));
    assert!(server_project_of(fragment).is_some());
}

#[test]
fn the_server_of_a_link_is_an_address() {
    let origin = "https://wiring.example.com";
    assert_eq!(server_address("/projects", origin).as_deref(), Ok("https://wiring.example.com/projects"));
    assert_eq!(server_address("/projects/", "https://wiring.example.com/").as_deref(), Ok("https://wiring.example.com/projects/"));
    assert_eq!(server_address(" /projects ", origin).as_deref(), Ok("https://wiring.example.com/projects"));
    // Only the editor's own site: a link must not point the editor at another server.
    for refused in ["https://evil.example", "https://wiring.example.com/projects", "HTTP://srv:8091", "/\\evil.example/p"] {
        assert_eq!(server_address(refused, origin), Err(refused.to_string()), "{refused:?}");
    }
    for refused in ["", "projects", "//evil.example/p", "javascript:alert(1)", "file:///etc", "ftp://srv", "https://", "/p\nq"] {
        assert_eq!(server_address(refused, origin), Err(refused.trim().to_string()), "{refused:?}");
    }
    // Without a page (the desktop) a path has no site.
    assert!(server_address("/projects", "").is_err());
    assert!(server_address("/projects", "null").is_err());
}

#[test]
fn a_project_whose_link_could_not_be_opened_gets_none() {
    let mut prj = crate::sample::demo_project();
    prj.cables[0].length = f32::INFINITY;
    assert!(link("https://editor.example.com", &prj).unwrap_err().contains("cables[0].length"));
}
