use super::*;
use axum::response::Redirect;
use axum::routing::get;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::pki_types::PrivateKeyDer;
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use std::sync::atomic::{AtomicUsize, Ordering};

/// An HTTPS server of `config` on a free port of this computer: its address.
fn serve(config: Arc<rustls::ServerConfig>, app: axum::Router) -> String {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();
    tcp.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        runtime.block_on(async move {
            let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
            let listener = openecraft_auth::tls::Listener::serve(tokio::net::TcpListener::from_std(tcp).unwrap(), config).unwrap();
            axum::serve(listener, app).await.unwrap();
        });
    });
    format!("https://127.0.0.1:{port}")
}

fn hello() -> axum::Router {
    axum::Router::new().route("/", get(|| async { "hello" }))
}

/// A server with a new certificate of `--tls-self-signed`: its address and fingerprint.
fn server(name: &str, app: axum::Router) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("oec-pinned-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = openecraft_auth::tls::load(&openecraft_auth::tls::Source::SelfSigned(dir.clone())).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (serve(config.server, app), config.fingerprint)
}

/// A server that shows `cert` and signs with `key`, whether they fit or not.
fn server_with(cert: &rcgen::Certificate, key: &KeyPair) -> (String, String) {
    let provider = rustls::crypto::ring::default_provider();
    let key = provider.key_provider.load_private_key(PrivateKeyDer::Pkcs8(key.serialize_der().into())).unwrap();
    let shown = CertifiedKey::new(vec![cert.der().clone()], key);
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider)).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_cert_resolver(Arc::new(SingleCertAndKey::from(shown)));
    (serve(Arc::new(config), hello()), openecraft_auth::tls::fingerprint(cert.der()))
}

fn params() -> CertificateParams {
    CertificateParams::new(vec!["parts.lan".to_string()]).unwrap()
}

fn ask(site: &str) -> ehttp::Result<ehttp::Response> {
    fetch_blocking(&ehttp::Request::get(format!("{site}/")))
}

#[test]
fn a_self_signed_certificate_is_trusted_only_when_pinned() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let (site, fingerprint) = server("first", axum::Router::new().route("/", get(move || async move { count.fetch_add(1, Ordering::SeqCst); "hello" })));
    let code = openecraft_parts::certificate::short_code(&fingerprint);

    let refused = ask(&site).unwrap_err();
    assert!(refused.starts_with("First connection") && refused.contains(&code) && refused.contains(&site), "{refused}");
    assert_eq!(pins::pending().map(|r| (r.origin, r.fingerprint)), Some((site.clone(), fingerprint.clone())));
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no request before the certificate is trusted");

    pins::trust(&site, &fingerprint);
    let answer = ask(&site).unwrap();
    assert_eq!((answer.status, answer.text()), (200, Some("hello")));

    // The connection kept for the next request is not used once the pin is gone.
    pins::remove(&site);
    assert!(ask(&site).is_err());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    pins::dismiss(&site);

    // A certificate other than the pinned one: refused with both codes.
    let (other, fingerprint) = server("changed", hello());
    pins::trust(&other, "00:11:22:33:44:55:66:77:88:99");
    let changed = ask(&other).unwrap_err();
    let code = openecraft_parts::certificate::short_code(&fingerprint);
    assert!(changed.contains(&code) && changed.contains("0011-2233-4455-6677"), "{changed}");
    assert_eq!(pins::pending(), None);
    pins::remove(&other);
}

/// `--trust` and `OPENECRAFT_TRUST` of the command line.
#[test]
fn a_code_given_beforehand_pins_the_certificate() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (site, fingerprint) = server("accepted", hello());
    pins::accept(&fingerprint);
    assert_eq!(ask(&site).unwrap().status, 200);
    assert_eq!(pins::get(&site), Some(fingerprint));
    pins::remove(&site);
}

#[test]
fn the_background_fetch_takes_the_pinned_transport() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (site, fingerprint) = server("background", hello());
    pins::trust(&site, &fingerprint);
    let (tx, rx) = std::sync::mpsc::channel();
    crate::fetch(ehttp::Request::get(format!("{site}/")), move |r| tx.send(r.map(|a| a.status)).unwrap());
    assert_eq!(rx.recv().unwrap(), Ok(200));
    pins::remove(&site);
}

#[test]
fn certificates_of_a_company_authority_and_of_openssl_can_be_pinned() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let mut authority = params();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let (ca_key, key) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let own = authority.self_signed(&ca_key).unwrap();
    let issued = params().signed_by(&key, &Issuer::from_params(&authority, &ca_key)).unwrap();
    // `openssl req -x509` marks its self-signed certificate as an authority.
    for (site, fingerprint) in [server_with(&issued, &key), server_with(&own, &ca_key)] {
        let refused = ask(&site).unwrap_err();
        assert!(refused.contains(&openecraft_parts::certificate::short_code(&fingerprint)), "{refused}");
        pins::trust(&site, &fingerprint);
        assert_eq!(ask(&site).unwrap().status, 200);
        pins::remove(&site);
    }
}

#[test]
fn a_pin_does_not_help_an_expired_certificate_or_one_without_its_key() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let key = KeyPair::generate().unwrap();
    let mut old = params();
    old.not_after = rcgen::date_time_ymd(2001, 1, 1);
    let (site, fingerprint) = server_with(&old.self_signed(&key).unwrap(), &key);
    assert!(ask(&site).unwrap_err().contains("expired"));
    assert_eq!(pins::pending(), None, "nothing to trust");
    pins::trust(&site, &fingerprint);
    let refused = ask(&site).unwrap_err();
    assert!(refused.contains("expired"), "{refused}");
    pins::remove(&site);

    // Another computer shows the pinned certificate, which is public.
    let (site, fingerprint) = server_with(&params().self_signed(&key).unwrap(), &KeyPair::generate().unwrap());
    pins::trust(&site, &fingerprint);
    let refused = ask(&site).unwrap_err();
    assert!(refused.contains("BadSignature") || refused.contains("bad signature"), "{refused}");
    pins::remove(&site);
}

#[test]
fn a_redirect_is_checked_like_a_request() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (target, target_print) = server("target", hello());
    let to = format!("{target}/");
    let app = axum::Router::new().route("/", get(move || async move { Redirect::temporary(&to) })).route("/plain", get(|| async { Redirect::temporary("http://parts.invalid/") }));
    let (site, fingerprint) = server("redirect", app);
    pins::trust(&site, &fingerprint);

    // The pin of the first address does not count for the second, and the question names it.
    let refused = ask(&site).unwrap_err();
    assert!(refused.contains(&target) && !refused.contains(&site), "{refused}");
    assert_eq!(pins::pending().map(|r| (r.origin, r.fingerprint)), Some((target.clone(), target_print.clone())));
    pins::trust(&target, &target_print);
    assert_eq!(ask(&site).unwrap().url, format!("{target}/"), "where the redirect ended");

    // Require encryption: not followed to http:// (no look-up of the name either).
    let refused = fetch_blocking(&ehttp::Request::get(format!("{site}/plain"))).unwrap_err();
    assert!(refused.contains("http://parts.invalid is not encrypted"), "{refused}");
    pins::remove(&site);
    pins::remove(&target);
}
