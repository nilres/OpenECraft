use super::*;
use axum::response::Redirect;
use axum::routing::get;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::pki_types::PrivateKeyDer;
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use std::sync::atomic::{AtomicUsize, Ordering};

fn hello() -> axum::Router {
    axum::Router::new().route("/", get(|| async { "hello" }))
}

/// A server the user named, with a new certificate of `--tls-self-signed`: its address and
/// fingerprint.
fn server(name: &str, app: axum::Router) -> (String, String) {
    let (site, fingerprint) = openecraft_auth::tls::self_signed_test_server(&format!("pinned-{name}"), app);
    pins::server(&site);
    (site, fingerprint)
}

/// A server that shows `cert` and signs with `key`, whether they fit or not.
fn server_with(cert: &rcgen::Certificate, key: &KeyPair) -> (String, String) {
    let provider = rustls::crypto::ring::default_provider();
    let key = provider.key_provider.load_private_key(PrivateKeyDer::Pkcs8(key.serialize_der().into())).unwrap();
    let shown = CertifiedKey::new(vec![cert.der().clone()], key);
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider)).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_cert_resolver(Arc::new(SingleCertAndKey::from(shown)));
    let site = openecraft_auth::tls::test_server(Arc::new(config), hello());
    pins::server(&site);
    (site, openecraft_auth::tls::fingerprint(cert.der()))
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

    // No connection of an earlier request is used once the pin is gone.
    pins::remove(&site);
    assert!(ask(&site).is_err());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    pins::answer(&pins::pending().unwrap(), false);

    // A certificate other than the pinned one: refused with both codes.
    let (other, fingerprint) = server("changed", hello());
    pins::trust(&other, "00:11:22:33:44:55:66:77:88:99:AA:BB:CC");
    let changed = ask(&other).unwrap_err();
    let code = openecraft_parts::certificate::short_code(&fingerprint);
    assert!(changed.contains(&code) && changed.contains("0011-2233-4455-6677-8899-AABB"), "{changed}");
    assert_eq!(pins::pending(), None);
    pins::remove(&other);
}

/// `--trust` and `OPENECRAFT_TRUST` of the command line.
#[test]
fn a_code_given_beforehand_pins_the_certificate() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (site, fingerprint) = server("accepted", hello());
    pins::accept(&fingerprint, std::slice::from_ref(&site));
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
    authority.distinguished_name.push(rcgen::DnType::CommonName, "Company authority");
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let (ca_key, key) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let own = authority.self_signed(&ca_key).unwrap();
    let issued = params().signed_by(&key, &Issuer::from_params(&authority, &ca_key)).unwrap();
    // `openssl req -x509` marks its self-signed certificate as an authority.
    let company = server_with(&issued, &key);
    for (site, fingerprint) in [company.clone(), server_with(&own, &ca_key)] {
        let refused = ask(&site).unwrap_err();
        assert!(refused.contains(&openecraft_parts::certificate::short_code(&fingerprint)), "{refused}");
        let asked = pins::pending().unwrap();
        assert_eq!(asked.reason, if site == company.0 { Reason::OtherAuthority } else { Reason::SelfSigned });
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
    let app = axum::Router::new().route("/", get(move || async move { Redirect::temporary(&to) })).route("/plain", get(|| async { Redirect::temporary("http://parts.invalid/") })).route("/local", get(|| async { Redirect::temporary("http://127.0.0.1:9/") }));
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
    let refused = fetch_blocking(&ehttp::Request::get(format!("{site}/local"))).unwrap_err();
    assert!(refused.contains("redirects to http://127.0.0.1:9,"), "{refused}");
    pins::remove(&site);
    pins::remove(&target);
}

#[test]
fn a_server_the_user_did_not_name_is_not_asked_about() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (stranger, print) = openecraft_auth::tls::self_signed_test_server("stranger", hello());
    let to = format!("{stranger}/");
    let (site, fingerprint) = server("leads", axum::Router::new().route("/", get(move || async move { Redirect::temporary(&to) })));
    pins::trust(&site, &fingerprint);
    pins::trust(&stranger, &print);
    for asked in [&stranger, &site] {
        let refused = ask(asked).unwrap_err();
        assert!(refused.contains("UnknownIssuer") && !refused.contains("First connection"), "{refused}");
    }
    assert_eq!(pins::pending(), None);
    pins::remove(&site);
    pins::remove(&stranger);
}

/// The updates of the program: a pin does not count and nothing is asked.
#[test]
fn a_public_request_takes_no_pin() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (site, fingerprint) = server("public", hello());
    let (tx, rx) = std::sync::mpsc::channel();
    let fetch = |tx: std::sync::mpsc::Sender<bool>| crate::fetch_public(ehttp::Request::get(format!("{site}/")), move |r| tx.send(r.is_ok()).unwrap());
    fetch(tx.clone());
    assert!(!rx.recv().unwrap());
    assert_eq!(pins::pending(), None);
    pins::trust(&site, &fingerprint);
    fetch(tx);
    assert!(!rx.recv().unwrap());
    pins::remove(&site);
}

#[test]
fn an_answer_is_streamed_from_a_pinned_server() {
    let _turn = pins::lock(&pins::TEST_LOCK);
    let (site, fingerprint) = server("stream", hello());
    let stream = || {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::stream(ehttp::Request::get(format!("{site}/")), move |part| {
            tx.send(part.map(|p| match p {
                Part::Response(head) => head.status.to_string(),
                Part::Chunk(bytes) => String::from_utf8(bytes).unwrap(),
            }))
            .unwrap();
            ControlFlow::Continue(())
        });
        rx.into_iter().collect::<Result<Vec<_>, _>>()
    };
    assert!(stream().unwrap_err().contains("First connection"));
    pins::answer(&pins::pending().unwrap(), true);
    assert_eq!(pins::get(&site), Some(fingerprint));
    assert_eq!(stream().unwrap(), ["200", "hello", ""]);
    pins::remove(&site);
}

#[test]
fn a_public_certificate_for_another_name_is_told_apart() {
    let name = rustls::Error::InvalidCertificate(CertificateError::NotValidForName);
    let issuer = rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer);
    assert_eq!([reason(&name, false), reason(&issuer, false), reason(&issuer, true)], [Reason::OtherName, Reason::OtherAuthority, Reason::SelfSigned]);
}
