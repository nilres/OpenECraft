use super::*;
use serde_json::json;
use std::io::Read;

fn send(port: u16, headers: &str, body: &str) -> (String, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST {PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().to_string(), body.to_string())
}

#[test]
fn messages_with_the_token_reach_the_editor_and_get_its_answer() {
    let endpoint = Endpoint::start(0, "secret".into(), Arc::new(|| {})).unwrap();
    let port = endpoint.port();
    assert!(endpoint.url().ends_with("/mcp"));
    let answering = std::thread::spawn(move || {
        let mut answered = 0;
        while answered < 2 {
            for incoming in endpoint.poll() {
                let reply = incoming.message.get("id").map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
                incoming.answer(reply);
                answered += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let auth = "Authorization: Bearer secret\r\n";
    let (status, body) = send(port, auth, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["id"], 1);
    let (status, _) = send(port, auth, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(status, "HTTP/1.1 202 Accepted");
    answering.join().unwrap();
}

#[test]
fn requests_without_the_token_or_from_other_pages_are_refused() {
    let endpoint = Endpoint::start(0, "secret".into(), Arc::new(|| {})).unwrap();
    let port = endpoint.port();
    assert_eq!(send(port, "", "{}").0, "HTTP/1.1 401 Unauthorized");
    assert_eq!(send(port, "Authorization: Bearer secreT\r\n", "{}").0, "HTTP/1.1 401 Unauthorized");
    assert_eq!(send(port, "Authorization: Bearer secret\r\nOrigin: http://evil.example\r\n", "{}").0, "HTTP/1.1 403 Forbidden");
    assert_eq!(send(port, "Authorization: Bearer secret\r\n", "[1]").0, "HTTP/1.1 400 Bad Request");
}

#[test]
fn tokens_differ() {
    let (a, b) = (new_token(), new_token());
    assert_eq!(a.len(), 64);
    assert_ne!(a, b);
    assert!(origin_allowed(None, 5) && origin_allowed(Some("http://localhost:5"), 5) && !origin_allowed(Some("http://localhost:6"), 5));
}
