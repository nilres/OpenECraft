//! The native transport of the requests to `https://` addresses (feature `pinning`; the
//! browser checks certificates itself): a ureq agent whose rustls verifier checks
//! certificates against the Mozilla roots, as ehttp does, and else takes the one pinned
//! for the address ([`crate::pins`]). A certificate that fails both is refused before
//! anything is sent; for a server the user named with its short code
//! ([`crate::pins::refuse`]).

use crate::pins::{self, Reason, Verdict};
use ehttp::streaming::Part;
use openecraft_i18n::tr_fmt;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{Resumption, WebPkiServerVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, OnceLock};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, TcpConnector, Transport, TransportAdapter};
use ureq::ResponseExt as _;

/// Sends `request` and waits for the answer: `https://` through the pinned transport,
/// plain `http://` through ehttp. Require encryption ([`crate::encryption`]) holds for
/// the request, for every address a redirect of `https://` leads to and for the answer.
pub fn fetch_blocking(request: &ehttp::Request) -> ehttp::Result<ehttp::Response> {
    if let Some(why) = crate::encryption::refused(&request.url) {
        return Err(why);
    }
    crate::encryption::checked(if https(&request.url) { send(request) } else { ehttp::fetch_blocking(request) })
}

pub(crate) fn https(url: &str) -> bool {
    url.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("https:"))
}

/// Sends `request` in a thread of its own; `on_done` gets the answer there.
pub fn fetch(request: ehttp::Request, on_done: impl 'static + Send + FnOnce(ehttp::Result<ehttp::Response>)) {
    std::thread::Builder::new().name("ehttp".into()).spawn(move || on_done(fetch_blocking(&request))).expect("thread for a request");
}

/// Sends `request` to an `https://` address in a thread of its own; `on_data` gets the
/// head of the answer and then its body piece by piece, as from `ehttp::streaming`.
pub(crate) fn stream(request: ehttp::Request, on_data: impl 'static + Send + Fn(ehttp::Result<Part>) -> ControlFlow<()>) {
    let run = move || {
        let (head, mut answer) = match open(&request, request.timeout) {
            Ok(opened) => opened,
            Err(e) => {
                let _ = on_data(Err(e));
                return;
            }
        };
        if on_data(Ok(Part::Response(head))).is_break() {
            return;
        }
        let mut body = answer.body_mut().as_reader();
        let mut buffer = [0; 2048];
        loop {
            let part = body.read(&mut buffer).map(|n| Part::Chunk(buffer[..n].to_vec())).map_err(|e| format!("Failed to read response body: {e}"));
            // An empty piece ends the answer.
            let end = !matches!(&part, Ok(Part::Chunk(bytes)) if !bytes.is_empty());
            if on_data(part).is_break() || end {
                return;
            }
        }
    };
    std::thread::Builder::new().name("ehttp".into()).spawn(run).expect("thread for a request");
}

fn send(request: &ehttp::Request) -> ehttp::Result<ehttp::Response> {
    // As ehttp: a POST waits for its answer without a limit.
    let (head, mut answer) = open(request, request.timeout.filter(|_| !request.method.contains_body()))?;
    let mut bytes = Vec::new();
    if let Err(e) = answer.body_mut().as_reader().read_to_end(&mut bytes) {
        if request.method != ehttp::Method::HEAD {
            return Err(format!("Failed to read response body: {e}"));
        }
    }
    Ok(ehttp::Response { url: head.url, ok: head.ok, status: head.status, status_text: head.status_text, headers: head.headers, bytes })
}

/// Sends `request` and waits for the head of the answer; `timeout` limits its body.
fn open(request: &ehttp::Request, timeout: Option<std::time::Duration>) -> ehttp::Result<(ehttp::PartialResponse, ureq::http::Response<ureq::Body>)> {
    let mut builder = ureq::http::Request::builder().method(request.method.as_str()).uri(&request.url);
    for (k, v) in &request.headers {
        builder = builder.header(k, v);
    }
    // As ehttp: a GET without a body sends none, a POST without one an empty one.
    let sent = if request.body.is_empty() && !request.method.contains_body() { run(builder, (), timeout) } else { run(builder, request.body.clone(), timeout) };
    let answer = sent.map_err(|e| match &e {
        ureq::Error::Other(refused) if refused.is::<Refused>() => refused.to_string(),
        // A redirect to plain http://, not followed.
        ureq::Error::RequireHttpsOnly(url) => crate::encryption::refused(url)
            .unwrap_or_else(|| tr_fmt!("The server redirects to {}, which is not encrypted: the request was not sent there.", pins::origin(url).unwrap_or_default())),
        _ => e.to_string(),
    })?;
    let mut headers = ehttp::Headers::default();
    for (k, v) in answer.headers() {
        headers.insert(k.as_str(), v.to_str().map_err(|e| format!("Failed to convert header value to string: {e}"))?);
    }
    headers.sort();
    let status = answer.status();
    let head = ehttp::PartialResponse {
        // Where the redirects ended.
        url: answer.get_uri().to_string(),
        ok: status.is_success(),
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("ERROR").to_string(),
        headers,
    };
    Ok((head, answer))
}

/// Follows redirects as ehttp does (without `Authorization` and cookies), but none to
/// `http://` while encryption is required: nothing is sent there.
fn run(builder: ureq::http::request::Builder, body: impl ureq::AsSendBody, timeout: Option<std::time::Duration>) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let http = builder.body(body)?;
    let agent = agent();
    agent.run(agent.configure_request(http).timeout_recv_body(timeout).http_status_as_error(false).https_only(crate::encryption::required()).build())
}

/// The agent of all requests. As with ehttp every request gets a connection of its own: a
/// certificate is checked for every request, and none meets a connection the server closes.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let connector = ().chain(ConnectProxyConnector::default()).chain(TcpConnector::default()).chain(Tls);
        ureq::Agent::with_parts(ureq::Agent::config_builder().max_idle_connections(0).build(), connector, DefaultResolver::default())
    })
}

/// The check against the Mozilla roots.
fn public() -> &'static WebPkiServerVerifier {
    static WEBPKI: OnceLock<Arc<WebPkiServerVerifier>> = OnceLock::new();
    WEBPKI.get_or_init(|| {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::new(rustls::crypto::ring::default_provider())).build().expect("the Mozilla roots")
    })
}

/// What a [`Verifier`] found out about a certificate the Mozilla roots do not vouch for.
#[derive(Debug)]
enum Found {
    /// Taken by its fingerprint; the pin of the address at this moment.
    Trusted(String, Reason, Option<String>),
    /// Refused; the user may trust this fingerprint.
    Unknown(String, Reason),
}

/// Checks the certificate of one connection: the Mozilla roots vouch for it, or it is the
/// one pinned for the address of this connection (after a redirect the new address).
///
/// The pin stands in for the signature of an authority and for the host name (a
/// self-signed certificate names the computer, clients also use its IP address): the user
/// compared this very certificate for this address. Its validity period still counts, and
/// the handshake has to be signed with its key.
#[derive(Debug)]
struct Verifier {
    origin: String,
    found: Mutex<Option<Found>>,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>], server_name: &ServerName<'_>, ocsp: &[u8], now: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let checked = public().verify_server_cert(end_entity, intermediates, server_name, ocsp, now);
        let Err(why) = &checked else { return checked };
        let cert = webpki::EndEntityCert::try_from(end_entity).map_err(|_| CertificateError::BadEncoding)?;
        // The certificate alone: webpki checks its period before it looks for the issuer.
        // `Other` is one marked as an authority itself (`openssl req -x509`).
        match public().verify_server_cert(end_entity, &[], server_name, ocsp, now) {
            Err(rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer | CertificateError::Other(_))) => {}
            Err(e) => return Err(e),
            Ok(_) => return checked,
        }
        let reason = reason(why, cert.issuer() == cert.subject());
        let fingerprint = openecraft_parts::certificate::fingerprint(&Sha256::digest(end_entity));
        let (found, answer) = match pins::verdict(&self.origin, &fingerprint) {
            Verdict::NotAsked => return checked,
            Verdict::Unknown => (Found::Unknown(fingerprint, reason), checked),
            Verdict::Trusted(pin) => (Found::Trusted(fingerprint, reason, pin), Ok(ServerCertVerified::assertion())),
        };
        *pins::lock(&self.found) = Some(found);
        answer
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        public().verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        public().verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        public().supported_verify_schemes()
    }
}

/// Why the public authorities do not vouch for a certificate (`why`: what the check said).
fn reason(why: &rustls::Error, self_signed: bool) -> Reason {
    match why {
        rustls::Error::InvalidCertificate(CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }) => Reason::OtherName,
        _ if self_signed => Reason::SelfSigned,
        _ => Reason::OtherAuthority,
    }
}

/// The text for the user about a certificate refused at the handshake.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// Wraps a connection in TLS with a [`Verifier`] of its own (ureq's connector takes none).
/// The handshake ends before the request is sent.
#[derive(Debug)]
struct Tls;

impl<In: Transport> Connector<In> for Tls {
    type Out = Either<In, TlsTransport>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(transport) = chained else { return Ok(None) };
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }
        let host = details.uri.host().unwrap_or_default().trim_start_matches('[').trim_end_matches(']');
        let name = ServerName::try_from(host.to_string()).map_err(|_| ureq::Error::Tls("invalid server name"))?;
        let origin = pins::origin(&details.uri.to_string()).ok_or(ureq::Error::Tls("invalid server name"))?;
        let verifier = Arc::new(Verifier { origin: origin.clone(), found: Mutex::new(None) });
        let mut config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_no_client_auth();
        // A resumed session would not ask the verifier again.
        config.resumption = Resumption::disabled();
        let mut conn = ClientConnection::new(Arc::new(config), name)?;
        let mut sock = TransportAdapter::new(transport.boxed());
        sock.set_timeout(details.timeout);
        let shaken = conn.complete_io(&mut sock);
        let found = pins::lock(&verifier.found).take();
        let refused = |fingerprint: &str, reason| ureq::Error::Other(Box::new(Refused(pins::refuse(&origin, fingerprint, reason).message())));
        match (shaken, found) {
            (Err(_), Some(Found::Unknown(fingerprint, reason))) => return Err(refused(&fingerprint, reason)),
            (Err(e), _) => return Err(e.into()),
            // Its pin was removed or replaced during the handshake.
            (Ok(_), Some(Found::Trusted(fingerprint, reason, pin))) if !pins::confirm(&origin, &fingerprint, &pin) => return Err(refused(&fingerprint, reason)),
            (Ok(_), _) => {}
        }
        let buffers = LazyBuffers::new(details.config.input_buffer_size(), details.config.output_buffer_size());
        Ok(Some(Either::B(TlsTransport { buffers, stream: StreamOwned { conn, sock } })))
    }
}

struct TlsTransport {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl std::fmt::Debug for TlsTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsTransport").finish()
    }
}

impl Transport for TlsTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let amount = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
