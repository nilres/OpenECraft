use super::*;
use axum::body::Body;
use axum::http::Request;

#[tokio::test]
async fn answers_get_the_security_headers() {
    let resp = security_headers(Response::new(Body::from("x"))).await;
    let h = resp.headers();
    assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(h[header::X_FRAME_OPTIONS], "DENY");
    assert_eq!(h[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(h[header::CONTENT_SECURITY_POLICY], DEFAULT_CSP);
    // A policy of the answer is kept.
    let mut own = Response::new(Body::from("x"));
    own.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'self'"));
    assert_eq!(security_headers(own).await.headers()[header::CONTENT_SECURITY_POLICY], "default-src 'self'");
}

#[tokio::test]
async fn client_address() {
    let (mut parts, _) = Request::new(Body::empty()).into_parts();
    assert_eq!(ClientIp::from_request_parts(&mut parts, &()).await.unwrap(), ClientIp(None));
    parts.extensions.insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 7], 4711))));
    assert_eq!(ClientIp::from_request_parts(&mut parts, &()).await.unwrap(), ClientIp(Some(IpAddr::from([192, 0, 2, 7]))));
}

/// The client of a request with `headers` from `peer`, with 127.0.0.1 as trusted proxy.
async fn ip(headers: &[(&str, &str)], peer: [u8; 4], client_header: Option<&str>) -> IpAddr {
    let mut req = Request::builder();
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let (mut parts, _) = req.body(Body::empty()).unwrap().into_parts();
    parts.extensions.insert(ConnectInfo(SocketAddr::from((peer, 4711))));
    parts.extensions.insert(TrustedProxies { addresses: vec![IpAddr::from(LOCAL)], client_header: client_ip_header(client_header).unwrap() });
    ClientIp::from_request_parts(&mut parts, &()).await.unwrap().0.unwrap()
}

const LOCAL: [u8; 4] = [127, 0, 0, 1];
const CF: Option<&str> = Some("CF-Connecting-IP");

#[tokio::test]
async fn trusted_proxies_name_the_client() {
    let xff = [("X-Forwarded-For", "203.0.113.1, 203.0.113.2")];
    assert_eq!(ip(&xff, LOCAL, None).await, IpAddr::from([203, 0, 113, 2]), "the address the proxy added");
    assert_eq!(ip(&xff, [192, 0, 2, 7], None).await, IpAddr::from([192, 0, 2, 7]), "others cannot name a client");
    let lines = [("X-Forwarded-For", "203.0.113.1"), ("X-Forwarded-For", "203.0.113.2")];
    assert_eq!(ip(&lines, LOCAL, None).await, IpAddr::from([203, 0, 113, 2]), "the line the proxy added");
    assert_eq!(ip(&[("X-Forwarded-For", "nonsense")], LOCAL, None).await, IpAddr::from(LOCAL));
    assert_eq!(ip(&[], LOCAL, None).await, IpAddr::from(LOCAL));
}

#[tokio::test]
async fn clients_do_not_choose_their_address_with_the_header_of_another_proxy() {
    // nginx and Caddy pass on the CF-Connecting-IP of the client.
    for spoofed in ["198.51.100.1", "198.51.100.2"] {
        let headers = [("CF-Connecting-IP", spoofed), ("X-Forwarded-For", "203.0.113.2")];
        assert_eq!(ip(&headers, LOCAL, None).await, IpAddr::from([203, 0, 113, 2]));
        assert_eq!(ip(&headers[..1], LOCAL, None).await, IpAddr::from(LOCAL), "without the header of the proxy");
    }
    // The same for X-Forwarded-For when another header is named.
    assert_eq!(ip(&[("X-Forwarded-For", "198.51.100.1")], LOCAL, CF).await, IpAddr::from(LOCAL));
}

#[tokio::test]
async fn cloudflare_names_the_client() {
    // Cloudflare adds the visitor to an X-Forwarded-For the visitor sent; cloudflared passes both on.
    let tunnel = [("CF-Connecting-IP", "198.51.100.9"), ("X-Forwarded-For", "203.0.113.1,198.51.100.9")];
    assert_eq!(ip(&tunnel, LOCAL, None).await, IpAddr::from([198, 51, 100, 9]));
    assert_eq!(ip(&tunnel, LOCAL, CF).await, IpAddr::from([198, 51, 100, 9]));
    // nginx between cloudflared and the server adds the address of cloudflared.
    let behind_nginx = [("CF-Connecting-IP", "198.51.100.9"), ("X-Forwarded-For", "198.51.100.9, 172.18.0.2")];
    assert_eq!(ip(&behind_nginx, LOCAL, CF).await, IpAddr::from([198, 51, 100, 9]));
}

#[test]
fn the_client_header_is_checked() {
    assert_eq!(client_ip_header(None).unwrap(), DEFAULT_CLIENT_IP_HEADER);
    assert_eq!(client_ip_header(Some(" ")).unwrap(), DEFAULT_CLIENT_IP_HEADER);
    assert_eq!(client_ip_header(CF).unwrap(), "cf-connecting-ip");
    assert!(client_ip_header(Some("X Real IP")).is_err());
}
