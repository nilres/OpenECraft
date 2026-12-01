//! The MCP server of the running editor for agents on this computer (Claude Code,
//! Claude Desktop, VS Code, Cursor, `openecraft-cli mcp --attach`): the Streamable
//! HTTP transport of MCP with answers as JSON, on 127.0.0.1 only, for requests with
//! the token of the editor. Messages go to the UI thread ([`Endpoint::poll`]), which
//! answers them with the open project; the connection waits meanwhile (the user may
//! have to allow a change). Not in the browser: it has no sockets.

use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Path of the endpoint.
pub const PATH: &str = "/mcp";

/// Longest wait for an answer of the editor (the user may have to allow a change).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(15 * 60);

const MAX_BODY: usize = 16 << 20;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// A message of an agent waiting for its answer.
pub struct Incoming {
    pub message: Value,
    reply: Sender<Option<Value>>,
}

impl Incoming {
    /// Answers the message; `None` for a notification.
    pub fn answer(self, reply: Option<Value>) {
        let _ = self.reply.send(reply);
    }
}

pub struct Endpoint {
    port: u16,
    stop: Arc<AtomicBool>,
    incoming: Receiver<Incoming>,
}

impl Endpoint {
    /// Listens on 127.0.0.1:`port` (0: a free port); `wake` is called for every
    /// message (to repaint the UI).
    pub fn start(port: u16, token: String, wake: Wake) -> Result<Endpoint, String> {
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (tx, incoming) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (tx, token, wake, stopped) = (tx.clone(), token.clone(), wake.clone(), stopped.clone());
                        std::thread::spawn(move || serve(stream, port, &token, &tx, &wake, &stopped));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        });
        Ok(Endpoint { port, stop, incoming })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address agents connect to.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}{PATH}", self.port)
    }

    /// The messages that arrived.
    pub fn poll(&self) -> Vec<Incoming> {
        self.incoming.try_iter().collect()
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut words = line.split_whitespace();
    let (method, target) = (words.next()?.to_string(), words.next()?.to_string());
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let length: usize = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    if length > MAX_BODY {
        return None;
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let path = target.split('?').next().unwrap_or_default().to_string();
    Some(Request { method, path, headers, body })
}

fn respond(stream: &mut TcpStream, status: &str, body: &[u8]) -> std::io::Result<()> {
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    write!(stream, "HTTP/1.1 {status}\r\n{kind}Content-Length: {}\r\n\r\n", body.len())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Same length and bytes, compared in constant time.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Only pages of the endpoint itself may send requests from a browser (DNS rebinding).
fn origin_allowed(origin: Option<&str>, port: u16) -> bool {
    origin.is_none_or(|o| o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}"))
}

fn serve(stream: TcpStream, port: u16, token: &str, tx: &Sender<Incoming>, wake: &Wake, stopped: &AtomicBool) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
    let Ok(mut out) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    while let Some(req) = read_request(&mut reader) {
        if stopped.load(Ordering::Relaxed) {
            return;
        }
        let authorized = req.header("authorization").and_then(|a| a.strip_prefix("Bearer ")).is_some_and(|t| same(t.trim(), token));
        let result = if req.path != PATH {
            respond(&mut out, "404 Not Found", b"")
        } else if !origin_allowed(req.header("origin"), port) {
            respond(&mut out, "403 Forbidden", b"")
        } else if !authorized {
            respond(&mut out, "401 Unauthorized", br#"{"error":"the token of the editor is missing or wrong"}"#)
        } else if req.method != "POST" {
            // No stream of messages from the server: it sends none.
            respond(&mut out, "405 Method Not Allowed", b"")
        } else {
            match serde_json::from_slice::<Value>(&req.body) {
                Ok(message) if message.is_object() => {
                    let (reply, answer) = channel();
                    if tx.send(Incoming { message, reply }).is_err() {
                        return;
                    }
                    wake();
                    match answer.recv_timeout(ANSWER_TIMEOUT) {
                        Ok(Some(v)) => respond(&mut out, "200 OK", v.to_string().as_bytes()),
                        Ok(None) => respond(&mut out, "202 Accepted", b""),
                        Err(_) => respond(&mut out, "503 Service Unavailable", b""),
                    }
                }
                _ => respond(&mut out, "400 Bad Request", br#"{"error":"one JSON-RPC message per request"}"#),
            }
        };
        let close = req.header("connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));
        if result.is_err() || close {
            return;
        }
    }
}

/// A token nobody can guess, from the random keys of the standard library (desktop:
/// the browser has no endpoint).
pub fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(i);
            format!("{:016x}", h.finish())
        })
        .collect()
}

#[cfg(test)]
mod tests;
